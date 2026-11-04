// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat, DsdMode, SourceFormat};
use crate::contract::output::AudioOutput;
use crate::contract::output::{OutputError, SessionReport, VolumeCaps};
pub use crate::decode::bit_perfect_status::{
    BitPerfectStatus, NonBitPerfectReason, NotBitPerfectReason,
};
use crate::playback::decoder_prefetch::DecoderOpenHook;
use crate::playback::play_queue::{TrackId, TrackRef};
use crate::playback::player_control::PlayerCore;
use crate::playback::track_boundaries::TrackBoundaries;
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Transport state of `Player`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayerState {
    #[default]
    Stopped,
    Playing,
    Paused,
    Error,
}

/// Commands accepted by the `Player` control loop (used by Phase 4/7 tests and Phase 9 Tauri IPC).
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerCommand {
    Load {
        queue: Vec<TrackRef>,
        start_index: usize,
    },
    Play,
    Pause,
    Resume,
    Stop,
    Seek(Duration),
    Next,
    Previous,
    SetOutput {
        backend: BackendKind,
        device_id: Option<String>,
        dsd_mode: DsdMode,
    },
    SetDopEnabled {
        device_id: Option<String>,
        enabled: bool,
    },
    SetHardwareVolume {
        db: f32,
    },
}

/// Events emitted by `Player` on transport transitions, format reopens, and backend errors.
#[derive(Debug, Clone, PartialEq)]
pub enum PlayerEvent {
    TrackChanged { track_id: TrackId, index: usize },
    StateChanged(PlayerState),
    OutputError { kind: OutputError },
    FormatReopened { gap_ms: u64, format: DeviceFormat },
    BitPerfectChanged(BitPerfectStatus),
    VolumeCapsChanged(VolumeCaps),
}

/// Point-in-time snapshot of `Player` combining non-RT metadata and lock-free `OutputShared` atomics.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayerSnapshot {
    pub state: PlayerState,
    pub track_id: Option<TrackId>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub source_format: Option<SourceFormat>,
    pub device_format: Option<DeviceFormat>,
    pub backend: BackendKind,
    pub bit_perfect: BitPerfectStatus,
    pub volume_caps: VolumeCaps,
    pub volume_db: f32,
}

impl Default for PlayerSnapshot {
    fn default() -> Self {
        Self::idle(BackendKind::WasapiExclusive, VolumeCaps::default())
    }
}

impl PlayerSnapshot {
    #[must_use]
    pub fn idle(backend: BackendKind, volume_caps: VolumeCaps) -> Self {
        Self {
            state: PlayerState::Stopped,
            track_id: None,
            position_ms: 0,
            duration_ms: 0,
            source_format: None,
            device_format: None,
            backend,
            bit_perfect: BitPerfectStatus::default(),
            volume_caps,
            volume_db: 0.0,
        }
    }
}

/// Configuration options for `Player`.
#[derive(Clone)]
pub struct PlayerOptions {
    pub backend: BackendKind,
    pub device_id: Option<String>,
    pub dsd_mode: DsdMode,
    pub dop_enabled_for_device: bool,
    pub ring_duration: Duration,
    pub hash_tap: bool,
    pub decoder_open_hook: Option<DecoderOpenHook>,
    pub thread_init_hook: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for PlayerOptions {
    fn default() -> Self {
        Self {
            backend: BackendKind::WasapiExclusive,
            device_id: None,
            dsd_mode: DsdMode::Dop,
            dop_enabled_for_device: false,
            ring_duration: Duration::from_secs(1),
            hash_tap: true,
            decoder_open_hook: None,
            thread_init_hook: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct PlayerSharedState {
    pub snapshot: Mutex<PlayerSnapshot>,
    pub events: Mutex<Vec<PlayerEvent>>,
    pub reports: Mutex<Vec<SessionReport>>,
    pub reopen_count: AtomicU64,
    pub boundaries: Mutex<TrackBoundaries>,
}

impl PlayerSharedState {
    pub fn set_state(&self, st: PlayerState) {
        if let Ok(mut s) = self.snapshot.lock() {
            s.state = st;
        }
        self.emit_event(PlayerEvent::StateChanged(st));
    }

    pub fn emit_event(&self, ev: PlayerEvent) {
        if let Ok(mut evs) = self.events.lock() {
            evs.push(ev);
        }
    }

    pub fn sync_boundaries(&self, b: &TrackBoundaries) {
        if let Ok(mut guard) = self.boundaries.lock() {
            *guard = b.clone();
        }
    }
}

impl<O: AudioOutput> PlayerCore<O> {
    pub fn emit_bit_perfect_if_changed(&mut self, bp: BitPerfectStatus) {
        if self.last_bit_perfect.as_ref() != Some(&bp) {
            self.last_bit_perfect = Some(bp.clone());
            self.emit_event(PlayerEvent::BitPerfectChanged(bp));
        }
    }
    pub fn emit_volume_caps_if_changed(&mut self, caps: VolumeCaps) {
        if self.last_volume_caps != Some(caps) {
            self.last_volume_caps = Some(caps);
            self.emit_event(PlayerEvent::VolumeCapsChanged(caps));
        }
    }
    pub fn enter_error_state(&mut self, err: OutputError) {
        self.draining_eof = false;
        self.set_state(PlayerState::Error);
        self.emit_event(PlayerEvent::OutputError { kind: err });
    }
    pub fn set_state(&self, st: PlayerState) {
        self.shared_state.set_state(st);
    }
    pub fn emit_event(&self, ev: PlayerEvent) {
        self.shared_state.emit_event(ev);
    }
    pub fn sync_shared_boundaries(&self) {
        self.shared_state.sync_boundaries(&self.boundaries);
    }
}
