// SPDX-License-Identifier: GPL-3.0-or-later

//! Serializable IPC data transfer objects (`DTO`s) for Tauri commands, channels, and events.

use crate::wire::bit_perfect_reason_translation::translate_bit_perfect_reason;
pub use crate::wire::dto_library::{
    AlbumDto, ArtistDto, FolderDto, QuarantinedTrackDto, TrackDto, TrackFilterDto, TracksPageDto,
};
pub use crate::wire::dto_snapshot::{
    OutputDeviceDto, PlayerSnapshotDto, PlaylistDto, PlaylistItemDto, ScanReportDto,
};
pub use crate::wire::incompat_payload::{IncompatPayload, ReconnectPromptDto};
use bitmusic_engine_core::{BitPerfectStatus, PlayerState, VolumeCaps, VolumeLockReason};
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

#[must_use]
pub const fn player_state_str(st: PlayerState) -> &'static str {
    match st {
        PlayerState::Stopped => "stopped",
        PlayerState::Playing => "playing",
        PlayerState::Paused => "paused",
        PlayerState::Error => "error",
    }
}
