// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::dop_packing::is_known_dop_device;
use crate::contract::format::{BackendKind, Encoding};
use crate::contract::output::{AudioOutput, OutputError, VolumeCaps, VolumeLockReason};
use crate::playback::player_control::PlayerCore;
use crate::playback::player_snapshot::{PlayerCommand, PlayerState};
use std::sync::atomic::Ordering::Release;

impl<O: AudioOutput> PlayerCore<O> {
    pub fn handle_user_cmd(&mut self, cmd: PlayerCommand) -> Result<(), OutputError> {
        match cmd {
            PlayerCommand::Load {
                queue,
                start_index,
                start_position_ms,
            } => {
                self.handle_stop()?;
                self.reset_limiter.clear();
                self.device_lost_emitted = false;
                self.boundaries.clear_all();
                self.sync_shared_boundaries();
                self.last_bit_perfect = None;
                if let Some((idx, t)) = self.queue.load(queue, start_index) {
                    let tid = t.id;
                    self.apply_cued_load(tid, idx, start_position_ms);
                } else if let Ok(mut s) = self.shared_state.snapshot.lock() {
                    (s.track_id, s.queue_index) = (None, None);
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
                self.device_lost_emitted = false;
                self.start_cued_or_fresh_session(idx, track)
            }
            PlayerCommand::Pause => self.set_paused(true),
            PlayerCommand::Resume => self.set_paused(false),
            PlayerCommand::Stop => self.handle_stop(),
            PlayerCommand::Seek(pos) => self.handle_seek_or_cue(pos),
            PlayerCommand::Next => self.handle_skip(true),
            PlayerCommand::Previous => self.handle_skip(false),
            PlayerCommand::SetOutput {
                backend,
                device_id,
                dsd_mode,
            } => {
                self.reset_limiter.clear();
                self.device_lost_emitted = false;
                self.opts.dop_enabled_for_device = backend != BackendKind::WasapiShared
                    && device_id.as_deref().is_some_and(is_known_dop_device);
                (self.opts.backend, self.opts.device_id, self.opts.dsd_mode) =
                    (backend, device_id, dsd_mode);
                self.boundaries.set_backend(backend);
                self.sync_shared_boundaries();
                let caps = match backend {
                    BackendKind::Asio => VolumeCaps::Locked {
                        reason: VolumeLockReason::AsioNoVolume,
                    },
                    BackendKind::File | BackendKind::Null | BackendKind::WasapiShared => {
                        VolumeCaps::Locked {
                            reason: VolumeLockReason::NonHardwareBackend,
                        }
                    }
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
                self.opts.dop_enabled_for_device =
                    self.opts.backend != BackendKind::WasapiShared && enabled;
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
            PlayerCommand::SetEndpointVolumeIntegrity(state) => {
                self.boundaries.set_endpoint_volume(state, &self.shared);
                self.sync_shared_boundaries();
                self.refresh_bit_perfect_status();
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
        self.device_lost_emitted = false;
        self.shutdown_and_close();
        if let Ok(mut s) = self.shared_state.snapshot.lock() {
            s.position_ms = 0;
        }
        self.set_state(PlayerState::Stopped);
        Ok(())
    }
}
