// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{
    BackendKind, DeviceFormat, DsdMode, Encoding, SourceFormat, SourceKind,
};
use std::fmt;

pub const MAX_DOP_PCM_RATE_HZ: u32 = 768_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegotiateCtx {
    pub backend: BackendKind,
    pub dsd_mode: DsdMode,
    pub dop_enabled_for_device: bool,
    pub device_is_wrapper: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub format: DeviceFormat,
    pub bit_perfect_possible: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegotiateError {
    DsdRateRequiresNativeAsio,
    DopNotEnabledForDevice,
    UnsupportedChannelCount,
    UnsupportedBitDepth { bits: u8 },
    DsdRequiresExclusive,
}

impl fmt::Display for NegotiateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DsdRateRequiresNativeAsio => {
                write!(
                    f,
                    "DSD rate exceeds DoP ceiling (768 kHz) and requires Native DSD"
                )
            }
            Self::DopNotEnabledForDevice => write!(f, "DoP is not enabled for this device"),
            Self::UnsupportedChannelCount => write!(f, "unsupported channel count"),
            Self::UnsupportedBitDepth { bits } => write!(f, "unsupported PCM bit depth: {bits}"),
            Self::DsdRequiresExclusive => write!(f, "DSD requires a verified exclusive output"),
        }
    }
}

impl std::error::Error for NegotiateError {}

const fn cand(rate: u32, ch: u16, cb: u8, vb: u8, enc: Encoding, bp: bool) -> Candidate {
    Candidate {
        format: DeviceFormat {
            rate,
            channels: ch,
            container_bytes: cb,
            valid_bits: vb,
            encoding: enc,
        },
        bit_perfect_possible: bp,
    }
}

pub fn negotiate(src: &SourceFormat, ctx: &NegotiateCtx) -> Result<Vec<Candidate>, NegotiateError> {
    if let SourceKind::Pcm { bits } = src.kind
        && (bits == 0 || bits > 32)
    {
        return Err(NegotiateError::UnsupportedBitDepth { bits });
    }
    if src.channels == 0 || src.channels > 8 {
        return Err(NegotiateError::UnsupportedChannelCount);
    }
    let (r, ch) = (src.rate, src.channels);

    match src.kind {
        SourceKind::Pcm { bits } => match bits {
            1..=16 => Ok(vec![
                cand(r, ch, 2, 16, Encoding::Pcm, true),
                cand(r, ch, 4, 32, Encoding::Pcm, true),
                cand(r, ch, 4, 24, Encoding::Pcm, true),
            ]),
            17..=24 => Ok(vec![
                cand(r, ch, 3, 24, Encoding::Pcm, true),
                cand(r, ch, 4, 32, Encoding::Pcm, true),
                cand(r, ch, 4, 24, Encoding::Pcm, true),
            ]),
            25..=32 => Ok(vec![cand(r, ch, 4, 32, Encoding::Pcm, true)]),
            bits => Err(NegotiateError::UnsupportedBitDepth { bits }),
        },
        SourceKind::Float { .. } | SourceKind::Lossy => Ok(vec![
            cand(r, ch, 4, 32, Encoding::Pcm, false),
            cand(r, ch, 3, 24, Encoding::Pcm, false),
        ]),
        SourceKind::Dsd { .. }
            if ctx.device_is_wrapper || ctx.backend == BackendKind::WasapiShared =>
        {
            Err(NegotiateError::DsdRequiresExclusive)
        }
        SourceKind::Dsd { dsd_rate_hz } => {
            let mut out = Vec::with_capacity(3);
            if ctx.backend == BackendKind::Asio && ctx.dsd_mode == DsdMode::Native {
                out.push(cand(dsd_rate_hz, ch, 1, 8, Encoding::NativeDsd, true));
            }
            let dop_rate = dsd_rate_hz / 16;
            if dop_rate > MAX_DOP_PCM_RATE_HZ {
                return if out.is_empty() {
                    Err(NegotiateError::DsdRateRequiresNativeAsio)
                } else {
                    Ok(out)
                };
            }
            if ctx.dop_enabled_for_device {
                out.push(cand(dop_rate, ch, 3, 24, Encoding::Dop, true));
                out.push(cand(dop_rate, ch, 4, 32, Encoding::Dop, true));
                out.push(cand(dop_rate, ch, 4, 24, Encoding::Dop, true));
            }
            if out.is_empty() {
                Err(NegotiateError::DopNotEnabledForDevice)
            } else {
                Ok(out)
            }
        }
    }
}
