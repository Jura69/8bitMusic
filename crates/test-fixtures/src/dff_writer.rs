// SPDX-License-Identifier: GPL-3.0-or-later

//! Philips DSDIFF 1.5 (`.dff`) container writer for CI and hardware test fixtures.

use std::fs;
use std::io;
use std::path::Path;

fn push_chunk(out: &mut Vec<u8>, id: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(id);
    out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    out.extend_from_slice(payload);
    if !payload.len().is_multiple_of(2) {
        out.push(0x00);
    }
}

/// Builds a Philips DSDIFF 1.5 (`'FRM8'` / `'DSD '`) file in memory with configurable `'CMPR'`
/// compression ID (`b"DSD "` or `b"DST "`), optional `'DIIN'` (`'DITI'`/`'DIAR'`) metadata, and `'ID3 '`.
#[must_use]
pub fn build_dff_bytes_full(
    dsd_rate_hz: u32,
    channels: u16,
    cmpr_id: &[u8; 4],
    canonical_msb_bytes: &[u8],
    diin_title_artist: Option<(&str, &str)>,
    id3_tag: Option<&[u8]>,
) -> Vec<u8> {
    let mut prop = Vec::from(&b"SND "[..]);
    push_chunk(&mut prop, b"FS  ", &dsd_rate_hz.to_be_bytes());

    let mut chnl = Vec::with_capacity(2 + (channels as usize) * 4);
    chnl.extend_from_slice(&channels.to_be_bytes());
    for c in 0..channels {
        let tag = match c {
            0 => b"SLFT",
            1 => b"SRGT",
            _ => b"C000",
        };
        chnl.extend_from_slice(tag);
    }
    push_chunk(&mut prop, b"CHNL", &chnl);

    let mut cmpr = Vec::with_capacity(20);
    cmpr.extend_from_slice(cmpr_id);
    let desc = b"not compressed";
    cmpr.push(desc.len() as u8);
    cmpr.extend_from_slice(desc);
    push_chunk(&mut prop, b"CMPR", &cmpr);

    let mut body = Vec::new();
    push_chunk(&mut body, b"PROP", &prop);

    if let Some((title, artist)) = diin_title_artist {
        let mut diin = Vec::new();
        let mut diti = Vec::with_capacity(4 + title.len());
        diti.extend_from_slice(&(title.len() as u32).to_be_bytes());
        diti.extend_from_slice(title.as_bytes());
        push_chunk(&mut diin, b"DITI", &diti);

        let mut diar = Vec::with_capacity(4 + artist.len());
        diar.extend_from_slice(&(artist.len() as u32).to_be_bytes());
        diar.extend_from_slice(artist.as_bytes());
        push_chunk(&mut diin, b"DIAR", &diar);
        push_chunk(&mut body, b"DIIN", &diin);
    }

    let audio_id = if cmpr_id == b"DST " { b"DST " } else { b"DSD " };
    push_chunk(&mut body, audio_id, canonical_msb_bytes);

    if let Some(tag) = id3_tag {
        push_chunk(&mut body, b"ID3 ", tag);
    }

    let form_size = 4 + body.len() as u64;
    let mut out = Vec::with_capacity(12 + form_size as usize);
    out.extend_from_slice(b"FRM8");
    out.extend_from_slice(&form_size.to_be_bytes());
    out.extend_from_slice(b"DSD ");
    out.extend_from_slice(&body);
    out
}

/// Builds an uncompressed (`CMPR = 'DSD '`) DFF file in memory.
#[must_use]
pub fn build_dff_bytes(dsd_rate_hz: u32, channels: u16, canonical_msb_bytes: &[u8]) -> Vec<u8> {
    build_dff_bytes_full(
        dsd_rate_hz,
        channels,
        b"DSD ",
        canonical_msb_bytes,
        None,
        None,
    )
}

/// Writes an uncompressed DFF file to `path`.
pub fn write_dff_file(
    path: &Path,
    dsd_rate_hz: u32,
    channels: u16,
    canonical_msb_bytes: &[u8],
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(
        path,
        build_dff_bytes(dsd_rate_hz, channels, canonical_msb_bytes),
    )
}

/// Writes a DST-compressed DFF stub (`CMPR = 'DST '`) to `path` for testing `DsdError::UnsupportedDst`.
pub fn write_dff_dst_stub(path: &Path, dsd_rate_hz: u32, channels: u16) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let dummy = vec![0x69u8; (channels as usize) * 64];
    let bytes = build_dff_bytes_full(dsd_rate_hz, channels, b"DST ", &dummy, None, None);
    fs::write(path, bytes)
}
