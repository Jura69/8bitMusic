// SPDX-License-Identifier: GPL-3.0-or-later

pub use crate::control::endpoint_hardware_volume::{
    EndpointVolumeInfo, query_endpoint_volume, query_endpoint_volume_caps,
    set_endpoint_hardware_volume,
};
pub use crate::rt::render_session::is_device_invalidated_error;
pub use bitmusic_engine_core::MIN_HARDWARE_VOLUME_SPAN_DB;
use bitmusic_engine_core::{DeviceFormat, OutputError};
use wasapi::{Device, DeviceEnumerator, Direction, WasapiError};
use windows::Win32::Foundation::{E_INVALIDARG, RPC_E_CHANGED_MODE, S_FALSE, S_OK};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_ENDPOINT_CREATE_FAILED,
    AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED, AUDCLNT_E_RESOURCES_INVALIDATED,
    AUDCLNT_E_SERVICE_NOT_RUNNING, AUDCLNT_E_UNSUPPORTED_FORMAT,
};

pub const WRONG_COM_APARTMENT: &str = "WrongComApartment";
pub const EXCLUSIVE_MODE_NOT_ALLOWED: &str = "ExclusiveModeNotAllowed";

/// Metadata for an active Windows WASAPI render endpoint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WasapiDeviceInfo {
    pub id: String,
    pub friendly_name: String,
    pub is_default: bool,
}

/// Verifies that the calling thread is in the COM Multi-Threaded Apartment (MTA),
/// initializing MTA if COM has not been initialized on this thread yet.
/// Returns `OutputError::InvalidState("WrongComApartment")` if the thread is in STA.
pub fn ensure_mta() -> Result<(), OutputError> {
    let hr = wasapi::initialize_mta();
    if hr == S_OK {
        Ok(())
    } else if hr == S_FALSE {
        wasapi::deinitialize();
        Ok(())
    } else if hr == RPC_E_CHANGED_MODE {
        Err(OutputError::InvalidState(WRONG_COM_APARTMENT))
    } else {
        Err(OutputError::BackendError(format!(
            "CoInitializeEx(MTA) failed with HRESULT 0x{:08X}",
            hr.0 as u32
        )))
    }
}

/// Enumerates all active WASAPI render endpoints (`DEVICE_STATE_ACTIVE`).
pub fn list_render_devices() -> Result<Vec<WasapiDeviceInfo>, OutputError> {
    ensure_mta()?;
    let enumerator = DeviceEnumerator::new().map_err(|e| map_wasapi_error(e, None))?;
    let default_id = enumerator
        .get_default_device(&Direction::Render)
        .and_then(|d| d.get_id())
        .ok();
    let collection = enumerator
        .get_device_collection(&Direction::Render)
        .map_err(|e| map_wasapi_error(e, None))?;
    let count = collection
        .get_nbr_devices()
        .map_err(|e| map_wasapi_error(e, None))?;
    let mut out = Vec::with_capacity(count as usize);
    for idx in 0..count {
        let dev = collection
            .get_device_at_index(idx)
            .map_err(|e| map_wasapi_error(e, None))?;
        let id = dev.get_id().map_err(|e| map_wasapi_error(e, None))?;
        let friendly_name = dev.get_friendlyname().unwrap_or_else(|_| id.clone());
        let is_default = default_id.as_deref() == Some(id.as_str());
        out.push(WasapiDeviceInfo {
            id,
            friendly_name,
            is_default,
        });
    }
    Ok(out)
}

/// Opens a render endpoint by `device_id` (or the default console render endpoint if `None`).
pub fn open_render_device(
    device_id: Option<&str>,
) -> Result<(Device, WasapiDeviceInfo), OutputError> {
    ensure_mta()?;
    let enumerator = DeviceEnumerator::new().map_err(|e| map_wasapi_error(e, None))?;
    let default_id = enumerator
        .get_default_device(&Direction::Render)
        .and_then(|d| d.get_id())
        .ok();
    let dev = match device_id {
        Some(id) => enumerator
            .get_device(id)
            .map_err(|e| map_wasapi_error(e, None))?,
        None => enumerator
            .get_default_device(&Direction::Render)
            .map_err(|e| map_wasapi_error(e, None))?,
    };
    if dev.get_direction() != Direction::Render {
        return Err(OutputError::InvalidState("Endpoint is not a render device"));
    }
    let id = dev.get_id().map_err(|e| map_wasapi_error(e, None))?;
    let friendly_name = dev.get_friendlyname().unwrap_or_else(|_| id.clone());
    let is_default = default_id.as_deref() == Some(id.as_str());
    Ok((
        dev,
        WasapiDeviceInfo {
            id,
            friendly_name,
            is_default,
        },
    ))
}

/// Constructs a `WasapiError::Windows` from a raw `HRESULT` (`i32`).
#[must_use]
pub fn wasapi_error_from_hresult(hresult: i32) -> WasapiError {
    WasapiError::Windows(windows::core::Error::from_hresult(windows::core::HRESULT(
        hresult,
    )))
}

/// Maps a `WasapiError` into a typed `OutputError`.
#[must_use]
pub fn map_wasapi_error(err: WasapiError, fmt: Option<&DeviceFormat>) -> OutputError {
    match err {
        WasapiError::UnsupportedFormat | WasapiError::UnsupportedSubformat(_) => fmt
            .map_or(OutputError::Unsupported, |f| {
                OutputError::FormatNotSupported(*f)
            }),
        WasapiError::Windows(ref werr) => match werr.code() {
            AUDCLNT_E_DEVICE_IN_USE => OutputError::DeviceInUse,
            AUDCLNT_E_UNSUPPORTED_FORMAT | E_INVALIDARG => fmt
                .map_or(OutputError::Unsupported, |f| {
                    OutputError::FormatNotSupported(*f)
                }),
            AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED => OutputError::ExclusiveDisabled,
            AUDCLNT_E_SERVICE_NOT_RUNNING => OutputError::ServiceUnavailable,
            AUDCLNT_E_DEVICE_INVALIDATED
            | AUDCLNT_E_ENDPOINT_CREATE_FAILED
            | AUDCLNT_E_RESOURCES_INVALIDATED => OutputError::DeviceInvalidated,
            RPC_E_CHANGED_MODE => OutputError::InvalidState(WRONG_COM_APARTMENT),
            other => OutputError::DriverRejected { hresult: other.0 },
        },
        _ => OutputError::BackendError(err.to_string()),
    }
}
