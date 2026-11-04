// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{DeviceFormat, device_frame_bytes, ring_frame_bytes};
use crate::contract::output_shared::OutputShared;
use crate::rt::hash_tap::HashTap;
use crate::rt::rt_bytes::sub_mut;
pub use crate::rt::rt_silence::PeriodSummary;
use crate::rt::rt_silence::{commit_period_to_tap, fill_encoding_silence, read_ring_frames};
use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};

/// Real-time stream state machine shared by all output backends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtState {
    Priming,
    Streaming,
    Draining,
}

/// Wait-free, allocation-free ring buffer reader and RT state machine.
#[derive(Debug)]
pub struct RtRingReader {
    format: DeviceFormat,
    state: RtState,
    drain_periods_target: u32,
    drain_periods_remaining: u32,
    last_flush_epoch: u64,
    stream_frames_emitted: u64,
    dop_marker: u8,
}

impl RtRingReader {
    #[must_use]
    pub fn new(format: DeviceFormat, drain_periods_target: u32, initial_flush_epoch: u64) -> Self {
        let target = drain_periods_target.max(1);
        Self {
            format,
            state: RtState::Priming,
            drain_periods_target: target,
            drain_periods_remaining: target,
            last_flush_epoch: initial_flush_epoch,
            stream_frames_emitted: 0,
            dop_marker: 0x05,
        }
    }

    #[inline]
    #[must_use]
    pub const fn state(&self) -> RtState {
        self.state
    }

    /// Checks `flush_epoch_req` and, if advanced, drains the ring, resets `tap`,
    /// transitions to `Priming`, and publishes `flush_epoch_ack`.
    #[inline]
    pub fn check_flush(
        &mut self,
        consumer: &mut rtrb::Consumer<u8>,
        shared: &OutputShared,
        mut tap: Option<&mut HashTap>,
    ) -> bool {
        let req = shared.flush_epoch_req.load(Acquire);
        if req == self.last_flush_epoch {
            return false;
        }
        let avail = consumer.slots();
        if avail > 0
            && let Ok(chunk) = consumer.read_chunk(avail)
        {
            chunk.commit_all();
        }
        if let Some(ref mut t) = tap {
            t.reset();
        }
        self.state = RtState::Priming;
        self.drain_periods_remaining = self.drain_periods_target;
        self.stream_frames_emitted = 0;
        self.dop_marker = 0x05;
        shared.drained.store(false, Release);
        self.last_flush_epoch = req;
        shared.flush_epoch_ack.store(req, Release);
        true
    }

    /// Fills `dst` with one period of audio frames (data and/or encoding-appropriate silence).
    #[inline]
    pub fn pull_period(
        &mut self,
        consumer: &mut rtrb::Consumer<u8>,
        shared: &OutputShared,
        tap: Option<&mut HashTap>,
        dst: &mut [u8],
        force_underrun: bool,
    ) -> PeriodSummary {
        self.check_flush(consumer, shared, tap);
        let (dev_fb, ring_fb) = (
            device_frame_bytes(&self.format),
            ring_frame_bytes(&self.format),
        );
        if dev_fb == 0 || ring_fb == 0 {
            return PeriodSummary::new(0, 0, false);
        }
        let pf = dst.len() / dev_fb;
        if shared.dsd_pause_silence.load(Acquire) {
            self.fill_silence(sub_mut(dst, 0, pf * dev_fb), pf);
            shared.frames_played.fetch_add(pf as u64, Relaxed);
            return PeriodSummary::new(0, pf, false);
        }

        let avail = if force_underrun {
            0
        } else {
            consumer.slots() / ring_fb
        };
        if self.state == RtState::Priming {
            if avail > 0 {
                self.state = RtState::Streaming;
            } else if shared.eos.load(Acquire) {
                self.state = RtState::Draining;
            } else {
                self.fill_silence(sub_mut(dst, 0, pf * dev_fb), pf);
                shared.priming_frames.fetch_add(pf as u64, Relaxed);
                shared.frames_played.fetch_add(pf as u64, Relaxed);
                return PeriodSummary::new(0, pf, false);
            }
        }

        if self.state == RtState::Streaming {
            let n = avail.min(pf);
            if n > 0 {
                let slice = sub_mut(dst, 0, n * dev_fb);
                self.dop_marker =
                    read_ring_frames(&self.format, consumer, slice, n, self.dop_marker);
                self.stream_frames_emitted = self.stream_frames_emitted.saturating_add(n as u64);
                shared.data_frames.fetch_add(n as u64, Relaxed);
            }
            let missing = pf - n;
            let mut underrun = false;
            if missing > 0 {
                self.fill_silence(sub_mut(dst, n * dev_fb, pf * dev_fb), missing);
                let empty = (consumer.slots() / ring_fb) == 0;
                if !force_underrun && shared.eos.load(Acquire) && empty {
                    self.state = RtState::Draining;
                } else {
                    underrun = true;
                    shared.underruns.fetch_add(1, Relaxed);
                    shared
                        .underrun_last_stream_frame
                        .store(self.stream_frames_emitted, Relaxed);
                }
            } else if shared.eos.load(Acquire) && (consumer.slots() / ring_fb) == 0 {
                self.state = RtState::Draining;
            }
            shared.frames_played.fetch_add(pf as u64, Relaxed);
            return PeriodSummary::new(n, missing, underrun);
        }

        self.fill_silence(sub_mut(dst, 0, pf * dev_fb), pf);
        if self.drain_periods_remaining > 0 {
            self.drain_periods_remaining -= 1;
            if self.drain_periods_remaining == 0 {
                shared.drained.store(true, Release);
            }
        }
        shared.frames_played.fetch_add(pf as u64, Relaxed);
        PeriodSummary::new(0, pf, false)
    }

    /// Commits a rendered period to `HashTap` after the backend driver write succeeds.
    #[inline]
    pub fn commit_period(
        &self,
        dst: &[u8],
        s: PeriodSummary,
        shared: &OutputShared,
        tap: Option<&mut HashTap>,
    ) {
        commit_period_to_tap(&self.format, dst, s, shared, tap);
    }

    #[inline]
    fn fill_silence(&mut self, dst: &mut [u8], frames: usize) {
        self.dop_marker = fill_encoding_silence(&self.format, dst, frames, self.dop_marker);
    }
}
