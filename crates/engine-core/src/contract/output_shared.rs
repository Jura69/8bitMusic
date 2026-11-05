// SPDX-License-Identifier: GPL-3.0-or-later

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

/// Bitflags stored inside `OutputShared::error_code`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputErrorFlags;

#[expect(
    non_upper_case_globals,
    reason = "flag names mirror the CamelCase OutputError variants they encode"
)]
impl OutputErrorFlags {
    pub const NONE: u32 = 0;
    pub const DeviceInvalidated: u32 = 1 << 0;
    pub const DriverResetRequest: u32 = 1 << 1;
    pub const DriverOverload: u32 = 1 << 2;
    pub const RtStalled: u32 = 1 << 3;
    /// Device clock advanced after start but no buffer event arrived within the grace period.
    pub const EventsNotFiring: u32 = 1 << 4;
}

/// Lock-free atomic state shared across the control thread, decode thread, RT thread, and UI bridge.
///
/// Owned by `Player` and survives across multiple output sessions.
/// Contains strictly the 15 contract atomic fields mandated by Phase 2.
#[derive(Debug, Default)]
pub struct OutputShared {
    pub session_generation: AtomicU64,
    pub frames_played: AtomicU64,
    pub data_frames: AtomicU64,
    pub priming_frames: AtomicU64,
    pub underruns: AtomicU64,
    pub underrun_last_stream_frame: AtomicU64,
    pub padding_violations: AtomicU64,
    pub marker_violations: AtomicU64,
    pub write_failures: AtomicU64,
    pub flush_epoch_req: AtomicU64,
    pub flush_epoch_ack: AtomicU64,
    pub eos: AtomicBool,
    pub drained: AtomicBool,
    pub dsd_pause_silence: AtomicBool,
    pub error_code: AtomicU32,
}

impl OutputShared {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            session_generation: AtomicU64::new(0),
            frames_played: AtomicU64::new(0),
            data_frames: AtomicU64::new(0),
            priming_frames: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
            underrun_last_stream_frame: AtomicU64::new(0),
            padding_violations: AtomicU64::new(0),
            marker_violations: AtomicU64::new(0),
            write_failures: AtomicU64::new(0),
            flush_epoch_req: AtomicU64::new(0),
            flush_epoch_ack: AtomicU64::new(0),
            eos: AtomicBool::new(false),
            drained: AtomicBool::new(false),
            dsd_pause_silence: AtomicBool::new(false),
            error_code: AtomicU32::new(OutputErrorFlags::NONE),
        }
    }

    /// Resets per-session telemetry counters and increments `session_generation`.
    pub fn reset_for_open(&self) {
        self.session_generation.fetch_add(1, Ordering::AcqRel);
        self.frames_played.store(0, Ordering::Release);
        self.data_frames.store(0, Ordering::Release);
        self.priming_frames.store(0, Ordering::Release);
        self.underruns.store(0, Ordering::Release);
        self.underrun_last_stream_frame.store(0, Ordering::Release);
        self.padding_violations.store(0, Ordering::Release);
        self.marker_violations.store(0, Ordering::Release);
        self.write_failures.store(0, Ordering::Release);
        let epoch = self.flush_epoch_req.load(Ordering::Acquire);
        self.flush_epoch_ack.store(epoch, Ordering::Release);
        self.eos.store(false, Ordering::Release);
        self.drained.store(false, Ordering::Release);
        self.dsd_pause_silence.store(false, Ordering::Release);
        self.error_code
            .store(OutputErrorFlags::NONE, Ordering::Release);
    }

    /// Atomically sets one or more `OutputErrorFlags` bits in `error_code`.
    #[inline]
    pub fn set_error(&self, flag: u32) {
        self.error_code.fetch_or(flag, Ordering::AcqRel);
    }

    /// Checks whether all bits in `flag` are currently set in `error_code`.
    #[inline]
    #[must_use]
    pub fn has_error(&self, flag: u32) -> bool {
        (self.error_code.load(Ordering::Acquire) & flag) == flag
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_shared_reset_and_error_bitflags() {
        let shared = OutputShared::new();
        shared.frames_played.store(100, Ordering::Relaxed);
        shared.underruns.store(3, Ordering::Relaxed);
        shared.flush_epoch_req.store(7, Ordering::Relaxed);
        shared.set_error(OutputErrorFlags::DeviceInvalidated | OutputErrorFlags::RtStalled);
        assert!(shared.has_error(OutputErrorFlags::DeviceInvalidated));
        assert!(shared.has_error(OutputErrorFlags::RtStalled));
        assert!(!shared.has_error(OutputErrorFlags::DriverOverload));

        shared.reset_for_open();
        assert_eq!(shared.session_generation.load(Ordering::Relaxed), 1);
        assert_eq!(shared.frames_played.load(Ordering::Relaxed), 0);
        assert_eq!(shared.underruns.load(Ordering::Relaxed), 0);
        assert_eq!(shared.flush_epoch_ack.load(Ordering::Relaxed), 7);
        assert_eq!(
            shared.error_code.load(Ordering::Relaxed),
            OutputErrorFlags::NONE
        );
    }
}
