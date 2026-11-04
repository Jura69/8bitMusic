// SPDX-License-Identifier: GPL-3.0-or-later

/// Packs a single left-aligned `i32` PCM sample into `dst[..container_bytes]` in little-endian order.
#[inline]
pub fn pack_left_aligned_i32(sample: i32, container_bytes: u8, dst: &mut [u8]) {
    let le = sample.to_le_bytes();
    match container_bytes {
        2 => dst[..2].copy_from_slice(&le[2..4]),
        3 => dst[..3].copy_from_slice(&le[1..4]),
        4 => dst[..4].copy_from_slice(&le[0..4]),
        _ => {}
    }
}

/// Converts a signed 8-bit sample to a left-aligned `i32` (`low 24 bits == 0`).
#[inline]
#[must_use]
pub const fn align_i8_to_i32(sample: i8) -> i32 {
    (sample as i32) << 24
}

/// Converts a WAV unsigned 8-bit sample (`0..=255`, midpoint `128`) to a signed left-aligned `i32`.
#[inline]
#[must_use]
pub const fn align_u8_to_i32(sample: u8) -> i32 {
    (((sample as i16) - 128) as i32) << 24
}

/// Converts a right-aligned 16-bit signed sample to a left-aligned `i32` (`low 16 bits == 0`).
#[inline]
#[must_use]
pub const fn align_i16_to_i32(sample: i16) -> i32 {
    (sample as i32) << 16
}

/// Converts a right-aligned 24-bit signed sample (in an `i32`) to a left-aligned `i32` (`low 8 bits == 0`).
#[inline]
#[must_use]
pub const fn align_i24_to_i32(sample_right_24: i32) -> i32 {
    sample_right_24 << 8
}

/// Converts any right-aligned signed PCM sample (`bits` in `1..=32`) to a left-aligned `i32`.
#[inline]
#[must_use]
pub const fn align_pcm_to_i32(sample_right: i32, bits: u8) -> i32 {
    if bits == 0 || bits >= 32 {
        sample_right
    } else {
        sample_right << (32 - bits)
    }
}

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

macro_rules! impl_pack_planar {
    ($fn_name:ident, $ty:ty, $align:expr) => {
        pub fn $fn_name(
            planes: &[&[$ty]],
            frame_offset: usize,
            frames: usize,
            container_bytes: u8,
            dst: &mut [u8],
        ) -> usize {
            let cb = container_bytes as usize;
            let mut pos = 0usize;
            for f in frame_offset..frame_offset + frames {
                for plane in planes {
                    let aligned = ($align)(plane[f], container_bytes);
                    pack_left_aligned_i32(aligned, container_bytes, &mut dst[pos..pos + cb]);
                    pos += cb;
                }
            }
            pos
        }
    };
}

impl_pack_planar!(pack_planar_i8, i8, |s, _| align_i8_to_i32(s));
impl_pack_planar!(pack_planar_u8, u8, |s, _| align_u8_to_i32(s));
impl_pack_planar!(pack_planar_i16, i16, |s, _| align_i16_to_i32(s));
impl_pack_planar!(pack_planar_i32, i32, |s, _| s);
impl_pack_planar!(pack_planar_f32, f32, quantize_f32_to_left_aligned_i32);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_byte_vectors_all_containers_and_odd_bits() {
        let (mut b2, mut b3, mut b4) = ([0u8; 2], [0u8; 3], [0u8; 4]);
        // 8-bit signed (-1 and 0x5A) & WAV 8-bit unsigned (0 -> -128, 128 -> 0, 255 -> 127)
        pack_left_aligned_i32(align_i8_to_i32(-1), 2, &mut b2);
        pack_left_aligned_i32(align_i8_to_i32(-1), 4, &mut b4);
        assert_eq!((b2, b4), ([0x00, 0xFF], [0x00, 0x00, 0x00, 0xFF]));
        pack_left_aligned_i32(align_u8_to_i32(0), 2, &mut b2);
        pack_left_aligned_i32(align_u8_to_i32(255), 4, &mut b4);
        assert_eq!((b2, b4), ([0x00, 0x80], [0x00, 0x00, 0x00, 0x7F]));
        pack_left_aligned_i32(align_u8_to_i32(128), 2, &mut b2);
        assert_eq!(b2, [0x00, 0x00]);
        // 12-bit: 0x0ABC -> [C0 AB] (2B) and [00 00 C0 AB] (4B); -1 -> [F0 FF]
        pack_left_aligned_i32(align_pcm_to_i32(0x0ABC - 0x1000, 12), 2, &mut b2);
        pack_left_aligned_i32(align_pcm_to_i32(0x0ABC - 0x1000, 12), 4, &mut b4);
        assert_eq!((b2, b4), ([0xC0, 0xAB], [0x00, 0x00, 0xC0, 0xAB]));
        // 20-bit: 0x012345 -> [50 34 12] (3B) and [00 50 34 12] (4B); -1 -> [F0 FF FF]
        pack_left_aligned_i32(align_pcm_to_i32(0x01_2345, 20), 3, &mut b3);
        pack_left_aligned_i32(align_pcm_to_i32(0x01_2345, 20), 4, &mut b4);
        assert_eq!((b3, b4), ([0x50, 0x34, 0x12], [0x00, 0x50, 0x34, 0x12]));
        pack_left_aligned_i32(align_pcm_to_i32(-1, 20), 3, &mut b3);
        assert_eq!(b3, [0xF0, 0xFF, 0xFF]);
        // 16/24/32-bit + float
        pack_left_aligned_i32(align_i16_to_i32(-2), 2, &mut b2);
        pack_left_aligned_i32(align_i24_to_i32(0x0012_3456), 3, &mut b3);
        pack_left_aligned_i32(0x1234_5678, 4, &mut b4);
        assert_eq!(b2, [0xFE, 0xFF]);
        assert_eq!(b3, [0x56, 0x34, 0x12]);
        assert_eq!(b4, [0x78, 0x56, 0x34, 0x12]);
        pack_left_aligned_i32(quantize_f32_to_left_aligned_i32(-1.5, 4), 4, &mut b4);
        assert_eq!(b4, i32::MIN.to_le_bytes());
    }
}
