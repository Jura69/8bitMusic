// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::Encoding;
use crate::contract::output::{AudioOutput, OutputError, SessionReport};
use crate::contract::output_shared::OutputShared;
use crate::playback::decoder_prefetch::DecoderPrefetch;
use crate::playback::driver_reset_limiter::DriverResetLimiter;
use crate::playback::play_queue::{PlayQueue, TrackId, TrackRef};
use crate::playback::player_control::PlayerCore;
pub use crate::playback::player_snapshot::PlayerOptions;
use crate::playback::player_snapshot::{
    BitPerfectStatus, PlayerCommand, PlayerEvent, PlayerSharedState, PlayerSnapshot, PlayerState,
};
use crate::playback::player_worker::CtrlMsg;
use crate::playback::track_boundaries::TrackBoundaries;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// High-level bit-perfect transport & gapless controller (`Player`).
pub struct Player {
    ctrl_tx: Sender<CtrlMsg>,
    shared: Arc<OutputShared>,
    state: Arc<PlayerSharedState>,
    handle: Option<JoinHandle<()>>,
}

impl Player {
    pub fn new<O: AudioOutput + 'static>(output: O) -> Result<Self, OutputError> {
        let opts = PlayerOptions {
            backend: output.backend(),
            ..PlayerOptions::default()
        };
        Self::with_options(output, opts)
    }

    pub fn with_options<O: AudioOutput + 'static>(
        output: O,
        opts: PlayerOptions,
    ) -> Result<Self, OutputError> {
        let shared = Arc::new(OutputShared::new());
        let init_snap = PlayerSnapshot::idle(opts.backend, output.volume_caps());
        let mut boundaries = TrackBoundaries::default();
        boundaries.set_backend(opts.backend);
        let state = Arc::new(PlayerSharedState {
            snapshot: Mutex::new(init_snap),
            boundaries: Mutex::new(boundaries.clone()),
            ..PlayerSharedState::default()
        });
        let (ctrl_tx, ctrl_rx) = mpsc::channel();
        let mut core = PlayerCore {
            output,
            output_open: false,
            opts,
            queue: PlayQueue::new(),
            prefetch: DecoderPrefetch::new(),
            boundaries,
            shared: Arc::clone(&shared),
            shared_state: Arc::clone(&state),
            ctrl_tx: ctrl_tx.clone(),
            worker: None,
            current_device_format: None,
            current_native_bits: None,
            session_frames_queued: 0,
            draining_eof: false,
            consecutive_rt_stalls: 0,
            reset_limiter: DriverResetLimiter::new(),
            last_volume_caps: None,
            last_bit_perfect: None,
        };
        let handle = thread::Builder::new()
            .name("bitmusic-player-ctrl".into())
            .spawn(move || core.run_control_loop(ctrl_rx))
            .map_err(|e| OutputError::IoError(e.to_string()))?;
        Ok(Self {
            ctrl_tx,
            shared,
            state,
            handle: Some(handle),
        })
    }

    pub fn send(&self, cmd: PlayerCommand) -> Result<(), OutputError> {
        let (tx, rx) = mpsc::sync_channel(1);
        self.ctrl_tx
            .send(CtrlMsg::UserCmd(cmd, Some(tx)))
            .map_err(|_| OutputError::BackendError("player control thread exited".into()))?;
        rx.recv()
            .map_err(|_| OutputError::BackendError("player reply closed".into()))?
    }

    pub fn load(&self, queue: Vec<TrackRef>, start_index: usize) -> Result<(), OutputError> {
        self.send(PlayerCommand::Load { queue, start_index })
    }
    pub fn play(&self) -> Result<(), OutputError> {
        self.send(PlayerCommand::Play)
    }
    pub fn pause(&self) -> Result<(), OutputError> {
        self.send(PlayerCommand::Pause)
    }
    pub fn resume(&self) -> Result<(), OutputError> {
        self.send(PlayerCommand::Resume)
    }
    pub fn stop(&self) -> Result<(), OutputError> {
        self.send(PlayerCommand::Stop)
    }
    pub fn seek(&self, pos: Duration) -> Result<(), OutputError> {
        self.send(PlayerCommand::Seek(pos))
    }
    pub fn next_track(&self) -> Result<(), OutputError> {
        self.send(PlayerCommand::Next)
    }
    pub fn previous_track(&self) -> Result<(), OutputError> {
        self.send(PlayerCommand::Previous)
    }
    pub fn set_dop_enabled(&self, dev: Option<String>, en: bool) -> Result<(), OutputError> {
        let (device_id, enabled) = (dev, en);
        self.send(PlayerCommand::SetDopEnabled { device_id, enabled })
    }
    pub fn set_hardware_volume(&self, db: f32) -> Result<(), OutputError> {
        self.send(PlayerCommand::SetHardwareVolume { db })
    }
    #[must_use]
    pub fn snapshot(&self) -> PlayerSnapshot {
        let g = self.state.snapshot.lock();
        let mut snap = g.map_or_else(|_| PlayerSnapshot::default(), |s| s.clone());
        if matches!(snap.state, PlayerState::Playing | PlayerState::Paused)
            && let Ok(b) = self.state.boundaries.lock()
        {
            (snap.position_ms, snap.duration_ms) = b.position_and_duration_ms(&self.shared);
            if let Some(ab) = b.active_boundary(&self.shared) {
                (snap.track_id, snap.source_format) = (Some(ab.track_id), Some(ab.source_format));
                if let Some(bp) = b.track_bit_perfect(ab.track_id, &self.shared) {
                    snap.bit_perfect = bp;
                }
            }
        }
        snap
    }
    #[must_use]
    pub fn drain_events(&self) -> Vec<PlayerEvent> {
        let mut g = self.state.events.lock().unwrap_or_else(|e| e.into_inner());
        std::mem::take(&mut *g)
    }
    #[must_use]
    pub fn session_reports(&self) -> Vec<SessionReport> {
        let g = self.state.reports.lock().unwrap_or_else(|e| e.into_inner());
        g.clone()
    }
    #[must_use]
    pub fn reopen_count(&self) -> u64 {
        self.state.reopen_count.load(Relaxed)
    }
    #[must_use]
    pub fn track_bit_perfect(&self, tid: TrackId) -> Option<BitPerfectStatus> {
        let b = self.state.boundaries.lock().ok()?;
        b.track_bit_perfect(tid, &self.shared)
    }
    #[must_use]
    pub fn track_underruns(&self, tid: TrackId) -> u64 {
        let b = self.state.boundaries.lock();
        b.map_or(0, |b| b.track_underruns(tid))
    }
    #[must_use]
    pub fn track_stream_frame_start(&self, tid: TrackId) -> Option<u64> {
        let b = self.state.boundaries.lock().ok()?;
        let found = b.boundaries().iter().rfind(|x| x.track_id == tid);
        found.map(|x| x.stream_frame_start)
    }
    #[must_use]
    pub fn shared(&self) -> Arc<OutputShared> {
        Arc::clone(&self.shared)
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
impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.ctrl_tx.send(CtrlMsg::Shutdown);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}
