// SPDX-License-Identifier: GPL-3.0-or-later

//! App-side playback queue copy (`AppQueueState`), transactional SQLite persistence
//! (`queue_items` + `playback_state`), `"Đã dừng tại m:ss"` label formatting, and `Stopped`
//! startup restoration.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::open_requests::OpenRequestState;
use bitmusic_engine_core::{PlayerEvent, PlayerState, TrackId, TrackRef};
use bitmusic_library::{
    CoverContext, PersistedQueueItem, QueueRestoreOutcome, restore_valid_queue,
    save_queue_and_state, update_playback_progress,
};
use std::sync::mpsc::Receiver;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Interval (`10 s`) between periodic playback position writes while playing (Requirement 8).
pub const PERSIST_INTERVAL: Duration = Duration::from_secs(10);

/// App-side authoritative copy of the loaded queue (`(track_id, path)`), updated on every
/// `player_load`, external track import, and startup restore without querying the engine back.
#[derive(Clone, Default)]
pub struct AppQueueState {
    items: Arc<Mutex<Vec<PersistedQueueItem>>>,
}

impl AppQueueState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    pub fn set_items(&self, items: Vec<PersistedQueueItem>) {
        if let Ok(mut g) = self.items.lock() {
            *g = items;
        }
    }
    #[must_use]
    pub fn items(&self) -> Vec<PersistedQueueItem> {
        self.items.lock().map_or_else(|_| Vec::new(), |g| g.clone())
    }
}

/// Formats a `Stopped` restore offset as `"Đã dừng tại m:ss"` (Requirement 1).
#[must_use]
pub fn format_stopped_at_vi(position_ms: u64) -> String {
    let total_secs = position_ms / 1_000;
    format!("Đã dừng tại {}:{:02}", total_secs / 60, total_secs % 60)
}

fn current_queue_index(engine: &EngineHandle, items: &[PersistedQueueItem]) -> Option<usize> {
    let snap = engine.player().snapshot();
    snap.queue_index.or_else(|| {
        let tid = snap.track_id?.0 as i64;
        items.iter().position(|it| it.track_id == Some(tid))
    })
}

/// Atomically persists the full `AppQueueState` and current playback state (`current_index`,
/// `position_ms`) in a single SQLite transaction.
pub fn persist_queue_snapshot(engine: &EngineHandle, lib: &LibraryHandle) -> Result<(), String> {
    let items = engine.queue_state().items();
    let snap = engine.player().snapshot();
    let idx = current_queue_index(engine, &items);
    lib.with_conn(|c| save_queue_and_state(c, &items, idx, snap.position_ms))
}

/// Persists only `playback_state` (`current_index`, `position_ms`) for periodic ~10 s / state
/// updates on the control thread.
pub fn persist_progress_only(engine: &EngineHandle, lib: &LibraryHandle) -> Result<(), String> {
    let items = engine.queue_state().items();
    if items.is_empty() {
        return Ok(());
    }
    let snap = engine.player().snapshot();
    let idx = current_queue_index(engine, &items);
    lib.with_conn(|c| update_playback_progress(c, idx, snap.position_ms))
}

/// Handles fan-out events and ~10 s periodic progress persistence without touching the RT thread.
pub fn poll_persistence_subscriber(
    rx: &Receiver<PlayerEvent>,
    engine: &EngineHandle,
    lib: &LibraryHandle,
    last_persist: &mut Instant,
) {
    let mut should_persist = false;
    while let Ok(ev) = rx.try_recv() {
        if matches!(
            ev,
            PlayerEvent::TrackChanged { .. } | PlayerEvent::StateChanged(_)
        ) {
            should_persist = true;
        }
    }
    let is_playing = engine.player().snapshot().state == PlayerState::Playing;
    if is_playing && last_persist.elapsed() >= PERSIST_INTERVAL {
        should_persist = true;
    }
    if should_persist {
        let _ = persist_progress_only(engine, lib);
        *last_persist = Instant::now();
    }
}

/// Restores the saved queue on startup in `Stopped` state at `position_ms` WITHOUT opening the
/// output device (`open()` is not called). Missing/quarantined files are skipped and reported.
pub fn restore_queue_on_startup(
    engine: &EngineHandle,
    lib: &LibraryHandle,
    cover_ctx: &CoverContext,
    open_state: &OpenRequestState,
) -> Result<QueueRestoreOutcome, String> {
    let outcome = lib.with_conn(|c| restore_valid_queue(c, cover_ctx))?;
    for missing in &outcome.skipped_missing {
        let msg = format!(
            "Đã bỏ qua tệp không còn tồn tại trong hàng đợi: {}",
            missing.display()
        );
        open_state.push_notice(msg);
    }
    if outcome.tracks.is_empty() {
        return Ok(outcome);
    }
    let mut items = Vec::with_capacity(outcome.tracks.len());
    let mut refs = Vec::with_capacity(outcome.tracks.len());
    let mut ids = Vec::with_capacity(outcome.tracks.len());
    for t in &outcome.tracks {
        items.push(PersistedQueueItem {
            track_id: Some(t.track_id),
            path: t.path.clone(),
        });
        refs.push(TrackRef::new(TrackId(t.track_id as u64), &t.path));
        ids.push(t.track_id);
    }
    engine.queue_state().set_items(items);
    let (si, pos) = (outcome.start_index, outcome.position_ms);
    engine.record_command_result(engine.player().load_at(refs, si, pos))?;
    open_state.set_restored(ids, Some(si), pos);
    Ok(outcome)
}
