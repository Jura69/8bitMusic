// SPDX-License-Identifier: GPL-3.0-or-later

//! Zero-allocation stereo de/re-interleaving between the ring's interleaved frames and the
//! ASIO per-channel double buffers, called once per `bufferSwitch`.

use std::ptr;

/// De-interleaves stereo frames from `interleaved_src` into non-interleaved `ch0_dst` (L)
/// and `ch1_dst` (R) ASIO double-buffer halves without heap allocation.
///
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

/// Re-interleaves stereo frames directly from the populated ASIO driver buffers `ch0_src` (L)
/// and `ch1_src` (R) into `interleaved_dst` so `HashTap` hashes the exact bytes inside the ASIO buffers.
///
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
