// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::output::{AudioOutput, OutputError};
use crate::decode::bit_perfect_status::NotBitPerfectReason;
use crate::playback::player_control::PlayerCore;
use crate::playback::player_snapshot::{PlayerEvent, PlayerState};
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
    pub fn load(&mut self, q: Vec<TrackRef>, start: usize) -> Option<(usize, &TrackRef)> {
        if q.is_empty() {
            self.clear();
            return None;
        }
        let idx = start.min(q.len() - 1);
        (self.tracks, self.current_index) = (q, Some(idx));
        Some((idx, &self.tracks[idx]))
    }
    pub fn clear(&mut self) {
        *self = Self::new();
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
    #[must_use]
    pub fn peek_next(&self) -> Option<(usize, &TrackRef)> {
        let next_idx = self.current_index?.checked_add(1)?;
        self.tracks.get(next_idx).map(|t| (next_idx, t))
    }
    pub fn advance_next(&mut self) -> Option<(usize, &TrackRef)> {
        let next_idx = self.current_index?.checked_add(1)?;
        (next_idx < self.tracks.len()).then(|| {
            self.current_index = Some(next_idx);
            (next_idx, &self.tracks[next_idx])
        })
    }
    pub fn retreat_previous(&mut self) -> Option<(usize, &TrackRef)> {
        let prev = self.current_index?.saturating_sub(1);
        (!self.tracks.is_empty()).then(|| {
            self.current_index = Some(prev);
            (prev, &self.tracks[prev])
        })
    }
    #[must_use]
    pub fn tracks(&self) -> &[TrackRef] {
        &self.tracks
    }
}

impl<O: AudioOutput> PlayerCore<O> {
    pub fn handle_skip(&mut self, forward: bool) -> Result<(), OutputError> {
        self.prefetch.cancel();
        let next = if forward {
            self.queue.advance_next()
        } else {
            self.queue.retreat_previous()
        };
        let Some((idx, tr)) = next else { return Ok(()) };
        let track = tr.clone();
        let snap = &self.shared_state.snapshot;
        if snap.lock().is_ok_and(|s| s.state != PlayerState::Stopped) {
            self.shutdown_and_close();
            self.start_track_in_new_session(idx, track, None, 0, None)
        } else {
            if let Ok(mut s) = snap.lock() {
                (s.track_id, s.position_ms) = (Some(track.id), 0);
            }
            let ev = PlayerEvent::TrackChanged {
                track_id: track.id,
                index: idx,
            };
            self.emit_event(ev);
            Ok(())
        }
    }
    pub fn shutdown_and_close(&mut self) {
        if let Some(w) = self.worker.take() {
            w.shutdown();
        }
        self.shared.dsd_pause_silence.store(false, Release);
        if self.output_open {
            let _ = self.boundaries.poll_underruns(&self.shared);
            let wf = self.shared.write_failures.load(Acquire);
            let mut pv = self.shared.padding_violations.load(Acquire);
            let mut mv = self.shared.marker_violations.load(Acquire);
            let mut sid = 0u64;
            let _ = self.output.stop();
            if let Ok(rep) = self.output.close() {
                if let Some(tap) = rep.tap {
                    sid = tap.silence_inside_data;
                    pv = pv.max(tap.padding_violations);
                    mv = mv.max(tap.marker_violations);
                }
                if let Ok(mut reps) = self.shared_state.reports.lock() {
                    reps.push(rep);
                }
            }
            self.output_open = false;
            self.boundaries.record_session_telemetry(sid, wf, pv, mv);
            self.sync_shared_boundaries();
            self.refresh_bit_perfect_status();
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
        self.shutdown_and_close();
        reopen_t0
    }
    pub fn refresh_bit_perfect_status(&mut self) {
        let ab = self.boundaries.active_boundary(&self.shared);
        let tid = ab
            .map(|b| b.track_id)
            .or_else(|| self.shared_state.snapshot.lock().ok()?.track_id);
        let Some(tid) = tid else { return };
        let bp_opt = self.boundaries.track_bit_perfect(tid, &self.shared);
        let Some(mut bp) = bp_opt else { return };
        if self.output.lossy_transport() {
            if !bp.reasons.contains(&NotBitPerfectReason::LossyTransport) {
                bp.reasons.push(NotBitPerfectReason::LossyTransport);
            }
            bp.ok = false;
        }
        if let Ok(mut s) = self.shared_state.snapshot.lock() {
            s.bit_perfect = bp.clone();
        }
        self.emit_bit_perfect_if_changed(bp);
    }
}
