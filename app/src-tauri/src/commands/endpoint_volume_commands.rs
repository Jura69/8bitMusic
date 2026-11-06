// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::endpoint_volume_guard::WasapiEndpointAccess;
use crate::bridge::engine_bridge::EngineHandle;
use crate::commands::library_commands::run_blocking;
use crate::wire::dto_endpoint_volume::{EndpointChoiceDto, EndpointVolumeStatusDto};
use tauri::State;

#[tauri::command]
pub fn endpoint_volume_status(
    engine: State<'_, EngineHandle>,
) -> Result<EndpointVolumeStatusDto, String> {
    Ok(engine.inner().endpoint_volume_status())
}

#[tauri::command]
pub async fn endpoint_volume_set_lock(
    engine: State<'_, EngineHandle>,
    endpoint_id: String,
    lock: bool,
) -> Result<EndpointVolumeStatusDto, String> {
    let e = engine.inner().clone();
    run_blocking(move || {
        let eps = e.endpoint_guard.endpoints();
        e.set_endpoint_lock_now(&endpoint_id, lock, &mut WasapiEndpointAccess, &eps)
    })
    .await
}

#[tauri::command]
pub async fn endpoint_volume_link(
    engine: State<'_, EngineHandle>,
    asio_name: String,
    endpoint_id: Option<String>,
) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || {
        e.set_endpoint_link(&asio_name, endpoint_id.as_deref());
        Ok(())
    })
    .await
}

#[tauri::command]
pub async fn endpoint_volume_choices(
    engine: State<'_, EngineHandle>,
) -> Result<Vec<EndpointChoiceDto>, String> {
    let e = engine.inner().clone();
    run_blocking(move || Ok(e.endpoint_choices(&e.endpoint_guard.endpoints()))).await
}
