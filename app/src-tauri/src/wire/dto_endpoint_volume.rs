// SPDX-License-Identifier: GPL-3.0-or-later

use crate::settings::endpoint_volume_settings::EndpointLockChoice;
use bitmusic_engine_core::EndpointVolumeIntegrity;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EndpointVolumeStatusDto {
    pub endpoint_id: Option<String>,
    pub name: Option<String>,
    pub percent: Option<u8>,
    pub muted: bool,
    pub integrity: String,
    pub lock: String,
    pub consent_required: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndpointChoiceDto {
    pub id: String,
    pub name: String,
}

#[must_use]
pub const fn integrity_str(i: EndpointVolumeIntegrity) -> &'static str {
    match i {
        EndpointVolumeIntegrity::NotMonitored => "not_monitored",
        EndpointVolumeIntegrity::NotApplicable => "not_applicable",
        EndpointVolumeIntegrity::Untouched => "untouched",
        EndpointVolumeIntegrity::Unverified => "unverified",
        EndpointVolumeIntegrity::Altered => "altered",
    }
}

#[must_use]
pub const fn lock_str(lock: Option<EndpointLockChoice>) -> &'static str {
    match lock {
        Some(EndpointLockChoice::Locked) => "locked",
        Some(EndpointLockChoice::Unlocked) => "unlocked",
        None => "unset",
    }
}
