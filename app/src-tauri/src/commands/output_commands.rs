// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri commands and testable Rust core functions for audio output device enumeration,
//! backend/device selection (`WASAPI Exclusive` / `ASIO`), DSD mode, and per-device DoP opt-in.

use crate::bridge::engine_bridge::EngineHandle;
use crate::commands::library_commands::run_blocking;
use crate::settings::app_settings::{AppSettings, BackendChoice, DsdModeChoice};
use crate::wire::dto::OutputDeviceDto;
use tauri::State;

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
