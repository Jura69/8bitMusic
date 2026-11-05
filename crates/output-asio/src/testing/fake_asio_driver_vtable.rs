// SPDX-License-Identifier: GPL-3.0-or-later

//! `IAsioVtable` entry points of the fake ASIO driver. Every entry is called by the host
//! through `FAKE_ASIO_VTABLE` with a live `FakeAsioDriver` `this` pointer and valid
//! out-pointers, which is the precondition each `// SAFETY:` comment below relies on.

use crate::ffi::ffi_iasio_vtable::{
    ASE_OK, ASE_SUCCESS, ASIO_TRUE, AsioBool, AsioChannelInfo, AsioError, AsioIoFormat,
    AsioSampleRate, AsioSamples, AsioTimeStamp, IAsioVtable, kASIODSDFormat, kASIOPCMFormat,
    kAsioCanDoIoFormat, kAsioSetIoFormat,
};
use crate::testing::fake_asio_driver::{FakeAsioDriver, P, as_fake};
use crate::testing::fake_asio_driver_streaming::{f_cbuf, f_dbuf, f_start, f_stop};
use core::ffi::c_void;
use std::ptr;
use std::sync::atomic::Ordering;

type I = *mut i32;

unsafe extern "system" fn f_qi(_t: P, _iid: *const c_void, _ppv: *mut *mut c_void) -> i32 {
    0
}
unsafe extern "system" fn f_add(_t: P) -> u32 {
    1
}
unsafe extern "system" fn f_rel(t: P) -> u32 {
    // SAFETY: `t` is the live driver allocated by `Box::into_raw`; COM `Release` is its last use.
    unsafe {
        as_fake(t).stop_worker();
        drop(Box::from_raw(t.cast::<FakeAsioDriver>()));
    }
    0
}
unsafe extern "system" fn f_init(t: P, _sys: *mut c_void) -> AsioBool {
    // SAFETY: `t` is a live `FakeAsioDriver` (module-level precondition).
    let drv = unsafe { as_fake(t) };
    if let Ok(mut ord) = drv.cfg.call_order.lock() {
        ord.push("init");
    }
    ASIO_TRUE
}
unsafe extern "system" fn f_name(t: P, n: *mut u8) {
    // SAFETY: The ASIO host passes a 32-byte name buffer; copies up to 31 bytes + NUL.
    unsafe {
        let name = as_fake(t).cfg.driver_name.as_bytes();
        let len = name.len().min(31);
        ptr::copy_nonoverlapping(name.as_ptr(), n, len);
        *n.add(len) = 0;
    }
}
unsafe extern "system" fn f_ver(_t: P) -> i32 {
    2
}
unsafe extern "system" fn f_err(_t: P, s: *mut u8) {
    // SAFETY: The ASIO host passes a writable message buffer of at least one byte.
    unsafe { *s = 0 };
}
unsafe extern "system" fn f_ch(_t: P, ins: I, outs: I) -> AsioError {
    // SAFETY: Both out-pointers are valid `i32` slots supplied by the host.
    unsafe { (*ins, *outs) = (0, 2) };
    ASE_OK
}
unsafe extern "system" fn f_bsz(t: P, a: I, b: I, c: I, d: I) -> AsioError {
    // SAFETY: `t` is a live driver and `a..d` are valid `i32` out-pointers from the host.
    unsafe {
        let cfg = &as_fake(t).cfg;
        if let Ok(mut ord) = cfg.call_order.lock() {
            ord.push("getBufferSize");
        }
        (*a, *b, *c, *d) = (
            cfg.min_buffer_size,
            cfg.max_buffer_size,
            cfg.preferred_buffer_size,
            cfg.granularity,
        );
    }
    ASE_OK
}
unsafe extern "system" fn f_can_r(t: P, r: AsioSampleRate) -> AsioError {
    // SAFETY: `t` is a live `FakeAsioDriver` (module-level precondition).
    let drv = unsafe { as_fake(t) };
    let is_dsd = drv.cfg.current_io_format.load(Ordering::Acquire) == kASIODSDFormat;
    let ok = if is_dsd {
        matches!(r as u32, 2_822_400 | 5_644_800 | 11_289_600 | 22_579_200)
    } else {
        (44_100.0..=768_000.0).contains(&r)
    };
    if ok { ASE_OK } else { -995 }
}
unsafe extern "system" fn f_get_r(t: P, o: *mut AsioSampleRate) -> AsioError {
    // SAFETY: `t` is a live driver and `o` is a valid out-pointer from the host.
    unsafe {
        let drv = as_fake(t);
        *o = drv.current_rate + drv.cfg.sample_rate_mismatch_offset;
    }
    ASE_OK
}
unsafe extern "system" fn f_set_r(t: P, r: AsioSampleRate) -> AsioError {
    // SAFETY: `t` is a live `FakeAsioDriver` (module-level precondition).
    let drv = unsafe { as_fake(t) };
    if let Ok(mut ord) = drv.cfg.call_order.lock() {
        ord.push("setSampleRate");
    }
    drv.current_rate = r;
    ASE_OK
}
unsafe extern "system" fn f_clk(_t: P, _c: *mut c_void, n: I) -> AsioError {
    // SAFETY: `n` is a valid `i32` out-pointer from the host.
    unsafe { *n = 0 };
    ASE_OK
}
unsafe extern "system" fn f_sclk(_t: P, _s: i32) -> AsioError {
    ASE_OK
}
unsafe extern "system" fn f_spos(_t: P, sp: *mut AsioSamples, ts: *mut AsioTimeStamp) -> AsioError {
    // SAFETY: `sp` and `ts` are valid out-pointers from the host.
    unsafe { (*sp, *ts) = (AsioSamples::default(), AsioTimeStamp::default()) };
    ASE_OK
}
unsafe extern "system" fn f_cinfo(t: P, i: *mut AsioChannelInfo) -> AsioError {
    // SAFETY: `t` is a live driver and `i` is a valid `AsioChannelInfo` from the host.
    unsafe {
        let drv = as_fake(t);
        (*i).is_active = ASIO_TRUE;
        let is_dsd = drv.cfg.current_io_format.load(Ordering::Acquire) == kASIODSDFormat;
        (*i).sample_type = if is_dsd {
            drv.cfg.dsd_sample_type_after_set
        } else {
            drv.cfg.sample_type
        };
    }
    ASE_OK
}
unsafe extern "system" fn f_noop(_t: P) -> AsioError {
    ASE_OK
}
unsafe extern "system" fn f_fut(t: P, sel: i32, opt: *mut c_void) -> AsioError {
    if opt.is_null() {
        return -1000;
    }
    // SAFETY: Non-null `opt` points to an `AsioIoFormat` for the IO-format selectors.
    let ft = unsafe { (*opt.cast::<AsioIoFormat>()).format_type };
    if !(ft == kASIOPCMFormat || ft == kASIODSDFormat) {
        return -1000;
    }
    if sel == kAsioSetIoFormat {
        // SAFETY: `t` is a live `FakeAsioDriver` (module-level precondition).
        unsafe { as_fake(t) }
            .cfg
            .current_io_format
            .store(ft, Ordering::Release);
    }
    if sel == kAsioCanDoIoFormat || sel == kAsioSetIoFormat {
        ASE_SUCCESS
    } else {
        -1000
    }
}

/// COM vtable handed out as the fake driver's `IAsio`; field order matches `IAsioVtable`.
pub(crate) static FAKE_ASIO_VTABLE: IAsioVtable = IAsioVtable {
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
