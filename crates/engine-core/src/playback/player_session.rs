// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::dop_packing::is_known_dop_device;
use crate::contract::format::{
    DeviceFormat, Encoding, SourceFormat, ring_capacity_one_second, ring_frame_bytes,
};
use crate::contract::negotiate::{Candidate, NegotiateCtx, negotiate};
use crate::contract::output::{AudioOutput, OpenOptions, OutputError};
use crate::decode::pcm_decoder::PcmDecoder;
use crate::playback::play_queue::{TrackId, TrackRef};
use crate::playback::player_control::PlayerCore;
use crate::playback::player_snapshot::{PlayerEvent, PlayerState};
use crate::playback::player_worker::{SessionDecodeWorker, WorkerCmd};
use crate::playback::track_boundaries::TrackBoundary;
use std::sync::Arc;
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
use std::time::Instant;

impl<O: AudioOutput> PlayerCore<O> {
    pub fn negotiate_for_source(&mut self, src: &SourceFormat) -> Result<Candidate, OutputError> {
        let dev_dop = self
            .opts
            .device_id
            .as_deref()
            .is_some_and(is_known_dop_device);
        let ctx = NegotiateCtx {
            backend: self.opts.backend,
            dsd_mode: self.opts.dsd_mode,
            dop_enabled_for_device: self.opts.dop_enabled_for_device || dev_dop,
            device_is_wrapper: self.output.device_is_wrapper(),
        };
        let cands = negotiate(src, &ctx).map_err(|e| OutputError::BackendError(e.to_string()))?;
        let mut last_err = None;
        for c in cands {
            match self.output.supports(&c.format) {
                Ok(true) => return Ok(c),
                Ok(false) => {}
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap_or_else(|| OutputError::BackendError("no candidate supported".into())))
    }
    pub fn start_track_in_new_session(
        &mut self,
        q_idx: usize,
        track: TrackRef,
        initial_decoder: Option<PcmDecoder>,
        seek_frame: u64,
        reopen_t0: Option<Instant>,
    ) -> Result<(), OutputError> {
        let hook = self.opts.decoder_open_hook.as_ref();
        let mut dec = match initial_decoder {
            Some(d) => d,
            None => self.prefetch.take_or_open(&track, true, hook)?,
        };
        if seek_frame > 0 {
            dec.seek_to_frame(seek_frame)?;
        }
        let src_fmt = dec.source_format();
        let cand = self.negotiate_for_source(&src_fmt)?;
        let (prod, cons) = self.create_ring(&cand.format);
        let open_opts = OpenOptions {
            hash_tap: self.opts.hash_tap,
            native_bits: src_fmt.native_pcm_bits(),
        };
        self.output
            .open(&cand.format, cons, Arc::clone(&self.shared), open_opts)
            .map_err(|f| f.error)?;
        (self.output_open, self.draining_eof) = (true, false);
        (self.current_device_format, self.current_native_bits) =
            (Some(cand.format), src_fmt.native_pcm_bits());
        let caps = self.output.volume_caps();
        self.output.start()?;
        if let Some(t0) = reopen_t0 {
            let (gap_ms, format) = (t0.elapsed().as_millis() as u64, cand.format);
            self.emit_event(PlayerEvent::FormatReopened { gap_ms, format });
        }
        let total_f = dec.total_stream_frames(&cand.format);
        let is_dop = cand.format.encoding == Encoding::Dop && dec.dsd_info().is_some();
        let seek_sf = if is_dop { seek_frame / 2 } else { seek_frame };
        let dfb = self.shared.data_frames.load(Acquire);
        let u = self.shared.underruns.load(Acquire);
        self.boundaries.set_backend(self.opts.backend);
        self.boundaries.set_device_flags(
            self.output.lossy_transport(),
            self.output.device_is_wrapper(),
        );
        self.boundaries.reset_for_session(dfb, u);
        self.boundaries.record_boundary(TrackBoundary {
            track_id: track.id,
            queue_index: q_idx,
            stream_frame_start: 0,
            track_frame_offset: seek_sf,
            duration_frames: total_f,
            source_format: src_fmt,
            device_format: cand.format,
            bit_perfect_possible: cand.bit_perfect_possible,
            underruns: 0,
        });
        self.session_frames_queued = total_f.unwrap_or(0).saturating_sub(seek_sf);
        self.sync_shared_boundaries();
        let (pos_ms, dur_ms) = self.boundaries.position_and_duration_ms(&self.shared);
        let bp = self
            .boundaries
            .track_bit_perfect(track.id, &self.shared)
            .unwrap_or_default();
        if let Ok(mut s) = self.shared_state.snapshot.lock() {
            (s.state, s.track_id) = (PlayerState::Playing, Some(track.id));
            (s.position_ms, s.duration_ms) = (pos_ms, dur_ms);
            (s.source_format, s.device_format) = (Some(src_fmt), Some(cand.format));
            (s.backend, s.bit_perfect, s.volume_caps) = (self.opts.backend, bp.clone(), caps);
        }
        self.emit_volume_caps_if_changed(caps);
        let (track_id, index) = (track.id, q_idx);
        self.emit_event(PlayerEvent::TrackChanged { track_id, index });
        self.emit_bit_perfect_if_changed(bp);
        self.emit_event(PlayerEvent::StateChanged(PlayerState::Playing));
        let (tx, sh) = (self.ctrl_tx.clone(), Arc::clone(&self.shared));
        self.worker = Some(SessionDecodeWorker::spawn(
            track.id,
            dec,
            cand.format,
            prod,
            sh,
            tx,
        )?);
        Ok(())
    }
    pub fn handle_track_eof(
        &mut self,
        track_id: TrackId,
        frames_decoded: u64,
    ) -> Result<(), OutputError> {
        self.session_frames_queued = self.boundaries.complete_track_eof(track_id, frames_decoded);
        self.sync_shared_boundaries();

        let Some((next_idx, next_ref)) = self.queue.advance_next() else {
            self.shared.eos.store(true, Release);
            self.draining_eof = true;
            return Ok(());
        };
        let next_track = next_ref.clone();
        let next_dec =
            self.prefetch
                .take_or_open(&next_track, true, self.opts.decoder_open_hook.as_ref())?;
        let src_fmt = next_dec.source_format();
        let cand = self.negotiate_for_source(&src_fmt)?;
        let same_fmt = Some(cand.format) == self.current_device_format
            && src_fmt.native_pcm_bits() == self.current_native_bits;

        if same_fmt && let Some(w) = &self.worker {
            let start_sf = self.session_frames_queued;
            let total_f = next_dec.total_stream_frames(&cand.format);
            self.boundaries.record_boundary(TrackBoundary {
                track_id: next_track.id,
                queue_index: next_idx,
                stream_frame_start: start_sf,
                track_frame_offset: 0,
                duration_frames: total_f,
                source_format: src_fmt,
                device_format: cand.format,
                bit_perfect_possible: cand.bit_perfect_possible,
                underruns: 0,
            });
            let _ = self.boundaries.poll_underruns(&self.shared);
            self.session_frames_queued = start_sf.saturating_add(total_f.unwrap_or(0));
            self.sync_shared_boundaries();
            let _ = w.cmd_tx.send(WorkerCmd::ContinueGapless {
                track_id: next_track.id,
                decoder: next_dec,
            });
            self.sync_progress_and_eof();
            let bp = self
                .boundaries
                .track_bit_perfect(next_track.id, &self.shared)
                .unwrap_or_default();
            let (track_id, index) = (next_track.id, next_idx);
            self.emit_event(PlayerEvent::TrackChanged { track_id, index });
            self.emit_bit_perfect_if_changed(bp);
            return Ok(());
        }
        let reopen_t0 = self.drain_and_close_for_reopen();
        self.shared_state.reopen_count.fetch_add(1, Relaxed);
        self.start_track_in_new_session(next_idx, next_track, Some(next_dec), 0, Some(reopen_t0))
    }
    pub fn create_ring(&self, fmt: &DeviceFormat) -> (rtrb::Producer<u8>, rtrb::Consumer<u8>) {
        let (one_sec, fb) = (ring_capacity_one_second(fmt), ring_frame_bytes(fmt).max(1));
        let ms = self.opts.ring_duration.as_millis().max(20) as usize;
        let frames = ((one_sec / fb) * ms / 1000).max(64);
        rtrb::RingBuffer::new(frames * fb)
    }
}
