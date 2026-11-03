// SPDX-License-Identifier: GPL-3.0-or-later

//! Sony DSF v1.01 container writer for deterministic CI and hardware test fixtures.

use std::fs;
use std::io;
use std::path::Path;

pub const DSF_BLOCK_BYTES: usize = 4096;

/// Builds a complete Sony DSF v1.01 file in memory from canonical MSB-first interleaved DSD bytes.
///
/// When `lsb_first` is `true`, sets `bits_per_sample = 1` and bit-reverses every byte (`reverse_bits()`).
/// When `lsb_first` is `false`, sets `bits_per_sample = 8` and writes MSB-first bytes directly.
/// Pads the final 4096-byte block of each channel with `0x00` when `byte_frames % 4096 != 0`.
#[must_use]
pub fn build_dsf_bytes(
    dsd_rate_hz: u32,
    channels: u16,
    lsb_first: bool,
    canonical_msb_bytes: &[u8],
    id3_tag: Option<&[u8]>,
) -> Vec<u8> {
    let ch = channels as usize;
    assert!((1..=8).contains(&ch), "invalid DSF channels: {channels}");
    assert!(
        !canonical_msb_bytes.is_empty() && canonical_msb_bytes.len().is_multiple_of(ch),
        "canonical_msb_bytes must be a non-empty multiple of channels"
    );
    let byte_frames = canonical_msb_bytes.len() / ch;
    let sample_count = (byte_frames as u64) * 8;
    let groups = byte_frames.div_ceil(DSF_BLOCK_BYTES);
    let payload_bytes = groups * ch * DSF_BLOCK_BYTES;
    let data_chunk_size = 12 + payload_bytes as u64;
    let tag_bytes = id3_tag.map_or(0usize, <[u8]>::len);
    let meta_ptr = if tag_bytes > 0 {
        92 + payload_bytes as u64
    } else {
        0
    };
    let total_size = 92 + (payload_bytes as u64) + (tag_bytes as u64);
    let channel_type: u32 = match channels {
        1 => 1,
        2 => 2,
        6 => 7,
        _ => 2,
    };
    let bps: u32 = if lsb_first { 1 } else { 8 };

    let mut out = Vec::with_capacity(total_size as usize);
    // 'DSD ' chunk (28 bytes)
    out.extend_from_slice(b"DSD ");
    out.extend_from_slice(&28u64.to_le_bytes());
    out.extend_from_slice(&total_size.to_le_bytes());
    out.extend_from_slice(&meta_ptr.to_le_bytes());

    // 'fmt ' chunk (52 bytes)
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&52u64.to_le_bytes());
    out.extend_from_slice(&1u32.to_le_bytes()); // format_version = 1
    out.extend_from_slice(&0u32.to_le_bytes()); // format_id = 0 (DSD raw)
    out.extend_from_slice(&channel_type.to_le_bytes());
    out.extend_from_slice(&(channels as u32).to_le_bytes());
    out.extend_from_slice(&dsd_rate_hz.to_le_bytes());
    out.extend_from_slice(&bps.to_le_bytes());
    out.extend_from_slice(&sample_count.to_le_bytes());
    out.extend_from_slice(&(DSF_BLOCK_BYTES as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes()); // reserved

    // 'data' chunk header (12 bytes) + block-planar payload
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_chunk_size.to_le_bytes());

    for g in 0..groups {
        let base_frame = g * DSF_BLOCK_BYTES;
        let valid_frames = (byte_frames - base_frame).min(DSF_BLOCK_BYTES);
        for c in 0..ch {
            for i in 0..valid_frames {
                let b = canonical_msb_bytes[(base_frame + i) * ch + c];
                out.push(if lsb_first { b.reverse_bits() } else { b });
            }
            if valid_frames < DSF_BLOCK_BYTES {
                out.resize(out.len() + (DSF_BLOCK_BYTES - valid_frames), 0x00);
            }
        }
    }

    if let Some(tag) = id3_tag {
        out.extend_from_slice(tag);
    }
    out
}

/// Writes a Sony DSF v1.01 file to `path`.
pub fn write_dsf_file(
    path: &Path,
    dsd_rate_hz: u32,
    channels: u16,
    lsb_first: bool,
    canonical_msb_bytes: &[u8],
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let bytes = build_dsf_bytes(dsd_rate_hz, channels, lsb_first, canonical_msb_bytes, None);
    fs::write(path, bytes)
}
