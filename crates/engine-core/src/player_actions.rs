// SPDX-License-Identifier: GPL-3.0-or-later

use crate::dop_packing::is_known_dop_device;
use crate::format::{Encoding, SourceKind};
use crate::output::{AudioOutput, OutputError};
use crate::output_shared::OutputErrorFlags;
use crate::pipeline_session::FLUSH_ACK_TIMEOUT;
use crate::player_control::PlayerCore;
use crate::player_snapshot::{PlayerCommand, PlayerEvent, PlayerState};
use crate::player_worker::WorkerCmd;
use crate::track_boundaries::{TrackBoundary, stream_frames_per_sec};
use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};
use std::time::{Duration, Instant};

impl<O: AudioOutput> PlayerCore<O> {
    pub fn handle_user_cmd(&mut self, cmd: PlayerCommand) -> Result<(), OutputError> {
        match cmd {
            PlayerCommand::Load { queue, start_index } => {
                self.handle_stop()?;
                self.boundaries.clear_all();
                self.sync_shared_boundaries();
                if let Some((idx, t)) = self.queue.load(queue, start_index) {
                    let tid = t.id;
                    if let Ok(mut s) = self.shared_state.snapshot.lock() {
                        (s.track_id, s.position_ms, s.duration_ms) = (Some(tid), 0, 0);
                    }
                    let ev = PlayerEvent::TrackChanged {
                        track_id: tid,
                        index: idx,
                    };
                    self.emit_event(ev);
                }
                Ok(())
            }
            PlayerCommand::Play => {
                let snap = &self.shared_state.snapshot;
                if snap.lock().is_ok_and(|s| s.state == PlayerState::Paused) {
                    return self.set_paused(false);
                }
                let Some((idx, track_ref)) = self.queue.current() else {
                    return Err(OutputError::InvalidState("Play called with empty queue"));
                };
                let track = track_ref.clone();
                self.shutdown_and_close();
                self.consecutive_rt_stalls = 0;
                self.start_track_in_new_session(idx, track, None, 0, None)
            }
            PlayerCommand::Pause => self.set_paused(true),
            PlayerCommand::Resume => self.set_paused(false),
            PlayerCommand::Stop => self.handle_stop(),
            PlayerCommand::Seek(pos) => self.handle_seek(pos),
            PlayerCommand::Next => self.handle_skip(true),
            PlayerCommand::Previous => self.handle_skip(false),
            PlayerCommand::SetOutput {
                backend,
                device_id,
                dsd_mode,
            } => {
                self.opts.dop_enabled_for_device =
                    device_id.as_deref().is_some_and(is_known_dop_device);
                (self.opts.backend, self.opts.device_id, self.opts.dsd_mode) =
                    (backend, device_id, dsd_mode);
                if let Ok(mut s) = self.shared_state.snapshot.lock() {
                    s.backend = backend;
                }
                Ok(())
            }
            PlayerCommand::SetDopEnabled { device_id, enabled } => {
                if device_id.is_some() {
                    self.opts.device_id = device_id;
                }
                self.opts.dop_enabled_for_device = enabled;
                Ok(())
            }
            PlayerCommand::SetHardwareVolume(db) => {
                self.output.set_hardware_volume(db)?;
                if let Ok(mut s) = self.shared_state.snapshot.lock() {
                    s.volume_db = db;
                }
                Ok(())
            }
        }
    }
    pub fn set_paused(&mut self, paused: bool) -> Result<(), OutputError> {
        if let Some(fmt) = self.current_device_format {
            match (fmt.encoding, paused) {
                (Encoding::Pcm, true) => self.output.stop()?,
                (Encoding::Pcm, false) => self.output.start()?,
                (_, p) => self.shared.dsd_pause_silence.store(p, Release),
            }
        }
        let st = if paused {
            PlayerState::Paused
        } else {
            PlayerState::Playing
        };
        self.set_state(st);
        Ok(())
    }
    pub fn handle_stop(&mut self) -> Result<(), OutputError> {
        self.prefetch.cancel();
        self.draining_eof = false;
        self.shutdown_and_close();
        if let Ok(mut s) = self.shared_state.snapshot.lock() {
            s.position_ms = 0;
        }
        self.set_state(PlayerState::Stopped);
        Ok(())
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
    pub fn handle_skip(&mut self, forward: bool) -> Result<(), OutputError> {
        self.prefetch.cancel();
        let next = if forward {
            self.queue.advance_next()
        } else {
            self.queue.retreat_previous()
        };
        let Some((idx, track_ref)) = next else {
            return Ok(());
        };
        let track = track_ref.clone();
        let snap = &self.shared_state.snapshot;
        let active = snap.lock().is_ok_and(|s| s.state != PlayerState::Stopped);
        if active {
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
}
