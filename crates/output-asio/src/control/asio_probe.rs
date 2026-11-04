// SPDX-License-Identifier: GPL-3.0-or-later

//! STA capability probing, `CoCreateInstance` (`IID == CLSID`), and message-only window helper.

use crate::control::driver_registry::{
    AsioDriverInfo, AsioSpecificError, resolve_registered_driver,
};
use crate::control::driver_thread::AsioDriverFactory;
use crate::control::rt_context_alloc::{AsioInstanceGuard, call_asio_future_io};
use crate::ffi::ffi_iasio_vtable::{
    ASE_OK, ASE_SUCCESS, ASIO_TRUE, ASIOSTDSDInt8MSB1, AsioChannelInfo, AsioSampleType, IAsio,
    kASIODSDFormat, kASIOPCMFormat, kAsioCanDoIoFormat, kAsioGetIoFormat, kAsioSetIoFormat,
    read_bounded_cstr,
};
use bitmusic_engine_core::OutputError;
use core::ffi::c_void;
use std::{ptr, thread};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{GUID, w};

pub const STANDARD_PCM_RATES: [u32; 10] = [
    44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000,
];
pub const STANDARD_DSD_RATES: [u32; 5] = [2_822_400, 5_644_800, 11_289_600, 22_579_200, 45_158_400];

#[derive(Debug, Clone)]
pub struct AsioDriverDetails {
    pub info: AsioDriverInfo,
    pub driver_name_reported: String,
    pub driver_version: i32,
    pub input_channels: i32,
    pub output_channels: i32,
    pub min_buffer_size: i32,
    pub max_buffer_size: i32,
    pub preferred_buffer_size: i32,
    pub buffer_granularity: i32,
    pub current_sample_rate: f64,
    pub supported_pcm_rates: Vec<u32>,
    pub output_channel_0_name: String,
    pub output_sample_type: AsioSampleType,
    pub can_do_dsd_status: i32,
    pub set_dsd_status: i32,
    pub get_io_format_status: i32,
    pub dsd_supported: bool,
    pub supported_dsd_rates: Vec<u32>,
    pub dsd_output_sample_type: Option<AsioSampleType>,
    pub restored_pcm_status: i32,
}

/// # Safety
/// Caller must have initialized COM (`CoInitializeEx`) on the current thread.
pub unsafe fn co_create_asio_instance(guid: &GUID) -> Result<*mut IAsio, AsioSpecificError> {
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoCreateInstance(
            c: *const GUID,
            u: *mut c_void,
            x: u32,
            i: *const GUID,
            p: *mut *mut c_void,
        ) -> i32;
    }
    let mut ppv: *mut c_void = ptr::null_mut();
    // SAFETY: `guid` is a valid pointer for both `clsid` and `iid` (`CLSCTX_INPROC_SERVER = 1`).
    let hr = unsafe { CoCreateInstance(guid, ptr::null_mut(), 1, guid, &mut ppv) };
    (hr >= 0 && !ppv.is_null())
        .then(|| ppv.cast::<IAsio>())
        .ok_or_else(|| AsioSpecificError::DriverError(format!("CoCreateInstance: 0x{hr:08X}")))
}

pub fn create_asio_message_window() -> Result<HWND, OutputError> {
    let (c, ex, ws) = (w!("STATIC"), WINDOW_EX_STYLE(0), WINDOW_STYLE(0));
    let p = Some(HWND_MESSAGE);
    // SAFETY: Creates a lightweight message-only `STATIC` window owned by the calling STA thread.
    let res = unsafe { CreateWindowExW(ex, c, c, ws, 0, 0, 0, 0, p, None, None, None) };
    res.map_err(|e| OutputError::BackendError(format!("CreateWindowExW failed: {e}")))
}
pub(crate) fn cleanup_win32_sta(hwnd: HWND) {
    // SAFETY: Destroys STA message window and balances `CoInitializeEx`.
    unsafe {
        let _ = DestroyWindow(hwnd);
        CoUninitialize();
    }
}
pub(crate) unsafe fn init_asio_ptr(asio: *mut IAsio, hwnd: HWND) -> Result<(), OutputError> {
    // SAFETY: `asio` and its `lp_vtbl` are valid on the current STA thread.
    unsafe {
        let vtbl = &*(*asio).lp_vtbl;
        if (vtbl.init)(asio, hwnd.0) != ASIO_TRUE && (vtbl.init)(asio, ptr::null_mut()) != ASIO_TRUE
        {
            let mut err_buf = [0u8; 124];
            (vtbl.get_error_message)(asio, err_buf.as_mut_ptr());
            return Err(AsioSpecificError::DriverError(read_bounded_cstr(&err_buf)).into());
        }
    }
    Ok(())
}
pub(crate) unsafe fn read_asio_driver_details(
    asio: *mut IAsio,
    info: AsioDriverInfo,
) -> Result<AsioDriverDetails, OutputError> {
    // SAFETY: `asio` is initialized on this STA thread; all out-pointers are stack-allocated and valid.
    unsafe {
        let vtbl = &*(*asio).lp_vtbl;
        let (mut name_buf, mut ch0) = ([0u8; 32], AsioChannelInfo::default());
        (vtbl.get_driver_name)(asio, name_buf.as_mut_ptr());
        let (mut ins, mut outs, mut min_b, mut max_b, mut pref_b, mut gran_b) = (0, 0, 0, 0, 0, 0);
        let rc_ch = (vtbl.get_channels)(asio, &mut ins, &mut outs);
        let rc_bs = (vtbl.get_buffer_size)(asio, &mut min_b, &mut max_b, &mut pref_b, &mut gran_b);
        if rc_ch != ASE_OK || rc_bs != ASE_OK || (vtbl.get_channel_info)(asio, &mut ch0) != ASE_OK {
            return Err(AsioSpecificError::DriverError("ASIO query failed".into()).into());
        }
        let mut cur_rate = 0.0f64;
        let _ = (vtbl.get_sample_rate)(asio, &mut cur_rate);
        let can_sr = |&r: &u32| (vtbl.can_sample_rate)(asio, f64::from(r)) == ASE_OK;
        let supported_pcm_rates = STANDARD_PCM_RATES.into_iter().filter(can_sr).collect();
        let can_do_dsd_status = call_asio_future_io(asio, kAsioCanDoIoFormat, kASIODSDFormat);
        let set_dsd_status = call_asio_future_io(asio, kAsioSetIoFormat, kASIODSDFormat);
        let get_io_format_status = call_asio_future_io(asio, kAsioGetIoFormat, -1);
        let (mut supported_dsd_rates, mut dsd_output_sample_type) = (Vec::new(), None);
        if set_dsd_status == ASE_SUCCESS || set_dsd_status == ASE_OK {
            supported_dsd_rates = STANDARD_DSD_RATES.into_iter().filter(can_sr).collect();
            if let Some(&r0) = supported_dsd_rates.first() {
                let _ = (vtbl.set_sample_rate)(asio, f64::from(r0));
            }
            let mut dsd_ch0 = AsioChannelInfo::default();
            if (vtbl.get_channel_info)(asio, &mut dsd_ch0) == ASE_OK {
                dsd_output_sample_type = Some(dsd_ch0.sample_type);
            }
        }
        let restored_pcm_status = call_asio_future_io(asio, kAsioSetIoFormat, kASIOPCMFormat);
        if cur_rate > 0.0 {
            let _ = (vtbl.set_sample_rate)(asio, cur_rate);
        }
        let is_33 = dsd_output_sample_type == Some(ASIOSTDSDInt8MSB1);
        let dsd_supported = !supported_dsd_rates.is_empty() && is_33;
        Ok(AsioDriverDetails {
            info,
            driver_name_reported: read_bounded_cstr(&name_buf),
            driver_version: (vtbl.get_driver_version)(asio),
            input_channels: ins,
            output_channels: outs,
            min_buffer_size: min_b,
            max_buffer_size: max_b,
            preferred_buffer_size: pref_b,
            buffer_granularity: gran_b,
            current_sample_rate: cur_rate,
            supported_pcm_rates,
            output_channel_0_name: read_bounded_cstr(&ch0.name),
            output_sample_type: ch0.sample_type,
            can_do_dsd_status,
            set_dsd_status,
            get_io_format_status,
            dsd_supported,
            supported_dsd_rates,
            dsd_output_sample_type,
            restored_pcm_status,
        })
    }
}

pub fn probe_asio_driver_with_factory(
    driver_id: Option<&str>,
    custom_factory: Option<&AsioDriverFactory>,
) -> Result<AsioDriverDetails, OutputError> {
    let (info, fac) = match custom_factory {
        Some(f) => (AsioDriverInfo::fake(), Some(f.clone())),
        None => (resolve_registered_driver(driver_id)?, None),
    };
    let _guard = AsioInstanceGuard::try_acquire()?;
    thread::scope(|s| {
        s.spawn(move || {
            // SAFETY: Initializes STA COM on this dedicated probe thread and pairs with `CoUninitialize`.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
                let hwnd = create_asio_message_window()?;
                let asio_res = fac.map_or_else(|| co_create_asio_instance(&info.guid), |f| f());
                let res = asio_res.map_err(OutputError::from).and_then(|asio| {
                    let r = init_asio_ptr(asio, hwnd)
                        .and_then(|()| read_asio_driver_details(asio, info));
                    let _ = ((*(*asio).lp_vtbl).release)(asio);
                    r
                });
                cleanup_win32_sta(hwnd);
                res
            }
        })
        .join()
        .map_err(|_| OutputError::BackendError("ASIO probe STA thread panicked".into()))?
    })
}

pub fn query_asio_driver_details(id: Option<&str>) -> Result<AsioDriverDetails, OutputError> {
    probe_asio_driver_with_factory(id, None)
}
