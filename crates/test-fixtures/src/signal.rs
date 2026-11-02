// SPDX-License-Identifier: GPL-3.0-or-later

use crate::prng::{SplitMix64, compute_native_pcm_md5};
use md5::{Digest, Md5};
use std::f64::consts::TAU;

/// Generates full-scale deterministic PRNG samples (right-aligned signed `i32` for `bits` in `1..=32`).
/// For CI/in-memory hash tests only; NEVER send full-scale signals to physical hardware.
#[must_use]
pub fn prng_full_scale_signal(seed: u64, frames: usize, channels: u16, bits: u8) -> Vec<i32> {
    assert!(
        (1..=32).contains(&bits),
        "unsupported PCM bit depth: {bits}"
    );
    let total_samples = frames
        .checked_mul(channels as usize)
        .expect("sample count overflow");
    let shift = 32 - u32::from(bits);
    let mut prng = SplitMix64::new(seed);
    let mut out = Vec::with_capacity(total_samples);
    for _ in 0..total_samples {
        let raw = prng.next_u64() as i32;
        out.push(raw >> shift);
    }
    out
}

/// Generates deterministic `bits`-bit right-aligned PCM samples whose active dynamic range uses
/// exactly `effective_bits` MSBs (with the low `bits - effective_bits` bits zero-padded).
#[must_use]
pub fn prng_signal_with_effective_bits(
    seed: u64,
    frames: usize,
    channels: u16,
    bits: u8,
    effective_bits: u8,
) -> Vec<i32> {
    assert!(
        (1..=32).contains(&bits) && (1..=bits).contains(&effective_bits),
        "invalid bits={bits} / effective_bits={effective_bits}"
    );
    let pad_shift = bits - effective_bits;
    let mut out = prng_full_scale_signal(seed, frames, channels, effective_bits);
    for s in &mut out {
        *s <<= pad_shift;
    }
    if let Some(first) = out.first_mut() {
        *first |= 1i32 << pad_shift;
    }
    out
}

/// Computes the FLAC `STREAMINFO`-convention MD5 (signed, right-aligned, `ceil(bits/8)` LE bytes)
/// for any `bits` in `1..=32`, completely independent of `engine-core`.
#[must_use]
pub fn compute_pcm_md5(samples: &[i32], bits: u8) -> [u8; 16] {
    match bits {
        1..=8 => {
            let mut hasher = Md5::new();
            let mut chunk = [0u8; 4096];
            let mut pos = 0usize;
            for &s in samples {
                if pos == chunk.len() {
                    hasher.update(chunk);
                    pos = 0;
                }
                chunk[pos] = s as i8 as u8;
                pos += 1;
            }
            if pos > 0 {
                hasher.update(&chunk[..pos]);
            }
            hasher.finalize().into()
        }
        9..=16 => compute_native_pcm_md5(samples, 16),
        17..=24 => compute_native_pcm_md5(samples, 24),
        25..=32 => compute_native_pcm_md5(samples, 32),
        _ => panic!("unsupported PCM bit depth for MD5: {bits}"),
    }
}

/// Returns the maximum allowed hardware-safe peak amplitude (-40.0 dBFS, i.e. 1% of full scale)
/// for a right-aligned signed sample of `bits` (`1..=32`).
#[must_use]
pub const fn hw_safe_max_peak(bits: u8) -> i64 {
    assert!(bits >= 1 && bits <= 32, "unsupported PCM bit depth");
    let full_scale: i64 = (1i64 << (bits - 1)) - 1;
    full_scale / 100
}

/// Asserts that every sample in `samples` has an absolute peak amplitude <= -40.0 dBFS.
pub fn assert_hw_safe_peak(samples: &[i32], bits: u8) {
    let limit = hw_safe_max_peak(bits);
    let mut max_seen: i64 = 0;
    for &s in samples {
        let mag = i64::from(s).abs();
        if mag > max_seen {
            max_seen = mag;
        }
    }
    assert!(
        max_seen <= limit,
        "hearing safety violation: signal peak {max_seen} exceeds -40 dBFS limit {limit} for {bits}-bit PCM"
    );
}

/// Generates a hardware-safe test signal (-42 dBFS 997 Hz sine + low-bit TPDF dither).
/// Immediately asserts that peak amplitude is <= -40 dBFS before returning.
#[must_use]
pub fn hw_safe_signal(
    seed: u64,
    sample_rate: u32,
    frames: usize,
    channels: u16,
    bits: u8,
) -> Vec<i32> {
    assert!(sample_rate > 0, "sample_rate must be > 0");
    assert!(
        (1..=32).contains(&bits),
        "unsupported PCM bit depth: {bits}"
    );
    let total_samples = frames
        .checked_mul(channels as usize)
        .expect("sample count overflow");
    let full_scale = ((1i64 << (bits - 1)) - 1) as f64;
    let amp = full_scale * 0.007_943_282_347_242_814;
    let freq = 997.0_f64;
    let sr = f64::from(sample_rate);
    let mut prng = SplitMix64::new(seed);
    let mut out = Vec::with_capacity(total_samples);

    for frame in 0..frames {
        let phase = (frame as f64) * TAU * freq / sr;
        let base = phase.sin() * amp;
        for ch in 0..channels {
            let dither_a = ((prng.next_u64() & 0xFF) as f64 / 255.0) - 0.5;
            let dither_b = ((prng.next_u64() & 0xFF) as f64 / 255.0) - 0.5;
            let ch_sign = if ch % 2 == 0 { 1.0 } else { -1.0 };
            let val = (base * ch_sign + (dither_a + dither_b)).round() as i64;
            out.push(val as i32);
        }
    }

    assert_hw_safe_peak(&out, bits);
    out
}
