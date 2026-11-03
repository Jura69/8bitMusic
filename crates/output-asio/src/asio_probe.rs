// SPDX-License-Identifier: GPL-3.0-or-later

//! STA capability probing, `CoCreateInstance` (`IID == CLSID`), and message-only window helper.

use crate::driver_registry::{AsioDriverInfo, AsioSpecificError, resolve_registered_driver};
use crate::driver_thread::AsioDriverFactory;
use crate::ffi_iasio_vtable::{
    ASE_OK, ASIO_TRUE, AsioChannelInfo, AsioSampleType, IAsio, read_bounded_cstr,
};
use crate::rt_context::AsioInstanceGuard;
use bitmusic_engine_core::OutputError;
use core::ffi::c_void;
use std::ptr;
use std::thread;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, HWND_MESSAGE, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{GUID, w};

pub const STANDARD_PCM_RATES: [u32; 10] = [
    44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000,
];

/// Detailed capabilities queried from an ASIO driver on an STA thread.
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
}

/// Instantiates an in-proc ASIO COM object on the current STA thread with `IID == CLSID`.
///
/// # Safety
/// Caller must have initialized COM (`CoInitializeEx`) on the current thread.
pub unsafe fn co_create_asio_instance(guid: &GUID) -> Result<*mut IAsio, AsioSpecificError> {
    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoCreateInstance(
            clsid: *const GUID,
            unk: *mut c_void,
            ctx: u32,
            iid: *const GUID,
            ppv: *mut *mut c_void,
        ) -> i32;
    }
    let mut ppv: *mut c_void = ptr::null_mut();
    // SAFETY: `guid` is a valid pointer for both `clsid` and `iid` (`CLSCTX_INPROC_SERVER = 1`).
    let hr = unsafe { CoCreateInstance(guid, ptr::null_mut(), 1, guid, &mut ppv) };
    if hr < 0 || ppv.is_null() {
        return Err(AsioSpecificError::DriverError(format!(
            "CoCreateInstance failed: 0x{hr:08X}"
        )));
    }
    Ok(ppv.cast::<IAsio>())
}

/// Creates a hidden Win32 message-only window (`HWND_MESSAGE` parent) for `IASIO::init`.
pub fn create_asio_message_window() -> Result<HWND, OutputError> {
    let (ex, ws, p) = (WINDOW_EX_STYLE(0), WINDOW_STYLE(0), Some(HWND_MESSAGE));
    let (cls, title, m, i, l) = (w!("STATIC"), w!("a"), None, None, None);
    // SAFETY: Creates a lightweight message-only `STATIC` window owned by the calling STA thread.
    let res = unsafe { CreateWindowExW(ex, cls, title, ws, 0, 0, 0, 0, p, m, i, l) };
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
            let msg = read_bounded_cstr(&err_buf);
            return Err(
                AsioSpecificError::DriverError(format!("IASIO::init failed: {msg}")).into(),
            );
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
        let mut name_buf = [0u8; 32];
        (vtbl.get_driver_name)(asio, name_buf.as_mut_ptr());
        let (mut ins, mut outs) = (0i32, 0i32);
        if (vtbl.get_channels)(asio, &mut ins, &mut outs) != ASE_OK {
            return Err(AsioSpecificError::DriverError("getChannels failed".into()).into());
        }
        let (mut min_b, mut max_b, mut pref_b, mut gran_b) = (0i32, 0i32, 0i32, 0i32);
        if (vtbl.get_buffer_size)(asio, &mut min_b, &mut max_b, &mut pref_b, &mut gran_b) != ASE_OK
        {
            return Err(AsioSpecificError::DriverError("getBufferSize failed".into()).into());
        }
        let mut cur_rate = 0.0f64;
        let _ = (vtbl.get_sample_rate)(asio, &mut cur_rate);
        let supported_pcm_rates = STANDARD_PCM_RATES
            .into_iter()
            .filter(|&r| (vtbl.can_sample_rate)(asio, f64::from(r)) == ASE_OK)
            .collect();
        let mut ch0 = AsioChannelInfo::default();
        if (vtbl.get_channel_info)(asio, &mut ch0) != ASE_OK {
            return Err(AsioSpecificError::DriverError("getChannelInfo failed".into()).into());
        }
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
        })
    }
}

/// Probes an ASIO driver (registered in HKLM or custom test factory) on a dedicated STA thread.
pub fn probe_asio_driver_with_factory(
    driver_id: Option<&str>,
    custom_factory: Option<&AsioDriverFactory>,
) -> Result<AsioDriverDetails, OutputError> {
    let (info, fac) = match custom_factory {
        Some(f) => (
            AsioDriverInfo {
                name: "FakeAsioDriver".into(),
                clsid: String::new(),
                guid: GUID::zeroed(),
                dll_path: String::new(),
            },
            Some(f.clone()),
        ),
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

/// Probes a registered ASIO driver on a dedicated STA thread and returns its `AsioDriverDetails`.
pub fn query_asio_driver_details(
    driver_id: Option<&str>,
) -> Result<AsioDriverDetails, OutputError> {
    probe_asio_driver_with_factory(driver_id, None)
}
