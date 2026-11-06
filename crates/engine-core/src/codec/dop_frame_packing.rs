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

use crate::codec::dop_packing::{DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE};

#[inline]
#[must_use]
pub const fn next_dop_marker(current: u8) -> u8 {
    if current == DOP_MARKER_EVEN {
        DOP_MARKER_ODD
    } else {
        DOP_MARKER_EVEN
    }
}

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

const fn advance_marker(marker: u8, frames: usize) -> u8 {
    if frames.is_multiple_of(2) {
        marker
    } else {
        next_dop_marker(marker)
    }
}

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
