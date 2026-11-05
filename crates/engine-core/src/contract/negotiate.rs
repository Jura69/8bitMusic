// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{
    BackendKind, DeviceFormat, DsdMode, Encoding, SourceFormat, SourceKind,
};
use std::fmt;

pub const MAX_DOP_PCM_RATE_HZ: u32 = 768_000;

/// Context provided by the player/device manager when negotiating output format candidates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegotiateCtx {
    pub backend: BackendKind,
    pub dsd_mode: DsdMode,
    pub dop_enabled_for_device: bool,
    /// The device is a known ASIO wrapper (ASIO4ALL, FlexASIO, ...) that may route audio through
    /// the Windows mixer: DSD (DoP or native) is refused before the device is opened.
    pub device_is_wrapper: bool,
}

/// An ordered format candidate returned by `negotiate`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate {
    pub format: DeviceFormat,
    pub bit_perfect_possible: bool,
}

/// Reason why format negotiation could not produce any valid candidate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NegotiateError {
    DsdRateRequiresNativeAsio,
    DopNotEnabledForDevice,
    UnsupportedChannelCount,
    UnsupportedBitDepth {
        bits: u8,
    },
    /// DSD needs a verified exclusive path; refused on ASIO wrappers (and on shared mode).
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

/// Produces the ordered list of `Candidate` device formats for `src` under `ctx`.
/// `24-in-32` (`container_bytes = 4, valid_bits = 24`) is only ever the last candidate, and only
/// for PCM sources of at most 24 bits and for DoP; 25..=32-bit sources never get it.
/// DSD (DoP or native) is refused with `DsdRequiresExclusive` on ASIO wrappers and on
/// `BackendKind::WasapiShared`, before any candidate is produced.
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
