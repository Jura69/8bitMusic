// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::asio_endpoint_match::asio_endpoint_for;
use crate::settings::app_settings::{AppSettings, BackendChoice};
use crate::wire::dto::OutputDeviceDto;
use crate::wire::spec_formatting::translate_output_error;
use bitmusic_engine_core::is_known_dop_device;
use bitmusic_output_asio::driver_registry::is_asio_wrapper_driver;
use bitmusic_output_asio::list_asio_drivers;
use bitmusic_output_wasapi::list_render_devices;

#[must_use]
pub(crate) fn is_wrapper_device_id(device_id: &str) -> bool {
    is_asio_wrapper_driver(device_id)
}

#[must_use]
pub(crate) fn is_asio_target_wrapper(device_id: Option<&str>) -> bool {
    match device_id {
        Some(id) if !id.trim_start().starts_with('{') => is_asio_wrapper_driver(id),
        _ => {
            use bitmusic_engine_core::AudioOutput;
            bitmusic_output_asio::AsioOutput::new(device_id.map(str::to_owned)).device_is_wrapper()
        }
    }
}

pub(crate) fn enumerate_backend_devices(
    s: &AppSettings,
    backend: BackendChoice,
    endpoints: impl FnOnce() -> Vec<(String, String)>,
) -> Result<Vec<OutputDeviceDto>, String> {
    let out = match backend {
        BackendChoice::WasapiExclusive => list_render_devices()
            .map_err(|e| translate_output_error(&e))?
            .into_iter()
            .map(|d| OutputDeviceDto {
                dop_enabled: s.is_dop_enabled_for(Some(&d.id)),
                is_known_dop: is_known_dop_device(&d.id),
                is_wrapper: false,
                endpoint_id: Some(d.id.clone()),
                id: d.id,
                name: d.friendly_name,
                backend,
                is_default: d.is_default,
                dll_path: None,
            })
            .collect(),
        BackendChoice::Asio => {
            let drivers = list_asio_drivers();
            let endpoint_list = if drivers.is_empty() {
                Vec::new()
            } else {
                endpoints()
            };
            drivers
                .into_iter()
                .enumerate()
                .map(|(i, d)| {
                    let is_wrapper = d.is_wrapper();
                    let endpoint_id = asio_endpoint_for(&d.name, s, &endpoint_list);
                    OutputDeviceDto {
                        endpoint_id,
                        dop_enabled: !is_wrapper && s.is_dop_enabled_for(Some(&d.name)),
                        is_known_dop: is_known_dop_device(&d.name) || is_known_dop_device(&d.clsid),
                        is_wrapper,
                        id: d.name.clone(),
                        name: d.name,
                        backend,
                        is_default: i == 0,
                        dll_path: Some(d.dll_path),
                    }
                })
                .collect()
        }
        BackendChoice::Null => vec![OutputDeviceDto {
            id: "null".into(),
            name: "Null Output".into(),
            backend,
            is_default: true,
            dll_path: None,
            dop_enabled: false,
            is_known_dop: false,
            is_wrapper: false,
            endpoint_id: None,
        }],
    };
    Ok(out)
}
