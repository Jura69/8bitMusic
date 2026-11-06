// SPDX-License-Identifier: GPL-3.0-or-later

use crate::settings::endpoint_volume_settings::EndpointLockChoice;
use bitmusic_engine_core::EndpointVolumeIntegrity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndpointReading {
    pub percent: u8,
    pub muted: bool,
    pub unity: bool,
}

pub trait EndpointVolumeAccess {
    fn read(&mut self, endpoint_id: &str) -> Result<EndpointReading, String>;
    fn pin(&mut self, endpoint_id: &str) -> Result<EndpointReading, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GuardDevice {
    NotApplicable,
    Unmatched,
    Endpoint(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardEvent {
    Reverted {
        previous_percent: u8,
        previous_muted: bool,
    },
    ConsentRequired {
        percent: u8,
        muted: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GuardOutcome {
    pub integrity: EndpointVolumeIntegrity,
    pub reading: Option<EndpointReading>,
    pub event: Option<GuardEvent>,
    pub persist_lock: Option<EndpointLockChoice>,
}

impl GuardOutcome {
    const fn only(integrity: EndpointVolumeIntegrity) -> Self {
        Self {
            integrity,
            reading: None,
            event: None,
            persist_lock: None,
        }
    }
}

pub fn guard_step(
    device: &GuardDevice,
    lock: Option<EndpointLockChoice>,
    access: &mut dyn EndpointVolumeAccess,
) -> GuardOutcome {
    let id = match device {
        GuardDevice::NotApplicable => {
            return GuardOutcome::only(EndpointVolumeIntegrity::NotApplicable);
        }
        GuardDevice::Unmatched => return GuardOutcome::only(EndpointVolumeIntegrity::Unverified),
        GuardDevice::Endpoint(id) => id.as_str(),
    };
    let Ok(r) = access.read(id) else {
        return GuardOutcome::only(EndpointVolumeIntegrity::Unverified);
    };
    if r.unity {
        return GuardOutcome {
            integrity: EndpointVolumeIntegrity::Untouched,
            reading: Some(r),
            event: None,
            persist_lock: lock.is_none().then_some(EndpointLockChoice::Locked),
        };
    }
    let mut out = GuardOutcome {
        integrity: EndpointVolumeIntegrity::Altered,
        reading: Some(r),
        event: None,
        persist_lock: None,
    };
    match lock {
        Some(EndpointLockChoice::Unlocked) => {}
        None => {
            out.event = Some(GuardEvent::ConsentRequired {
                percent: r.percent,
                muted: r.muted,
            });
        }
        Some(EndpointLockChoice::Locked) => {
            out.event = Some(GuardEvent::Reverted {
                previous_percent: r.percent,
                previous_muted: r.muted,
            });
            if let Ok(after) = access.pin(id) {
                out.reading = Some(after);
            }
        }
    }
    out
}
