// SPDX-License-Identifier: GPL-3.0-or-later

use crate::decode::dsd::dsd_decoder::DsdSourceInfo;
use crate::decode::dsd::dsf_parser::{DsdError, is_valid_dsd_rate};
use std::io::{Cursor, Read, Seek, SeekFrom};

/// Physical layout of 1-bit DSD bytes inside the container's audio data chunk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DsdDataLayout {
    DsfBlockPlanar {
        block_size_per_channel: u32,
        lsb_first: bool,
    },
    DffByteInterleaved,
}

const MAX_META_CHUNK_BYTES: u64 = 4 * 1024 * 1024;

fn parse_prop_snd(buf: &[u8]) -> Result<(u32, u16), DsdError> {
    if buf.len() < 4 || &buf[0..4] != b"SND " {
        return Err(DsdError::UnsupportedFormat("DFF PROP is not SND ".into()));
    }
    let (mut pos, mut rate, mut ch, mut cmpr_ok) = (4usize, None, None, false);
    while pos < buf.len() {
        if pos + 12 > buf.len() {
            return Err(DsdError::truncated(*b"PROP", 12, (buf.len() - pos) as u64));
        }
        let id: [u8; 4] = buf[pos..pos + 4].try_into().unwrap();
        let sz = u64::from_be_bytes(buf[pos + 4..pos + 12].try_into().unwrap());
        let pay_start = pos + 12;
        let pay_end = (pay_start as u64)
            .checked_add(sz)
            .ok_or(DsdError::ArithmeticOverflow)?;
        if pay_end > buf.len() as u64 {
            return Err(DsdError::truncated(id, sz, (buf.len() - pay_start) as u64));
        }
        let pay = &buf[pay_start..pay_end as usize];
        match &id {
            b"FS  " => {
                if pay.len() < 4 {
                    return Err(DsdError::truncated(id, 4, pay.len() as u64));
                }
                let r = u32::from_be_bytes(pay[0..4].try_into().unwrap());
                is_valid_dsd_rate(r)
                    .then_some(())
                    .ok_or(DsdError::InvalidSampleRate(r))?;
                rate = Some(r);
            }
            b"CHNL" => {
                if pay.len() < 2 {
                    return Err(DsdError::truncated(id, 2, pay.len() as u64));
                }
                let c = u16::from_be_bytes([pay[0], pay[1]]);
                (1..=8)
                    .contains(&c)
                    .then_some(())
                    .ok_or(DsdError::InvalidChannelCount(c))?;
                ch = Some(c);
            }
            b"CMPR" => {
                if pay.len() < 4 {
                    return Err(DsdError::truncated(id, 4, pay.len() as u64));
                }
                match &pay[0..4] {
                    b"DSD " => cmpr_ok = true,
                    b"DST " => return Err(DsdError::UnsupportedDst),
                    o => {
                        return Err(DsdError::UnsupportedFormat(
                            String::from_utf8_lossy(o).into(),
                        ));
                    }
                }
            }
            _ => {}
        }
        pos = (pay_end + (sz & 1)).min(buf.len() as u64) as usize;
    }
    if !cmpr_ok {
        return Err(DsdError::UnsupportedFormat("missing DFF CMPR".into()));
    }
    Ok((
        rate.ok_or_else(|| DsdError::UnsupportedFormat("missing DFF FS".into()))?,
        ch.ok_or_else(|| DsdError::UnsupportedFormat("missing DFF CHNL".into()))?,
    ))
}

fn parse_diin(buf: &[u8]) -> (Option<String>, Option<String>) {
    let (mut pos, mut title, mut artist) = (0usize, None, None);
    while pos + 12 <= buf.len() {
        let id: [u8; 4] = buf[pos..pos + 4].try_into().unwrap();
        let sz = u64::from_be_bytes(buf[pos + 4..pos + 12].try_into().unwrap());
        let end = (pos as u64 + 12).saturating_add(sz).min(buf.len() as u64) as usize;
        let pay = &buf[pos + 12..end];
        if matches!(&id, b"DITI" | b"DIAR") && pay.len() >= 4 {
            let n = (u32::from_be_bytes(pay[0..4].try_into().unwrap()) as usize).min(pay.len() - 4);
            let s = String::from_utf8_lossy(&pay[4..4 + n]).trim().to_string();
            if &id == b"DITI" {
                title = Some(s);
            } else {
                artist = Some(s);
            }
        }
        pos = (end as u64 + (sz & 1)).min(buf.len() as u64) as usize;
    }
    (title, artist)
}

/// Parses and validates a Philips DSDIFF 1.5 (`'FRM8'` / `'DSD '`) header from `reader`.
pub fn parse_dff_header<R: Read + Seek>(reader: &mut R) -> Result<DsdSourceInfo, DsdError> {
    let io_err = |e: std::io::Error| DsdError::Io(e.to_string());
    let file_len = reader.seek(SeekFrom::End(0)).map_err(io_err)?;
    reader.seek(SeekFrom::Start(0)).map_err(io_err)?;
    if file_len < 16 {
        return Err(DsdError::truncated(*b"FRM8", 16, file_len));
    }
    let mut top = [0u8; 16];
    reader.read_exact(&mut top).map_err(io_err)?;
    if &top[0..4] != b"FRM8" || &top[12..16] != b"DSD " {
        return Err(DsdError::InvalidMagic);
    }
    let form_sz = u64::from_be_bytes(top[4..12].try_into().unwrap());
    let form_end = 12u64
        .checked_add(form_sz)
        .ok_or(DsdError::ArithmeticOverflow)?;
    if form_sz < 4 || form_end > file_len {
        return Err(DsdError::truncated(*b"FRM8", form_sz, file_len - 12));
    }
    let (mut pos, mut spec, mut data_span) = (16u64, None, None);
    let (mut id3_span, mut diin_title, mut diin_artist) = (None, None, None);
    while pos < form_end {
        if pos.checked_add(12).is_none_or(|p| p > form_end) {
            return Err(DsdError::truncated(*b"FRM8", 12, form_end - pos));
        }
        reader.seek(SeekFrom::Start(pos)).map_err(io_err)?;
        let mut chdr = [0u8; 12];
        reader.read_exact(&mut chdr).map_err(io_err)?;
        let id: [u8; 4] = chdr[0..4].try_into().unwrap();
        let sz = u64::from_be_bytes(chdr[4..12].try_into().unwrap());
        let pay_pos = pos + 12;
        let pay_end = pay_pos
            .checked_add(sz)
            .ok_or(DsdError::ArithmeticOverflow)?;
        if pay_end > form_end {
            return Err(DsdError::truncated(id, sz, form_end - pay_pos));
        }
        match &id {
            b"PROP" => {
                if sz > MAX_META_CHUNK_BYTES {
                    return Err(DsdError::UnsupportedFormat("PROP chunk too large".into()));
                }
                let mut pbuf = vec![0u8; sz as usize];
                reader.read_exact(&mut pbuf).map_err(io_err)?;
                spec = Some(parse_prop_snd(&pbuf)?);
            }
            b"DSD " => data_span = Some((pay_pos, sz)),
            b"DST " => return Err(DsdError::UnsupportedDst),
            b"ID3 " => id3_span = Some((pay_pos, sz)),
            b"DIIN" if sz <= MAX_META_CHUNK_BYTES => {
                let mut dbuf = vec![0u8; sz as usize];
                reader.read_exact(&mut dbuf).map_err(io_err)?;
                (diin_title, diin_artist) = parse_diin(&dbuf);
            }
            _ => {}
        }
        pos = pay_end.saturating_add(sz & 1).min(form_end);
    }
    let (dsd_rate_hz, channels) =
        spec.ok_or_else(|| DsdError::UnsupportedFormat("missing DFF PROP".into()))?;
    let (data_offset, data_byte_len) =
        data_span.ok_or_else(|| DsdError::UnsupportedFormat("missing DFF DSD chunk".into()))?;
    if data_byte_len == 0 || !data_byte_len.is_multiple_of(channels as u64) {
        return Err(DsdError::UnsupportedFormat("unaligned DFF DSD data".into()));
    }
    let byte_frames = data_byte_len / (channels as u64);
    let sample_count = byte_frames
        .checked_mul(8)
        .ok_or(DsdError::ArithmeticOverflow)?;
    Ok(DsdSourceInfo {
        dsd_rate_hz,
        channels,
        sample_count,
        byte_frames,
        data_offset,
        data_byte_len,
        data_layout: DsdDataLayout::DffByteInterleaved,
        metadata_pointer: None,
        id3_offset_len: id3_span,
        diin_title,
        diin_artist,
    })
}

/// Parses an in-memory DFF byte slice and returns `(DsdSourceInfo, canonical_msb_byte_frames)`.
pub fn parse_dff_bytes(bytes: &[u8]) -> Result<(DsdSourceInfo, Vec<u8>), DsdError> {
    let info = parse_dff_header(&mut Cursor::new(bytes))?;
    let s = info.data_offset as usize;
    let e = (info.data_offset + info.data_byte_len) as usize;
    Ok((info, bytes[s..e].to_vec()))
}
