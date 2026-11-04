// SPDX-License-Identifier: GPL-3.0-or-later

//! Phase 5 Step 0 Spike: Streams 2.5 seconds of PCM silence (`0x00`) to `ONIX_XI1 ASIO`
//! on a dedicated STA thread with a message-only window (`HWND_MESSAGE`) and message pump.

use bitmusic_output_asio::asio_probe::{co_create_asio_instance, create_asio_message_window};
use bitmusic_output_asio::driver_registry::resolve_registered_driver;
use bitmusic_output_asio::ffi_iasio_vtable::{
    ASE_OK, ASIO_FALSE, ASIO_TRUE, AsioBool, AsioBufferInfo, AsioCallbacks, AsioChannelInfo,
    AsioSampleRate, AsioTime, kAsioEngineVersion, kAsioSelectorSupported, kAsioSupportsTimeInfo,
    read_bounded_cstr,
};
use core::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, AtomicU32, AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyWindow, DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
};

struct SpikeRtState {
    buf_ch0: [*mut u8; 2],
    buf_ch1: [*mut u8; 2],
    byte_len: usize,
}

static SPIKE_STATE: AtomicPtr<SpikeRtState> = AtomicPtr::new(ptr::null_mut());
static CALLBACK_COUNT: AtomicU64 = AtomicU64::new(0);
static CALLBACK_THREAD_ID: AtomicU32 = AtomicU32::new(0);

unsafe extern "C" fn on_buffer_switch(index: i32, _direct_process: AsioBool) {
    // SAFETY: Queries the OS thread ID of the real-time ASIO callback thread.
    let tid = unsafe { GetCurrentThreadId() };
    CALLBACK_THREAD_ID.store(tid, Ordering::Relaxed);
    let ptr = SPIKE_STATE.load(Ordering::Acquire);
    if !ptr.is_null() && (index == 0 || index == 1) {
        let idx = index as usize;
        // SAFETY: `ptr` is valid while `SPIKE_STATE` is non-null; `buf_ch0`/`buf_ch1` point to driver buffers.
        unsafe {
            let st = &*ptr;
            if !st.buf_ch0[idx].is_null() {
                ptr::write_bytes(st.buf_ch0[idx], 0u8, st.byte_len);
            }
            if !st.buf_ch1[idx].is_null() {
                ptr::write_bytes(st.buf_ch1[idx], 0u8, st.byte_len);
            }
        }
    }
    CALLBACK_COUNT.fetch_add(1, Ordering::Relaxed);
}

unsafe extern "C" fn on_sample_rate_change(_rate: AsioSampleRate) {}

#[expect(
    non_upper_case_globals,
    reason = "match arms use ASIO SDK selector constant names verbatim"
)]
unsafe extern "C" fn on_asio_message(sel: i32, val: i32, _m: *mut c_void, _o: *mut f64) -> i32 {
    match sel {
        kAsioSelectorSupported => i32::from(matches!(
            val,
            kAsioSelectorSupported | kAsioEngineVersion | kAsioSupportsTimeInfo
        )),
        kAsioEngineVersion => 2,
        kAsioSupportsTimeInfo => 1,
        _ => 0,
    }
}

unsafe extern "C" fn on_buffer_switch_time_info(
    params: *mut AsioTime,
    index: i32,
    direct_process: AsioBool,
) -> *mut AsioTime {
    // SAFETY: Delegates to `on_buffer_switch` with identical index/direct_process invariants.
    unsafe { on_buffer_switch(index, direct_process) };
    params
}

fn main() -> Result<(), String> {
    let driver_name = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "ONIX_XI1 ASIO".to_owned());
    let info = resolve_registered_driver(Some(&driver_name)).map_err(|e| e.to_string())?;
    // SAFETY: Initializes STA COM on this thread and pairs with `CoUninitialize` before exit.
    unsafe {
        let hr = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if hr.is_err() {
            return Err(format!("CoInitializeEx(STA) failed: {hr:?}"));
        }
        let sta_tid = GetCurrentThreadId();
        let hwnd = create_asio_message_window().map_err(|e| e.to_string())?;
        let asio = co_create_asio_instance(&info.guid).map_err(|e| e.to_string())?;
        let vtbl = &*(*asio).lp_vtbl;

        let mut hwnd_kind = "HWND_MESSAGE child";
        let mut init_ok = (vtbl.init)(asio, hwnd.0);
        if init_ok != ASIO_TRUE {
            hwnd_kind = "NULL HWND fallback";
            init_ok = (vtbl.init)(asio, ptr::null_mut());
        }
        assert_eq!(init_ok, ASIO_TRUE, "IASIO::init failed");

        let mut name_buf = [0u8; 64];
        (vtbl.get_driver_name)(asio, name_buf.as_mut_ptr());
        let drv_ver = (vtbl.get_driver_version)(asio);
        let (mut min_s, mut max_s, mut pref_s, mut gran) = (0i32, 0i32, 0i32, 0i32);
        assert_eq!(
            (vtbl.get_buffer_size)(asio, &mut min_s, &mut max_s, &mut pref_s, &mut gran),
            ASE_OK
        );
        assert_eq!((vtbl.set_sample_rate)(asio, 48_000.0), ASE_OK);
        let mut cur_rate = 0.0f64;
        assert_eq!((vtbl.get_sample_rate)(asio, &mut cur_rate), ASE_OK);

        let mut ch_info = AsioChannelInfo {
            channel: 0,
            is_input: ASIO_FALSE,
            is_active: 0,
            channel_group: 0,
            sample_type: 0,
            name: [0u8; 32],
        };
        assert_eq!((vtbl.get_channel_info)(asio, &mut ch_info), ASE_OK);

        let mut buf_infos = [0, 1].map(|ch| AsioBufferInfo {
            is_input: ASIO_FALSE,
            channel_num: ch,
            buffers: [ptr::null_mut(); 2],
        });
        let cbs = AsioCallbacks {
            buffer_switch: on_buffer_switch,
            sample_rate_did_change: on_sample_rate_change,
            asio_message: on_asio_message,
            buffer_switch_time_info: on_buffer_switch_time_info,
        };
        assert_eq!(
            (vtbl.create_buffers)(asio, buf_infos.as_mut_ptr(), 2, pref_s, &cbs),
            ASE_OK
        );

        let mut state = Box::new(SpikeRtState {
            buf_ch0: buf_infos[0].buffers.map(|p| p.cast::<u8>()),
            buf_ch1: buf_infos[1].buffers.map(|p| p.cast::<u8>()),
            byte_len: (pref_s as usize) * 4,
        });
        SPIKE_STATE.store(&mut *state, Ordering::Release);
        assert_eq!((vtbl.start)(asio), ASE_OK);

        let deadline = Instant::now() + Duration::from_millis(2500);
        let mut msg = MSG::default();
        while Instant::now() < deadline {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            std::thread::sleep(Duration::from_millis(5));
        }

        let _ = (vtbl.stop)(asio);
        SPIKE_STATE.store(ptr::null_mut(), Ordering::Release);
        let _ = (vtbl.dispose_buffers)(asio);
        let _ = (vtbl.release)(asio);
        let _ = DestroyWindow(hwnd);
        CoUninitialize();

        let (cbs_count, cb_tid) = (
            CALLBACK_COUNT.load(Ordering::Relaxed),
            CALLBACK_THREAD_ID.load(Ordering::Relaxed),
        );
        let drv_name = read_bounded_cstr(&name_buf);
        let same_tid = sta_tid == cb_tid;
        let st = ch_info.sample_type;
        println!(
            "SPIKE_OK driver=\"{drv_name}\" ver={drv_ver} dll=\"{}\" hwnd_kind=\"{hwnd_kind}\" sta_tid={sta_tid} cb_tid={cb_tid} same_thread={same_tid} rate={cur_rate} sample_type={st} buf=({min_s},{max_s},{pref_s},{gran}) callbacks_2.5s={cbs_count}",
            info.dll_path
        );
        assert!(cbs_count > 20, "expected >20 callbacks, got {cbs_count}");
    }
    Ok(())
}
