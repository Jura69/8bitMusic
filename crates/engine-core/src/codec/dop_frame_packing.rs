// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented,
        clippy::indexing_slicing,
        clippy::disallowed_methods,
        clippy::disallowed_types,
        clippy::disallowed_macros,
        clippy::float_arithmetic
    )
)]

//! Per-frame DoP (DSD over PCM, Open Standard v1.1) packing called from the RT path every
//! period (`rt_silence`, `hash_tap`). Same real-time rules as `rt/`: no indexing, allocation,
//! locks or panics. Out-of-range input (never produced by the callers) leaves bytes untouched
//! and is reported through the hash tap's marker/padding violation counters.

use crate::codec::dop_packing::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE};

/// Returns the alternating DoP marker for the next DoP frame (`0x05 <-> 0xFA`).
#[inline]
#[must_use]
pub const fn next_dop_marker(current: u8) -> u8 {
    if current == DOP_MARKER_EVEN {
        DOP_MARKER_ODD
    } else {
        DOP_MARKER_EVEN
    }
}

/// Packs two consecutive MSB-first DSD bytes (`b_older` at `t0`, `b_newer` at `t1`)
/// and a DoP `marker` (`0x05` or `0xFA`) into a little-endian PCM container (`3B/24` or `4B/32`).
///
/// Per DoP Open Standard v1.1:
/// - Bits `23..16` (MSB of 24-bit word): `marker` (`0x05` or `0xFA`)
/// - Bits `15..8`  (middle byte): `b_older` (`t0`, older DSD byte)
/// - Bits `7..0`   (LSB of 24-bit word): `b_newer` (`t1`, newer DSD byte)
/// - In `4B/32`, the lowest byte (`dst[0]`) is zero-padded (`0x00`).
#[inline]
pub fn pack_dop_sample(b_older: u8, b_newer: u8, marker: u8, container_bytes: u8, dst: &mut [u8]) {
    match (container_bytes, dst) {
        (4, [pad, newer, older, mark, ..]) => {
            (*pad, *newer, *older, *mark) = (0x00, b_newer, b_older, marker);
        }
        (3, [newer, older, mark, ..]) => (*newer, *older, *mark) = (b_newer, b_older, marker),
        _ => {}
    }
}

/// Unpacks a single little-endian DoP sample (`3B/24` or `4B/32`) and returns
/// `(b_older, b_newer, padding_violation, marker_violation)`. A container size other than
/// 3/4 bytes, or a short sample, counts as both violations.
#[inline]
#[must_use]
pub fn unpack_dop_sample(
    src: &[u8],
    container_bytes: u8,
    expected_marker: u8,
) -> (u8, u8, u64, u64) {
    match (container_bytes, src) {
        (4, [pad, newer, older, marker, ..]) => {
            let (pad_v, mark_v) = (u64::from(*pad != 0), u64::from(*marker != expected_marker));
            (*older, *newer, pad_v, mark_v)
        }
        (3, [newer, older, marker, ..]) => {
            (*older, *newer, 0, u64::from(*marker != expected_marker))
        }
        _ => (DSD_SILENCE_BYTE, DSD_SILENCE_BYTE, 1, 1),
    }
}

/// Marker after `frames` frames when there are no sample bytes to write.
const fn advance_marker(marker: u8, frames: usize) -> u8 {
    if frames.is_multiple_of(2) {
        marker
    } else {
        next_dop_marker(marker)
    }
}

/// Packs `frames` of DoP silence (`0x69` DSD payload bytes) with continuous alternating
/// `0x05`/`0xFA` markers into `dst`, returning the next frame's marker.
#[inline]
pub fn pack_dop_silence_frames(
    channels: usize,
    container_bytes: u8,
    frames: usize,
    mut marker: u8,
    dst: &mut [u8],
) -> u8 {
    let cb = container_bytes as usize;
    let stride = cb * channels;
    if stride == 0 {
        return advance_marker(marker, frames);
    }
    for frame in dst.chunks_exact_mut(stride).take(frames) {
        for sample in frame.chunks_exact_mut(cb) {
            pack_dop_sample(
                DSD_SILENCE_BYTE,
                DSD_SILENCE_BYTE,
                marker,
                container_bytes,
                sample,
            );
        }
        marker = next_dop_marker(marker);
    }
    marker
}

/// Reads `frames` of DoP payload from SPSC ring buffer slices `(s1, s2)` (where each frame
/// stores `[b_older, b_newer]` per channel) and packs them into `dst` with alternating markers.
#[inline]
pub fn pack_dop_ring_slices(
    s1: &[u8],
    s2: &[u8],
    channels: usize,
    container_bytes: u8,
    frames: usize,
    mut marker: u8,
    dst: &mut [u8],
) -> u8 {
    let cb = container_bytes as usize;
    let stride = cb * channels;
    if stride == 0 {
        return advance_marker(marker, frames);
    }
    let mut payload = s1.iter().chain(s2).copied();
    for frame in dst.chunks_exact_mut(stride).take(frames) {
        for sample in frame.chunks_exact_mut(cb) {
            let (Some(b_older), Some(b_newer)) = (payload.next(), payload.next()) else {
                return marker;
            };
            pack_dop_sample(b_older, b_newer, marker, container_bytes, sample);
        }
        marker = next_dop_marker(marker);
    }
    marker
}
