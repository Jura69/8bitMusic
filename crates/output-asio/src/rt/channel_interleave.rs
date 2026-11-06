// SPDX-License-Identifier: GPL-3.0-or-later

use crate::rt::right_aligned_int32_packing::{
    deinterleave_right_aligned_i32_stereo, is_right_aligned_32bit_valid_bits,
    reinterleave_right_aligned_i32_stereo,
};
use std::ptr;

/// # Safety
/// - `ch0_dst` and `ch1_dst` must each be valid writable pointers for `frames * container_bytes` bytes.
#[inline]
pub unsafe fn deinterleave_stereo_to_asio_buffers(
    interleaved_src: &[u8],
    ch0_dst: *mut u8,
    ch1_dst: *mut u8,
    frames: usize,
    container_bytes: u8,
) {
    let cb = container_bytes as usize;
    let frame_stride = cb * 2;
    debug_assert!(interleaved_src.len() >= frames * frame_stride);
    let src_ptr = interleaved_src.as_ptr();
    if matches!(cb, 1..=4) {
        for i in 0..frames {
            let (s, d) = (i * frame_stride, i * cb);
            // SAFETY: `s + 2 * cb <= interleaved_src.len()` and `d + cb <= frames * cb` in both channel buffers.
            unsafe {
                ptr::copy_nonoverlapping(src_ptr.add(s), ch0_dst.add(d), cb);
                ptr::copy_nonoverlapping(src_ptr.add(s + cb), ch1_dst.add(d), cb);
            }
        }
    }
}

/// # Safety
/// - `ch0_src` and `ch1_src` must each be valid readable pointers for `frames * container_bytes` bytes.
#[inline]
pub unsafe fn reinterleave_asio_buffers_to_scratch(
    ch0_src: *const u8,
    ch1_src: *const u8,
    interleaved_dst: &mut [u8],
    frames: usize,
    container_bytes: u8,
) {
    let cb = container_bytes as usize;
    let frame_stride = cb * 2;
    debug_assert!(interleaved_dst.len() >= frames * frame_stride);
    let dst_ptr = interleaved_dst.as_mut_ptr();
    for i in 0..frames {
        let (s, d) = (i * cb, i * frame_stride);
        // SAFETY: `s + cb` is within each channel buffer and `d + 2 * cb <= interleaved_dst.len()`.
        unsafe {
            ptr::copy_nonoverlapping(ch0_src.add(s), dst_ptr.add(d), cb);
            ptr::copy_nonoverlapping(ch1_src.add(s), dst_ptr.add(d + cb), cb);
        }
    }
}

#[inline]
pub(crate) unsafe fn transfer_period_with_asio_buffers(
    interleaved_src: &[u8],
    ch0: *mut u8,
    ch1: *mut u8,
    verify_dst: &mut [u8],
    frames: usize,
    container_bytes: u8,
    pcm_valid_bits: Option<u8>,
) {
    if container_bytes == 4 && pcm_valid_bits.is_some_and(is_right_aligned_32bit_valid_bits) {
        let vb = pcm_valid_bits.unwrap_or(32);
        // SAFETY: `ch0` and `ch1` are valid for `frames * 4` bytes.
        unsafe {
            deinterleave_right_aligned_i32_stereo(interleaved_src, ch0, ch1, frames, vb);
            reinterleave_right_aligned_i32_stereo(ch0, ch1, verify_dst, frames, vb);
        }
    } else {
        // SAFETY: `ch0` and `ch1` are valid for `frames * container_bytes` bytes.
        unsafe {
            deinterleave_stereo_to_asio_buffers(interleaved_src, ch0, ch1, frames, container_bytes);
            reinterleave_asio_buffers_to_scratch(ch0, ch1, verify_dst, frames, container_bytes);
        }
    }
}
