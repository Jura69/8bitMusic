// SPDX-License-Identifier: GPL-3.0-or-later

//! Audio metadata reader combining `engine_core::analyze_source` (for all stream technical specs)
//! with `lofty` (PCM/lossy tags + pictures) and `id3` + DSF/DFF parsers (DSD tags + pictures).

use crate::cover::cover_picture_select::{select_id3_picture, select_lofty_picture};
use crate::scan::dsd_tag_reader::{
    default_tags_for_path, lower_ext, read_dsd_id3_only, read_dsd_tags_and_id3,
};
use crate::store::schema_migrations::LibraryError;
use bitmusic_engine_core::{SourceCodecKind, SourceKind, analyze_source};
use lofty::config::ParseOptions;
use lofty::prelude::{Accessor, ItemKey, TaggedFileExt};
use lofty::probe::Probe;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

static PANIC_ON_FILENAME: Mutex<Option<String>> = Mutex::new(None);
static TAGS_READ_COUNT: AtomicUsize = AtomicUsize::new(0);
static ANALYZE_COUNT: AtomicUsize = AtomicUsize::new(0);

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

pub fn reset_analyze_count() {
    ANALYZE_COUNT.store(0, Ordering::SeqCst);
}

#[must_use]
pub fn analyze_count() -> usize {
    ANALYZE_COUNT.load(Ordering::SeqCst)
}

fn check_simulated_panic(path: &Path) {
    if let Ok(g) = PANIC_ON_FILENAME.lock()
        && let Some(ref trig) = *g
        && path.file_name().and_then(|n| n.to_str()) == Some(trig.as_str())
    {
        panic!("simulated tag_reader panic on {trig}");
    }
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

pub(crate) fn non_empty(opt: Option<&str>) -> Option<String> {
    let s = opt?.trim();
    (!s.is_empty()).then(|| s.to_string())
}

fn read_lofty_tags_and_pic(path: &Path, mut t: TrackTags) -> (TrackTags, Option<Vec<u8>>) {
    let opts = ParseOptions::new().read_properties(false);
    let Ok(tagged) = Probe::open(path).and_then(|p| p.options(opts).read()) else {
        return (t, None);
    };
    let pic = select_lofty_picture(&tagged);
    let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) else {
        return (t, pic);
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
    (t, pic)
}

/// Reads only the embedded cover picture from `path` without calling `analyze_source`.
pub fn read_embedded_picture(path: &Path) -> Option<Vec<u8>> {
    TAGS_READ_COUNT.fetch_add(1, Ordering::SeqCst);
    check_simulated_panic(path);
    match lower_ext(path).as_str() {
        "dsf" => read_dsd_id3_only(path, true).and_then(|t| select_id3_picture(&t)),
        "dff" => read_dsd_id3_only(path, false).and_then(|t| select_id3_picture(&t)),
        "caf" => None,
        _ => {
            let opts = ParseOptions::new().read_properties(false);
            let tagged = Probe::open(path)
                .and_then(|p| p.options(opts).read())
                .ok()?;
            select_lofty_picture(&tagged)
        }
    }
}

pub(crate) fn read_track_metadata_with_picture(
    path: &Path,
) -> Result<(AnalyzedTrack, Option<Vec<u8>>), LibraryError> {
    TAGS_READ_COUNT.fetch_add(1, Ordering::SeqCst);
    ANALYZE_COUNT.fetch_add(1, Ordering::SeqCst);
    check_simulated_panic(path);
    let spec = analyze_source(path).map_err(|e| {
        eprintln!("library: skipping {}: {e}", path.display());
        LibraryError::Engine(e.to_string())
    })?;
    let ext = lower_ext(path);
    let base = default_tags_for_path(path);
    let (tags, pic) = match ext.as_str() {
        "dsf" => {
            let (t, id3) = read_dsd_tags_and_id3(path, true, base);
            (t, id3.as_ref().and_then(select_id3_picture))
        }
        "dff" => {
            let (t, id3) = read_dsd_tags_and_id3(path, false, base);
            (t, id3.as_ref().and_then(select_id3_picture))
        }
        "caf" => (base, None),
        _ => read_lofty_tags_and_pic(path, base),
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
    let codec = match (ext.as_str(), spec.codec) {
        ("dsf", _) => "DSF",
        ("dff", _) => "DFF",
        ("caf", SourceCodecKind::Alac) => "CAF ALAC",
        ("caf", SourceCodecKind::Pcm | SourceCodecKind::IeeeFloat) => "CAF PCM",
        ("ogg" | "oga", SourceCodecKind::Vorbis) | (_, SourceCodecKind::Vorbis) => "OGG Vorbis",
        (_, SourceCodecKind::Flac) | ("flac", _) => "FLAC",
        (_, SourceCodecKind::Alac) | ("alac", _) => "ALAC",
        ("m4a", _) if lossless => "ALAC",
        (_, SourceCodecKind::Aac) | ("aac" | "m4a", _) => "AAC",
        (_, SourceCodecKind::Mp3) | ("mp3", _) => "MP3",
        ("wav", _) => "WAV",
        ("aif" | "aiff", _) => "AIFF",
        _ => "PCM",
    };
    Ok((
        AnalyzedTrack {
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
        },
        pic,
    ))
}

pub fn read_track_metadata(path: &Path) -> Result<AnalyzedTrack, LibraryError> {
    read_track_metadata_with_picture(path).map(|(tr, _)| tr)
}
