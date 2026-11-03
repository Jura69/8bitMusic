// SPDX-License-Identifier: GPL-3.0-or-later

//! Serializable IPC data transfer objects (`DTO`s) for Tauri commands, channels, and events.

pub use crate::dto_snapshot::{
    AlbumDto, ArtistDto, FolderDto, OutputDeviceDto, PlayerSnapshotDto, PlaylistDto,
    PlaylistItemDto, QuarantinedTrackDto, ScanReportDto, TrackFilterDto, TracksPageDto,
};
use crate::spec_formatting::{dsd_tier_name, format_rate_khz_short, translate_bit_perfect_reason};
use bitmusic_engine_core::{BitPerfectStatus, PlayerState, VolumeCaps, VolumeLockReason};
use bitmusic_library::LibraryTrack;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlaybackTick {
    pub position_ms: u64,
    pub duration_ms: u64,
    pub state: String,
    pub underruns_track: u64,
    pub bit_perfect_ok: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanProgressPayload {
    pub processed: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BitPerfectDto {
    pub ok: bool,
    pub badge_label: String,
    pub reasons_vi: Vec<String>,
    pub reason_codes: Vec<String>,
    pub software_volume_untouched: bool,
    pub dsp_bypassed: bool,
}

impl From<&BitPerfectStatus> for BitPerfectDto {
    fn from(bp: &BitPerfectStatus) -> Self {
        Self {
            ok: bp.ok,
            badge_label: if bp.ok {
                "Bit-perfect".to_string()
            } else {
                "Không bit-perfect".to_string()
            },
            reasons_vi: bp
                .reasons
                .iter()
                .map(translate_bit_perfect_reason)
                .collect(),
            reason_codes: bp.reasons.iter().map(|r| r.code().to_string()).collect(),
            software_volume_untouched: bp.software_volume_untouched,
            dsp_bypassed: bp.dsp_bypassed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeCapsDto {
    pub locked: bool,
    pub reason_code: Option<String>,
    pub label_vi: String,
    pub min_db: Option<f32>,
    pub max_db: Option<f32>,
    pub step_db: Option<f32>,
}

impl From<&VolumeCaps> for VolumeCapsDto {
    fn from(caps: &VolumeCaps) -> Self {
        match *caps {
            VolumeCaps::Locked { reason } => {
                let code = match reason {
                    VolumeLockReason::AsioNoVolume => "ASIO_NO_VOLUME",
                    VolumeLockReason::NoHardwareVolume => "NO_HARDWARE_VOLUME",
                    VolumeLockReason::RangeTooSmall { .. } => "RANGE_TOO_SMALL",
                    VolumeLockReason::NonHardwareBackend => "NON_HARDWARE_BACKEND",
                    VolumeLockReason::UnsupportedFormat => "UNSUPPORTED_FORMAT",
                };
                Self {
                    locked: true,
                    reason_code: Some(code.to_string()),
                    label_vi: "Volume: khóa 100% — chỉnh trên DAC/amp".to_string(),
                    min_db: None,
                    max_db: None,
                    step_db: None,
                }
            }
            VolumeCaps::Hardware {
                min_db,
                max_db,
                step_db,
            } => Self {
                locked: false,
                reason_code: None,
                label_vi: "Volume phần cứng DAC".to_string(),
                min_db: Some(min_db),
                max_db: Some(max_db),
                step_db: Some(step_db),
            },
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
        }
    }
}

#[must_use]
pub const fn player_state_str(st: PlayerState) -> &'static str {
    match st {
        PlayerState::Stopped => "stopped",
        PlayerState::Playing => "playing",
        PlayerState::Paused => "paused",
        PlayerState::Error => "error",
    }
}
