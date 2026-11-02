// SPDX-License-Identifier: GPL-3.0-or-later

use crate::prng::SplitMix64;
use std::f64::consts::TAU;

/// Generates full-scale deterministic PRNG samples (right-aligned signed `i32`).
/// For CI/in-memory hash tests only; NEVER send full-scale signals to physical hardware.
#[must_use]
pub fn prng_full_scale_signal(seed: u64, frames: usize, channels: u16, bits: u8) -> Vec<i32> {
    let total_samples = frames
        .checked_mul(channels as usize)
        .expect("sample count overflow");
    let mut prng = SplitMix64::new(seed);
    let mut out = Vec::with_capacity(total_samples);
    for _ in 0..total_samples {
        out.push(prng.next_pcm_sample(bits));
    }
    out
}

/// Returns the maximum allowed hardware-safe peak amplitude (-40.0 dBFS, i.e. 1% of full scale)
/// for a right-aligned signed sample of `bits` (16, 24, or 32).
#[must_use]
pub const fn hw_safe_max_peak(bits: u8) -> i64 {
    let full_scale: i64 = match bits {
        16 => 32_767,
        24 => 8_388_607,
        32 => 2_147_483_647,
        _ => panic!("unsupported PCM bit depth"),
    };
    // -40 dBFS = 10^(-40/20) = 0.01
    full_scale / 100
}

/// Asserts that every sample in `samples` has an absolute peak amplitude <= -40.0 dBFS.
pub fn assert_hw_safe_peak(samples: &[i32], bits: u8) {
    let limit = hw_safe_max_peak(bits);
    let mut max_seen: i64 = 0;
    for &s in samples {
        let mag = (s as i64).abs();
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
///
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
    let total_samples = frames
        .checked_mul(channels as usize)
        .expect("sample count overflow");
    let full_scale: f64 = match bits {
        16 => 32_767.0,
        24 => 8_388_607.0,
        32 => 2_147_483_647.0,
        _ => panic!("unsupported PCM bit depth: {bits}"),
    };
    // -42.0 dBFS (~0.00794328) leaves ~2 dB headroom below the -40 dBFS hard ceiling.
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
