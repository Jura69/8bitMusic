// SPDX-License-Identifier: GPL-3.0-or-later

//! Background worker (`"bitmusic-open-paths"`) and startup `argv`-vs-restore coordinator for
//! importing external audio files under the application scan mutex and starting playback.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::open_requests::{OpenRequestState, ValidatedOpenBatch, validate_open_paths};
use crate::bridge::queue_persistence::{persist_queue_snapshot, restore_queue_on_startup};
use bitmusic_engine_core::{TrackId, TrackRef};
use bitmusic_library::{CoverContext, PersistedQueueItem, import_external_files};
use serde_json::json;
use std::path::PathBuf;
use std::sync::MutexGuard;
use std::sync::mpsc::Receiver;
use std::thread;
use tauri::{AppHandle, Emitter, Runtime};

/// Imports a validated batch of external files (serialized by `lock_fn`), updates `AppQueueState`,
/// loads the queue at index `0`, and starts playback (`Open with` / `argv` / `DragDrop` = explicit
/// user play action, Requirement 6).
pub fn process_open_batch(
    batch: ValidatedOpenBatch,
    engine: &EngineHandle,
    lib: &LibraryHandle,
    cover_ctx: &CoverContext,
    open_state: &OpenRequestState,
    lock_fn: fn() -> MutexGuard<'static, ()>,
) -> Result<Vec<i64>, String> {
    for folder in batch.folders {
        let _ = open_state.tokens().issue(folder);
    }
    for notice in batch.notices {
        open_state.push_notice(notice);
    }
    if batch.audio_files.is_empty() {
        return Ok(Vec::new());
    }
    let rep = {
        let _scan_guard = lock_fn();
        lib.with_conn(|conn| import_external_files(conn, &batch.audio_files, cover_ctx))?
    };
    for q in &rep.skipped_quarantined {
        open_state.push_notice(format!("Đã bỏ qua tệp bị cách ly: {}", q.display()));
    }
    for (p, err) in &rep.failed {
        open_state.push_notice(format!("Không thể đọc tệp {}: {err}", p.display()));
    }
    if rep.imported.is_empty() {
        return Ok(Vec::new());
    }
    let mut items = Vec::with_capacity(rep.imported.len());
    let mut refs = Vec::with_capacity(rep.imported.len());
    let mut ids = Vec::with_capacity(rep.imported.len());
    for tr in &rep.imported {
        items.push(PersistedQueueItem {
            track_id: Some(tr.id),
            path: tr.path.clone(),
        });
        refs.push(TrackRef::new(TrackId(tr.id as u64), &tr.path));
        ids.push(tr.id);
    }
    engine.queue_state().set_items(items);
    open_state.set_restored(ids.clone(), Some(0), 0);
    engine.ensure_playback_output_resolved();
    engine.record_command_result(engine.player().load(refs, 0))?;
    engine.record_command_result(engine.player().play())?;
    let _ = persist_queue_snapshot(engine, lib);
    Ok(ids)
}

/// Coordinates startup priority (Requirement 7): if `raw_argv_paths` contains valid audio files or
/// folders, `argv` wins and replaces/skips queue restoration; otherwise restores the persisted
/// queue in `Stopped` state without opening the audio device.
pub fn setup_startup_queue_or_argv(
    raw_argv_paths: &[PathBuf],
    engine: &EngineHandle,
    lib: &LibraryHandle,
    cover_ctx: &CoverContext,
    open_state: &OpenRequestState,
    lock_fn: fn() -> MutexGuard<'static, ()>,
) {
    if !raw_argv_paths.is_empty() {
        let batch = validate_open_paths(raw_argv_paths);
        if !batch.audio_files.is_empty() || !batch.folders.is_empty() {
            if let Err(err) = process_open_batch(batch, engine, lib, cover_ctx, open_state, lock_fn)
            {
                open_state.push_notice(err);
            }
            return;
        }
        for notice in batch.notices {
            open_state.push_notice(notice);
        }
    }
    if let Err(err) = restore_queue_on_startup(engine, lib, cover_ctx, open_state) {
        open_state.push_notice(err);
    }
}

/// Spawns the dedicated `"bitmusic-open-paths"` worker thread that drains `rx` and processes
/// external file/folder batches off the main event loop.
pub fn spawn_open_paths_worker<R: Runtime>(
    app: AppHandle<R>,
    rx: Receiver<ValidatedOpenBatch>,
    engine: EngineHandle,
    lib: LibraryHandle,
    cover_ctx: CoverContext,
    open_state: OpenRequestState,
    lock_fn: fn() -> MutexGuard<'static, ()>,
) {
    let _ = thread::Builder::new()
        .name("bitmusic-open-paths".into())
        .spawn(move || {
            while let Ok(batch) = rx.recv() {
                match process_open_batch(batch, &engine, &lib, &cover_ctx, &open_state, lock_fn) {
                    Ok(ids) => {
                        let _ = app.emit("open-requests-updated", json!({ "imported_ids": ids }));
                    }
                    Err(err) => {
                        open_state.push_notice(err);
                        let _ = app.emit("open-requests-updated", json!({ "imported_ids": [] }));
                    }
                }
            }
        });
}
