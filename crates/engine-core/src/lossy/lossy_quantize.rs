// SPDX-License-Identifier: GPL-3.0-or-later

//! Quantization of float (`f32`/`f64`) decoder output to left-aligned `i32` PCM, used only for
//! `SourceKind::Float` and `SourceKind::Lossy` sources.

use crate::codec::sample_packing::{impl_pack_planar, pack_left_aligned_i32};

/// Quantizes a normalized `f32` sample (`[-1.0, 1.0]`) to a left-aligned `i32` (clamp, no dither).
/// Used exclusively for `SourceKind::Float` and `SourceKind::Lossy`.
#[inline]
#[must_use]
pub fn quantize_f32_to_left_aligned_i32(sample: f32, container_bytes: u8) -> i32 {
    if !sample.is_finite() {
        return 0;
    }
    let clamped = f64::from(sample.clamp(-1.0, 1.0));
    match container_bytes {
        3 => {
            let s24 = (clamped * 8_388_608.0)
                .round()
                .clamp(-8_388_608.0, 8_388_607.0) as i32;
            s24 << 8
        }
        _ => (clamped * 2_147_483_648.0)
            .round()
            .clamp(-2_147_483_648.0, 2_147_483_647.0) as i64 as i32,
    }
}

impl_pack_planar!(pack_planar_f32, f32, quantize_f32_to_left_aligned_i32);

/// Packs `f64` planes by narrowing each sample to `f32` and quantizing it (Symphonia `F64`).
pub fn pack_planar_f64_via_f32(
    pl: &[&[f64]],
    off: usize,
    frames: usize,
    cb: u8,
    dst: &mut [u8],
) -> usize {
    let (cbu, mut pos) = (cb as usize, 0usize);
    for f in off..off + frames {
        for p in pl {
            let q = quantize_f32_to_left_aligned_i32(p[f] as f32, cb);
            pack_left_aligned_i32(q, cb, &mut dst[pos..pos + cbu]);
            pos += cbu;
        }
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantize_clamps_out_of_range_float_to_full_scale() {
        let mut b4 = [0u8; 4];
        pack_left_aligned_i32(quantize_f32_to_left_aligned_i32(-1.5, 4), 4, &mut b4);
        assert_eq!(b4, i32::MIN.to_le_bytes());
    }
}
