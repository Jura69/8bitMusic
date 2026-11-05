// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time integer packing and unpacking for right-aligned 32-bit ASIO sample types
//! (`ASIOSTInt32LSB16` = 24, `ASIOSTInt32LSB18` = 25, `ASIOSTInt32LSB20` = 26,
//! `ASIOSTInt32LSB24` = 27). Pure integer bit shifts; zero allocation, locks, panics or indexing.

use core::ptr;

/// Returns `true` when `valid_bits` corresponds to a right-aligned 32-bit ASIO container
/// (`ASIOSTInt32LSB16/18/20/24`).
#[inline]
#[must_use]
pub const fn is_right_aligned_32bit_valid_bits(valid_bits: u8) -> bool {
    matches!(valid_bits, 16 | 18 | 20 | 24)
}

/// Arithmetic right-shifts a left-aligned `i32` sample from the ring buffer into a
/// right-aligned 32-bit container with `valid_bits` active LSB bits and sign-extended MSBs.
#[inline]
#[must_use]
pub const fn pack_right_aligned_i32(sample_left: i32, valid_bits: u8) -> i32 {
    let shift = 32u8.saturating_sub(valid_bits);
    if shift == 0 || shift >= 32 {
        sample_left
    } else {
        sample_left >> shift
    }
}

/// Restores a right-aligned `i32` word read back from the ASIO channel buffer into a
/// left-aligned `i32` for `HashTap`. Sets LSB to `1` if the sign-extended upper bits were
/// corrupted in the buffer so `HashTap` records a padding violation.
#[inline]
#[must_use]
pub const fn unpack_right_aligned_i32_to_left(sample_right: i32, valid_bits: u8) -> i32 {
    let shift = 32u8.saturating_sub(valid_bits);
    if shift == 0 || shift >= 32 {
        sample_right
    } else {
        let left = sample_right.wrapping_shl(shift as u32);
        if (left >> shift) == sample_right {
            left
        } else {
            left | 1
        }
    }
}

/// De-interleaves stereo left-aligned 32-bit ring frames into right-aligned `ch0_dst` (L) and
/// `ch1_dst` (R) ASIO buffers for `ASIOSTInt32LSB16/18/20/24`.
///
/// # Safety
/// `ch0_dst` and `ch1_dst` must each be valid writable pointers for `frames * 4` bytes.
#[inline]
pub unsafe fn deinterleave_right_aligned_i32_stereo(
    interleaved_src: &[u8],
    ch0_dst: *mut u8,
    ch1_dst: *mut u8,
    frames: usize,
    valid_bits: u8,
) {
    for (i, &[l0, l1, l2, l3, r0, r1, r2, r3]) in interleaved_src
        .as_chunks::<8>()
        .0
        .iter()
        .take(frames)
        .enumerate()
    {
        let l_left = i32::from_le_bytes([l0, l1, l2, l3]);
        let r_left = i32::from_le_bytes([r0, r1, r2, r3]);
        let l_out = pack_right_aligned_i32(l_left, valid_bits).to_le_bytes();
        let r_out = pack_right_aligned_i32(r_left, valid_bits).to_le_bytes();
        let d = i.saturating_mul(4);
        // SAFETY: `d + 4 <= frames * 4` within both channel buffers.
        unsafe {
            ptr::copy_nonoverlapping(l_out.as_ptr(), ch0_dst.add(d), 4);
            ptr::copy_nonoverlapping(r_out.as_ptr(), ch1_dst.add(d), 4);
        }
    }
}

/// Re-interleaves right-aligned 32-bit words from `ch0_src` (L) and `ch1_src` (R) back into
/// left-aligned `i32` frames in `interleaved_dst` so `HashTap` verifies native MD5 and sign bits.
///
/// # Safety
/// `ch0_src` and `ch1_src` must each be valid readable pointers for `frames * 4` bytes.
#[inline]
pub unsafe fn reinterleave_right_aligned_i32_stereo(
    ch0_src: *const u8,
    ch1_src: *const u8,
    interleaved_dst: &mut [u8],
    frames: usize,
    valid_bits: u8,
) {
    for (i, [d0, d1, d2, d3, d4, d5, d6, d7]) in interleaved_dst
        .as_chunks_mut::<8>()
        .0
        .iter_mut()
        .take(frames)
        .enumerate()
    {
        let s = i.saturating_mul(4);
        let (mut l_raw, mut r_raw) = ([0u8; 4], [0u8; 4]);
        // SAFETY: `s + 4 <= frames * 4` within both channel buffers.
        unsafe {
            ptr::copy_nonoverlapping(ch0_src.add(s), l_raw.as_mut_ptr(), 4);
            ptr::copy_nonoverlapping(ch1_src.add(s), r_raw.as_mut_ptr(), 4);
        }
        let l_left = unpack_right_aligned_i32_to_left(i32::from_le_bytes(l_raw), valid_bits);
        let r_left = unpack_right_aligned_i32_to_left(i32::from_le_bytes(r_raw), valid_bits);
        let [l0, l1, l2, l3] = l_left.to_le_bytes();
        let [r0, r1, r2, r3] = r_left.to_le_bytes();
        (*d0, *d1, *d2, *d3) = (l0, l1, l2, l3);
        (*d4, *d5, *d6, *d7) = (r0, r1, r2, r3);
    }
}
