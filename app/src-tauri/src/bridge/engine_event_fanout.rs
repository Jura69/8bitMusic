// SPDX-License-Identifier: GPL-3.0-or-later

//! Single-drain `PlayerEvent` fan-out hub: `playback_ticker` is the sole consumer of
//! `Player::drain_events()` and broadcasts drained events to internal subscribers (SMTC,
//! queue persistence, and tests).

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::{
    LibraryHandle, inspect_track_spec_warnings, resolve_source_label,
};
use crate::bridge::queue_persistence::format_stopped_at_vi;
use crate::wire::dto::{
    BitPerfectDto, PlayerSnapshotDto, TrackDto, VolumeCapsDto, player_state_str,
};
use crate::wire::spec_formatting::{backend_wire_key, format_device_label};
use bitmusic_engine_core::{PlayerEvent, PlayerState};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};

/// Builds `PlayerSnapshotDto` for `EngineHandle::rich_snapshot`, displaying `"Đã dừng tại m:ss"`
/// in `device_label` when a track is cued in `Stopped` state with a non-zero offset.
#[must_use]
pub(crate) fn build_rich_snapshot(engine: &EngineHandle, lib: &LibraryHandle) -> PlayerSnapshotDto {
    let snap = engine.player.snapshot();
    let (s, eff) = (engine.settings(), engine.effective_output());
    let tid_i64 = snap.track_id.map(|t| t.0 as i64);
    let lt = tid_i64.and_then(|id| lib.track_by_id(id).ok().flatten());
    let (spec_warnings, declared_bits) = lt.as_ref().map_or((Vec::new(), None), |t| {
        let hit = engine.spec_cache.lock().ok().and_then(|g| g.clone());
        if let Some((_, w, db)) = hit.filter(|(c, _, _)| *c == t.id) {
            return (w, db);
        }
        let (w, db) = inspect_track_spec_warnings(t);
        if let Ok(mut g) = engine.spec_cache.lock() {
            *g = Some((t.id, w.clone(), db));
        }
        (w, db)
    });
    let td = lt.map(TrackDto::from);
    let (src_fmt, dev_fmt) = (snap.source_format.as_ref(), snap.device_format.as_ref());
    let dur_t = td.as_ref().map_or(0, |t| t.duration_ms);
    let underruns = snap
        .track_id
        .map_or(0, |id| engine.player.track_underruns(id));
    let last_error = engine.last_error.lock().ok().and_then(|g| g.clone());
    let device_label = match dev_fmt {
        Some(df) => Some(format_device_label(df, snap.backend)),
        None if snap.state == PlayerState::Stopped && tid_i64.is_some() && snap.position_ms > 0 => {
            Some(format_stopped_at_vi(snap.position_ms))
        }
        None => None,
    };
    PlayerSnapshotDto {
        state: player_state_str(snap.state).to_string(),
        track_id: tid_i64,
        position_ms: snap.position_ms,
        duration_ms: snap.duration_ms.max(dur_t),
        underruns_track: underruns,
        backend: s.backend,
        effective_backend: backend_wire_key(eff.backend).to_string(),
        effective_device_id: eff.device_id,
        device_id: s.device_id,
        dsd_mode: s.dsd_mode,
        dop_enabled: eff.dop_enabled,
        shared_devices: s.shared_devices,
        source_label: resolve_source_label(src_fmt, td.as_ref(), declared_bits),
        device_label,
        track: td,
        spec_warnings,
        bit_perfect: BitPerfectDto::from(&snap.bit_perfect),
        volume_caps: VolumeCapsDto::from(&snap.volume_caps),
        volume_db: snap.volume_db,
        last_error,
        last_incompat: engine.last_incompat(),
        reconnect_prompt: engine.reconnect_prompt(),
    }
}

/// Broadcast hub for `PlayerEvent`s drained exclusively by `EngineHandle::drain_player_events`.
#[derive(Clone, Default)]
pub struct EngineEventFanout {
    subscribers: Arc<Mutex<Vec<Sender<PlayerEvent>>>>,
    drain_calls: Arc<AtomicUsize>,
}

impl EngineEventFanout {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a new internal subscriber channel (used by SMTC bridge, queue persistence, and
    /// integration tests).
    #[must_use]
    pub fn subscribe(&self) -> Receiver<PlayerEvent> {
        let (tx, rx) = mpsc::channel();
        if let Ok(mut guard) = self.subscribers.lock() {
            guard.push(tx);
        }
        rx
    }

    /// Broadcasts events drained from `Player::drain_events()` to all live subscribers, pruning
    /// disconnected receivers.
    pub fn broadcast(&self, events: &[PlayerEvent]) {
        self.drain_calls.fetch_add(1, Relaxed);
        if events.is_empty() {
            return;
        }
        let Ok(mut guard) = self.subscribers.lock() else {
            return;
        };
        guard.retain(|tx| events.iter().all(|ev| tx.send(ev.clone()).is_ok()));
    }

    /// Number of times `EngineHandle::drain_player_events` has been invoked.
    #[must_use]
    pub fn drain_call_count(&self) -> usize {
        self.drain_calls.load(Relaxed)
    }

    /// Number of active internal subscribers.
    #[must_use]
    pub fn subscriber_count(&self) -> usize {
        self.subscribers.lock().map_or(0, |g| g.len())
    }
}
