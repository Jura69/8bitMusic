// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri commands and testable Rust core functions for audio output device enumeration,
//! backend/device selection (`WASAPI Exclusive` / `ASIO`), DSD mode, and per-device DoP opt-in.

use crate::app_settings::{AppSettings, BackendChoice, DsdModeChoice};
use crate::commands::library_commands::run_blocking;
use crate::dto::OutputDeviceDto;
use crate::engine_bridge::EngineHandle;
use crate::spec_formatting::translate_output_error;
use bitmusic_engine_core::is_known_dop_device;
use bitmusic_output_asio::list_asio_drivers;
use bitmusic_output_wasapi::list_render_devices;
use tauri::State;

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

pub fn core_output_devices(
    engine: &EngineHandle,
    backend: BackendChoice,
) -> Result<Vec<OutputDeviceDto>, String> {
    engine.list_devices(backend)
}

pub fn core_output_select(
    engine: &EngineHandle,
    backend: BackendChoice,
    device_id: Option<String>,
    dsd_mode: DsdModeChoice,
) -> Result<AppSettings, String> {
    engine.select_output(backend, device_id, dsd_mode)
}

pub fn core_output_set_dop_enabled(
    engine: &EngineHandle,
    device_id: &str,
    enabled: bool,
) -> Result<AppSettings, String> {
    engine.set_dop_enabled(device_id, enabled)
}

pub fn core_output_settings(engine: &EngineHandle) -> AppSettings {
    engine.settings()
}

#[tauri::command]
pub async fn output_devices(
    engine: State<'_, EngineHandle>,
    backend: BackendChoice,
) -> Result<Vec<OutputDeviceDto>, String> {
    let e = engine.inner().clone();
    run_blocking(move || core_output_devices(&e, backend)).await
}

#[tauri::command]
pub async fn output_select(
    engine: State<'_, EngineHandle>,
    backend: BackendChoice,
    device_id: Option<String>,
    dsd_mode: DsdModeChoice,
) -> Result<AppSettings, String> {
    let e = engine.inner().clone();
    run_blocking(move || core_output_select(&e, backend, device_id, dsd_mode)).await
}

#[tauri::command]
pub async fn output_set_dop_enabled(
    engine: State<'_, EngineHandle>,
    device_id: String,
    enabled: bool,
) -> Result<AppSettings, String> {
    let e = engine.inner().clone();
    run_blocking(move || core_output_set_dop_enabled(&e, &device_id, enabled)).await
}

#[tauri::command]
pub fn output_settings(engine: State<'_, EngineHandle>) -> Result<AppSettings, String> {
    Ok(core_output_settings(engine.inner()))
}
