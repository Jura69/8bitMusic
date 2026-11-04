// SPDX-License-Identifier: GPL-3.0-or-later

//! Lists output devices of one backend (WASAPI endpoints, registered ASIO drivers or the null
//! output) as wire DTOs, marking per-device DoP opt-in and known-DoP devices.

use crate::settings::app_settings::{AppSettings, BackendChoice};
use crate::wire::dto::OutputDeviceDto;
use crate::wire::spec_formatting::translate_output_error;
use bitmusic_engine_core::is_known_dop_device;
use bitmusic_output_asio::list_asio_drivers;
use bitmusic_output_wasapi::list_render_devices;

pub(crate) fn enumerate_backend_devices(
    s: &AppSettings,
    backend: BackendChoice,
) -> Result<Vec<OutputDeviceDto>, String> {
    let out = match backend {
        BackendChoice::WasapiExclusive => list_render_devices()
            .map_err(|e| translate_output_error(&e))?
            .into_iter()
            .map(|d| OutputDeviceDto {
                dop_enabled: s.is_dop_enabled_for(Some(&d.id)),
                is_known_dop: is_known_dop_device(&d.id),
                id: d.id,
                name: d.friendly_name,
                backend,
                is_default: d.is_default,
                dll_path: None,
            })
            .collect(),
        BackendChoice::Asio => list_asio_drivers()
            .into_iter()
            .enumerate()
            .map(|(i, d)| OutputDeviceDto {
                dop_enabled: s.is_dop_enabled_for(Some(&d.name)),
                is_known_dop: is_known_dop_device(&d.name) || is_known_dop_device(&d.clsid),
                id: d.name.clone(),
                name: d.name,
                backend,
                is_default: i == 0,
                dll_path: Some(d.dll_path),
            })
            .collect(),
        BackendChoice::Null => vec![OutputDeviceDto {
            id: "null".into(),
            name: "Null Output".into(),
            backend,
            is_default: true,
            dll_path: None,
            dop_enabled: false,
            is_known_dop: false,
        }],
    };
    Ok(out)
}
