// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri commands and testable Rust core functions for audio output device enumeration,
//! backend/device selection (`WASAPI Exclusive` / `ASIO`), DSD mode, and per-device DoP opt-in.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::output_device_enumeration::is_wrapper_device_id;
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
    if enabled && is_wrapper_device_id(device_id) {
        return Err(
            "Không thể bật DoP trên driver cầu nối ASIO (wrapper) để bảo vệ thính giác."
                .to_string(),
        );
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_set_dop_enabled_rejects_asio_wrapper_devices() {
        let dir = std::env::temp_dir().join("bitmusic_p6_dop_wrapper_cmd_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let engine = EngineHandle::new(dir.join("settings.json")).expect("init engine");

        for wrapper in ["ASIO4ALL v2", "FlexASIO", "Realtek ASIO"] {
            let err = core_output_set_dop_enabled(&engine, wrapper, true).unwrap_err();
            assert!(err.contains("wrapper"), "unexpected err: {err}");
            assert!(!engine.settings().is_dop_enabled_for(Some(wrapper)));
            assert!(core_output_set_dop_enabled(&engine, wrapper, false).is_ok());
        }
        let ok = core_output_set_dop_enabled(&engine, "ONIX_XI1 ASIO", true).expect("xi1 dop");
        assert!(ok.is_dop_enabled_for(Some("ONIX_XI1 ASIO")));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
