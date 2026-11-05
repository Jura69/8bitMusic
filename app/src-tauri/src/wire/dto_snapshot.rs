// SPDX-License-Identifier: GPL-3.0-or-later

//! Snapshot, Playlist, Scan Report, and Output Device DTOs for Tauri IPC.

use crate::settings::app_settings::{BackendChoice, DsdModeChoice};
use crate::wire::dto::{BitPerfectDto, VolumeCapsDto};
pub use crate::wire::dto_library::{
    AlbumDto, ArtistDto, FolderDto, QuarantinedTrackDto, TrackDto, TrackFilterDto, TracksPageDto,
};
use crate::wire::incompat_payload::{IncompatPayload, ReconnectPromptDto};
use bitmusic_library::{Playlist, PlaylistItemEntry, ScanReport};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanReportDto {
    pub total_files_seen: usize,
    pub tags_read_count: usize,
    pub skipped_unchanged_count: usize,
    pub quarantined_count: usize,
    pub missing_marked_count: usize,
    pub relinked_playlist_items: usize,
}

impl From<ScanReport> for ScanReportDto {
    fn from(r: ScanReport) -> Self {
        Self {
            total_files_seen: r.total_files_seen,
            tags_read_count: r.tags_read_count,
            skipped_unchanged_count: r.skipped_unchanged_count,
            quarantined_count: r.quarantined_count,
            missing_marked_count: r.missing_marked_count,
            relinked_playlist_items: r.relinked_playlist_items,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistDto {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub updated_at: i64,
}

impl From<Playlist> for PlaylistDto {
    fn from(p: Playlist) -> Self {
        Self {
            id: p.id,
            name: p.name,
            created_at: p.created_at,
            updated_at: p.updated_at,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaylistItemDto {
    pub item_id: i64,
    pub playlist_id: i64,
    pub position: usize,
    pub track_id: Option<i64>,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub missing: bool,
}

impl From<PlaylistItemEntry> for PlaylistItemDto {
    fn from(e: PlaylistItemEntry) -> Self {
        Self {
            item_id: e.item_id,
            playlist_id: e.playlist_id,
            position: e.position,
            track_id: e.track_id,
            title: e.title,
            artist: e.artist,
            album: e.album,
            duration_ms: e.duration_ms,
            missing: e.missing,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OutputDeviceDto {
    pub id: String,
    pub name: String,
    pub backend: BackendChoice,
    pub is_default: bool,
    pub dll_path: Option<String>,
    pub dop_enabled: bool,
    pub is_known_dop: bool,
    #[serde(default)]
    pub is_wrapper: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerSnapshotDto {
    pub state: String,
    pub track_id: Option<i64>,
    pub position_ms: u64,
    pub duration_ms: u64,
    pub underruns_track: u64,
    pub backend: BackendChoice,
    pub device_id: Option<String>,
    pub dsd_mode: DsdModeChoice,
    pub dop_enabled: bool,
    pub track: Option<TrackDto>,
    pub source_label: Option<String>,
    pub spec_warnings: Vec<String>,
    pub device_label: Option<String>,
    pub bit_perfect: BitPerfectDto,
    pub volume_caps: VolumeCapsDto,
    pub volume_db: f32,
    pub last_error: Option<String>,
    #[serde(default)]
    pub effective_backend: String,
    #[serde(default)]
    pub effective_device_id: Option<String>,
    #[serde(default)]
    pub shared_devices: Vec<String>,
    #[serde(default)]
    pub last_incompat: Option<IncompatPayload>,
    #[serde(default)]
    pub reconnect_prompt: Option<ReconnectPromptDto>,
}
