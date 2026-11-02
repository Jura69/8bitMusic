// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BackendKind, DsdMode, FileOutput, NegotiateCtx, SourceFormat, SourceKind, negotiate,
    run_file_with_candidate,
};
use bitmusic_test_fixtures::{
    COMMITTED_ALAC_16_44100_FRAMES, COMMITTED_ALAC_16_44100_SEED, COMMITTED_ALAC_24_96000_FRAMES,
    COMMITTED_ALAC_24_96000_SEED, COMMITTED_FLAC_16_44100_FRAMES, COMMITTED_FLAC_16_44100_SEED,
    COMMITTED_FLAC_24_96000_FRAMES, COMMITTED_FLAC_24_96000_SEED, committed_fixtures_dir,
    flac_cli::read_flac_streaminfo_md5,
    matrix::{FixtureContainer, lossless_matrix},
    prng::compute_native_pcm_md5,
    signal::prng_full_scale_signal,
};
use std::sync::atomic::Ordering;
use std::thread;

#[test]
fn lossless_11_file_matrix_all_valid_containers_match_dual_oracles() {
    let fixtures = lossless_matrix();
    assert_eq!(fixtures.len(), 11);

    let ctx = NegotiateCtx {
        backend: BackendKind::File,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: true,
    };

    for fix in fixtures {
        let src_fmt = SourceFormat {
            rate: fix.spec.sample_rate,
            channels: fix.spec.channels,
            kind: SourceKind::Pcm {
                bits: fix.spec.bits,
            },
        };
        let candidates = negotiate(&src_fmt, &ctx).expect("negotiate lossless matrix spec");
        assert!(!candidates.is_empty());

        for cand in candidates {
            assert!(cand.bit_perfect_possible);
            let mut out = FileOutput::lockstep();
            let report = run_file_with_candidate(&fix.path, cand, &mut out, true, None)
                .unwrap_or_else(|e| panic!("pipeline failed for {}: {e}", fix.spec.name));
            let tap = report.session.tap.expect("hash_tap enabled");

            assert_eq!(tap.md5_native, fix.expected_prng_md5, "{}", fix.spec.name);
            if fix.spec.container == FixtureContainer::Flac {
                let flac_md5 = fix.streaminfo_md5.expect("FLAC STREAMINFO MD5");
                assert_eq!(tap.md5_native, flac_md5, "{}", fix.spec.name);
                assert_eq!(report.streaminfo_md5, Some(flac_md5), "{}", fix.spec.name);
            }

            assert_eq!(tap.data_frames, fix.frames as u64);
            assert_eq!(tap.padding_violations, 0);
            assert_eq!(tap.marker_violations, 0);
            assert_eq!(tap.silence_inside_data, 0);
            assert_eq!(report.shared.underruns.load(Ordering::Relaxed), 0);
            assert_eq!(report.shared.padding_violations.load(Ordering::Relaxed), 0);
            assert!(report.shared.drained.load(Ordering::Acquire));
        }
    }
}

#[test]
fn committed_lossless_flac_and_alac_fixtures_match_oracles() {
    let dir = committed_fixtures_dir();
    let ctx = NegotiateCtx {
        backend: BackendKind::File,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: true,
    };

    let cases: [(&str, u32, u8, u64, usize, bool); 4] = [
        (
            "flac_16_44100.flac",
            44_100,
            16,
            COMMITTED_FLAC_16_44100_SEED,
            COMMITTED_FLAC_16_44100_FRAMES,
            true,
        ),
        (
            "flac_24_96000.flac",
            96_000,
            24,
            COMMITTED_FLAC_24_96000_SEED,
            COMMITTED_FLAC_24_96000_FRAMES,
            true,
        ),
        (
            "alac_16_44100.m4a",
            44_100,
            16,
            COMMITTED_ALAC_16_44100_SEED,
            COMMITTED_ALAC_16_44100_FRAMES,
            false,
        ),
        (
            "alac_24_96000.m4a",
            96_000,
            24,
            COMMITTED_ALAC_24_96000_SEED,
            COMMITTED_ALAC_24_96000_FRAMES,
            false,
        ),
    ];

    for (file_name, rate, bits, seed, frames, is_flac) in cases {
        let path = dir.join(file_name);
        assert!(path.is_file(), "missing {}", path.display());
        assert!(dir.join(format!("{file_name}.sha256")).is_file());

        let expected_md5 = prng_md5(seed, frames, bits);
        if is_flac {
            let hdr_md5 = read_flac_streaminfo_md5(&path).expect("read committed flac md5");
            assert_eq!(hdr_md5, expected_md5);
        }

        let src_fmt = SourceFormat {
            rate,
            channels: 2,
            kind: SourceKind::Pcm { bits },
        };
        for cand in negotiate(&src_fmt, &ctx).expect("negotiate committed lossless") {
            let mut out = FileOutput::lockstep();
            let rep = run_file_with_candidate(&path, cand, &mut out, true, None)
                .unwrap_or_else(|e| panic!("failed on committed {file_name}: {e}"));
            let tap = rep.session.tap.expect("tap");
            assert_eq!(tap.md5_native, expected_md5, "MD5 mismatch on {file_name}");
            assert_eq!(tap.data_frames, frames as u64);
            assert_eq!(tap.padding_violations, 0);
            assert_eq!(tap.silence_inside_data, 0);
            assert_eq!(rep.shared.underruns.load(Ordering::Relaxed), 0);
        }
    }
}

fn prng_md5(seed: u64, frames: usize, bits: u8) -> [u8; 16] {
    compute_native_pcm_md5(&prng_full_scale_signal(seed, frames, 2, bits), bits)
}

#[test]
fn concurrent_16bit_and_24bit_4b32_sessions_20_rounds_no_race() {
    let dir = committed_fixtures_dir();
    let (path16, path24) = (
        dir.join("flac_16_44100.flac"),
        dir.join("flac_24_96000.flac"),
    );
    let md5_16 = prng_md5(
        COMMITTED_FLAC_16_44100_SEED,
        COMMITTED_FLAC_16_44100_FRAMES,
        16,
    );
    let md5_24 = prng_md5(
        COMMITTED_FLAC_24_96000_SEED,
        COMMITTED_FLAC_24_96000_FRAMES,
        24,
    );
    let ctx = NegotiateCtx {
        backend: BackendKind::File,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
    };
    let s16 = SourceFormat {
        rate: 44_100,
        channels: 2,
        kind: SourceKind::Pcm { bits: 16 },
    };
    let s24 = SourceFormat {
        rate: 96_000,
        channels: 2,
        kind: SourceKind::Pcm { bits: 24 },
    };
    let cand16 = negotiate(&s16, &ctx).expect("negotiate 16")[1];
    let cand24 = negotiate(&s24, &ctx).expect("negotiate 24")[1];
    assert_eq!(
        (cand16.format.container_bytes, cand24.format.container_bytes),
        (4, 4)
    );

    for _ in 0..25 {
        let (p16, p24) = (path16.clone(), path24.clone());
        let t16 = thread::spawn(move || {
            let mut out = FileOutput::lockstep();
            run_file_with_candidate(&p16, cand16, &mut out, true, None).expect("16-bit 4B/32")
        });
        let t24 = thread::spawn(move || {
            let mut out = FileOutput::lockstep();
            run_file_with_candidate(&p24, cand24, &mut out, true, None).expect("24-bit 4B/32")
        });
        let rep16 = t16.join().expect("join 16").session.tap.expect("tap 16");
        let rep24 = t24.join().expect("join 24").session.tap.expect("tap 24");
        assert_eq!(rep16.md5_native, md5_16);
        assert_eq!(rep24.md5_native, md5_24);
        assert_eq!((rep16.padding_violations, rep24.padding_violations), (0, 0));
    }
}
