// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::dop_packing::{DOP_MARKER_EVEN, next_dop_marker, unpack_dop_sample};
use crate::contract::format::{DeviceFormat, Encoding, device_frame_bytes};
use crate::contract::output::TapReport;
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
            expected_dop_marker: DOP_MARKER_EVEN,
        }
    }
    #[inline]
    pub fn reset(&mut self) {
        *self = Self::with_native_bits(self.format, self.native_bits);
    }
    #[inline]
    pub fn record_data_frames(&mut self, bytes: &[u8], frames: usize) -> (u64, u64) {
        let fb = device_frame_bytes(&self.format);
        if fb == 0 || frames == 0 {
            return (0, 0);
        }
        let slice = &bytes[..frames.saturating_mul(fb).min(bytes.len())];
        if self.data_frames > 0 && self.trailing_drain_silence > 0 {
            self.silence_inside_data += self.trailing_drain_silence;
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
            self.silence_inside_data += frames as u64;
        } else if self.data_frames > 0 {
            self.trailing_drain_silence += frames as u64;
        }
        let (pad_v, mark_v) = self.inspect_frames(slice, false);
        self.padding_violations = self.padding_violations.saturating_add(pad_v);
        self.marker_violations = self.marker_violations.saturating_add(mark_v);
        (pad_v, mark_v)
    }

    #[inline]
    fn inspect_frames(&mut self, slice: &[u8], is_data: bool) -> (u64, u64) {
        let (mut pad_v, mut mark_v) = (0u64, 0u64);
        let ch = self.format.channels as usize;
        let cb = self.format.container_bytes as usize;
        match self.format.encoding {
            Encoding::Pcm if matches!(cb, 2..=4) => {
                let c_bits = (cb * 8) as u8;
                let pad_bits = c_bits - self.native_bits.clamp(1, c_bits);
                if pad_bits == 0 {
                    if is_data {
                        self.md5_native.update(slice);
                    }
                } else {
                    let n_bytes = ((c_bits - pad_bits) as usize).div_ceil(8);
                    let (pad_mask, mut batch, mut bpos) = ((1i32 << pad_bits) - 1, [0u8; 256], 0);
                    for s in slice.chunks_exact(cb) {
                        let c_val = match cb {
                            2 => i16::from_le_bytes([s[0], s[1]]) as i32,
                            3 => i32::from_le_bytes([0, s[0], s[1], s[2]]) >> 8,
                            _ => i32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                        };
                        pad_v += u64::from((c_val & pad_mask) != 0);
                        if is_data {
                            if bpos + n_bytes > batch.len() {
                                self.md5_native.update(&batch[..bpos]);
                                bpos = 0;
                            }
                            let le = (c_val >> pad_bits).to_le_bytes();
                            batch[bpos..bpos + n_bytes].copy_from_slice(&le[..n_bytes]);
                            bpos += n_bytes;
                        }
                    }
                    if bpos > 0 {
                        self.md5_native.update(&batch[..bpos]);
                    }
                }
            }
            Encoding::Pcm => {}
            Encoding::Dop => {
                let (n_ch, mut older, mut newer) = (ch.min(8), [0u8; 8], [0u8; 8]);
                for frame in slice.chunks_exact(cb * ch) {
                    let expected = self.expected_dop_marker;
                    for (c, s) in frame.chunks_exact(cb).take(n_ch).enumerate() {
                        let (o, n, pv, mv) = unpack_dop_sample(s, cb as u8, expected);
                        (pad_v, mark_v, older[c], newer[c]) = (pad_v + pv, mark_v + mv, o, n);
                    }
                    if is_data {
                        self.md5_native.update(&older[..n_ch]);
                        self.md5_native.update(&newer[..n_ch]);
                    }
                    self.expected_dop_marker = next_dop_marker(expected);
                }
            }
            Encoding::NativeDsd if is_data => self.md5_native.update(slice),
            Encoding::NativeDsd => {}
        }
        (pad_v, mark_v)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn odd_bit_md5_native_and_padding_violations() {
        let fmt = |cb, vb| DeviceFormat {
            rate: 48_000,
            channels: 1,
            container_bytes: cb,
            valid_bits: vb,
            encoding: Encoding::Pcm,
        };
        let mut t24 = HashTap::with_native_bits(fmt(3, 24), 20);
        let mut t32 = HashTap::with_native_bits(fmt(4, 32), 20);
        t24.record_data_frames(&[0xF0, 0xFF, 0xFF, 0x50, 0x34, 0x12], 2);
        t32.record_data_frames(&[0x00, 0xF0, 0xFF, 0xFF, 0x00, 0x50, 0x34, 0x12], 2);
        let exp20: [u8; 16] = Md5::digest([0xFF, 0xFF, 0xFF, 0x45, 0x23, 0x01]).into();
        let (r24, r32) = (t24.report(), t32.report());
        assert_eq!((r24.md5_native, r32.md5_native), (exp20, exp20));
        t24.record_data_frames(&[0xF1, 0xFF, 0xFF], 1);
        assert_eq!(
            (t24.report().padding_violations, r32.padding_violations),
            (1, 0)
        );
        let mut t12 = HashTap::with_native_bits(fmt(2, 16), 12);
        let mut t8 = HashTap::with_native_bits(fmt(2, 16), 8);
        t12.record_data_frames(&[0xF0, 0xFF, 0x34, 0x12], 2);
        t8.record_data_frames(&[0x00, 0x80, 0x02, 0x7F], 2);
        let (r12, r8) = (t12.report(), t8.report());
        let exp12: [u8; 16] = Md5::digest([0xFF, 0xFF, 0x23, 0x01]).into();
        let exp8: [u8; 16] = Md5::digest([0x80, 0x7F]).into();
        assert_eq!((r12.md5_native, r8.md5_native), (exp12, exp8));
        assert_eq!((r12.padding_violations, r8.padding_violations), (1, 1));
    }
}
