// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri commands and testable Rust core functions for `Player` transport control,
//! hardware volume adjustment, rich snapshot queries, and `Channel<PlaybackTick>` subscription.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::playback_ticker::PlaybackSubscriberState;
use crate::bridge::queue_persistence::persist_queue_snapshot;
use crate::commands::library_commands::run_blocking;
use crate::wire::dto::{PlaybackTick, PlayerSnapshotDto};
use bitmusic_library::PersistedQueueItem;
use std::time::Duration;
use tauri::State;
use tauri::ipc::Channel;

#[must_use]
pub fn core_player_snapshot(engine: &EngineHandle, lib: &LibraryHandle) -> PlayerSnapshotDto {
    engine.rich_snapshot(lib)
}

pub fn core_player_load(
    engine: &EngineHandle,
    lib: &LibraryHandle,
    track_ids: &[i64],
    start_index: usize,
) -> Result<(), String> {
    engine.ensure_playback_output_resolved();
    let refs = lib.resolve_track_refs(track_ids)?;
    let items: Vec<PersistedQueueItem> = refs
        .iter()
        .map(|r| PersistedQueueItem {
            track_id: Some(r.id.0 as i64),
            path: r.path.clone(),
        })
        .collect();
    engine.queue_state().set_items(items);
    engine.record_command_result(engine.player().load(refs, start_index))?;
    let _ = persist_queue_snapshot(engine, lib);
    Ok(())
}

pub fn core_player_play(engine: &EngineHandle) -> Result<(), String> {
    engine.ensure_playback_output_resolved();
    engine.record_command_result(engine.player().play())
}

pub fn core_player_pause(engine: &EngineHandle) -> Result<(), String> {
    engine.record_command_result(engine.player().pause())
}

pub fn core_player_resume(engine: &EngineHandle) -> Result<(), String> {
    engine.record_command_result(engine.player().resume())
}

pub fn core_player_stop(engine: &EngineHandle) -> Result<(), String> {
    engine.record_command_result(engine.player().stop())
}

pub fn core_player_next(engine: &EngineHandle) -> Result<(), String> {
    engine.record_command_result(engine.player().next_track())
}

pub fn core_player_previous(engine: &EngineHandle) -> Result<(), String> {
    engine.record_command_result(engine.player().previous_track())
}

pub fn core_player_seek(engine: &EngineHandle, ms: u64) -> Result<(), String> {
    engine.record_command_result(engine.player().seek(Duration::from_millis(ms)))
}

pub fn core_player_set_volume(engine: &EngineHandle, db: f32) -> Result<(), String> {
    engine.record_command_result(engine.player().set_hardware_volume(db))
}

#[tauri::command]
pub async fn player_snapshot(
    engine: State<'_, EngineHandle>,
    lib: State<'_, LibraryHandle>,
) -> Result<PlayerSnapshotDto, String> {
    let (e, l) = (engine.inner().clone(), lib.inner().clone());
    run_blocking(move || Ok(core_player_snapshot(&e, &l))).await
}

#[tauri::command]
pub async fn player_load(
    engine: State<'_, EngineHandle>,
    lib: State<'_, LibraryHandle>,
    track_ids: Vec<i64>,
    start_index: usize,
) -> Result<(), String> {
    let (e, l) = (engine.inner().clone(), lib.inner().clone());
    run_blocking(move || core_player_load(&e, &l, &track_ids, start_index)).await
}

#[tauri::command]
pub async fn player_play(engine: State<'_, EngineHandle>) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_play(&e)).await
}

#[tauri::command]
pub async fn player_pause(engine: State<'_, EngineHandle>) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_pause(&e)).await
}

#[tauri::command]
pub async fn player_resume(engine: State<'_, EngineHandle>) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_resume(&e)).await
}

#[tauri::command]
pub async fn player_stop(engine: State<'_, EngineHandle>) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_stop(&e)).await
}

#[tauri::command]
pub async fn player_next(engine: State<'_, EngineHandle>) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_next(&e)).await
}

#[tauri::command]
pub async fn player_previous(engine: State<'_, EngineHandle>) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_previous(&e)).await
}

#[tauri::command]
pub async fn player_seek(engine: State<'_, EngineHandle>, ms: u64) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_seek(&e, ms)).await
}

#[tauri::command]
pub async fn player_set_volume(engine: State<'_, EngineHandle>, db: f32) -> Result<(), String> {
    let e = engine.inner().clone();
    run_blocking(move || core_player_set_volume(&e, db)).await
}

#[tauri::command]
pub fn subscribe_playback(
    engine: State<'_, EngineHandle>,
    sub: State<'_, PlaybackSubscriberState>,
    channel: Channel<PlaybackTick>,
) -> Result<(), String> {
    sub.inner().subscribe(engine.inner(), channel);
    Ok(())
}
