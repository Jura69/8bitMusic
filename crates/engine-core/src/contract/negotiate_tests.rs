// SPDX-License-Identifier: GPL-3.0-or-later

//! Unit tests for `negotiate` candidate ordering and DSD rules.

use crate::contract::format::{BackendKind, DsdMode, Encoding, SourceFormat, SourceKind};
use crate::contract::negotiate::{Candidate, NegotiateCtx, NegotiateError, negotiate};

#[test]
fn negotiate_pcm_bit_depths_and_dsd_rules() {
    let wasapi_ctx = NegotiateCtx {
        backend: BackendKind::WasapiExclusive,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
        device_is_wrapper: false,
    };
    let pcm = |bits| SourceFormat {
        rate: 96_000,
        channels: 2,
        kind: SourceKind::Pcm { bits },
    };
    let cv = |c: &Candidate| (c.format.container_bytes, c.format.valid_bits);

    for bits in [4u8, 8, 12, 16] {
        let cands = negotiate(&pcm(bits), &wasapi_ctx).expect("1..=16");
        let got: Vec<_> = cands.iter().map(cv).collect();
        assert_eq!(got, [(2, 16), (4, 32), (4, 24)]);
        assert!(cands.iter().all(|c| c.bit_perfect_possible));
    }
    for bits in [20u8, 24] {
        let cands = negotiate(&pcm(bits), &wasapi_ctx).expect("17..=24");
        let got: Vec<_> = cands.iter().map(cv).collect();
        assert_eq!(got, [(3, 24), (4, 32), (4, 24)]);
    }
    for bits in [28u8, 32] {
        let cands = negotiate(&pcm(bits), &wasapi_ctx).expect("25..=32");
        assert_eq!(cands.len(), 1);
        assert_eq!(cv(&cands[0]), (4, 32));
    }
    for bits in [0u8, 33] {
        let err = Err(NegotiateError::UnsupportedBitDepth { bits });
        assert_eq!(negotiate(&pcm(bits), &wasapi_ctx), err);
    }

    let dsd = |r| SourceFormat {
        rate: r,
        channels: 2,
        kind: SourceKind::Dsd { dsd_rate_hz: r },
    };
    let dop_ctx = NegotiateCtx {
        dop_enabled_for_device: true,
        ..wasapi_ctx
    };
    assert_eq!(
        negotiate(&dsd(22_579_200), &dop_ctx),
        Err(NegotiateError::DsdRateRequiresNativeAsio)
    );
    assert_eq!(
        negotiate(&dsd(2_822_400), &wasapi_ctx),
        Err(NegotiateError::DopNotEnabledForDevice)
    );

    let asio_ctx = NegotiateCtx {
        backend: BackendKind::Asio,
        dsd_mode: DsdMode::Native,
        dop_enabled_for_device: true,
        device_is_wrapper: false,
    };
    let dsd_cands = negotiate(&dsd(2_822_400), &asio_ctx).expect("asio dsd64");
    assert_eq!(dsd_cands[0].format.encoding, Encoding::NativeDsd);
    assert!(
        dsd_cands[1..]
            .iter()
            .all(|c| c.format.encoding == Encoding::Dop)
    );
    let dop: Vec<_> = dsd_cands[1..].iter().map(cv).collect();
    assert_eq!(dop, [(3, 24), (4, 32), (4, 24)]);
}

#[test]
fn wrapper_device_refuses_dop_and_native_dsd_but_keeps_pcm() {
    let ctx = |backend, dsd_mode| NegotiateCtx {
        backend,
        dsd_mode,
        dop_enabled_for_device: true,
        device_is_wrapper: true,
    };
    let dsd64 = SourceFormat {
        rate: 2_822_400,
        channels: 2,
        kind: SourceKind::Dsd {
            dsd_rate_hz: 2_822_400,
        },
    };
    for (backend, mode) in [
        (BackendKind::Asio, DsdMode::Native),
        (BackendKind::Asio, DsdMode::Dop),
        (BackendKind::WasapiExclusive, DsdMode::Dop),
    ] {
        let got = negotiate(&dsd64, &ctx(backend, mode));
        assert_eq!(got, Err(NegotiateError::DsdRequiresExclusive));
    }
    let pcm = SourceFormat {
        rate: 44_100,
        channels: 2,
        kind: SourceKind::Pcm { bits: 16 },
    };
    let pcm_cands = negotiate(&pcm, &ctx(BackendKind::Asio, DsdMode::Native)).expect("pcm");
    assert!(pcm_cands.iter().all(|c| c.format.encoding == Encoding::Pcm));
}

#[test]
fn shared_backend_refuses_dsd_even_for_known_dop_devices() {
    let ctx = NegotiateCtx {
        backend: BackendKind::WasapiShared,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: true,
        device_is_wrapper: false,
    };
    let dsd64 = SourceFormat {
        rate: 2_822_400,
        channels: 2,
        kind: SourceKind::Dsd {
            dsd_rate_hz: 2_822_400,
        },
    };
    assert_eq!(
        negotiate(&dsd64, &ctx),
        Err(NegotiateError::DsdRequiresExclusive)
    );
    let pcm = SourceFormat {
        rate: 192_000,
        channels: 2,
        kind: SourceKind::Pcm { bits: 24 },
    };
    let cands = negotiate(&pcm, &ctx).expect("pcm on shared");
    assert!(cands.iter().all(|c| c.format.encoding == Encoding::Pcm));
}
