// SPDX-License-Identifier: GPL-3.0-or-later

use crate::wire::spec_formatting::{dsd_tier_name, format_rate_khz_short};
use bitmusic_library::{AlbumSummary, ArtistSummary, LibraryTrack};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct TrackFilterDto {
    pub album_artist: Option<String>,
    pub album: Option<String>,
    pub artist: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderDto {
    pub id: i64,
    pub display_path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantinedTrackDto {
    pub id: i64,
    pub file_name: String,
    pub folder_id: Option<i64>,
    pub size: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlbumDto {
    pub album_artist: String,
    pub album: String,
    pub year: Option<u32>,
    pub track_count: usize,
    pub cover_id: Option<String>,
    pub dominant_color: Option<String>,
    #[serde(default)]
    pub latest_track_id: i64,
    #[serde(default)]
    pub has_dsd: bool,
    #[serde(default)]
    pub all_lossy: bool,
    #[serde(default)]
    pub hi_res: bool,
}

impl From<AlbumSummary> for AlbumDto {
    fn from(a: AlbumSummary) -> Self {
        Self {
            album_artist: a.album_artist,
            album: a.album,
            year: a.year,
            track_count: a.track_count,
            cover_id: a.cover_id,
            dominant_color: a.dominant_color,
            latest_track_id: a.latest_track_id,
            has_dsd: a.has_dsd,
            all_lossy: a.all_lossy,
            hi_res: a.hi_res,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtistDto {
    pub artist: String,
    pub album_count: usize,
    pub track_count: usize,
    #[serde(default)]
    pub cover_id: Option<String>,
    #[serde(default)]
    pub dominant_color: Option<String>,
}

impl From<ArtistSummary> for ArtistDto {
    fn from(a: ArtistSummary) -> Self {
        Self {
            artist: a.artist,
            album_count: a.album_count,
            track_count: a.track_count,
            cover_id: a.cover_id,
            dominant_color: a.dominant_color,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrackDto {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub bit_depth: Option<u8>,
    pub effective_bits: Option<u8>,
    pub spec_mismatch: bool,
    pub channels: u16,
    pub codec: String,
    pub dsd_rate: Option<u32>,
    pub lossless: bool,
    pub missing: bool,
    pub format_label: String,
    pub cover_id: Option<String>,
    pub dominant_color: Option<String>,
}

impl From<LibraryTrack> for TrackDto {
    fn from(t: LibraryTrack) -> Self {
        let rate_s = format_rate_khz_short(t.sample_rate);
        let format_label = if let Some(dsd) = t.dsd_rate {
            format!("{} {}", t.codec, dsd_tier_name(dsd))
        } else if let Some(bits) = t.bit_depth {
            match t.effective_bits {
                Some(eff) if eff < bits => {
                    format!("{} {bits}/{rate_s} (thực tế {eff}-bit)", t.codec)
                }
                _ => format!("{} {bits}/{rate_s}", t.codec),
            }
        } else {
            format!("{} {rate_s} kHz (Lossy)", t.codec)
        };
        Self {
            id: t.id,
            folder_id: t.folder_id,
            title: t.title,
            artist: t.artist,
            album: t.album,
            album_artist: t.album_artist,
            track_no: t.track_no,
            disc_no: t.disc_no,
            year: t.year,
            genre: t.genre,
            duration_ms: t.duration_ms,
            sample_rate: t.sample_rate,
            bit_depth: t.bit_depth,
            effective_bits: t.effective_bits,
            spec_mismatch: t.spec_mismatch,
            channels: t.channels,
            codec: t.codec,
            dsd_rate: t.dsd_rate,
            lossless: t.lossless,
            missing: t.missing,
            format_label,
            cover_id: t.cover_id,
            dominant_color: t.dominant_color,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TracksPageDto {
    pub total: usize,
    pub offset: usize,
    pub limit: usize,
    pub items: Vec<TrackDto>,
}
