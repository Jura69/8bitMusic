// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat, Encoding, SourceFormat, SourceKind};
use crate::contract::negotiate::MAX_DOP_PCM_RATE_HZ;
use crate::decode::dsd::dsd_decoder::is_valid_dsd_rate;
use crate::decode::endpoint_volume_integrity::EndpointVolumeIntegrity;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotBitPerfectReason {
    NoActiveSession,
    NonExclusiveBackend,
    LossyTransport,
    UnverifiedAsioWrapper,
    LossySource,
    FloatSource,
    FormatMismatch,
    Underrun { count: u64 },
    SilenceInsideData { frames: u64 },
    WriteFailures { count: u64 },
    PaddingViolation { count: u64 },
    DopMarkerViolation { count: u64 },
    EndpointVolumeAltered,
    EndpointVolumeUnverified,
}

pub type NonBitPerfectReason = NotBitPerfectReason;

impl NotBitPerfectReason {
    #[must_use]
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NoActiveSession => "NO_ACTIVE_SESSION",
            Self::NonExclusiveBackend => "NON_EXCLUSIVE_BACKEND",
            Self::LossyTransport => "LOSSY_TRANSPORT",
            Self::UnverifiedAsioWrapper => "UNVERIFIED_ASIO_WRAPPER",
            Self::LossySource => "LOSSY_SOURCE",
            Self::FloatSource => "FLOAT_SOURCE",
            Self::FormatMismatch => "FORMAT_MISMATCH",
            Self::Underrun { .. } => "UNDERRUN",
            Self::SilenceInsideData { .. } => "SILENCE_INSIDE_DATA",
            Self::WriteFailures { .. } => "WRITE_FAILURES",
            Self::PaddingViolation { .. } => "PADDING_VIOLATION",
            Self::DopMarkerViolation { .. } => "DOP_MARKER_VIOLATION",
            Self::EndpointVolumeAltered => "ENDPOINT_VOLUME_ALTERED",
            Self::EndpointVolumeUnverified => "ENDPOINT_VOLUME_UNVERIFIED",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitPerfectStatus {
    pub ok: bool,
    pub reasons: Vec<NotBitPerfectReason>,
    pub software_volume_untouched: bool,
    pub dsp_bypassed: bool,
}

impl BitPerfectStatus {
    #[must_use]
    pub const fn bit_perfect() -> Self {
        Self {
            ok: true,
            reasons: Vec::new(),
            software_volume_untouched: true,
            dsp_bypassed: true,
        }
    }

    #[must_use]
    pub fn not_bit_perfect(reason: NotBitPerfectReason) -> Self {
        Self {
            ok: false,
            reasons: vec![reason],
            software_volume_untouched: true,
            dsp_bypassed: true,
        }
    }

    #[must_use]
    pub fn from_reasons(reasons: Vec<NotBitPerfectReason>) -> Self {
        Self {
            ok: reasons.is_empty(),
            reasons,
            software_volume_untouched: true,
            dsp_bypassed: true,
        }
    }
}

impl Default for BitPerfectStatus {
    fn default() -> Self {
        Self::not_bit_perfect(NotBitPerfectReason::NoActiveSession)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BitPerfectInput {
    pub backend: BackendKind,
    pub source_format: Option<SourceFormat>,
    pub device_format: Option<DeviceFormat>,
    pub track_underruns: u64,
    pub silence_inside_data: u64,
    pub write_failures: u64,
    pub padding_violations: u64,
    pub marker_violations: u64,
    pub lossy_transport: bool,
    pub unverified_asio_wrapper: bool,
    pub endpoint_volume: EndpointVolumeIntegrity,
}

#[must_use]
pub fn is_format_bit_perfect_match(src: &SourceFormat, dev: &DeviceFormat) -> bool {
    if src.channels == 0 || src.channels > 8 || dev.channels != src.channels {
        return false;
    }
    let cv = (dev.container_bytes, dev.valid_bits);
    match src.kind {
        SourceKind::Pcm { bits } => {
            if dev.encoding != Encoding::Pcm || dev.rate != src.rate {
                return false;
            }
            match bits {
                1..=16 => matches!(cv, (2, 16) | (4, 32) | (4, 24)),
                17..=24 => matches!(cv, (3, 24) | (4, 32) | (4, 24)),
                25..=32 => matches!(cv, (4, 32)),
                _ => false,
            }
        }
        SourceKind::Dsd { dsd_rate_hz } => {
            if src.rate != dsd_rate_hz || !is_valid_dsd_rate(dsd_rate_hz) {
                return false;
            }
            match dev.encoding {
                Encoding::NativeDsd => dev.rate == dsd_rate_hz && matches!(cv, (1, 8)),
                Encoding::Dop => {
                    let dop_rate = dsd_rate_hz / 16;
                    dev.rate == dop_rate
                        && dop_rate <= MAX_DOP_PCM_RATE_HZ
                        && matches!(cv, (3, 24) | (4, 32) | (4, 24))
                }
                Encoding::Pcm => false,
            }
        }
        SourceKind::Lossy | SourceKind::Float { .. } => {
            dev.encoding == Encoding::Pcm && dev.rate == src.rate && matches!(cv, (4, 32) | (3, 24))
        }
    }
}

#[must_use]
pub fn evaluate_bit_perfect_status(input: &BitPerfectInput) -> BitPerfectStatus {
    let (Some(src), Some(dev)) = (input.source_format, input.device_format) else {
        return BitPerfectStatus::not_bit_perfect(NotBitPerfectReason::NoActiveSession);
    };
    let mut r = Vec::new();
    if matches!(
        input.backend,
        BackendKind::File | BackendKind::Null | BackendKind::WasapiShared
    ) {
        r.push(NotBitPerfectReason::NonExclusiveBackend);
    }
    if input.lossy_transport {
        r.push(NotBitPerfectReason::LossyTransport);
    }
    if input.unverified_asio_wrapper {
        r.push(NotBitPerfectReason::UnverifiedAsioWrapper);
    }
    match src.kind {
        SourceKind::Lossy => r.push(NotBitPerfectReason::LossySource),
        SourceKind::Float { .. } => r.push(NotBitPerfectReason::FloatSource),
        SourceKind::Pcm { .. } | SourceKind::Dsd { .. } => {}
    }
    if !is_format_bit_perfect_match(&src, &dev) {
        r.push(NotBitPerfectReason::FormatMismatch);
    }
    if let count @ 1.. = input.track_underruns {
        r.push(NotBitPerfectReason::Underrun { count });
    }
    if let frames @ 1.. = input.silence_inside_data {
        r.push(NotBitPerfectReason::SilenceInsideData { frames });
    }
    if let count @ 1.. = input.write_failures {
        r.push(NotBitPerfectReason::WriteFailures { count });
    }
    if let count @ 1.. = input.padding_violations {
        r.push(NotBitPerfectReason::PaddingViolation { count });
    }
    if let count @ 1.. = input.marker_violations {
        r.push(NotBitPerfectReason::DopMarkerViolation { count });
    }
    if let Some(reason) = input.endpoint_volume.reason() {
        r.push(reason);
    }
    BitPerfectStatus::from_reasons(r)
}
