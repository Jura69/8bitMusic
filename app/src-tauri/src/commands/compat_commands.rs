// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri command `output_apply_compat_action` and testable Rust core helpers for applying
//! compatibility dialog actions and per-device WASAPI Shared mode toggles.

use crate::bridge::compat_actions::CompatAction;
use crate::bridge::engine_bridge::EngineHandle;
use crate::commands::library_commands::run_blocking;
use crate::settings::app_settings::AppSettings;
use tauri::State;

pub fn core_output_apply_compat_action(
    engine: &EngineHandle,
    action: CompatAction,
    device_id: Option<String>,
) -> Result<AppSettings, String> {
    engine.apply_compat_action(action, device_id)
}

pub fn core_output_apply_compat_action_str(
    engine: &EngineHandle,
    action_str: &str,
    device_id: Option<String>,
) -> Result<AppSettings, String> {
    let action = CompatAction::parse_wire(action_str)?;
    engine.apply_compat_action(action, device_id)
}

#[tauri::command]
pub async fn output_apply_compat_action(
    engine: State<'_, EngineHandle>,
    action: CompatAction,
    device_id: Option<String>,
) -> Result<AppSettings, String> {
    let e = engine.inner().clone();
    run_blocking(move || core_output_apply_compat_action(&e, action, device_id)).await
}
