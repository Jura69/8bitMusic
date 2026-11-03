// SPDX-License-Identifier: GPL-3.0-or-later

//! Helpers to generate WAV, FLAC, DSF, and DFF test fixtures with embedded metadata tags.

use crate::dff_writer::build_dff_bytes_full;
use crate::dsf_writer::build_dsf_bytes;
use crate::flac_cli::encode_wav_to_flac;
use crate::wav_writer::write_wav_pcm;
use id3::TagLike;
use lofty::config::WriteOptions;
use lofty::prelude::{Accessor, TagExt, TaggedFileExt};
use lofty::probe::Probe;
use lofty::tag::{ItemKey, Tag};
use std::fs;
use std::io;
use std::path::Path;

/// Textual metadata fields to embed into a generated audio fixture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureTags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
}

impl FixtureTags {
    #[must_use]
    pub fn sample(title: &str, artist: &str, album: &str) -> Self {
        Self {
            title: title.to_string(),
            artist: artist.to_string(),
            album: album.to_string(),
            album_artist: artist.to_string(),
            track_no: Some(1),
            disc_no: Some(1),
            year: Some(2026),
            genre: Some("Classical".to_string()),
        }
    }
}

/// Serializes `tags` into an ID3v2.4 byte vector for DSF/DFF embedding.
#[must_use]
pub fn build_id3v2_bytes(tags: &FixtureTags) -> Vec<u8> {
    let mut tag = id3::Tag::new();
    tag.set_title(&tags.title);
    tag.set_artist(&tags.artist);
    tag.set_album(&tags.album);
    tag.set_album_artist(&tags.album_artist);
    if let Some(t) = tags.track_no {
        tag.set_track(t);
    }
    if let Some(d) = tags.disc_no {
        tag.set_disc(d);
    }
    if let Some(y) = tags.year {
        tag.set_year(y as i32);
    }
    if let Some(ref g) = tags.genre {
        tag.set_genre(g);
    }
    let mut buf = Vec::new();
    tag.write_to(&mut buf, id3::Version::Id3v24)
        .expect("serialize ID3v2.4 tag to memory");
    buf
}

/// Applies `tags` to an existing PCM/lossless container (`WAV`, `FLAC`, `AIFF`, `M4A`) via `lofty`.
pub fn apply_lofty_tags(path: &Path, tags: &FixtureTags) -> io::Result<()> {
    let tagged = Probe::open(path)
        .map_err(io::Error::other)?
        .read()
        .map_err(io::Error::other)?;
    let tag_type = tagged.primary_tag_type();
    let mut tag = Tag::new(tag_type);
    tag.set_title(tags.title.clone());
    tag.set_artist(tags.artist.clone());
    tag.set_album(tags.album.clone());
    tag.insert_text(ItemKey::AlbumArtist, tags.album_artist.clone());
    if let Some(t) = tags.track_no {
        tag.set_track(t);
    }
    if let Some(d) = tags.disc_no {
        tag.set_disk(d);
    }
    if let Some(y) = tags.year {
        tag.insert_text(ItemKey::Year, y.to_string());
        tag.insert_text(ItemKey::RecordingDate, y.to_string());
    }
    if let Some(ref g) = tags.genre {
        tag.set_genre(g.clone());
    }
    tag.save_to_path(path, WriteOptions::default())
        .map_err(io::Error::other)
}

/// Writes a PCM WAV file and embeds `tags` via `lofty`.
pub fn write_tagged_wav(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u8,
    samples: &[i32],
    tags: &FixtureTags,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    write_wav_pcm(path, sample_rate, channels, bits, samples)?;
    apply_lofty_tags(path, tags)
}

/// Encodes a FLAC file via the official `flac` CLI and embeds Vorbis Comments via `lofty`.
pub fn write_tagged_flac(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u8,
    samples: &[i32],
    tags: &FixtureTags,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp_wav = path.with_extension("tmp_src.wav");
    write_wav_pcm(&tmp_wav, sample_rate, channels, bits, samples)?;
    let res = encode_wav_to_flac(&tmp_wav, path).map_err(io::Error::other);
    let _ = fs::remove_file(&tmp_wav);
    res?;
    apply_lofty_tags(path, tags)
}

/// Writes a Sony DSF v1.01 file with an embedded ID3v2.4 metadata block at `metadata_pointer`.
pub fn write_tagged_dsf(
    path: &Path,
    dsd_rate_hz: u32,
    channels: u16,
    lsb_first: bool,
    canonical_msb_bytes: &[u8],
    tags: &FixtureTags,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let id3_bytes = build_id3v2_bytes(tags);
    let bytes = build_dsf_bytes(
        dsd_rate_hz,
        channels,
        lsb_first,
        canonical_msb_bytes,
        Some(&id3_bytes),
    );
    fs::write(path, bytes)
}

/// Writes a Philips DSDIFF 1.5 (`.dff`) file with optional `'DIIN'` (`DITI`/`DIAR`) and/or `'ID3 '` chunks.
pub fn write_tagged_dff(
    path: &Path,
    dsd_rate_hz: u32,
    channels: u16,
    canonical_msb_bytes: &[u8],
    diin_title_artist: Option<(&str, &str)>,
    id3_tags: Option<&FixtureTags>,
) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let id3_buf = id3_tags.map(build_id3v2_bytes);
    let bytes = build_dff_bytes_full(
        dsd_rate_hz,
        channels,
        b"DSD ",
        canonical_msb_bytes,
        diin_title_artist,
        id3_buf.as_deref(),
    );
    fs::write(path, bytes)
}
