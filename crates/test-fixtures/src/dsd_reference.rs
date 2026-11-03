// SPDX-License-Identifier: GPL-3.0-or-later

//! Independent PRNG-based DSD stream generator and DoP v1.1 reference packer for hash verification.

use crate::prng::SplitMix64;
use md5::{Digest, Md5};

/// Generates a deterministic canonical MSB-first byte-interleaved DSD stream (`[L0, R0, L1, R1, ...]`)
/// directly from `SplitMix64(seed)`, completely independent of `engine-core`'s DSF/DFF parsers.
#[must_use]
pub fn prng_dsd_stream(seed: u64, byte_frames: usize, channels: u16) -> Vec<u8> {
    assert!(
        (1..=8).contains(&channels),
        "invalid channel count: {channels}"
    );
    let total_bytes = byte_frames
        .checked_mul(channels as usize)
        .expect("DSD byte count overflow");
    let mut prng = SplitMix64::new(seed);
    let mut out = Vec::with_capacity(total_bytes);
    let mut i = 0usize;
    while i + 8 <= total_bytes {
        out.extend_from_slice(&prng.next_u64().to_le_bytes());
        i += 8;
    }
    if i < total_bytes {
        let tail = prng.next_u64().to_le_bytes();
        out.extend_from_slice(&tail[..total_bytes - i]);
    }
    out
}

/// Computes the expected `md5_native` digest directly over a canonical MSB-first DSD byte stream.
#[must_use]
pub fn compute_dsd_md5(canonical_msb_bytes: &[u8]) -> [u8; 16] {
    Md5::digest(canonical_msb_bytes).into()
}

/// Independent reference packer that wraps a canonical MSB-first interleaved DSD byte stream
/// (`[L0, R0, L1, R1, ...]`) into a raw DoP (`3B/24` or `4B/32` little-endian) device byte stream.
#[must_use]
pub fn reference_pack_dop_stream(
    canonical_msb_bytes: &[u8],
    channels: u16,
    container_bytes: u8,
) -> Vec<u8> {
    let ch = channels as usize;
    let cb = container_bytes as usize;
    assert!(
        ch >= 1 && (cb == 3 || cb == 4),
        "invalid DoP ch={ch} cb={cb}"
    );
    assert!(
        canonical_msb_bytes.len().is_multiple_of(ch),
        "unaligned canonical DSD stream length"
    );
    let byte_frames = canonical_msb_bytes.len() / ch;
    let dop_frames = byte_frames.div_ceil(2);
    let mut out = Vec::with_capacity(dop_frames * ch * cb);
    let mut marker: u8 = 0x05;

    for df in 0..dop_frames {
        let f_older = df * 2;
        let f_newer = f_older + 1;
        for c in 0..ch {
            let b_older = canonical_msb_bytes[f_older * ch + c];
            let b_newer = if f_newer < byte_frames {
                canonical_msb_bytes[f_newer * ch + c]
            } else {
                0x69
            };
            if cb == 4 {
                out.extend_from_slice(&[0x00, b_newer, b_older, marker]);
            } else {
                out.extend_from_slice(&[b_newer, b_older, marker]);
            }
        }
        marker = if marker == 0x05 { 0xFA } else { 0x05 };
    }
    out
}

/// Computes the expected `md5_device_raw` digest for a DoP (`3B/24` or `4B/32`) stream.
#[must_use]
pub fn compute_reference_dop_md5(
    canonical_msb_bytes: &[u8],
    channels: u16,
    container_bytes: u8,
) -> [u8; 16] {
    let raw = reference_pack_dop_stream(canonical_msb_bytes, channels, container_bytes);
    Md5::digest(&raw).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reference_dop_pack_matches_spec_byte_order() {
        let dsd = [0x11u8, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88];
        let dop3 = reference_pack_dop_stream(&dsd, 2, 3);
        assert_eq!(
            dop3,
            vec![
                0x33, 0x11, 0x05, 0x44, 0x22, 0x05, // frame 0 (marker 0x05)
                0x77, 0x55, 0xFA, 0x88, 0x66, 0xFA, // frame 1 (marker 0xFA)
            ]
        );
        let dop4 = reference_pack_dop_stream(&dsd, 2, 4);
        assert_eq!(
            dop4,
            vec![
                0x00, 0x33, 0x11, 0x05, 0x00, 0x44, 0x22, 0x05, // frame 0
                0x00, 0x77, 0x55, 0xFA, 0x00, 0x88, 0x66, 0xFA, // frame 1
            ]
        );
    }
}
