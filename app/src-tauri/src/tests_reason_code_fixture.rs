// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::NotBitPerfectReason;

const FRONTEND_REASON_CODES: &str = include_str!("../../src/lib/api/copy/reason-codes.json");

fn every_reason() -> Vec<NotBitPerfectReason> {
    vec![
        NotBitPerfectReason::NoActiveSession,
        NotBitPerfectReason::NonExclusiveBackend,
        NotBitPerfectReason::LossyTransport,
        NotBitPerfectReason::UnverifiedAsioWrapper,
        NotBitPerfectReason::LossySource,
        NotBitPerfectReason::FloatSource,
        NotBitPerfectReason::FormatMismatch,
        NotBitPerfectReason::Underrun { count: 1 },
        NotBitPerfectReason::SilenceInsideData { frames: 1 },
        NotBitPerfectReason::WriteFailures { count: 1 },
        NotBitPerfectReason::PaddingViolation { count: 1 },
        NotBitPerfectReason::DopMarkerViolation { count: 1 },
        NotBitPerfectReason::EndpointVolumeAltered,
        NotBitPerfectReason::EndpointVolumeUnverified,
    ]
}

const fn variant_rank(reason: &NotBitPerfectReason) -> usize {
    match reason {
        NotBitPerfectReason::NoActiveSession => 0,
        NotBitPerfectReason::NonExclusiveBackend => 1,
        NotBitPerfectReason::LossyTransport => 2,
        NotBitPerfectReason::UnverifiedAsioWrapper => 3,
        NotBitPerfectReason::LossySource => 4,
        NotBitPerfectReason::FloatSource => 5,
        NotBitPerfectReason::FormatMismatch => 6,
        NotBitPerfectReason::Underrun { .. } => 7,
        NotBitPerfectReason::SilenceInsideData { .. } => 8,
        NotBitPerfectReason::WriteFailures { .. } => 9,
        NotBitPerfectReason::PaddingViolation { .. } => 10,
        NotBitPerfectReason::DopMarkerViolation { .. } => 11,
        NotBitPerfectReason::EndpointVolumeAltered => 12,
        NotBitPerfectReason::EndpointVolumeUnverified => 13,
    }
}

#[test]
fn every_reason_variant_is_listed_once() {
    let ranks: Vec<usize> = every_reason().iter().map(variant_rank).collect();
    assert_eq!(ranks, (0..ranks.len()).collect::<Vec<_>>());
}

#[test]
fn frontend_reason_code_fixture_matches_engine_codes() {
    let fixture: Vec<String> =
        serde_json::from_str(FRONTEND_REASON_CODES).expect("reason-codes.json là mảng chuỗi");
    let engine: Vec<String> = every_reason()
        .iter()
        .map(|r| r.code().to_string())
        .collect();
    assert_eq!(fixture, engine);
}
