// SPDX-License-Identifier: GPL-3.0-or-later

use crate::format::{BackendKind, DeviceFormat, DsdMode, Encoding, SourceFormat, SourceKind};
use std::fmt;

pub const MAX_DOP_PCM_RATE_HZ: u32 = 768_000;

/// Context provided by the player/device manager when negotiating output format candidates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NegotiateCtx {
    pub backend: BackendKind,
    pub dsd_mode: DsdMode,
    pub dop_enabled_for_device: bool,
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
/// Never produces `container_bytes = 4, valid_bits = 24` (`24-in-32`).
pub fn negotiate(src: &SourceFormat, ctx: &NegotiateCtx) -> Result<Vec<Candidate>, NegotiateError> {
    if src.channels == 0 || src.channels > 8 {
        return Err(NegotiateError::UnsupportedChannelCount);
    }
    let (r, ch) = (src.rate, src.channels);

    match src.kind {
        SourceKind::Pcm { bits } => match bits {
            16 => Ok(vec![
                cand(r, ch, 2, 16, Encoding::Pcm, true),
                cand(r, ch, 4, 32, Encoding::Pcm, true),
            ]),
            24 => Ok(vec![
                cand(r, ch, 3, 24, Encoding::Pcm, true),
                cand(r, ch, 4, 32, Encoding::Pcm, true),
            ]),
            32 => Ok(vec![cand(r, ch, 4, 32, Encoding::Pcm, true)]),
            _ => Err(NegotiateError::UnsupportedChannelCount),
        },
        SourceKind::Float { .. } | SourceKind::Lossy => Ok(vec![
            cand(r, ch, 4, 32, Encoding::Pcm, false),
            cand(r, ch, 3, 24, Encoding::Pcm, false),
        ]),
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
            }
            if out.is_empty() {
                Err(NegotiateError::DopNotEnabledForDevice)
            } else {
                Ok(out)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negotiate_24bit_and_dsd_rules() {
        let s24 = SourceFormat {
            rate: 96_000,
            channels: 2,
            kind: SourceKind::Pcm { bits: 24 },
        };
        let wasapi_ctx = NegotiateCtx {
            backend: BackendKind::WasapiExclusive,
            dsd_mode: DsdMode::Dop,
            dop_enabled_for_device: false,
        };
        let cands = negotiate(&s24, &wasapi_ctx).expect("24-bit");
        assert_eq!(cands.len(), 2);
        assert_eq!(
            (cands[0].format.container_bytes, cands[0].format.valid_bits),
            (3, 24)
        );
        assert_eq!(
            (cands[1].format.container_bytes, cands[1].format.valid_bits),
            (4, 32)
        );
        assert!(
            cands
                .iter()
                .all(|c| !(c.format.container_bytes == 4 && c.format.valid_bits == 24))
        );

        let dsd512 = SourceFormat {
            rate: 22_579_200,
            channels: 2,
            kind: SourceKind::Dsd {
                dsd_rate_hz: 22_579_200,
            },
        };
        let dop_ctx = NegotiateCtx {
            dop_enabled_for_device: true,
            ..wasapi_ctx
        };
        assert_eq!(
            negotiate(&dsd512, &dop_ctx),
            Err(NegotiateError::DsdRateRequiresNativeAsio)
        );

        let dsd64 = SourceFormat {
            rate: 2_822_400,
            channels: 2,
            kind: SourceKind::Dsd {
                dsd_rate_hz: 2_822_400,
            },
        };
        assert_eq!(
            negotiate(&dsd64, &wasapi_ctx),
            Err(NegotiateError::DopNotEnabledForDevice)
        );

        let asio_ctx = NegotiateCtx {
            backend: BackendKind::Asio,
            dsd_mode: DsdMode::Native,
            dop_enabled_for_device: true,
        };
        let dsd_cands = negotiate(&dsd64, &asio_ctx).expect("asio dsd64");
        assert_eq!(dsd_cands.len(), 3);
        assert_eq!(dsd_cands[0].format.encoding, Encoding::NativeDsd);
        assert_eq!(dsd_cands[1].format.encoding, Encoding::Dop);
        assert_eq!(dsd_cands[2].format.encoding, Encoding::Dop);
    }
}
