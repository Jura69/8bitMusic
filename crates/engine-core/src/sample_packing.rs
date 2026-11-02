// SPDX-License-Identifier: GPL-3.0-or-later

/// Packs a single left-aligned `i32` PCM sample into `dst[..container_bytes]` in little-endian order.
///
/// Precondition for bit-perfect zero padding in `4B/32`:
/// - 16-bit sample must be left-aligned (`(s16 as i32) << 16`, so low 16 bits are `0`).
/// - 24-bit sample must be left-aligned (`s24 << 8`, so low 8 bits are `0`).
/// - 32-bit sample occupies all 32 bits.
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

/// Interleaves and packs planar left-aligned `i32` buffers into `dst`.
/// Returns the number of bytes written.
pub fn pack_planar_i32(
    planes: &[&[i32]],
    frame_offset: usize,
    frames: usize,
    container_bytes: u8,
    dst: &mut [u8],
) -> usize {
    let cb = container_bytes as usize;
    let ch = planes.len();
    let mut pos = 0usize;
    for f in frame_offset..frame_offset + frames {
        for plane in planes.iter().take(ch) {
            pack_left_aligned_i32(plane[f], container_bytes, &mut dst[pos..pos + cb]);
            pos += cb;
        }
    }
    pos
}

/// Interleaves and packs planar `i16` buffers into `dst` using integer bit-shifts only.
pub fn pack_planar_i16(
    planes: &[&[i16]],
    frame_offset: usize,
    frames: usize,
    container_bytes: u8,
    dst: &mut [u8],
) -> usize {
    let cb = container_bytes as usize;
    let ch = planes.len();
    let mut pos = 0usize;
    for f in frame_offset..frame_offset + frames {
        for plane in planes.iter().take(ch) {
            let aligned = align_i16_to_i32(plane[f]);
            pack_left_aligned_i32(aligned, container_bytes, &mut dst[pos..pos + cb]);
            pos += cb;
        }
    }
    pos
}

/// Interleaves, quantizes, and packs planar `f32` buffers into `dst`.
pub fn pack_planar_f32(
    planes: &[&[f32]],
    frame_offset: usize,
    frames: usize,
    container_bytes: u8,
    dst: &mut [u8],
) -> usize {
    let cb = container_bytes as usize;
    let ch = planes.len();
    let mut pos = 0usize;
    for f in frame_offset..frame_offset + frames {
        for plane in planes.iter().take(ch) {
            let q = quantize_f32_to_left_aligned_i32(plane[f], container_bytes);
            pack_left_aligned_i32(q, container_bytes, &mut dst[pos..pos + cb]);
            pos += cb;
        }
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn golden_byte_vectors_all_containers() {
        // 24-bit 0x123456 -> [56 34 12] (3B) and [00 56 34 12] (4B)
        let s24 = align_i24_to_i32(0x0012_3456);
        let mut b3 = [0u8; 3];
        let mut b4 = [0u8; 4];
        pack_left_aligned_i32(s24, 3, &mut b3);
        pack_left_aligned_i32(s24, 4, &mut b4);
        assert_eq!(b3, [0x56, 0x34, 0x12]);
        assert_eq!(b4, [0x00, 0x56, 0x34, 0x12]);

        // 24-bit negative -1 (0xFFFFFF) -> [FF FF FF] (3B) and [00 FF FF FF] (4B)
        let s24_neg = align_i24_to_i32(-1);
        pack_left_aligned_i32(s24_neg, 3, &mut b3);
        pack_left_aligned_i32(s24_neg, 4, &mut b4);
        assert_eq!(b3, [0xFF, 0xFF, 0xFF]);
        assert_eq!(b4, [0x00, 0xFF, 0xFF, 0xFF]);

        // 16-bit -2 -> [FE FF] (2B) and [00 00 FE FF] (4B)
        let s16 = align_i16_to_i32(-2);
        let mut b2 = [0u8; 2];
        pack_left_aligned_i32(s16, 2, &mut b2);
        pack_left_aligned_i32(s16, 4, &mut b4);
        assert_eq!(b2, [0xFE, 0xFF]);
        assert_eq!(b4, [0x00, 0x00, 0xFE, 0xFF]);

        // 32-bit 0x12345678 -> [78 56 34 12] (4B)
        pack_left_aligned_i32(0x1234_5678, 4, &mut b4);
        assert_eq!(b4, [0x78, 0x56, 0x34, 0x12]);
    }

    #[test]
    fn float_quantization_clamps_and_packs_cleanly() {
        let mut b4 = [0u8; 4];
        pack_left_aligned_i32(quantize_f32_to_left_aligned_i32(-1.5, 4), 4, &mut b4);
        assert_eq!(b4, i32::MIN.to_le_bytes());

        pack_left_aligned_i32(quantize_f32_to_left_aligned_i32(1.5, 4), 4, &mut b4);
        assert_eq!(b4, i32::MAX.to_le_bytes());

        let mut b3 = [0u8; 3];
        pack_left_aligned_i32(quantize_f32_to_left_aligned_i32(0.0, 3), 3, &mut b3);
        assert_eq!(b3, [0, 0, 0]);
    }
}
