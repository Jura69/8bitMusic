// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat, device_frame_bytes, ring_frame_bytes};
use crate::contract::output::{AudioOutput, OpenFailure, OpenOptions, OutputError, SessionReport};
use crate::contract::output_shared::OutputShared;
use crate::decode::pcm_decoder::PcmDecoder;
use crate::playback::play_queue::{TrackId, TrackRef};
use crate::rt::hash_tap::HashTap;
use crate::rt::rt_ring_reader::{RtRingReader, RtState};
use crate::session::null_output::{
    close_software_worker, is_supported_software_format, set_software_worker_running,
};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{Acquire, Release};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub const PREFETCH_THRESHOLD: Duration = Duration::from_secs(5);

/// Optional test hook returning a simulated delay before opening a decoder for a given path.
pub type DecoderOpenHook = Arc<dyn Fn(&Path) -> Duration + Send + Sync>;

pub fn open_decoder_with_hook(
    path: &Path,
    verify: bool,
    hook: Option<&DecoderOpenHook>,
) -> Result<PcmDecoder, OutputError> {
    if let Some(d) = hook.map(|h| h(path)).filter(|d| !d.is_zero()) {
        thread::sleep(d);
    }
    PcmDecoder::open(path, verify)
}

/// Asynchronous next-track `PcmDecoder` prefetcher triggered when the active track has `<= 5s` left.
#[derive(Default)]
pub struct DecoderPrefetch {
    pending_id: Option<TrackId>,
    handle: Option<JoinHandle<Result<PcmDecoder, OutputError>>>,
}

impl DecoderPrefetch {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            pending_id: None,
            handle: None,
        }
    }

    #[must_use]
    pub fn should_prefetch(remaining_frames: Option<u64>, rate: u32) -> bool {
        rate == 0
            || remaining_frames
                .is_none_or(|rem| rem <= u64::from(rate) * PREFETCH_THRESHOLD.as_secs())
    }

    pub fn cancel(&mut self) {
        (self.pending_id, self.handle) = (None, None);
    }

    pub fn trigger_if_needed(
        &mut self,
        next: &TrackRef,
        remaining_frames: Option<u64>,
        rate: u32,
        verify: bool,
        hook: Option<&DecoderOpenHook>,
    ) {
        if self.pending_id == Some(next.id) || !Self::should_prefetch(remaining_frames, rate) {
            return;
        }
        let (path, hook_clone) = (next.path.clone(), hook.cloned());
        if let Ok(h) = thread::Builder::new()
            .name("bitmusic-prefetch".into())
            .spawn(move || open_decoder_with_hook(&path, verify, hook_clone.as_ref()))
        {
            (self.pending_id, self.handle) = (Some(next.id), Some(h));
        }
    }

    pub fn take_or_open(
        &mut self,
        track: &TrackRef,
        verify: bool,
        hook: Option<&DecoderOpenHook>,
    ) -> Result<PcmDecoder, OutputError> {
        if self.pending_id == Some(track.id)
            && let Some(h) = self.handle.take()
        {
            self.pending_id = None;
            return h
                .join()
                .map_err(|_| OutputError::BackendError("prefetch panicked".into()))?;
        }
        self.cancel();
        open_decoder_with_hook(&track.path, verify, hook)
    }
}

/// Real-time paced software `AudioOutput` driven by wall-clock periods (`period_frames / rate`).
pub struct PacedOutput {
    period_frames: usize,
    running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<Option<HashTap>>>,
}

impl PacedOutput {
    #[must_use]
    pub fn new(period_frames: usize) -> Self {
        Self {
            period_frames: period_frames.max(1),
            running: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(AtomicBool::new(false)),
            worker: None,
        }
    }
}

impl AudioOutput for PacedOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::File
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        Ok(is_supported_software_format(f))
    }

    fn open(
        &mut self,
        f: &DeviceFormat,
        mut src: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        if self.worker.is_some() || !matches!(self.supports(f), Ok(true)) {
            return Err(OpenFailure {
                error: OutputError::InvalidState("PacedOutput invalid state or format"),
                consumer: src,
            });
        }
        shared.reset_for_open();
        self.running.store(false, Release);
        self.shutdown.store(false, Release);
        let (format, pf) = (*f, self.period_frames);
        let (running, shutdown) = (Arc::clone(&self.running), Arc::clone(&self.shutdown));
        let nb = opts.native_bits.unwrap_or(format.valid_bits);
        let mut tap = opts.hash_tap.then(|| HashTap::with_native_bits(format, nb));
        let mut reader = RtRingReader::new(format, 2, shared.flush_epoch_req.load(Acquire));
        let handle = thread::Builder::new()
            .name("bitmusic-paced-output".into())
            .spawn(move || {
                let (dev_fb, ring_fb) = (device_frame_bytes(&format), ring_frame_bytes(&format));
                let mut buf = vec![0u8; pf * dev_fb];
                let fps = crate::playback::track_boundaries::stream_frames_per_sec(&format).max(1);
                let ns = ((pf as u128) * 1_000_000_000) / u128::from(fps);
                let period_dur = Duration::from_nanos(ns.max(500_000) as u64);
                let mut next_tick = Instant::now();
                while !shutdown.load(Acquire) {
                    reader.check_flush(&mut src, &shared, tap.as_mut());
                    if !running.load(Acquire) || shared.drained.load(Acquire) {
                        thread::park_timeout(Duration::from_millis(2));
                        next_tick = Instant::now() + period_dur;
                        continue;
                    }
                    let now = Instant::now();
                    if now < next_tick {
                        thread::sleep(next_tick - now);
                    }
                    next_tick += period_dur;
                    let hold = reader.state() == RtState::Priming
                        && src.slots() < pf * ring_fb
                        && !shared.eos.load(Acquire);
                    let s = reader.pull_period(&mut src, &shared, tap.as_mut(), &mut buf, hold);
                    reader.commit_period(&buf, s, &shared, tap.as_mut());
                }
                tap
            })
            .expect("spawn bitmusic-paced-output");
        self.worker = Some(handle);
        Ok(())
    }

    fn start(&mut self) -> Result<(), OutputError> {
        set_software_worker_running(&self.running, &self.worker, true)
    }
    fn stop(&mut self) -> Result<(), OutputError> {
        set_software_worker_running(&self.running, &self.worker, false)
    }
    fn close(&mut self) -> Result<SessionReport, OutputError> {
        close_software_worker(&self.running, &self.shutdown, &mut self.worker)
    }
}
