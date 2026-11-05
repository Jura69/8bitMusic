// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BackendKind, Candidate, DsdMode, FileOutput, NegotiateCtx, PcmDecoder, SourceFormat,
    SourceKind, negotiate, run_file_with_candidate,
};
use bitmusic_test_fixtures::matrix::{FixtureContainer, odd_bit_lossless_matrix};
use std::sync::atomic::Ordering;

#[test]
fn odd_and_8bit_lossless_matrix_all_valid_containers_match_dual_oracles() {
    let fixtures = odd_bit_lossless_matrix();
    assert_eq!(fixtures.len(), 8);

    let ctx = NegotiateCtx {
        backend: BackendKind::File,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
        device_is_wrapper: false,
    };

    for fix in fixtures {
        let dec = PcmDecoder::open(&fix.path, true).expect("open odd-bit fixture");
        let src_fmt = SourceFormat {
            rate: fix.spec.sample_rate,
            channels: fix.spec.channels,
            kind: SourceKind::Pcm {
                bits: fix.spec.stream_bits(),
            },
        };
        assert_eq!(dec.source_format(), src_fmt);
        let candidates = negotiate(&src_fmt, &ctx).expect("negotiate odd-bit lossless");
        assert!(!candidates.is_empty());
        let is_24_in_32 =
            |c: &Candidate| c.format.container_bytes == 4 && c.format.valid_bits == 24;
        let last = candidates.len() - 1;
        for (i, c) in candidates.iter().enumerate() {
            let allowed = i == last && fix.spec.stream_bits() <= 24;
            assert!(
                !is_24_in_32(c) || allowed,
                "24-in-32 only last and only for <= 24-bit"
            );
        }

        for cand in candidates {
            assert!(cand.bit_perfect_possible);

            let mut out = FileOutput::lockstep();
            let rep = run_file_with_candidate(&fix.path, cand, &mut out, true, None)
                .unwrap_or_else(|e| {
                    panic!(
                        "pipeline failed for {} ({:?}): {e}",
                        fix.spec.name, cand.format
                    )
                });

            let tap = rep.session.tap.expect("hash tap must be present");
            assert_eq!(
                tap.data_frames, fix.frames as u64,
                "frame count mismatch for {} in {:?}",
                fix.spec.name, cand.format
            );
            assert_eq!(
                tap.padding_violations, 0,
                "padding violations for {} in {:?}",
                fix.spec.name, cand.format
            );
            assert_eq!(tap.marker_violations, 0);
            assert_eq!(
                tap.silence_inside_data, 0,
                "unexpected silence inside data for {} in {:?}",
                fix.spec.name, cand.format
            );
            assert_eq!(rep.shared.underruns.load(Ordering::Relaxed), 0);
            assert_eq!(rep.shared.error_code.load(Ordering::Relaxed), 0);

            assert_eq!(
                tap.md5_native, fix.expected_prng_md5,
                "PRNG oracle MD5 mismatch for {} in {:?}",
                fix.spec.name, cand.format
            );

            if fix.spec.container == FixtureContainer::Flac {
                let flac_md5 = fix
                    .streaminfo_md5
                    .expect("FLAC fixture must have STREAMINFO MD5");
                assert_eq!(
                    tap.md5_native, flac_md5,
                    "FLAC STREAMINFO MD5 mismatch for {} in {:?}",
                    fix.spec.name, cand.format
                );
                assert_eq!(rep.streaminfo_md5, Some(flac_md5));
            }
        }
    }
}
