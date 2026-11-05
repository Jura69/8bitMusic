// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::DeviceFormat;
use crate::contract::output::{AudioOutput, OutputError, VolumeCaps};
use crate::contract::output_shared::{OutputErrorFlags, OutputShared};
use crate::playback::decoder_prefetch::DecoderPrefetch;
use crate::playback::driver_reset_limiter::DriverResetLimiter;
use crate::playback::play_queue::PlayQueue;
use crate::playback::player::PlayerOptions;
use crate::playback::player_snapshot::{BitPerfectStatus, PlayerSharedState, PlayerState};
use crate::playback::player_worker::{CtrlMsg, SessionDecodeWorker};
use crate::playback::track_boundaries::TrackBoundaries;
use std::sync::Arc;
use std::sync::atomic::Ordering::{AcqRel, Acquire, Relaxed};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;

pub(crate) const CTRL_POLL_INTERVAL: Duration = Duration::from_millis(20);
pub(crate) const MAX_CONSECUTIVE_RT_STALLS: u32 = 3;

pub(crate) struct PlayerCore<O: AudioOutput> {
    pub output: O,
    pub output_open: bool,
    pub opts: PlayerOptions,
    pub queue: PlayQueue,
    pub prefetch: DecoderPrefetch,
    pub boundaries: TrackBoundaries,
    pub shared: Arc<OutputShared>,
    pub shared_state: Arc<PlayerSharedState>,
    pub ctrl_tx: Sender<CtrlMsg>,
    pub worker: Option<SessionDecodeWorker>,
    pub current_device_format: Option<DeviceFormat>,
    pub current_native_bits: Option<u8>,
    pub session_frames_queued: u64,
    pub draining_eof: bool,
    pub consecutive_rt_stalls: u32,
    pub reset_limiter: DriverResetLimiter,
    pub last_volume_caps: Option<VolumeCaps>,
    pub last_bit_perfect: Option<BitPerfectStatus>,
}

impl<O: AudioOutput> PlayerCore<O> {
    pub fn run_control_loop(&mut self, ctrl_rx: Receiver<CtrlMsg>) {
        if let Some(init) = &self.opts.thread_init_hook {
            init();
        }
        loop {
            match ctrl_rx.recv_timeout(CTRL_POLL_INTERVAL) {
                Ok(msg) => {
                    if !self.handle_ctrl_msg(msg) {
                        self.shutdown_and_close();
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    self.shutdown_and_close();
                    return;
                }
            }
            self.poll_tick();
        }
    }

    fn handle_ctrl_msg(&mut self, msg: CtrlMsg) -> bool {
        match msg {
            CtrlMsg::UserCmd(cmd, reply) => {
                let res = self.handle_user_cmd(cmd);
                if let Some(tx) = reply {
                    let _ = tx.send(res);
                }
            }
            CtrlMsg::WorkerNeedPrefetch {
                track_id,
                remaining_frames,
                rate,
            } => {
                if self.queue.current().is_some_and(|(_, c)| c.id == track_id)
                    && let Some((_, next)) = self.queue.peek_next()
                {
                    let next_ref = next.clone();
                    self.prefetch.trigger_if_needed(
                        &next_ref,
                        remaining_frames,
                        rate,
                        true,
                        self.opts.decoder_open_hook.as_ref(),
                    );
                }
            }
            CtrlMsg::WorkerTrackEof {
                track_id,
                frames_decoded,
            } => {
                if let Err(e) = self.handle_track_eof(track_id, frames_decoded) {
                    self.enter_error_state(e);
                }
            }
            CtrlMsg::WorkerError(e) => self.enter_error_state(e),
            CtrlMsg::OverrideEncoding(enc, ack) => {
                if let Some(fmt) = &mut self.current_device_format {
                    fmt.encoding = enc;
                }
                let _ = ack.send(());
            }
            CtrlMsg::Shutdown => return false,
        }
        true
    }

    pub fn poll_tick(&mut self) {
        self.poll_rt_errors();
        self.poll_underruns();
        self.sync_progress_and_eof();
    }

    fn poll_rt_errors(&mut self) {
        let code = self.shared.error_code.swap(OutputErrorFlags::NONE, AcqRel);
        if code == OutputErrorFlags::NONE {
            return;
        }
        if (code & OutputErrorFlags::DeviceInvalidated) != 0 {
            self.shutdown_and_close();
            self.enter_error_state(OutputError::DeviceInvalidated);
        } else if (code & OutputErrorFlags::EventsNotFiring) != 0 {
            self.shutdown_and_close();
            self.enter_error_state(OutputError::EventsNotFiring);
        } else if (code & OutputErrorFlags::RtStalled) != 0 {
            self.consecutive_rt_stalls += 1;
            if self.consecutive_rt_stalls >= MAX_CONSECUTIVE_RT_STALLS {
                self.shutdown_and_close();
                self.enter_error_state(OutputError::RtStalled);
            } else if let Err(e) = self.recover_session() {
                self.enter_error_state(e);
            }
        } else if (code & OutputErrorFlags::DriverResetRequest) != 0 {
            self.consecutive_rt_stalls = 0;
            if !self.reset_limiter.record_reset() {
                self.shutdown_and_close();
                self.enter_error_state(OutputError::DriverResetLoop);
            } else if let Err(e) = self.recover_session() {
                self.enter_error_state(e);
            }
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

    pub fn poll_underruns(&mut self) {
        if self.boundaries.poll_underruns(&self.shared).is_some() {
            self.sync_shared_boundaries();
        }
        self.refresh_bit_perfect_status();
    }

    pub fn sync_progress_and_eof(&mut self) {
        let (pos_ms, dur_ms) = self.boundaries.position_and_duration_ms(&self.shared);
        let active = self
            .boundaries
            .active_boundary(&self.shared)
            .map(|b| (b.track_id, b.source_format));
        if let Ok(mut s) = self.shared_state.snapshot.lock()
            && matches!(s.state, PlayerState::Playing | PlayerState::Paused)
        {
            (s.position_ms, s.duration_ms) = (pos_ms, dur_ms);
            if let Some((tid, sfmt)) = active {
                (s.track_id, s.source_format) = (Some(tid), Some(sfmt));
            }
        }
        self.refresh_bit_perfect_status();
        if self.draining_eof && self.shared.drained.load(Acquire) {
            self.poll_underruns();
            self.shutdown_and_close();
            self.draining_eof = false;
            self.set_state(PlayerState::Stopped);
        }
    }
}
