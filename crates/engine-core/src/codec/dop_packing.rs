// SPDX-License-Identifier: GPL-3.0-or-later

//! Zero-allocation DoP (DSD over PCM, Open Standard v1.1) packing, unpacking,
//! and known DoP-capable hardware identification.

pub const DOP_MARKER_EVEN: u8 = 0x05;
pub const DOP_MARKER_ODD: u8 = 0xFA;
pub const DSD_SILENCE_BYTE: u8 = 0x69;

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
    if container_bytes == 4 {
        dst[..4].copy_from_slice(&[0x00, b_newer, b_older, marker]);
    } else if container_bytes == 3 {
        dst[..3].copy_from_slice(&[b_newer, b_older, marker]);
    }
}

/// Unpacks a single little-endian DoP sample (`3B/24` or `4B/32`) and returns
/// `(b_older, b_newer, padding_violation, marker_violation)`.
#[inline]
#[must_use]
pub fn unpack_dop_sample(
    src: &[u8],
    container_bytes: u8,
    expected_marker: u8,
) -> (u8, u8, u64, u64) {
    let cb = container_bytes as usize;
    let marker = src[cb - 1];
    let b_older = src[cb - 2];
    let b_newer = src[cb - 3];
    let pad_v = u64::from(cb == 4 && src[0] != 0);
    let mark_v = u64::from(marker != expected_marker);
    (b_older, b_newer, pad_v, mark_v)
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
    for f in 0..frames {
        let m = marker;
        for c in 0..channels {
            let oi = (f * channels + c) * cb;
            pack_dop_sample(
                DSD_SILENCE_BYTE,
                DSD_SILENCE_BYTE,
                m,
                container_bytes,
                &mut dst[oi..oi + cb],
            );
        }
        marker = next_dop_marker(m);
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
    for f in 0..frames {
        let m = marker;
        for c in 0..channels {
            let ri = (f * channels + c) * 2;
            let b_older = if ri < s1.len() {
                s1[ri]
            } else {
                s2[ri - s1.len()]
            };
            let b_newer = if ri + 1 < s1.len() {
                s1[ri + 1]
            } else {
                s2[ri + 1 - s1.len()]
            };
            let oi = (f * channels + c) * cb;
            pack_dop_sample(b_older, b_newer, m, container_bytes, &mut dst[oi..oi + cb]);
        }
        marker = next_dop_marker(m);
    }
    marker
}

/// Returns `true` if `device_id` matches a hardware device pre-verified for DoP playback
/// (specifically the target DAC SHANLING ONIX Alpha XI1 across WASAPI Exclusive and ASIO).
#[must_use]
pub fn is_known_dop_device(device_id: &str) -> bool {
    let lower = device_id.trim().to_ascii_lowercase();
    lower.contains("ffd12cd5-6c5d-4efb-934d-3d5030359e99")
        || lower.contains("vid_26b6&pid_60c0")
        || lower.contains("onix_xi1")
        || lower.contains("76a83a33-c1e5-4105-959f-793b5b5d16d1")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dop_pack_and_unpack_roundtrip_3b24_and_4b32() {
        let (mut b3, mut b4) = ([0u8; 3], [0u8; 4]);
        pack_dop_sample(0x12, 0x34, DOP_MARKER_EVEN, 3, &mut b3);
        assert_eq!(b3, [0x34, 0x12, 0x05]);
        assert_eq!(
            unpack_dop_sample(&b3, 3, DOP_MARKER_EVEN),
            (0x12, 0x34, 0, 0)
        );

        pack_dop_sample(0xAB, 0xCD, DOP_MARKER_ODD, 4, &mut b4);
        assert_eq!(b4, [0x00, 0xCD, 0xAB, 0xFA]);
        assert_eq!(
            unpack_dop_sample(&b4, 4, DOP_MARKER_ODD),
            (0xAB, 0xCD, 0, 0)
        );

        assert_eq!(
            unpack_dop_sample(&[0x01, 0xCD, 0xAB, 0x05], 4, DOP_MARKER_ODD),
            (0xAB, 0xCD, 1, 1)
        );
    }

    #[test]
    fn known_dop_device_recognizes_shanling_onix_xi1() {
        assert!(is_known_dop_device(
            "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}"
        ));
        assert!(is_known_dop_device("ONIX_XI1 ASIO"));
        assert!(is_known_dop_device("USB\\VID_26B6&PID_60C0"));
        assert!(!is_known_dop_device("Unknown Generic USB Audio"));
    }
}
