// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

const MAX_MOOV_ATOM_BYTES: u64 = 8 * 1024 * 1024;

/// Gapless playback trim parameters parsed from an MP4/M4A `----:com.apple.iTunes:iTunSMPB` atom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItunSmpb {
    pub encoder_delay: u32,
    pub padding_frames: u32,
    pub original_sample_count: u64,
}

/// Defensively parses the hex payload of an `iTunSMPB` atom.
#[must_use]
pub fn parse_itunsmpb_hex(raw: &str) -> Option<ItunSmpb> {
    let trimmed = raw.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\0');
    let mut toks = trimmed.split_ascii_whitespace();
    let (t0, t1, t2, t3) = (toks.next()?, toks.next()?, toks.next()?, toks.next()?);
    if t0.len() > 8 || t1.len() > 8 || t2.len() > 8 || t3.len() > 16 {
        return None;
    }
    let _reserved = u32::from_str_radix(t0, 16).ok()?;
    let encoder_delay = u32::from_str_radix(t1, 16).ok()?;
    let padding_frames = u32::from_str_radix(t2, 16).ok()?;
    let original_sample_count = u64::from_str_radix(t3, 16).ok()?;
    if original_sample_count == 0
        || toks.any(|x| x.len() > 16 || !x.bytes().all(|b| b.is_ascii_hexdigit()))
    {
        return None;
    }
    Some(ItunSmpb {
        encoder_delay,
        padding_frames,
        original_sample_count,
    })
}

fn next_atom(buf: &[u8]) -> Option<([u8; 4], &[u8], &[u8])> {
    if buf.len() < 8 {
        return None;
    }
    let size32 = u32::from_be_bytes([buf[0], buf[1], buf[2], buf[3]]) as usize;
    let fourcc = [buf[4], buf[5], buf[6], buf[7]];
    let (hdr_len, total_len) = match size32 {
        0 => (8usize, buf.len()),
        1 if buf.len() >= 16 => {
            let total = usize::try_from(u64::from_be_bytes(buf[8..16].try_into().ok()?)).ok()?;
            if total < 16 || total > buf.len() {
                return None;
            }
            (16usize, total)
        }
        s if s >= 8 && s <= buf.len() => (8usize, s),
        _ => return None,
    };
    Some((fourcc, &buf[hdr_len..total_len], &buf[total_len..]))
}

fn parse_freeform_atom(mut body: &[u8]) -> Option<ItunSmpb> {
    let (mut mean_ok, mut name_ok, mut data_str) = (false, false, None);
    while !body.is_empty() {
        let (fourcc, payload, rest) = next_atom(body)?;
        body = rest;
        match &fourcc {
            b"mean" if payload.len() >= 4 => {
                let s = std::str::from_utf8(&payload[4..])
                    .ok()?
                    .trim_end_matches('\0');
                mean_ok = s.eq_ignore_ascii_case("com.apple.iTunes");
            }
            b"name" if payload.len() >= 4 => {
                let s = std::str::from_utf8(&payload[4..])
                    .ok()?
                    .trim_end_matches('\0');
                name_ok = s.eq_ignore_ascii_case("iTunSMPB");
            }
            b"data" if payload.len() >= 8 && payload[0] == 0 => {
                data_str = std::str::from_utf8(&payload[8..]).ok();
            }
            _ => {}
        }
    }
    (mean_ok && name_ok).then(|| parse_itunsmpb_hex(data_str?))?
}

/// Walks an MP4/M4A atom hierarchy (`moov` -> `udta` -> `meta` -> `ilst` -> `----`) defensively.
#[must_use]
pub fn parse_mp4_itunsmpb(bytes: &[u8]) -> Option<ItunSmpb> {
    fn walk(mut slice: &[u8], depth: u8) -> Option<ItunSmpb> {
        if depth > 8 {
            return None;
        }
        while !slice.is_empty() {
            let (fourcc, payload, rest) = next_atom(slice)?;
            slice = rest;
            let found = match &fourcc {
                b"moov" | b"udta" | b"ilst" => walk(payload, depth + 1),
                b"meta" if payload.len() >= 4 => walk(&payload[4..], depth + 1),
                b"----" => parse_freeform_atom(payload),
                _ => None,
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    walk(bytes, 0)
}

/// Probes `path` for an `iTunSMPB` atom by seeking across top-level MP4 atoms without loading `mdat`.
#[must_use]
pub fn probe_m4a_itunsmpb(path: &Path) -> Option<ItunSmpb> {
    let mut file = File::open(path).ok()?;
    let file_len = file.metadata().ok()?.len();
    let (mut pos, mut hdr) = (0u64, [0u8; 16]);
    while pos.saturating_add(8) <= file_len {
        file.seek(SeekFrom::Start(pos)).ok()?;
        file.read_exact(&mut hdr[..8]).ok()?;
        let size32 = u64::from(u32::from_be_bytes([hdr[0], hdr[1], hdr[2], hdr[3]]));
        let fourcc = [hdr[4], hdr[5], hdr[6], hdr[7]];
        let atom_len = match size32 {
            0 => file_len - pos,
            1 => {
                file.read_exact(&mut hdr[8..16]).ok()?;
                u64::from_be_bytes(hdr[8..16].try_into().ok()?)
            }
            s if s >= 8 => s,
            _ => return None,
        };
        if atom_len < 8 || pos.saturating_add(atom_len) > file_len {
            return None;
        }
        if matches!(&fourcc, b"moov" | b"meta") && atom_len <= MAX_MOOV_ATOM_BYTES {
            file.seek(SeekFrom::Start(pos)).ok()?;
            let mut buf = vec![0u8; atom_len as usize];
            file.read_exact(&mut buf).ok()?;
            if let Some(smpb) = parse_mp4_itunsmpb(&buf) {
                return Some(smpb);
            }
        }
        pos = pos.saturating_add(atom_len);
    }
    None
}

/// Appends a `----:com.apple.iTunes:iTunSMPB` atom into a trailing `moov -> udta -> meta -> ilst` tree.
#[must_use]
pub fn inject_itunsmpb_into_m4a(m4a_bytes: &[u8], smpb_hex: &str) -> Option<Vec<u8>> {
    fn atom(fourcc: &[u8; 4], prefix: &[u8], body: &[u8]) -> Vec<u8> {
        let len = (8 + prefix.len() + body.len()) as u32;
        [&len.to_be_bytes()[..], &fourcc[..], prefix, body].concat()
    }
    let mean = atom(b"mean", &[0, 0, 0, 0], b"com.apple.iTunes");
    let name = atom(b"name", &[0, 0, 0, 0], b"iTunSMPB");
    let data = atom(b"data", &[0, 0, 0, 1, 0, 0, 0, 0], smpb_hex.as_bytes());
    let freeform = atom(b"----", &[], &[mean, name, data].concat());
    let add_u32 = freeform.len() as u32;

    let mut out = m4a_bytes.to_vec();
    for tag in [b"moov", b"udta", b"meta", b"ilst"] {
        let idx = out.windows(4).rposition(|w| w == tag)?;
        let s_off = idx.checked_sub(4)?;
        let old = u32::from_be_bytes(out[s_off..idx].try_into().ok()?);
        if s_off + (old as usize) != out.len() {
            return None;
        }
        out[s_off..idx].copy_from_slice(&old.checked_add(add_u32)?.to_be_bytes());
    }
    out.extend_from_slice(&freeform);
    Some(out)
}
