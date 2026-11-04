// SPDX-License-Identifier: GPL-3.0-or-later

pub use crate::codec::dop_packing::{DSD_SILENCE_BYTE, is_known_dop_device};
use crate::contract::format::{DeviceFormat, Encoding, SourceFormat, SourceKind, ring_frame_bytes};
use crate::contract::{output::OutputError, output_shared::OutputShared};
pub use crate::decode::dsd::dff_parser::DsdDataLayout;
use crate::decode::dsd::dff_parser::parse_dff_header;
pub use crate::decode::dsd::dsf_parser::{
    DSF_BLOCK_SIZE, DsdError, VALID_DSD_RATES, is_valid_dsd_rate,
};
use crate::decode::dsd::dsf_parser::{decode_dsf_block_range, parse_dsf_header};
use crate::decode::pcm_decoder::DecodeOutcome;
use crate::rt::rt_silence::push_slice_to_ring;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

/// Validated metadata and layout information extracted from a DSF or DFF container.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DsdSourceInfo {
    pub dsd_rate_hz: u32,
    pub channels: u16,
    pub sample_count: u64,
    pub byte_frames: u64,
    pub data_offset: u64,
    pub data_byte_len: u64,
    pub data_layout: DsdDataLayout,
    pub metadata_pointer: Option<u64>,
    pub id3_offset_len: Option<(u64, u64)>,
    pub diin_title: Option<String>,
    pub diin_artist: Option<String>,
}

impl DsdSourceInfo {
    #[must_use]
    pub const fn source_format(&self) -> SourceFormat {
        let r = self.dsd_rate_hz;
        SourceFormat {
            rate: r,
            channels: self.channels,
            kind: SourceKind::Dsd { dsd_rate_hz: r },
        }
    }
}

/// Streaming reader that normalizes DSF/DFF audio into MSB-first byte-frames (`[L0, R0, ...]`).
pub struct DsdDecoder {
    reader: BufReader<File>,
    info: DsdSourceInfo,
    cursor_byte_frame: u64,
    raw_buf: Vec<u8>,
    frame_buf: Vec<u8>,
    frame_pos: usize,
    ring_scratch: Vec<u8>,
}

fn io_e(e: std::io::Error) -> DsdError {
    DsdError::Io(e.to_string())
}

impl DsdDecoder {
    pub fn open(path: &Path) -> Result<Self, DsdError> {
        let mut reader = BufReader::new(File::open(path).map_err(io_e)?);
        let mut magic = [0u8; 4];
        reader.read_exact(&mut magic).map_err(io_e)?;
        reader.seek(SeekFrom::Start(0)).map_err(io_e)?;
        let info = match &magic {
            b"DSD " => parse_dsf_header(&mut reader)?,
            b"FRM8" => parse_dff_header(&mut reader)?,
            _ => return Err(DsdError::InvalidMagic),
        };
        let off = info.data_offset;
        reader.seek(SeekFrom::Start(off)).map_err(io_e)?;
        Ok(Self {
            reader,
            info,
            cursor_byte_frame: 0,
            raw_buf: Vec::with_capacity(8192),
            frame_buf: Vec::with_capacity(8192),
            frame_pos: 0,
            ring_scratch: Vec::with_capacity(16384),
        })
    }
    #[must_use]
    pub const fn info(&self) -> &DsdSourceInfo {
        &self.info
    }
    #[must_use]
    pub const fn cursor_byte_frame(&self) -> u64 {
        self.cursor_byte_frame
    }
    pub fn seek_to_byte_frame(&mut self, target_frame: u64) -> Result<(), DsdError> {
        let clamped = target_frame.min(self.info.byte_frames);
        let ch = self.info.channels as u64;
        (self.frame_pos, self.cursor_byte_frame) = (0, clamped);
        self.frame_buf.clear();
        match self.info.data_layout {
            DsdDataLayout::DffByteInterleaved => {
                let off = self.info.data_offset + clamped * ch;
                self.reader.seek(SeekFrom::Start(off)).map_err(io_e)?;
            }
            DsdDataLayout::DsfBlockPlanar { lsb_first, .. } => {
                let bsz = DSF_BLOCK_SIZE as u64;
                let (blk, in_blk) = (clamped / bsz, (clamped % bsz) as usize);
                let off = self.info.data_offset + blk * ch * bsz;
                self.reader.seek(SeekFrom::Start(off)).map_err(io_e)?;
                self.cursor_byte_frame = blk * bsz;
                if in_blk > 0 && self.cursor_byte_frame < self.info.byte_frames {
                    self.fill_next_dsf_block(lsb_first, in_blk)?;
                }
            }
        }
        Ok(())
    }
    fn fill_next_dsf_block(&mut self, lsb: bool, s: usize) -> Result<(), DsdError> {
        let ch = self.info.channels as usize;
        let rem = (self.info.byte_frames - self.cursor_byte_frame).min(DSF_BLOCK_SIZE as u64);
        self.raw_buf.resize(ch * DSF_BLOCK_SIZE, 0);
        self.reader.read_exact(&mut self.raw_buf).map_err(io_e)?;
        let e = rem as usize;
        decode_dsf_block_range(&self.raw_buf, ch, lsb, s, e, &mut self.frame_buf);
        self.cursor_byte_frame += rem;
        Ok(())
    }

    pub fn read_byte_frames(&mut self, max: usize, out: &mut Vec<u8>) -> Result<usize, DsdError> {
        let (ch, mut collected) = (self.info.channels as usize, 0usize);
        out.clear();
        while collected < max {
            let buffered = (self.frame_buf.len() - self.frame_pos) / ch;
            if buffered > 0 {
                let bytes = buffered.min(max - collected) * ch;
                out.extend_from_slice(&self.frame_buf[self.frame_pos..self.frame_pos + bytes]);
                (self.frame_pos, collected) = (self.frame_pos + bytes, collected + bytes / ch);
                if self.frame_pos >= self.frame_buf.len() {
                    (self.frame_pos, _) = (0, self.frame_buf.clear());
                }
                continue;
            }
            if self.cursor_byte_frame >= self.info.byte_frames {
                break;
            }
            match self.info.data_layout {
                DsdDataLayout::DsfBlockPlanar { lsb_first, .. } => {
                    self.fill_next_dsf_block(lsb_first, 0)?;
                }
                DsdDataLayout::DffByteInterleaved => {
                    let rem = (self.info.byte_frames - self.cursor_byte_frame) as usize;
                    let step = rem.min(DSF_BLOCK_SIZE).min(max - collected);
                    let start = out.len();
                    out.resize(start + step * ch, 0);
                    self.reader.read_exact(&mut out[start..]).map_err(io_e)?;
                    (self.cursor_byte_frame, collected) =
                        (self.cursor_byte_frame + step as u64, collected + step);
                }
            }
        }
        Ok(collected)
    }

    pub fn decode_next_to_ring(
        &mut self,
        dev_fmt: &DeviceFormat,
        producer: &mut rtrb::Producer<u8>,
        shared: &OutputShared,
        stop_flag: &AtomicBool,
    ) -> Result<DecodeOutcome, OutputError> {
        if stop_flag.load(Ordering::Acquire) || shared.error_code.load(Ordering::Acquire) != 0 {
            return Ok(DecodeOutcome::Stopped);
        }
        let (ch, mut temp) = (self.info.channels as usize, Vec::new());
        let n_bf = self.read_byte_frames(DSF_BLOCK_SIZE, &mut temp)?;
        if n_bf == 0 {
            return Ok(DecodeOutcome::Eof);
        }
        self.ring_scratch.clear();
        let frames = if dev_fmt.encoding == Encoding::Dop {
            let dop_frames = n_bf.div_ceil(2);
            self.ring_scratch.reserve(dop_frames * ch * 2);
            for df in 0..dop_frames {
                let (f0, f1) = (df * 2, df * 2 + 1);
                for c in 0..ch {
                    let b0 = temp[f0 * ch + c];
                    let b1 = temp.get(f1 * ch + c).copied().unwrap_or(DSD_SILENCE_BYTE);
                    self.ring_scratch.extend_from_slice(&[b0, b1]);
                }
            }
            dop_frames
        } else {
            self.ring_scratch.extend_from_slice(&temp);
            n_bf
        };
        let fb = ring_frame_bytes(dev_fmt);
        if !push_slice_to_ring(&self.ring_scratch, fb, producer, shared, stop_flag) {
            return Ok(DecodeOutcome::Stopped);
        }
        Ok(DecodeOutcome::PacketWritten { frames })
    }
}
