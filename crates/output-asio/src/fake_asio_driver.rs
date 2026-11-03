// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure-Rust fake `IASIO` COM driver (`IAsioVtable`) with a background RT callback thread
//! for deterministic CI testing (PCM, DoP, and Native DSD) without physical ASIO hardware.

use crate::driver_thread::AsioDriverFactory;
use crate::ffi_iasio_vtable::{
    ASE_OK, ASE_SUCCESS, ASIO_TRUE, ASIOSTDSDInt8MSB1, ASIOSTInt32LSB, AsioBool, AsioBufferInfo,
    AsioCallbacks, AsioChannelInfo, AsioError, AsioIoFormat, AsioSampleRate, AsioSampleType,
    AsioSamples, AsioTimeStamp, IAsio, IAsioVtable, kASIODSDFormat, kASIOPCMFormat,
    kAsioCanDoIoFormat, kAsioResetRequest, kAsioSetIoFormat,
};
use core::ffi::c_void;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

type P = *mut IAsio;
type I = *mut i32;

#[derive(Clone)]
pub struct FakeDriverConfig {
    pub sample_type: AsioSampleType,
    pub dsd_sample_type_after_set: AsioSampleType,
    pub preferred_buffer_size: i32,
    pub sample_rate_mismatch_offset: f64,
    pub callback_sleep: Option<Duration>,
    pub trigger_reset_at_cb: Option<u64>,
    pub reset_fired: Arc<AtomicBool>,
    pub total_callbacks: Arc<AtomicU64>,
    pub current_io_format: Arc<AtomicI32>,
    pub buffers_disposed: Arc<AtomicBool>,
}

impl Default for FakeDriverConfig {
    fn default() -> Self {
        Self {
            sample_type: ASIOSTInt32LSB,
            dsd_sample_type_after_set: ASIOSTDSDInt8MSB1,
            preferred_buffer_size: 64,
            sample_rate_mismatch_offset: 0.0,
            callback_sleep: Some(Duration::from_micros(250)),
            trigger_reset_at_cb: None,
            reset_fired: Arc::new(AtomicBool::new(false)),
            total_callbacks: Arc::new(AtomicU64::new(0)),
            current_io_format: Arc::new(AtomicI32::new(kASIOPCMFormat)),
            buffers_disposed: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[repr(C)]
pub struct FakeAsioDriver {
    pub vtbl: *const IAsioVtable,
    pub cfg: FakeDriverConfig,
    pub current_rate: f64,
    pub buffers: [[Vec<u8>; 2]; 2],
    pub callbacks: Option<AsioCallbacks>,
    pub running: Arc<AtomicBool>,
    pub worker: Option<JoinHandle<()>>,
}

impl FakeAsioDriver {
    pub fn into_factory(cfg: FakeDriverConfig) -> AsioDriverFactory {
        Arc::new(move || {
            let b = Box::new(Self {
                vtbl: &FAKE_ASIO_VTABLE,
                cfg: cfg.clone(),
                current_rate: 48_000.0,
                buffers: Default::default(),
                callbacks: None,
                running: Arc::new(AtomicBool::new(false)),
                worker: None,
            });
            Ok(Box::into_raw(b).cast::<IAsio>())
        })
    }

    fn stop_worker(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

unsafe fn as_fake<'a>(this: P) -> &'a mut FakeAsioDriver {
    // SAFETY: `this` was allocated via `Box::into_raw(Box<FakeAsioDriver>)`.
    unsafe { &mut *this.cast::<FakeAsioDriver>() }
}

macro_rules! vtbl_fns {
    ($(fn $name:ident($($arg:ident : $ty:ty),*) -> $ret:ty $body:block)*) => {
        $(unsafe extern "system" fn $name($($arg: $ty),*) -> $ret {
            // SAFETY: Invoked by ASIO host on a valid `FakeAsioDriver` COM pointer and valid out-pointers.
            #[allow(unused_unsafe)]
            unsafe { $body }
        })*
    };
}

vtbl_fns! {
    fn f_qi(_t: P, _iid: *const c_void, _ppv: *mut *mut c_void) -> i32 { 0 }
    fn f_add(_t: P) -> u32 { 1 }
    fn f_rel(t: P) -> u32 { as_fake(t).stop_worker(); drop(Box::from_raw(t.cast::<FakeAsioDriver>())); 0 }
    fn f_init(_t: P, _sys: *mut c_void) -> AsioBool { ASIO_TRUE }
    fn f_name(_t: P, n: *mut u8) -> () { ptr::copy_nonoverlapping(c"FakeAsioDriver".as_ptr().cast(), n, 15); }
    fn f_ver(_t: P) -> i32 { 2 }
    fn f_err(_t: P, s: *mut u8) -> () { *s = 0; }
    fn f_stop(t: P) -> AsioError { as_fake(t).running.store(false, Ordering::Release); ASE_OK }
    fn f_ch(_t: P, ins: I, outs: I) -> AsioError { (*ins, *outs) = (0, 2); ASE_OK }
    fn f_bsz(t: P, a: I, b: I, c: I, d: I) -> AsioError { (*a, *b, *c, *d) = (16, 65536, as_fake(t).cfg.preferred_buffer_size, 16); ASE_OK }
    fn f_can_r(t: P, r: AsioSampleRate) -> AsioError {
        let is_dsd = as_fake(t).cfg.current_io_format.load(Ordering::Acquire) == kASIODSDFormat;
        let ok = if is_dsd { matches!(r as u32, 2_822_400 | 5_644_800 | 11_289_600 | 22_579_200) } else { (44_100.0..=768_000.0).contains(&r) };
        if ok { ASE_OK } else { -995 }
    }
    fn f_get_r(t: P, o: *mut AsioSampleRate) -> AsioError { *o = as_fake(t).current_rate + as_fake(t).cfg.sample_rate_mismatch_offset; ASE_OK }
    fn f_set_r(t: P, r: AsioSampleRate) -> AsioError { as_fake(t).current_rate = r; ASE_OK }
    fn f_clk(_t: P, _c: *mut c_void, n: I) -> AsioError { *n = 0; ASE_OK }
    fn f_sclk(_t: P, _s: i32) -> AsioError { ASE_OK }
    fn f_spos(_t: P, sp: *mut AsioSamples, ts: *mut AsioTimeStamp) -> AsioError { (*sp, *ts) = (AsioSamples::default(), AsioTimeStamp::default()); ASE_OK }
    fn f_cinfo(t: P, i: *mut AsioChannelInfo) -> AsioError {
        let drv = as_fake(t);
        (*i).is_active = ASIO_TRUE;
        let is_dsd = drv.cfg.current_io_format.load(Ordering::Acquire) == kASIODSDFormat;
        (*i).sample_type = if is_dsd { drv.cfg.dsd_sample_type_after_set } else { drv.cfg.sample_type };
        ASE_OK
    }
    fn f_dbuf(t: P) -> AsioError { let d = as_fake(t); d.stop_worker(); d.callbacks = None; d.cfg.buffers_disposed.store(true, Ordering::Release); ASE_OK }
    fn f_noop(_t: P) -> AsioError { ASE_OK }
    fn f_fut(t: P, sel: i32, opt: *mut c_void) -> AsioError {
        if opt.is_null() { return -1000; }
        let ft = (*opt.cast::<AsioIoFormat>()).format_type;
        if !(ft == kASIOPCMFormat || ft == kASIODSDFormat) { return -1000; }
        if sel == kAsioSetIoFormat { as_fake(t).cfg.current_io_format.store(ft, Ordering::Release); }
        if sel == kAsioCanDoIoFormat || sel == kAsioSetIoFormat { ASE_SUCCESS } else { -1000 }
    }
    fn f_start(this: P) -> AsioError {
        let drv = as_fake(this);
        let Some(cbs) = drv.callbacks else { return -997 };
        drv.running.store(true, Ordering::Release);
        let (run, sd, ra, rf, tc) = (Arc::clone(&drv.running), drv.cfg.callback_sleep, drv.cfg.trigger_reset_at_cb, Arc::clone(&drv.cfg.reset_fired), Arc::clone(&drv.cfg.total_callbacks));
        drv.worker = Some(thread::spawn(move || {
            let mut idx = 0i32;
            while run.load(Ordering::Acquire) {
                // SAFETY: Calls the registered ASIO host `bufferSwitch` callback with `idx` in `{0, 1}`.
                unsafe { (cbs.buffer_switch)(idx, ASIO_TRUE) };
                idx ^= 1;
                let n = tc.fetch_add(1, Ordering::Relaxed) + 1;
                if ra.is_some_and(|t| n >= t) && !rf.swap(true, Ordering::AcqRel) {
                    // SAFETY: Sends `kAsioResetRequest` via `asioMessage` to test `Player` recovery.
                    let _ = unsafe { (cbs.asio_message)(kAsioResetRequest, 0, ptr::null_mut(), ptr::null_mut()) };
                }
                sd.map_or_else(thread::yield_now, thread::sleep);
            }
        }));
        ASE_OK
    }
    fn f_cbuf(this: P, infos: *mut AsioBufferInfo, num_ch: i32, buf_sz: i32, cbs: *const AsioCallbacks) -> AsioError {
        if num_ch != 2 || buf_sz <= 0 || infos.is_null() || cbs.is_null() { return -998; }
        let (drv, bytes) = (as_fake(this), (buf_sz as usize) * 4);
        for ch in 0..2 {
            drv.buffers[ch] = [vec![0u8; bytes], vec![0u8; bytes]];
            let [ref mut b0, ref mut b1] = drv.buffers[ch];
            (*infos.add(ch)).buffers = [b0.as_mut_ptr().cast(), b1.as_mut_ptr().cast()];
        }
        drv.callbacks = Some(*cbs);
        ASE_OK
    }
}

static FAKE_ASIO_VTABLE: IAsioVtable = IAsioVtable {
    query_interface: f_qi,
    add_ref: f_add,
    release: f_rel,
    init: f_init,
    get_driver_name: f_name,
    get_driver_version: f_ver,
    get_error_message: f_err,
    start: f_start,
    stop: f_stop,
    get_channels: f_ch,
    get_latencies: f_ch,
    get_buffer_size: f_bsz,
    can_sample_rate: f_can_r,
    get_sample_rate: f_get_r,
    set_sample_rate: f_set_r,
    get_clock_sources: f_clk,
    set_clock_source: f_sclk,
    get_sample_position: f_spos,
    get_channel_info: f_cinfo,
    create_buffers: f_cbuf,
    dispose_buffers: f_dbuf,
    control_panel: f_noop,
    future: f_fut,
    output_ready: f_noop,
};
