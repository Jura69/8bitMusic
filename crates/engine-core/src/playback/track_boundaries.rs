// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat, Encoding, SourceFormat};
use crate::contract::output_shared::OutputShared;
use crate::decode::bit_perfect_status::evaluate_bit_perfect_status;
use crate::decode::bit_perfect_status::{BitPerfectInput, BitPerfectStatus};
use crate::playback::play_queue::TrackId;
use std::sync::atomic::Ordering::{Acquire, Relaxed};

/// Returns the number of ring/stream frames per second for `fmt`.
#[must_use]
pub const fn stream_frames_per_sec(fmt: &DeviceFormat) -> u64 {
    match fmt.encoding {
        Encoding::Pcm | Encoding::Dop => fmt.rate as u64,
        Encoding::NativeDsd => (fmt.rate / 8) as u64,
    }
}

/// Non-RT record of a track segment within a continuous hardware stream session.
#[derive(Debug, Clone)]
pub struct TrackBoundary {
    pub track_id: TrackId,
    pub queue_index: usize,
    pub stream_frame_start: u64,
    pub track_frame_offset: u64,
    pub duration_frames: Option<u64>,
    pub source_format: SourceFormat,
    pub device_format: DeviceFormat,
    pub bit_perfect_possible: bool,
    pub underruns: u64,
}

#[derive(Debug, Clone)]
struct TrackLedger {
    track_id: TrackId,
    source_format: SourceFormat,
    device_format: DeviceFormat,
    underruns: u64,
    telemetry: [u64; 4],
}

/// Tracks stream-frame boundaries across gapless transitions, computes track position/duration,
/// and attributes RT underruns and session telemetry to the exact track.
#[derive(Debug, Clone)]
pub struct TrackBoundaries {
    backend: BackendKind,
    boundaries: Vec<TrackBoundary>,
    ledger: Vec<TrackLedger>,
    session_data_frames_base: u64,
    last_seen_underruns: u64,
}

impl Default for TrackBoundaries {
    fn default() -> Self {
        Self {
            backend: BackendKind::WasapiExclusive,
            boundaries: Vec::new(),
            ledger: Vec::new(),
            session_data_frames_base: 0,
            last_seen_underruns: 0,
        }
    }
}

impl TrackBoundaries {
    pub fn set_backend(&mut self, backend: BackendKind) {
        self.backend = backend;
    }
    pub fn clear_all(&mut self) {
        self.boundaries.clear();
        self.ledger.clear();
        (self.session_data_frames_base, self.last_seen_underruns) = (0, 0);
    }
    pub fn reset_for_session(&mut self, base: u64, cur_u: u64) {
        self.boundaries.clear();
        (self.session_data_frames_base, self.last_seen_underruns) = (base, cur_u);
    }
    pub fn record_boundary(&mut self, mut b: TrackBoundary) {
        if let Some(l) = self.ledger.iter_mut().find(|x| x.track_id == b.track_id) {
            (l.source_format, l.device_format) = (b.source_format, b.device_format);
            b.underruns = b.underruns.max(l.underruns);
        } else {
            self.ledger.push(TrackLedger {
                track_id: b.track_id,
                source_format: b.source_format,
                device_format: b.device_format,
                underruns: b.underruns,
                telemetry: [0; 4],
            });
        }
        let same = |x: &&mut TrackBoundary| {
            x.track_id == b.track_id && x.stream_frame_start == b.stream_frame_start
        };
        if let Some(prev) = self.boundaries.iter_mut().find(same) {
            b.underruns = b.underruns.max(prev.underruns);
            *prev = b;
        } else {
            self.boundaries.push(b);
        }
    }
    pub fn record_session_telemetry(&mut self, sid: u64, wf: u64, pv: u64, mv: u64) {
        let Some(tid) = self.boundaries.last().map(|b| b.track_id) else {
            return;
        };
        if let Some(l) = self.ledger.iter_mut().find(|x| x.track_id == tid) {
            for (dst, val) in l.telemetry.iter_mut().zip([sid, wf, pv, mv]) {
                *dst = (*dst).max(val);
            }
        }
    }
    pub fn complete_track_eof(&mut self, track_id: TrackId, frames_decoded: u64) -> u64 {
        if let Some(b) = self.boundaries.iter_mut().rfind(|b| b.track_id == track_id) {
            b.duration_frames = Some(frames_decoded);
            return b.stream_frame_start.saturating_add(frames_decoded);
        }
        let start = self.boundaries.last().map_or(0, |b| b.stream_frame_start);
        start.saturating_add(frames_decoded)
    }
    #[must_use]
    pub fn boundaries(&self) -> &[TrackBoundary] {
        &self.boundaries
    }
    #[must_use]
    pub fn current_stream_frame(&self, shared: &OutputShared) -> u64 {
        let df = shared.data_frames.load(Acquire);
        df.saturating_sub(self.session_data_frames_base)
    }
    #[must_use]
    pub fn boundary_at_stream_frame(&self, sf: u64) -> Option<&TrackBoundary> {
        let found = self.boundaries.iter().rfind(|b| b.stream_frame_start <= sf);
        found.or_else(|| self.boundaries.first())
    }
    #[must_use]
    pub fn active_boundary(&self, shared: &OutputShared) -> Option<&TrackBoundary> {
        self.boundary_at_stream_frame(self.current_stream_frame(shared))
    }
    #[must_use]
    pub fn current_track_frame(&self, shared: &OutputShared) -> u64 {
        let sf = self.current_stream_frame(shared);
        self.boundary_at_stream_frame(sf).map_or(0, |b| {
            let raw = b.track_frame_offset + sf.saturating_sub(b.stream_frame_start);
            b.duration_frames.map_or(raw, |df| raw.min(df))
        })
    }
    #[must_use]
    pub fn position_and_duration_ms(&self, shared: &OutputShared) -> (u64, u64) {
        self.active_boundary(shared).map_or((0, 0), |b| {
            let fps = stream_frames_per_sec(&b.device_format).max(1);
            let pos = self.current_track_frame(shared).saturating_mul(1000) / fps;
            let dur = b.duration_frames.unwrap_or(0).saturating_mul(1000) / fps;
            (pos, dur)
        })
    }
    pub fn poll_underruns(&mut self, shared: &OutputShared) -> Option<(TrackId, BitPerfectStatus)> {
        let cur_u = shared.underruns.load(Acquire);
        if cur_u <= self.last_seen_underruns {
            return None;
        }
        let delta = cur_u - self.last_seen_underruns;
        self.last_seen_underruns = cur_u;
        let frame = shared.underrun_last_stream_frame.load(Acquire);
        let rpos = self
            .boundaries
            .iter()
            .rposition(|b| b.stream_frame_start <= frame);
        let idx = rpos.or_else(|| (!self.boundaries.is_empty()).then_some(0))?;
        let tid = self.boundaries[idx].track_id;
        self.boundaries[idx].underruns = self.boundaries[idx].underruns.saturating_add(delta);
        if let Some(l) = self.ledger.iter_mut().find(|x| x.track_id == tid) {
            l.underruns = l.underruns.saturating_add(delta);
        }
        Some((tid, self.track_bit_perfect(tid, shared)?))
    }
    #[must_use]
    pub fn track_underruns(&self, track_id: TrackId) -> u64 {
        let found = self.ledger.iter().find(|l| l.track_id == track_id);
        found.map_or(0, |l| l.underruns)
    }
    #[must_use]
    pub fn track_bit_perfect(&self, tid: TrackId, sh: &OutputShared) -> Option<BitPerfectStatus> {
        let l = self.ledger.iter().find(|x| x.track_id == tid)?;
        let act = self.active_boundary(sh).is_some_and(|b| b.track_id == tid);
        let [sid, mut wf, mut pv, mut mv] = l.telemetry;
        if act {
            wf = wf.max(sh.write_failures.load(Relaxed));
            pv = pv.max(sh.padding_violations.load(Relaxed));
            mv = mv.max(sh.marker_violations.load(Relaxed));
        }
        Some(evaluate_bit_perfect_status(&BitPerfectInput {
            backend: self.backend,
            source_format: Some(l.source_format),
            device_format: Some(l.device_format),
            track_underruns: l.underruns,
            silence_inside_data: sid,
            write_failures: wf,
            padding_violations: pv,
            marker_violations: mv,
        }))
    }
}
