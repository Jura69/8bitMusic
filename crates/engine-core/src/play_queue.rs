// SPDX-License-Identifier: GPL-3.0-or-later

use crate::output::{AudioOutput, OutputError};
use crate::player_control::PlayerCore;
use crate::player_snapshot::{PlayerEvent, PlayerState};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::{Acquire, Release};
use std::thread;
use std::time::{Duration, Instant};

/// Unique identifier for a track in `PlayQueue` and `TrackBoundaries`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct TrackId(pub u64);

impl From<u64> for TrackId {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

/// Lightweight reference to an audio track managed by `PlayQueue`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackRef {
    pub id: TrackId,
    pub path: PathBuf,
}

impl TrackRef {
    #[must_use]
    pub fn new(id: impl Into<TrackId>, path: impl Into<PathBuf>) -> Self {
        Self {
            id: id.into(),
            path: path.into(),
        }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }
}

/// Non-RT playback queue supporting safe boundary navigation and next-track prefetch lookup.
#[derive(Debug, Clone, Default)]
pub struct PlayQueue {
    tracks: Vec<TrackRef>,
    current_index: Option<usize>,
}

impl PlayQueue {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            tracks: Vec::new(),
            current_index: None,
        }
    }

    /// Replaces the queue and selects `start_index` (clamped if non-empty).
    pub fn load(&mut self, queue: Vec<TrackRef>, start_index: usize) -> Option<(usize, &TrackRef)> {
        if queue.is_empty() {
            self.tracks.clear();
            self.current_index = None;
            return None;
        }
        let idx = start_index.min(queue.len() - 1);
        self.tracks = queue;
        self.current_index = Some(idx);
        Some((idx, &self.tracks[idx]))
    }

    pub fn clear(&mut self) {
        self.tracks.clear();
        self.current_index = None;
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.tracks.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.tracks.len()
    }

    #[must_use]
    pub const fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn set_current_index(&mut self, idx: usize) {
        if idx < self.tracks.len() {
            self.current_index = Some(idx);
        }
    }

    #[must_use]
    pub fn current(&self) -> Option<(usize, &TrackRef)> {
        let idx = self.current_index?;
        self.tracks.get(idx).map(|t| (idx, t))
    }

    /// Returns the next track in the queue without advancing `current_index`.
    #[must_use]
    pub fn peek_next(&self) -> Option<(usize, &TrackRef)> {
        let next_idx = self.current_index?.checked_add(1)?;
        self.tracks.get(next_idx).map(|t| (next_idx, t))
    }

    /// Advances to the next track if one exists. At the end of the queue, returns `None` without panicking.
    pub fn advance_next(&mut self) -> Option<(usize, &TrackRef)> {
        let next_idx = self.current_index?.checked_add(1)?;
        if next_idx < self.tracks.len() {
            self.current_index = Some(next_idx);
            Some((next_idx, &self.tracks[next_idx]))
        } else {
            None
        }
    }

    /// Moves to the previous track. If already at index `0`, stays at `0` without panicking.
    pub fn retreat_previous(&mut self) -> Option<(usize, &TrackRef)> {
        let idx = self.current_index?;
        if self.tracks.is_empty() {
            self.current_index = None;
            return None;
        }
        let prev_idx = idx.saturating_sub(1);
        self.current_index = Some(prev_idx);
        Some((prev_idx, &self.tracks[prev_idx]))
    }

    #[must_use]
    pub fn tracks(&self) -> &[TrackRef] {
        &self.tracks
    }
}

impl<O: AudioOutput> PlayerCore<O> {
    pub fn shutdown_and_close(&mut self) {
        if let Some(w) = self.worker.take() {
            w.shutdown();
        }
        self.shared.dsd_pause_silence.store(false, Release);
        if self.output_open {
            let _ = self.output.stop();
            if let Ok(rep) = self.output.close()
                && let Ok(mut reps) = self.shared_state.reports.lock()
            {
                reps.push(rep);
            }
            self.output_open = false;
        }
    }

    pub fn drain_and_close_for_reopen(&mut self) -> Instant {
        if let Some(w) = self.worker.take() {
            w.shutdown();
        }
        self.shared.eos.store(true, Release);
        let deadline = Instant::now() + (self.opts.ring_duration * 2).max(Duration::from_secs(2));
        while !self.shared.drained.load(Acquire) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(1));
        }
        let reopen_t0 = Instant::now();
        self.poll_underruns();
        self.shutdown_and_close();
        reopen_t0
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
