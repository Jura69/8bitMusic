// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::output::OutputError;
use crate::decode::dsd::dsd_decoder::{DsdDataLayout, DsdSourceInfo};
use std::fmt;
use std::io::{Cursor, Read, Seek, SeekFrom};

pub const DSF_BLOCK_SIZE: usize = 4096;
pub const VALID_DSD_RATES: [u32; 5] = [2_822_400, 5_644_800, 11_289_600, 22_579_200, 45_158_400];

#[must_use]
pub fn is_valid_dsd_rate(rate: u32) -> bool {
    VALID_DSD_RATES.contains(&rate)
}

/// Typed error produced by defensive DSF / DFF container parsing and DSD decoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DsdError {
    InvalidMagic,
    TruncatedChunk {
        chunk_id: [u8; 4],
        declared: u64,
        available: u64,
    },
    UnsupportedDst,
    UnsupportedFormat(String),
    InvalidBlockSize(u32),
    InvalidBitsPerSample(u32),
    InvalidSampleRate(u32),
    InvalidChannelCount(u16),
    ArithmeticOverflow,
    Io(String),
}

impl DsdError {
    #[must_use]
    pub const fn truncated(chunk_id: [u8; 4], declared: u64, available: u64) -> Self {
        Self::TruncatedChunk {
            chunk_id,
            declared,
            available,
        }
    }
}

impl fmt::Display for DsdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMagic => write!(f, "invalid DSD container magic"),
            Self::TruncatedChunk {
                chunk_id,
                declared,
                available,
            } => write!(
                f,
                "truncated chunk '{}': {declared} > {available}",
                String::from_utf8_lossy(chunk_id)
            ),
            Self::UnsupportedDst => write!(f, "DST-compressed DFF is unsupported"),
            Self::UnsupportedFormat(s) => write!(f, "unsupported DSD format: {s}"),
            Self::InvalidBlockSize(b) => write!(f, "invalid DSF block size: {b}"),
            Self::InvalidBitsPerSample(b) => write!(f, "invalid DSF bits_per_sample: {b}"),
            Self::InvalidSampleRate(r) => write!(f, "invalid DSD sample rate: {r}"),
            Self::InvalidChannelCount(c) => write!(f, "invalid DSD channel count: {c}"),
            Self::ArithmeticOverflow => write!(f, "arithmetic overflow in DSD header"),
            Self::Io(s) => write!(f, "DSD I/O error: {s}"),
        }
    }
}

impl std::error::Error for DsdError {}
impl From<DsdError> for OutputError {
    fn from(e: DsdError) -> Self {
        Self::DecodeError(e.to_string())
    }
}

fn u32_le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}
fn u64_le(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}

/// Parses and validates a Sony DSF v1.01 header (`'DSD '`, `'fmt '`, `'data'`) from `reader`.
pub fn parse_dsf_header<R: Read + Seek>(reader: &mut R) -> Result<DsdSourceInfo, DsdError> {
    let io_err = |e: std::io::Error| DsdError::Io(e.to_string());
    let file_len = reader.seek(SeekFrom::End(0)).map_err(io_err)?;
    reader.seek(SeekFrom::Start(0)).map_err(io_err)?;
    if file_len < 92 {
        return Err(DsdError::truncated(*b"DSD ", 92, file_len));
    }
    let mut h = [0u8; 92];
    reader.read_exact(&mut h).map_err(io_err)?;
    if &h[0..4] != b"DSD " {
        return Err(DsdError::InvalidMagic);
    }
    let (dsd_sz, total_sz, meta_ptr) = (u64_le(&h, 4), u64_le(&h, 12), u64_le(&h, 20));
    if dsd_sz != 28 || total_sz < 92 {
        return Err(DsdError::UnsupportedFormat("invalid DSF chunk size".into()));
    }
    if total_sz > file_len {
        return Err(DsdError::truncated(*b"DSD ", total_sz, file_len));
    }
    if meta_ptr > file_len {
        return Err(DsdError::truncated(*b"ID3 ", meta_ptr, file_len));
    }
    if &h[28..32] != b"fmt " || u64_le(&h, 32) != 52 || u32_le(&h, 40) != 1 || u32_le(&h, 44) != 0 {
        return Err(DsdError::UnsupportedFormat("invalid DSF fmt chunk".into()));
    }
    let (ch, rate, bps) = (u32_le(&h, 52), u32_le(&h, 56), u32_le(&h, 60));
    if !(1..=8).contains(&ch) {
        return Err(DsdError::InvalidChannelCount(ch as u16));
    }
    if !is_valid_dsd_rate(rate) {
        return Err(DsdError::InvalidSampleRate(rate));
    }
    if bps != 1 && bps != 8 {
        return Err(DsdError::InvalidBitsPerSample(bps));
    }
    let (sample_count, blk_sz) = (u64_le(&h, 64), u32_le(&h, 72));
    let byte_frames = sample_count / 8;
    if byte_frames == 0 {
        return Err(DsdError::UnsupportedFormat("zero DSD samples".into()));
    }
    if blk_sz != DSF_BLOCK_SIZE as u32 {
        return Err(DsdError::InvalidBlockSize(blk_sz));
    }
    if &h[80..84] != b"data" {
        return Err(DsdError::UnsupportedFormat("missing DSF data chunk".into()));
    }
    let data_ck_sz = u64_le(&h, 84);
    let data_end = 80u64
        .checked_add(data_ck_sz)
        .ok_or(DsdError::ArithmeticOverflow)?;
    let data_len = data_ck_sz
        .checked_sub(12)
        .ok_or(DsdError::ArithmeticOverflow)?;
    let groups = byte_frames.div_ceil(DSF_BLOCK_SIZE as u64);
    let req_b = groups
        .checked_mul(ch as u64)
        .and_then(|v| v.checked_mul(DSF_BLOCK_SIZE as u64))
        .ok_or(DsdError::ArithmeticOverflow)?;
    if data_end > file_len || data_len < req_b {
        let decl = data_ck_sz.max(req_b + 12);
        return Err(DsdError::truncated(*b"data", decl, file_len - 80));
    }
    Ok(DsdSourceInfo {
        dsd_rate_hz: rate,
        channels: ch as u16,
        sample_count,
        byte_frames,
        data_offset: 92,
        data_byte_len: req_b,
        data_layout: DsdDataLayout::DsfBlockPlanar {
            block_size_per_channel: blk_sz,
            lsb_first: bps == 1,
        },
        metadata_pointer: (meta_ptr > 0).then_some(meta_ptr),
        id3_offset_len: None,
        diin_title: None,
        diin_artist: None,
    })
}

/// De-interleaves `[s..e]` from one DSF block group into MSB-first byte-frames.
pub fn decode_dsf_block_range(
    grp: &[u8],
    ch: usize,
    lsb: bool,
    s: usize,
    e: usize,
    out: &mut Vec<u8>,
) {
    for i in s..e.min(DSF_BLOCK_SIZE) {
        for c in 0..ch {
            let b = grp[c * DSF_BLOCK_SIZE + i];
            out.push(if lsb { b.reverse_bits() } else { b });
        }
    }
}

/// Parses an in-memory DSF byte slice and returns `(DsdSourceInfo, canonical_msb_byte_frames)`.
pub fn parse_dsf_bytes(bytes: &[u8]) -> Result<(DsdSourceInfo, Vec<u8>), DsdError> {
    let info = parse_dsf_header(&mut Cursor::new(bytes))?;
    let (ch, mut rem) = (info.channels as usize, info.byte_frames as usize);
    let DsdDataLayout::DsfBlockPlanar { lsb_first: lsb, .. } = info.data_layout else {
        unreachable!()
    };
    let mut out = Vec::with_capacity(rem * ch);
    let slice = &bytes[info.data_offset as usize..(info.data_offset + info.data_byte_len) as usize];
    for grp in slice.chunks_exact(ch * DSF_BLOCK_SIZE) {
        let valid = rem.min(DSF_BLOCK_SIZE);
        decode_dsf_block_range(grp, ch, lsb, 0, valid, &mut out);
        rem -= valid;
    }
    Ok((info, out))
}
