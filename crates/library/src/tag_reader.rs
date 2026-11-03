// SPDX-License-Identifier: GPL-3.0-or-later

//! Audio metadata reader combining `engine_core::analyze_source` (for all stream technical specs)
//! with `lofty` (PCM/lossy tags) and `id3` + DSF/DFF parsers (DSD tags).

use crate::schema_migrations::LibraryError;
use bitmusic_engine_core::{
    SourceKind, analyze_source, dff_parser::parse_dff_header, dsf_parser::parse_dsf_header,
};
use id3::TagLike;
use lofty::config::ParseOptions;
use lofty::prelude::{Accessor, ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

static PANIC_ON_FILENAME: Mutex<Option<String>> = Mutex::new(None);
static TAGS_READ_COUNT: AtomicUsize = AtomicUsize::new(0);

pub fn set_panic_on_filename(filename: Option<&str>) {
    if let Ok(mut guard) = PANIC_ON_FILENAME.lock() {
        *guard = filename.map(str::to_string);
    }
}

pub fn reset_tags_read_count() {
    TAGS_READ_COUNT.store(0, Ordering::SeqCst);
}

#[must_use]
pub fn tags_read_count() -> usize {
    TAGS_READ_COUNT.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackTags {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalyzedTrack {
    pub tags: TrackTags,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub bit_depth: Option<u8>,
    pub effective_bits: Option<u8>,
    pub spec_mismatch: bool,
    pub channels: u16,
    pub codec: String,
    pub dsd_rate: Option<u32>,
    pub lossless: bool,
}

fn non_empty(opt: Option<&str>) -> Option<String> {
    let s = opt?.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn default_tags_for_path(path: &Path) -> TrackTags {
    let stem = path.file_stem().or_else(|| path.file_name());
    let title = stem.map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    TrackTags {
        title,
        artist: String::new(),
        album: String::new(),
        album_artist: String::new(),
        track_no: None,
        disc_no: None,
        year: None,
        genre: None,
    }
}

fn apply_id3_to_tags(id3_tag: &id3::Tag, t: &mut TrackTags) {
    t.title = non_empty(id3_tag.title()).unwrap_or_else(|| t.title.clone());
    t.artist = non_empty(id3_tag.artist()).unwrap_or_else(|| t.artist.clone());
    t.album = non_empty(id3_tag.album()).unwrap_or_else(|| t.album.clone());
    t.album_artist = non_empty(id3_tag.album_artist()).unwrap_or_else(|| t.artist.clone());
    (t.track_no, t.disc_no) = (id3_tag.track(), id3_tag.disc());
    let yr = id3_tag
        .year()
        .or_else(|| id3_tag.date_recorded().map(|d| d.year));
    t.year = yr.and_then(|y| u32::try_from(y).ok());
    t.genre = non_empty(id3_tag.genre_parsed().as_deref());
}

fn read_dsd_tags(path: &Path, is_dsf: bool, mut tags: TrackTags) -> TrackTags {
    let Ok(file) = File::open(path) else {
        return tags;
    };
    let mut r = BufReader::new(file);
    if is_dsf {
        if let Ok(info) = parse_dsf_header(&mut r)
            && let Some(off) = info.metadata_pointer
            && r.seek(SeekFrom::Start(off)).is_ok()
            && let Ok(id3_tag) = id3::Tag::read_from2(&mut r)
        {
            apply_id3_to_tags(&id3_tag, &mut tags);
        }
    } else if let Ok(info) = parse_dff_header(&mut r) {
        tags.title = non_empty(info.diin_title.as_deref()).unwrap_or(tags.title);
        if let Some(a) = non_empty(info.diin_artist.as_deref()) {
            (tags.artist, tags.album_artist) = (a.clone(), a);
        }
        if let Some((off, len)) = info.id3_offset_len
            && r.seek(SeekFrom::Start(off)).is_ok()
            && let Ok(id3_tag) = id3::Tag::read_from2(&mut r.take(len))
        {
            apply_id3_to_tags(&id3_tag, &mut tags);
        }
    }
    tags
}

fn read_lofty_tags(path: &Path, mut t: TrackTags) -> TrackTags {
    let opts = ParseOptions::new().read_properties(false);
    let Ok(tagged) = Probe::open(path).and_then(|p| p.options(opts).read()) else {
        return t;
    };
    let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) else {
        return t;
    };
    t.title = non_empty(tag.title().as_deref()).unwrap_or(t.title);
    t.artist = non_empty(tag.artist().as_deref()).unwrap_or(t.artist);
    t.album = non_empty(tag.album().as_deref()).unwrap_or(t.album);
    let aa = non_empty(tag.get_string(ItemKey::AlbumArtist));
    t.album_artist = aa.unwrap_or_else(|| t.artist.clone());
    (t.track_no, t.disc_no) = (tag.track(), tag.disk());
    let yr = tag
        .get_string(ItemKey::Year)
        .or_else(|| tag.get_string(ItemKey::RecordingDate));
    t.year = yr.and_then(|s| s.trim().get(..4)?.parse().ok());
    t.genre = non_empty(tag.genre().as_deref());
    t
}

pub fn read_track_metadata(path: &Path) -> Result<AnalyzedTrack, LibraryError> {
    TAGS_READ_COUNT.fetch_add(1, Ordering::SeqCst);
    if let Ok(g) = PANIC_ON_FILENAME.lock()
        && let Some(ref trig) = *g
        && path.file_name().and_then(|n| n.to_str()) == Some(trig.as_str())
    {
        panic!("simulated tag_reader panic on {trig}");
    }
    let spec = analyze_source(path).map_err(|e| LibraryError::Engine(e.to_string()))?;
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let ext = ext.to_ascii_lowercase();
    let base = default_tags_for_path(path);
    let tags = match ext.as_str() {
        "dsf" => read_dsd_tags(path, true, base),
        "dff" => read_dsd_tags(path, false, base),
        _ => read_lofty_tags(path, base),
    };
    let rate_u64 = u64::from(spec.format.rate.max(1));
    let (bit_depth, dsd_rate, duration_ms) = match spec.format.kind {
        SourceKind::Pcm { bits } | SourceKind::Float { bits } => {
            (Some(bits), None, (spec.total_frames * 1000) / rate_u64)
        }
        SourceKind::Lossy => (None, None, (spec.total_frames * 1000) / rate_u64),
        SourceKind::Dsd { dsd_rate_hz } => {
            let d = (spec.total_frames * 8 * 1000) / u64::from(dsd_rate_hz.max(1));
            (Some(1), Some(dsd_rate_hz), d)
        }
    };
    let lossless = spec.format.lossless();
    let codec = match (ext.as_str(), lossless) {
        ("dsf", _) => "DSF",
        ("dff", _) => "DFF",
        ("flac", _) => "FLAC",
        ("wav", _) => "WAV",
        ("aif" | "aiff", _) => "AIFF",
        ("alac", _) | ("m4a", true) => "ALAC",
        ("aac" | "m4a", _) => "AAC",
        ("mp3", _) => "MP3",
        _ => "PCM",
    };
    Ok(AnalyzedTrack {
        tags,
        duration_ms,
        sample_rate: spec.format.rate,
        bit_depth,
        effective_bits: spec.effective_bits,
        spec_mismatch: !spec.mismatches.is_empty(),
        channels: spec.format.channels,
        codec: codec.to_string(),
        dsd_rate,
        lossless,
    })
}
