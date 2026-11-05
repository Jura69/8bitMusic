// SPDX-License-Identifier: GPL-3.0-or-later

//! Cued-offset loading (`Load { start_position_ms }`) and deferred frame-accurate seek when
//! `Play` transitions from `Stopped` without opening the audio device during startup restore.

use crate::contract::output::{AudioOutput, OutputError};
use crate::decode::pcm_decoder::PcmDecoder;
use crate::playback::play_queue::{TrackId, TrackRef};
use crate::playback::player::Player;
use crate::playback::player_control::PlayerCore;
use crate::playback::player_snapshot::{
    BitPerfectStatus, PlayerCommand, PlayerEvent, PlayerSharedState, PlayerState,
};
use crate::playback::track_boundaries::TrackBoundaries;
use std::sync::atomic::Ordering::{Acquire, Release};
use std::time::Duration;

impl PlayerSharedState {
    pub fn set_state(&self, st: PlayerState) {
        if st == PlayerState::Stopped {
            self.cued_position_ms.store(0, Release);
        }
        if let Ok(mut s) = self.snapshot.lock() {
            s.state = st;
        }
        self.emit_event(PlayerEvent::StateChanged(st));
    }

    pub fn emit_event(&self, ev: PlayerEvent) {
        if let PlayerEvent::TrackChanged { track_id, index } = &ev {
            self.cued_position_ms.store(0, Release);
            if let Ok(mut s) = self.snapshot.lock() {
                (s.track_id, s.queue_index) = (Some(*track_id), Some(*index));
            }
        }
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

#[must_use]
pub fn decoder_duration_ms(dec: &PcmDecoder) -> Option<u64> {
    let fps = if let Some(info) = dec.dsd_info() {
        (info.dsd_rate_hz / 8).max(1)
    } else {
        dec.source_format().rate.max(1)
    };
    dec.total_frames()
        .map(|tf| ((u128::from(tf) * 1_000) / u128::from(fps)) as u64)
}

/// Converts a millisecond offset into a decoder frame index (`PCM` frames or `DSD` byte-frames),
/// clamping to total track frames when known.
#[must_use]
pub fn ms_to_decoder_seek_frame(dec: &PcmDecoder, pos_ms: u64) -> u64 {
    if pos_ms == 0 {
        return 0;
    }
    let fps = if let Some(info) = dec.dsd_info() {
        (info.dsd_rate_hz / 8).max(1)
    } else {
        dec.source_format().rate.max(1)
    };
    let raw = ((u128::from(pos_ms) * u128::from(fps)) / 1_000) as u64;
    let clamped = dec.total_frames().map_or(raw, |tf| raw.min(tf));
    if dec.dsd_info().is_some() {
        clamped & !1
    } else {
        clamped
    }
}

impl Player {
    /// Loads a queue at `start_index` with a cued `start_position_ms` in `Stopped` state without
    /// opening the output device until `play()` is called.
    pub fn load_at(
        &self,
        queue: Vec<TrackRef>,
        start_index: usize,
        start_position_ms: u64,
    ) -> Result<(), OutputError> {
        self.send(PlayerCommand::Load {
            queue,
            start_index,
            start_position_ms,
        })
    }
}

impl<O: AudioOutput> PlayerCore<O> {
    pub fn apply_cued_load(&mut self, tid: TrackId, idx: usize, start_position_ms: u64) {
        let track_id = tid;
        let index = idx;
        self.emit_event(PlayerEvent::TrackChanged { track_id, index });
        self.shared_state
            .cued_position_ms
            .store(start_position_ms, Release);
        if let Ok(mut s) = self.shared_state.snapshot.lock() {
            (s.track_id, s.queue_index) = (Some(tid), Some(idx));
            (s.position_ms, s.duration_ms) = (start_position_ms, 0);
            s.bit_perfect = BitPerfectStatus::default();
        }
    }

    pub fn handle_seek_or_cue(&mut self, pos: Duration) -> Result<(), OutputError> {
        if self.boundaries.active_boundary(&self.shared).is_some() {
            return self.handle_seek(pos);
        }
        let Some((_, track)) = self.queue.current() else {
            return Ok(());
        };
        let req_ms = pos.as_millis() as u64;
        let dur_opt = PcmDecoder::open(&track.path, false)
            .ok()
            .and_then(|d| decoder_duration_ms(&d));
        let clamped_ms = dur_opt.map_or(req_ms, |d| req_ms.min(d));
        self.shared_state
            .cued_position_ms
            .store(clamped_ms, Release);
        if let Ok(mut s) = self.shared_state.snapshot.lock() {
            s.position_ms = clamped_ms;
            if let Some(d) = dur_opt
                && s.duration_ms == 0
            {
                s.duration_ms = d;
            }
        }
        Ok(())
    }

    pub fn start_cued_or_fresh_session(
        &mut self,
        idx: usize,
        track: TrackRef,
    ) -> Result<(), OutputError> {
        let cued_ms = self.shared_state.cued_position_ms.load(Acquire);
        let res = if cued_ms == 0 {
            self.start_track_in_new_session(idx, track, None, 0, None)
        } else {
            let hook = self.opts.decoder_open_hook.as_ref();
            let dec = self.prefetch.take_or_open(&track, true, hook)?;
            let seek_frame = ms_to_decoder_seek_frame(&dec, cued_ms);
            self.start_track_in_new_session(idx, track, Some(dec), seek_frame, None)
        };
        if res.is_ok() {
            self.shared_state.cued_position_ms.store(0, Release);
        }
        res
    }
}
