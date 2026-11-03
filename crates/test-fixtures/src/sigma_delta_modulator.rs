// SPDX-License-Identifier: GPL-3.0-or-later

//! 2nd-order 1-bit Sigma-Delta modulator that converts `hw_safe_signal()` (≤ -40 dBFS) into
//! a hearing-safe MSB-first DSD bitstream for physical DAC hardware tests.

use crate::signal::{assert_hw_safe_peak, hw_safe_signal};

#[derive(Debug, Default, Clone, Copy)]
struct SecondOrderModulator {
    i1: f64,
    i2: f64,
    fb: f64,
}

impl SecondOrderModulator {
    #[inline]
    fn step_bit(&mut self, x: f64) -> u8 {
        self.i1 = (self.i1 + (x - self.fb)).clamp(-2.0, 2.0);
        self.i2 = (self.i2 + (self.i1 - self.fb)).clamp(-4.0, 4.0);
        if self.i2 >= 0.0 {
            self.fb = 1.0;
            1
        } else {
            self.fb = -1.0;
            0
        }
    }

    #[inline]
    fn encode_msb_byte(&mut self, x: f64) -> u8 {
        let mut byte = 0u8;
        for bit_idx in (0..8).rev() {
            byte |= self.step_bit(x) << bit_idx;
        }
        byte
    }
}

/// Generates a hardware-safe canonical MSB-first interleaved DSD stream (`byte_frames * channels` bytes)
/// by generating a 24-bit PCM base signal with `hw_safe_signal()` (asserted ≤ -40 dBFS) and modulating
/// it with a 2nd-order 1-bit Sigma-Delta loop.
#[must_use]
pub fn hw_safe_dsd_stream(
    seed: u64,
    dsd_rate_hz: u32,
    byte_frames: usize,
    channels: u16,
) -> Vec<u8> {
    let ch = channels as usize;
    assert!((1..=8).contains(&ch), "invalid channel count: {channels}");
    let osr_bytes = 8usize; // 64x oversampling (8 DSD byte-frames per base PCM frame)
    let pcm_rate = (dsd_rate_hz / 64).max(44_100);
    let pcm_frames = byte_frames.div_ceil(osr_bytes).max(1);
    let pcm = hw_safe_signal(seed, pcm_rate, pcm_frames, channels, 24);
    assert_hw_safe_peak(&pcm, 24);

    let full_scale = ((1i64 << 23) - 1) as f64;
    let mut mods = [SecondOrderModulator::default(); 8];
    let mut out = Vec::with_capacity(byte_frames * ch);

    for bf in 0..byte_frames {
        let p_idx = (bf / osr_bytes).min(pcm_frames - 1);
        for c in 0..ch {
            let s = f64::from(pcm[p_idx * ch + c]) / full_scale;
            out.push(mods[c].encode_msb_byte(s));
        }
    }

    assert_dsd_hw_safe(&out, channels);
    out
}

/// Computes the peak sliding-window baseband amplitude (in `[0.0, 1.0]`, where `0.01` = -40 dBFS)
/// of a canonical MSB-first interleaved DSD stream using a 64-byte (512-bit) window per channel.
#[must_use]
pub fn measure_dsd_baseband_peak(canonical_msb_bytes: &[u8], channels: u16) -> f64 {
    let ch = channels as usize;
    if ch == 0 || canonical_msb_bytes.len() < ch {
        return 0.0;
    }
    let byte_frames = canonical_msb_bytes.len() / ch;
    let win_frames = 64usize.min(byte_frames).max(1);
    let total_bits = (win_frames * 8) as f64;
    let mut max_abs_dc = 0.0_f64;

    for c in 0..ch {
        let mut ones_sum = 0u32;
        for f in 0..win_frames {
            ones_sum += canonical_msb_bytes[f * ch + c].count_ones();
        }
        let level = (f64::from(ones_sum) / total_bits) * 2.0 - 1.0;
        max_abs_dc = max_abs_dc.max(level.abs());

        let mut f = win_frames;
        while f < byte_frames {
            ones_sum -= canonical_msb_bytes[(f - win_frames) * ch + c].count_ones();
            ones_sum += canonical_msb_bytes[f * ch + c].count_ones();
            let lv = (f64::from(ones_sum) / total_bits) * 2.0 - 1.0;
            max_abs_dc = max_abs_dc.max(lv.abs());
            f += 1;
        }
    }
    max_abs_dc
}

/// Asserts that the baseband peak of `canonical_msb_bytes` does not exceed the -40 dBFS (`0.01` +
/// sigma-delta quantization ripple margin `0.006` = `0.016`) ceiling.
pub fn assert_dsd_hw_safe(canonical_msb_bytes: &[u8], channels: u16) {
    let peak = measure_dsd_baseband_peak(canonical_msb_bytes, channels);
    assert!(
        peak <= 0.016,
        "hearing safety violation: DSD baseband peak {peak:.5} exceeds safe ceiling 0.016 (~ -40 dBFS)"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sigma_delta_modulator_produces_hw_safe_dsd_stream() {
        let dsd = hw_safe_dsd_stream(0x5AFE_D5D0, 2_822_400, 4096, 2);
        assert_eq!(dsd.len(), 8192);
        let peak = measure_dsd_baseband_peak(&dsd, 2);
        assert!(peak > 0.002 && peak <= 0.012, "unexpected DSD peak: {peak}");
    }

    #[test]
    #[should_panic(expected = "hearing safety violation")]
    fn dsd_safety_guard_rejects_full_scale_ones() {
        let loud = vec![0xFFu8; 512];
        assert_dsd_hw_safe(&loud, 2);
    }
}
