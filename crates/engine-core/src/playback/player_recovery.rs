// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{
    DeviceFormat, Encoding, SourceKind, ring_capacity_one_second, ring_frame_bytes,
};
use crate::contract::output::{AudioOutput, OutputError};
use crate::contract::output_shared::OutputErrorFlags;
use crate::playback::player::Player;
use crate::playback::player_control::PlayerCore;
use crate::playback::player_snapshot::PlayerState;
use crate::playback::player_worker::{CtrlMsg, WorkerCmd};
use crate::playback::track_boundaries::{TrackBoundary, stream_frames_per_sec};
use crate::session::pipeline_session::FLUSH_ACK_TIMEOUT;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed, Release};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

impl Player {
    /// Notifies the player control loop that the active output device was removed (hot-plug).
    /// Stops playback, clears `OutputShared::error_code`, and deduplicates `DeviceInvalidated`
    /// with the RT error path so exactly one `OutputError::DeviceInvalidated` event is emitted.
    pub fn notify_device_removed(&self) {
        let (tx, rx) = mpsc::sync_channel(1);
        if self.ctrl_tx.send(CtrlMsg::DeviceRemoved(tx)).is_ok() {
            let _ = rx.recv();
        }
    }

    pub fn override_active_encoding_for_test(&self, enc: Encoding) {
        let (tx, rx) = mpsc::sync_channel(1);
        let _ = self.ctrl_tx.send(CtrlMsg::OverrideEncoding(enc, tx));
        let _ = rx.recv();
    }

    pub fn wait_until_stopped(&self, timeout: Duration) -> bool {
        use PlayerState::{Error, Stopped};
        let deadline = Instant::now() + timeout;
        let done = || matches!(self.snapshot().state, Stopped | Error);
        while Instant::now() < deadline && !done() {
            thread::sleep(Duration::from_millis(10));
        }
        done()
    }
}

impl<O: AudioOutput> PlayerCore<O> {
    /// Single control-loop deduplication point for device removal / invalidation (Scenario G).
    pub fn handle_device_invalidated_once(&mut self) {
        self.prefetch.cancel();
        self.draining_eof = false;
        self.shutdown_and_close();
        self.shared
            .error_code
            .store(OutputErrorFlags::NONE, Release);
        if !self.device_lost_emitted {
            self.device_lost_emitted = true;
            self.enter_error_state(OutputError::DeviceInvalidated);
        }
    }

    pub fn recover_session(&mut self) -> Result<(), OutputError> {
        let resume_frame = self.boundaries.current_track_frame(&self.shared);
        let active = self.boundaries.active_boundary(&self.shared).and_then(|b| {
            self.queue
                .tracks()
                .get(b.queue_index)
                .cloned()
                .map(|t| (b.queue_index, t))
        });
        let Some((idx, track)) =
            active.or_else(|| self.queue.current().map(|(i, t)| (i, t.clone())))
        else {
            return Ok(());
        };
        self.queue.set_current_index(idx);
        self.shutdown_and_close();
        self.shared_state.reopen_count.fetch_add(1, Relaxed);
        self.start_track_in_new_session(idx, track, None, resume_frame, None)
    }

    pub fn handle_seek(&mut self, pos: Duration) -> Result<(), OutputError> {
        let Some(b) = self.boundaries.active_boundary(&self.shared).cloned() else {
            return Ok(());
        };
        let fps = stream_frames_per_sec(&b.device_format).max(1);
        let raw_f = ((pos.as_nanos() * u128::from(fps)) / 1_000_000_000) as u64;
        let target_frame = b.duration_frames.map_or(raw_f, |df| raw_f.min(df));
        let is_dop = b.device_format.encoding == Encoding::Dop;
        let is_dsd = matches!(b.source_format.kind, SourceKind::Dsd { .. });
        let dec_frame = if is_dop && is_dsd {
            target_frame * 2
        } else {
            target_frame
        };
        let Some(w) = &self.worker else { return Ok(()) };
        w.stop_flag.store(true, Release);
        w.cmd_tx
            .send(WorkerCmd::PauseForSeek)
            .map_err(|_| OutputError::BackendError("decode exited".into()))?;
        w.handle.thread().unpark();
        w.ack_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| OutputError::BackendError("seek pause timeout".into()))??;

        self.shared.eos.store(false, Release);
        self.shared.drained.store(false, Release);
        self.draining_eof = false;
        let req = self.shared.flush_epoch_req.fetch_add(1, AcqRel) + 1;
        let deadline = Instant::now() + FLUSH_ACK_TIMEOUT;
        while self.shared.flush_epoch_ack.load(Acquire) != req {
            if Instant::now() >= deadline {
                self.shared.set_error(OutputErrorFlags::RtStalled);
                return Err(OutputError::RtStalled);
            }
            std::thread::sleep(Duration::from_micros(250));
        }
        w.stop_flag.store(false, Release);
        let seek_cmd = WorkerCmd::SeekAndResume {
            target_frame: dec_frame,
            replacement: None,
        };
        w.cmd_tx
            .send(seek_cmd)
            .map_err(|_| OutputError::BackendError("decode exited".into()))?;
        w.ack_rx
            .recv_timeout(Duration::from_secs(5))
            .map_err(|_| OutputError::BackendError("seek ack timeout".into()))??;
        self.queue.set_current_index(b.queue_index);
        let dfb = self.shared.data_frames.load(Acquire);
        let u = self.shared.underruns.load(Acquire);
        self.boundaries.reset_for_session(dfb, u);
        self.boundaries.record_boundary(TrackBoundary {
            stream_frame_start: 0,
            track_frame_offset: target_frame,
            ..b
        });
        self.session_frames_queued = b.duration_frames.unwrap_or(0).saturating_sub(target_frame);
        self.sync_shared_boundaries();
        self.sync_progress_and_eof();
        Ok(())
    }

    pub fn create_ring(&self, fmt: &DeviceFormat) -> (rtrb::Producer<u8>, rtrb::Consumer<u8>) {
        let (one_sec, fb) = (ring_capacity_one_second(fmt), ring_frame_bytes(fmt).max(1));
        let ms = self.opts.ring_duration.as_millis().max(20) as usize;
        let frames = ((one_sec / fb) * ms / 1000).max(64);
        rtrb::RingBuffer::new(frames * fb)
    }
}
