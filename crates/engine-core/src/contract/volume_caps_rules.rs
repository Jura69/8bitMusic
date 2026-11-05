// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::output::OutputError;

/// Hardware support bitmask flag for endpoint volume (`ENDPOINT_HARDWARE_SUPPORT_VOLUME`).
pub const ENDPOINT_HARDWARE_SUPPORT_VOLUME: u32 = 0x0000_0001;

/// Hardware support bitmask flag for endpoint mute (`ENDPOINT_HARDWARE_SUPPORT_MUTE`).
pub const ENDPOINT_HARDWARE_SUPPORT_MUTE: u32 = 0x0000_0002;

/// Minimum dB span (`max_db - min_db`) required to enable hardware volume control.
/// Devices with narrower spans (such as SHANLING ONIX Alpha XI1 at ~0.25 dB) are locked at 100%.
pub const MIN_HARDWARE_VOLUME_SPAN_DB: f32 = 20.0;

/// Reason why hardware volume is locked at 100% (0 dB).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VolumeLockReason {
    /// ASIO protocol has no standard hardware volume control interface.
    AsioNoVolume,
    /// Endpoint does not report `ENDPOINT_HARDWARE_SUPPORT_VOLUME` or reports invalid range/step.
    NoHardwareVolume,
    /// Endpoint reports hardware volume support, but the dB range is narrower than 20.0 dB.
    RangeTooSmall {
        min_db: f32,
        max_db: f32,
        span_db: f32,
    },
    /// Software/test backend (`FileOutput` or `NullOutput`) without hardware volume.
    NonHardwareBackend,
    /// Output format does not allow volume control.
    UnsupportedFormat,
}

/// Hardware volume capabilities of an output backend.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VolumeCaps {
    /// Volume is locked at 100% (0 dB); the application never touches device volume level.
    Locked { reason: VolumeLockReason },
    /// True hardware volume control is supported with a usable dB range (`>= 20.0 dB`).
    Hardware {
        min_db: f32,
        max_db: f32,
        step_db: f32,
    },
}

/// Alias for `VolumeCaps` for callers referring to `VolumeControlInfo`.
pub type VolumeControlInfo = VolumeCaps;

impl VolumeCaps {
    #[must_use]
    pub const fn is_locked(&self) -> bool {
        matches!(self, Self::Locked { .. })
    }

    #[must_use]
    pub const fn is_hardware(&self) -> bool {
        matches!(self, Self::Hardware { .. })
    }
}

impl Default for VolumeCaps {
    fn default() -> Self {
        Self::Locked {
            reason: VolumeLockReason::NonHardwareBackend,
        }
    }
}

/// Pure decision rule determining `VolumeCaps` from `IAudioEndpointVolume` hardware support flags
/// and dB range (`min_db`, `max_db`, `step_db`).
///
/// Hardware volume is enabled ONLY when `(support_flags & ENDPOINT_HARDWARE_SUPPORT_VOLUME) != 0`,
/// all parameters are finite with `step_db > 0.0`, and `(max_db - min_db) >= 20.0`.
/// `max_db` is clamped to `0.0` first, so the app never boosts above unity gain and the span
/// counts only the usable attenuation range.
#[must_use]
pub fn decide_volume_caps(
    support_flags: u32,
    min_db: f32,
    max_db: f32,
    step_db: f32,
) -> VolumeCaps {
    if (support_flags & ENDPOINT_HARDWARE_SUPPORT_VOLUME) == 0 {
        return VolumeCaps::Locked {
            reason: VolumeLockReason::NoHardwareVolume,
        };
    }
    let max_db = max_db.min(0.0);
    if !min_db.is_finite() || !max_db.is_finite() || max_db < min_db {
        return VolumeCaps::Locked {
            reason: VolumeLockReason::NoHardwareVolume,
        };
    }
    let span_db = max_db - min_db;
    if span_db < MIN_HARDWARE_VOLUME_SPAN_DB {
        return VolumeCaps::Locked {
            reason: VolumeLockReason::RangeTooSmall {
                min_db,
                max_db,
                span_db,
            },
        };
    }
    if !step_db.is_finite() || step_db <= 0.0 {
        return VolumeCaps::Locked {
            reason: VolumeLockReason::NoHardwareVolume,
        };
    }
    VolumeCaps::Hardware {
        min_db,
        max_db,
        step_db,
    }
}

/// Validates and clamps a requested hardware volume `db` against `caps`.
/// Returns `Err(OutputError::VolumeLocked)` if volume is locked.
pub fn clamp_hardware_volume(caps: &VolumeCaps, requested_db: f32) -> Result<f32, OutputError> {
    match *caps {
        VolumeCaps::Locked { .. } => Err(OutputError::VolumeLocked),
        VolumeCaps::Hardware { min_db, max_db, .. } => {
            if !requested_db.is_finite() {
                return Err(OutputError::InvalidState("volume dB must be finite"));
            }
            Ok(requested_db.clamp(min_db, max_db))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xi1_narrow_span_locks_with_range_too_small() {
        let caps = decide_volume_caps(0x3, -0.248, 0.0, 0.00195);
        match caps {
            VolumeCaps::Locked {
                reason:
                    VolumeLockReason::RangeTooSmall {
                        min_db,
                        max_db,
                        span_db,
                    },
            } => {
                assert!((min_db - (-0.248)).abs() < 1e-5);
                assert!((max_db - 0.0).abs() < 1e-5);
                assert!((span_db - 0.248).abs() < 1e-5);
            }
            other => panic!("expected RangeTooSmall for XI1, got {other:?}"),
        }
        assert_eq!(
            clamp_hardware_volume(&caps, 0.0),
            Err(OutputError::VolumeLocked)
        );
    }

    #[test]
    fn wide_hardware_span_enables_hardware_volume_and_clamps() {
        let caps = decide_volume_caps(ENDPOINT_HARDWARE_SUPPORT_VOLUME, -60.0, 0.0, 0.5);
        assert_eq!(
            caps,
            VolumeCaps::Hardware {
                min_db: -60.0,
                max_db: 0.0,
                step_db: 0.5,
            }
        );
        assert_eq!(clamp_hardware_volume(&caps, -12.5), Ok(-12.5));
        assert_eq!(clamp_hardware_volume(&caps, -99.0), Ok(-60.0));
        assert_eq!(clamp_hardware_volume(&caps, 6.0), Ok(0.0));
        let boost = decide_volume_caps(ENDPOINT_HARDWARE_SUPPORT_VOLUME, -60.0, 12.0, 0.5);
        assert!(matches!(boost, VolumeCaps::Hardware { max_db, .. } if max_db == 0.0));
        let narrow = decide_volume_caps(ENDPOINT_HARDWARE_SUPPORT_VOLUME, -10.0, 12.0, 0.5);
        assert!(narrow.is_locked());
    }

    #[test]
    fn missing_flag_or_invalid_step_locks_with_no_hardware_volume() {
        assert_eq!(
            decide_volume_caps(0, -60.0, 0.0, 0.5),
            VolumeCaps::Locked {
                reason: VolumeLockReason::NoHardwareVolume
            }
        );
        assert_eq!(
            decide_volume_caps(ENDPOINT_HARDWARE_SUPPORT_VOLUME, -60.0, 0.0, 0.0),
            VolumeCaps::Locked {
                reason: VolumeLockReason::NoHardwareVolume
            }
        );
    }
}
