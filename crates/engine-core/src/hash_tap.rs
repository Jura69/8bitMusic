// SPDX-License-Identifier: GPL-3.0-or-later

use crate::format::{DeviceFormat, Encoding, device_frame_bytes};
use crate::output::TapReport;
use md5::{Digest, Md5};

/// Real-time safe verification tap that inspects committed driver bytes without allocations or locks.
#[derive(Debug, Clone)]
pub struct HashTap {
    format: DeviceFormat,
    native_bits: u8,
    md5_native: Md5,
    md5_device_raw: Md5,
    data_frames: u64,
    padding_violations: u64,
    marker_violations: u64,
    silence_inside_data: u64,
    trailing_drain_silence: u64,
    expected_dop_marker: u8,
}

impl HashTap {
    #[must_use]
    pub fn new(format: DeviceFormat) -> Self {
        Self::with_native_bits(format, format.valid_bits)
    }

    #[must_use]
    pub fn with_native_bits(format: DeviceFormat, native_bits: u8) -> Self {
        Self {
            format,
            native_bits,
            md5_native: Md5::new(),
            md5_device_raw: Md5::new(),
            data_frames: 0,
            padding_violations: 0,
            marker_violations: 0,
            silence_inside_data: 0,
            trailing_drain_silence: 0,
            expected_dop_marker: 0x05,
        }
    }

    /// Resets the tap for a new segment (called on flush/seek).
    #[inline]
    pub fn reset(&mut self) {
        *self = Self::with_native_bits(self.format, self.native_bits);
    }

    /// Inspects `frames` of non-silence audio data after driver write succeeds.
    #[inline]
    pub fn record_data_frames(&mut self, bytes: &[u8], frames: usize) -> (u64, u64) {
        let fb = device_frame_bytes(&self.format);
        if fb == 0 || frames == 0 {
            return (0, 0);
        }
        let slice = &bytes[..frames.saturating_mul(fb).min(bytes.len())];
        if self.data_frames > 0 && self.trailing_drain_silence > 0 {
            self.silence_inside_data = self
                .silence_inside_data
                .saturating_add(self.trailing_drain_silence);
            self.trailing_drain_silence = 0;
        }
        self.md5_device_raw.update(slice);
        self.data_frames = self.data_frames.saturating_add(frames as u64);
        let (pad_v, mark_v) = self.inspect_frames(slice, true);
        self.padding_violations = self.padding_violations.saturating_add(pad_v);
        self.marker_violations = self.marker_violations.saturating_add(mark_v);
        (pad_v, mark_v)
    }

    /// Inspects `frames` of engine-inserted silence (priming, streaming underrun, or draining).
    #[inline]
    pub fn record_silence_frames(
        &mut self,
        bytes: &[u8],
        frames: usize,
        is_streaming_underrun: bool,
    ) -> (u64, u64) {
        let fb = device_frame_bytes(&self.format);
        if fb == 0 || frames == 0 {
            return (0, 0);
        }
        let slice = &bytes[..frames.saturating_mul(fb).min(bytes.len())];
        if is_streaming_underrun {
            self.silence_inside_data = self.silence_inside_data.saturating_add(frames as u64);
        } else if self.data_frames > 0 {
            self.trailing_drain_silence = self.trailing_drain_silence.saturating_add(frames as u64);
        }
        let (pad_v, mark_v) = self.inspect_frames(slice, false);
        self.padding_violations = self.padding_violations.saturating_add(pad_v);
        self.marker_violations = self.marker_violations.saturating_add(mark_v);
        (pad_v, mark_v)
    }

    #[inline]
    fn inspect_frames(&mut self, slice: &[u8], is_data: bool) -> (u64, u64) {
        let (mut pad_v, mut mark_v) = (0u64, 0u64);
        let (ch, cb) = (
            self.format.channels as usize,
            self.format.container_bytes as usize,
        );
        match self.format.encoding {
            Encoding::Pcm => match cb {
                2 | 3 if is_data => self.md5_native.update(slice),
                4 => {
                    let pad = match self.native_bits {
                        16 => 2usize,
                        24 => 1usize,
                        _ => 0usize,
                    };
                    for s in slice.as_chunks::<4>().0 {
                        for &b in &s[..pad] {
                            if b != 0 {
                                pad_v += 1;
                            }
                        }
                        if is_data {
                            self.md5_native.update(&s[pad..4]);
                        }
                    }
                }
                _ => {}
            },
            Encoding::Dop => {
                for frame in slice.chunks_exact(cb * ch) {
                    let expected = self.expected_dop_marker;
                    for s in frame.chunks_exact(cb) {
                        if cb == 4 && s[0] != 0 {
                            pad_v += 1;
                        }
                        if s[cb - 1] != expected {
                            mark_v += 1;
                        }
                        if is_data {
                            self.md5_native.update([s[cb - 2], s[cb - 3]]);
                        }
                    }
                    self.expected_dop_marker = if expected == 0x05 { 0xFA } else { 0x05 };
                }
            }
            Encoding::NativeDsd if is_data => self.md5_native.update(slice),
            Encoding::NativeDsd => {}
        }
        (pad_v, mark_v)
    }

    /// Produces a snapshot `TapReport` without consuming the tap.
    #[must_use]
    pub fn report(&self) -> TapReport {
        TapReport {
            md5_native: self.md5_native.clone().finalize().into(),
            md5_device_raw: self.md5_device_raw.clone().finalize().into(),
            data_frames: self.data_frames,
            padding_violations: self.padding_violations,
            marker_violations: self.marker_violations,
            silence_inside_data: self.silence_inside_data,
        }
    }
}
