// SPDX-License-Identifier: GPL-3.0-or-later

//! Cover art test fixtures: valid RGB/grayscale PNG & JPEG generators, malformed/oversized blobs,
//! and helpers to embed pictures into FLAC, MP3, M4A (ALAC), and DSF containers.

use crate::tagged_fixtures::{FixtureTags, apply_lofty_tags, write_tagged_flac};
use crate::{committed_fixtures_dir, dsf_writer::build_dsf_bytes, wav_writer::write_wav_pcm};
use id3::frame::{Content, Picture as Id3Picture, PictureType as Id3PictureType};
use id3::{Frame, TagLike};
use lofty::config::WriteOptions;
use lofty::picture::{MimeType, Picture, PictureType};
use lofty::prelude::{AudioFile, TaggedFileExt};
use lofty::probe::Probe;
use std::{fs, io, io::Result as IoResult, path::Path};

pub type CoverPic = (PictureType, MimeType, Vec<u8>);

fn crc32_png(chunk_type: &[u8; 4], data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in chunk_type.iter().chain(data.iter()) {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 * (crc & 1));
        }
    }
    !crc
}

fn push_png_chunk(out: &mut Vec<u8>, chunk_type: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(chunk_type);
    out.extend_from_slice(data);
    out.extend_from_slice(&crc32_png(chunk_type, data).to_be_bytes());
}

fn ihdr_bytes(w: u32, h: u32) -> [u8; 13] {
    let (wb, hb) = (w.to_be_bytes(), h.to_be_bytes());
    [
        wb[0], wb[1], wb[2], wb[3], hb[0], hb[1], hb[2], hb[3], 8, 2, 0, 0, 0,
    ]
}

/// Builds a valid uncompressed-deflate 8-bit RGB PNG with dimensions `width x height` filled with `(r, g, b)`.
#[must_use]
pub fn build_rgb_png(width: u32, height: u32, r: u8, g: u8, b: u8) -> Vec<u8> {
    let mut row = vec![0u8; 1 + (width as usize) * 3];
    for px in row[1..].as_chunks_mut::<3>().0 {
        *px = [r, g, b];
    }
    let mut raw = Vec::with_capacity(row.len() * (height as usize));
    for _ in 0..height {
        raw.extend_from_slice(&row);
    }
    let mut zlib = vec![0x78, 0x01];
    let n_chunks = raw.chunks(65535).len().max(1);
    for (i, ch) in raw.chunks(65535).enumerate() {
        zlib.push(u8::from(i + 1 == n_chunks));
        let len = ch.len() as u16;
        zlib.extend_from_slice(&len.to_le_bytes());
        zlib.extend_from_slice(&(!len).to_le_bytes());
        zlib.extend_from_slice(ch);
    }
    let (mut s1, mut s2) = (1u32, 0u32);
    for &byte in &raw {
        s1 = (s1 + u32::from(byte)) % 65521;
        s2 = (s2 + s1) % 65521;
    }
    zlib.extend_from_slice(&((s2 << 16) | s1).to_be_bytes());
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    push_png_chunk(&mut out, b"IHDR", &ihdr_bytes(width, height));
    push_png_chunk(&mut out, b"IDAT", &zlib);
    push_png_chunk(&mut out, b"IEND", &[]);
    out
}

/// Builds a PNG whose `IHDR` declares `60000 x 60000` pixels (exceeding the 6000x6000 limit).
#[must_use]
pub fn build_oversized_dim_png_60000() -> Vec<u8> {
    let mut png = build_rgb_png(4, 4, 200, 50, 50);
    let ihdr = ihdr_bytes(60_000, 60_000);
    png[16..29].copy_from_slice(&ihdr);
    png[29..33].copy_from_slice(&crc32_png(b"IHDR", &ihdr).to_be_bytes());
    png
}

/// Builds a minimal valid baseline 8x8 grayscale/tinted JPEG with a custom comment byte `tag_byte`.
#[must_use]
pub fn build_minimal_jpeg(tag_byte: u8) -> Vec<u8> {
    let mut out = vec![0xFF, 0xD8, 0xFF, 0xFE, 0x00, 0x04, tag_byte, tag_byte];
    out.extend_from_slice(b"\xFF\xDB\x00\x43\x00");
    out.extend_from_slice(&[16u8; 64]);
    out.extend_from_slice(
        b"\xFF\xC0\x00\x0B\x08\x00\x08\x00\x08\x01\x01\x11\x00\xFF\xC4\x00\x14\x00\x01",
    );
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(b"\xFF\xC4\x00\x14\x10\x01");
    out.extend_from_slice(&[0u8; 16]);
    out.extend_from_slice(b"\xFF\xDA\x00\x08\x01\x01\x00\x00\x3F\x00\x3F\xFF\xD9");
    out
}

#[must_use]
pub fn build_truncated_jpeg() -> Vec<u8> {
    b"\xFF\xD8\xFF\xE0\x00\x10JFIF".to_vec()
}

#[must_use]
pub fn build_20mib_blob() -> Vec<u8> {
    let mut v = vec![0u8; 20 * 1024 * 1024];
    v[..4].copy_from_slice(b"\xFF\xD8\xFF\xE0");
    v
}

/// Builds a ~15.0 MiB valid RGB PNG (`2300 x 2280`) for RSS pressure testing.
#[must_use]
pub fn build_15mib_valid_png(seed_r: u8) -> Vec<u8> {
    build_rgb_png(2300, 2280, seed_r, 80, 180)
}

fn mkdir_p(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)
}

pub fn attach_lofty_pictures(path: &Path, pics: &[CoverPic]) -> io::Result<()> {
    let mut tagged = Probe::open(path)
        .and_then(Probe::read)
        .map_err(io::Error::other)?;
    let tag_type = tagged.primary_tag_type();
    if tagged.tag(tag_type).is_none() {
        tagged.insert_tag(lofty::tag::Tag::new(tag_type));
    }
    let tag = tagged.tag_mut(tag_type).expect("tag inserted");
    for (pt, mime, data) in pics {
        let pic = Picture::unchecked(data.clone())
            .pic_type(*pt)
            .mime_type(mime.clone())
            .build();
        tag.push_picture(pic);
    }
    tagged
        .save_to_path(path, WriteOptions::default())
        .map_err(io::Error::other)
}

pub fn write_flac_with_covers(
    p: &Path,
    s: &[i32],
    t: &FixtureTags,
    c: &[CoverPic],
) -> IoResult<()> {
    write_tagged_flac(p, 44_100, 2, 16, s, t)?;
    attach_lofty_pictures(p, c)
}

pub fn write_wav_with_covers(p: &Path, s: &[i32], t: &FixtureTags, c: &[CoverPic]) -> IoResult<()> {
    mkdir_p(p)?;
    write_wav_pcm(p, 44_100, 2, 16, s)?;
    apply_lofty_tags(p, t)?;
    attach_lofty_pictures(p, c)
}

pub fn write_committed_copy_with_covers(
    name: &str,
    dest: &Path,
    t: &FixtureTags,
    c: &[CoverPic],
) -> IoResult<()> {
    mkdir_p(dest)?;
    fs::copy(committed_fixtures_dir().join(name), dest)?;
    apply_lofty_tags(dest, t)?;
    attach_lofty_pictures(dest, c)
}

pub fn write_dsf_with_apic(p: &Path, t: &FixtureTags, data: Vec<u8>, mime: &str) -> IoResult<()> {
    mkdir_p(p)?;
    let mut id3_tag = id3::Tag::new();
    id3_tag.set_title(&t.title);
    id3_tag.set_artist(&t.artist);
    id3_tag.set_album(&t.album);
    id3_tag.set_album_artist(&t.album_artist);
    let pic = Id3Picture {
        mime_type: mime.to_string(),
        picture_type: Id3PictureType::CoverFront,
        description: String::new(),
        data,
    };
    id3_tag.add_frame(Frame::with_content("APIC", Content::Picture(pic)));
    let mut id3_buf = Vec::new();
    id3_tag
        .write_to(&mut id3_buf, id3::Version::Id3v24)
        .expect("serialize ID3v2.4 with APIC");
    let dsd = vec![0x69u8; 2 * 4096];
    let dsf = build_dsf_bytes(2_822_400, 2, true, &dsd, Some(&id3_buf));
    fs::write(p, dsf)
}
