// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::dop_packing::is_known_dop_device;
use crate::contract::format::{BackendKind, Encoding, SourceKind};
use crate::contract::output::{AudioOutput, OutputError, VolumeCaps, VolumeLockReason};
use crate::contract::output_shared::OutputErrorFlags;
use crate::playback::player_control::PlayerCore;
use crate::playback::player_snapshot::{BitPerfectStatus, PlayerCommand, PlayerEvent, PlayerState};
use crate::playback::player_worker::WorkerCmd;
use crate::playback::track_boundaries::{TrackBoundary, stream_frames_per_sec};
use crate::session::pipeline_session::FLUSH_ACK_TIMEOUT;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Release};
use std::time::{Duration, Instant};

impl<O: AudioOutput> PlayerCore<O> {
    pub fn handle_user_cmd(&mut self, cmd: PlayerCommand) -> Result<(), OutputError> {
        match cmd {
            PlayerCommand::Load { queue, start_index } => {
                self.handle_stop()?;
                self.reset_limiter.clear();
                self.boundaries.clear_all();
                self.sync_shared_boundaries();
                self.last_bit_perfect = None;
                if let Some((idx, t)) = self.queue.load(queue, start_index) {
                    let tid = t.id;
                    if let Ok(mut s) = self.shared_state.snapshot.lock() {
                        (s.track_id, s.position_ms, s.duration_ms) = (Some(tid), 0, 0);
                        s.bit_perfect = BitPerfectStatus::default();
                    }
                    let (track_id, index) = (tid, idx);
                    self.emit_event(PlayerEvent::TrackChanged { track_id, index });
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
                self.reset_limiter.clear();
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
                self.reset_limiter.clear();
                self.opts.dop_enabled_for_device =
                    device_id.as_deref().is_some_and(is_known_dop_device);
                (self.opts.backend, self.opts.device_id, self.opts.dsd_mode) =
                    (backend, device_id, dsd_mode);
                self.boundaries.set_backend(backend);
                self.sync_shared_boundaries();
                let caps = match backend {
                    BackendKind::Asio => VolumeCaps::Locked {
                        reason: VolumeLockReason::AsioNoVolume,
                    },
                    BackendKind::File | BackendKind::Null => VolumeCaps::Locked {
                        reason: VolumeLockReason::NonHardwareBackend,
                    },
                    BackendKind::WasapiExclusive => self.output.volume_caps(),
                };
                if let Ok(mut s) = self.shared_state.snapshot.lock() {
                    (s.backend, s.volume_caps) = (backend, caps);
                }
                self.emit_volume_caps_if_changed(caps);
                self.refresh_bit_perfect_status();
                Ok(())
            }
            PlayerCommand::SetDopEnabled { device_id, enabled } => {
                if device_id.is_some() {
                    self.opts.device_id = device_id;
                }
                self.opts.dop_enabled_for_device = enabled;
                Ok(())
            }
            PlayerCommand::SetHardwareVolume { db } => {
                self.output.set_hardware_volume(db)?;
                let caps = self.output.volume_caps();
                let clamped = match caps {
                    VolumeCaps::Hardware { min_db, max_db, .. } => db.clamp(min_db, max_db),
                    VolumeCaps::Locked { .. } => 0.0,
                };
                if let Ok(mut s) = self.shared_state.snapshot.lock() {
                    (s.volume_db, s.volume_caps) = (clamped, caps);
                }
                self.emit_volume_caps_if_changed(caps);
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
}
