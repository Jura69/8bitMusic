// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BackendKind, DEFAULT_FILE_PERIOD_FRAMES, DsdMode, FileOutput, NegotiateCtx, OutputError,
    PipelineSession, SourceFormat, SourceKind, negotiate, run_file_to_completion,
    run_file_with_candidate,
};
use bitmusic_test_fixtures::{
    fixture_cache::fixture_cache_dir,
    matrix::{MATRIX_SPECS, generate_fixture, spec_samples},
    prng::{SplitMix64, compute_native_pcm_md5},
};
use std::fs;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[test]
fn seek_to_mid_packet_frame_matches_prng_tail_md5() {
    // Spec 0 is flac_16_44100 (block size 4096); frame 12_345 is inside packet 3.
    let spec = &MATRIX_SPECS[0];
    let fix = generate_fixture(spec);
    let samples = spec_samples(spec);
    let target_frame: usize = 12_345;
    let expected_tail_md5 = compute_native_pcm_md5(
        &samples[target_frame * (spec.channels as usize)..],
        spec.bits,
    );

    let mut session =
        PipelineSession::open(&fix.path, FileOutput::lockstep(), true).expect("open session");
    let ack_time = session.seek(target_frame as u64).expect("seek mid-packet");
    assert!(ack_time <= Duration::from_millis(500));

    let rep = session.finish().expect("finish after seek");
    let tap = rep.session.tap.expect("tap");
    assert_eq!(tap.data_frames, (fix.frames - target_frame) as u64);
    assert_eq!(tap.md5_native, expected_tail_md5);
    assert_eq!(tap.padding_violations, 0);
    assert_eq!(tap.silence_inside_data, 0);
}

#[test]
fn rapid_100_random_seeks_then_play_to_end_matches_oracle() {
    // Test across both FLAC (packet-based) and WAV (PCM frame-based)
    for spec_idx in [2usize, 6usize] {
        let spec = &MATRIX_SPECS[spec_idx];
        let fix = generate_fixture(spec);
        let samples = spec_samples(spec);

        let mut session =
            PipelineSession::open(&fix.path, FileOutput::lockstep(), true).expect("open session");
        let mut prng = SplitMix64::new(0x5EE4_0100 + spec_idx as u64);
        let max_seek = (fix.frames - 1024) as u64;
        let mut last_target = 0usize;

        for _ in 0..100 {
            let target = (prng.next_u64() % max_seek) as usize;
            session.seek(target as u64).expect("rapid seek");
            last_target = target;
        }

        let expected_md5 = compute_native_pcm_md5(
            &samples[last_target * (spec.channels as usize)..],
            spec.bits,
        );
        let rep = session.finish().expect("finish after 100 seeks");
        let tap = rep.session.tap.expect("tap");
        assert_eq!(tap.data_frames, (fix.frames - last_target) as u64);
        assert_eq!(
            tap.md5_native, expected_md5,
            "tail MD5 mismatch after 100 seeks on {}",
            spec.name
        );
        assert_eq!(tap.padding_violations, 0);
        assert_eq!(tap.silence_inside_data, 0);
    }
}

#[test]
fn seek_while_output_stopped_acks_within_100ms() {
    let spec = &MATRIX_SPECS[0];
    let fix = generate_fixture(spec);
    let samples = spec_samples(spec);
    let target_frame = 20_000usize;
    let expected_md5 = compute_native_pcm_md5(
        &samples[target_frame * (spec.channels as usize)..],
        spec.bits,
    );

    let mut session =
        PipelineSession::open(&fix.path, FileOutput::lockstep(), true).expect("open session");
    session.stop().expect("stop output");

    let ack_elapsed = session
        .seek(target_frame as u64)
        .expect("seek while stopped");
    assert!(
        ack_elapsed <= Duration::from_millis(100),
        "flush ack while stopped took {:?} (> 100 ms)",
        ack_elapsed
    );

    session.start().expect("restart output");
    let rep = session.finish().expect("finish after stopped seek");
    let tap = rep.session.tap.expect("tap");
    assert_eq!(tap.data_frames, (fix.frames - target_frame) as u64);
    assert_eq!(tap.md5_native, expected_md5);
}

#[test]
fn free_run_underrun_at_cycle_50_records_telemetry_and_silence_inside_data() {
    let spec = &MATRIX_SPECS[0];
    let fix = generate_fixture(spec);

    let mut out = FileOutput::free_run(vec![50]);
    let rep = run_file_to_completion(&fix.path, &mut out, true).expect("run free_run");
    let tap = rep.session.tap.expect("tap");

    assert!(rep.shared.underruns.load(Ordering::Relaxed) >= 1);
    assert_eq!(
        rep.shared
            .underrun_last_stream_frame
            .load(Ordering::Relaxed),
        (50 * DEFAULT_FILE_PERIOD_FRAMES) as u64
    );
    assert!(tap.silence_inside_data >= DEFAULT_FILE_PERIOD_FRAMES as u64);
    // All actual audio frames are still delivered intact around the underrun gap.
    assert_eq!(tap.data_frames, fix.frames as u64);
    assert_eq!(tap.md5_native, fix.expected_prng_md5);
}

#[test]
fn small_ring_wrap_around_preserves_bit_perfect_md5() {
    let path = bitmusic_test_fixtures::committed_fixtures_dir().join("flac_24_96000.flac");
    let samples = bitmusic_test_fixtures::signal::prng_full_scale_signal(
        bitmusic_test_fixtures::COMMITTED_FLAC_24_96000_SEED,
        bitmusic_test_fixtures::COMMITTED_FLAC_24_96000_FRAMES,
        2,
        24,
    );
    let expected_md5 = compute_native_pcm_md5(&samples, 24);
    let src_fmt = SourceFormat {
        rate: 96_000,
        channels: 2,
        kind: SourceKind::Pcm { bits: 24 },
    };
    let ctx = NegotiateCtx {
        backend: BackendKind::File,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
        device_is_wrapper: false,
    };
    let cand = negotiate(&src_fmt, &ctx).expect("negotiate")[0];

    // 257 frames * 6 bytes/frame: non-power-of-two capacity forcing 37+ wrap-around splits.
    let mut out = FileOutput::lockstep().with_period_frames(113);
    let rep = run_file_with_candidate(&path, cand, &mut out, true, Some(257 * 6))
        .expect("wrap-around run");
    let tap = rep.session.tap.expect("tap");
    assert_eq!(tap.md5_native, expected_md5);
    assert_eq!(
        tap.data_frames,
        bitmusic_test_fixtures::COMMITTED_FLAC_24_96000_FRAMES as u64
    );
    assert_eq!(tap.padding_violations, 0);
}

#[test]
fn corrupted_and_truncated_files_return_typed_error_without_panic() {
    let dir = fixture_cache_dir();

    // 1. Garbage header
    let garbage_path = dir.join("corrupted_header.flac");
    fs::write(&garbage_path, b"NOT_A_VALID_AUDIO_FILE_HEADER_1234567890").expect("write garbage");
    let mut out1 = FileOutput::lockstep();
    let res1 = run_file_to_completion(&garbage_path, &mut out1, true);
    assert!(matches!(res1, Err(OutputError::DecodeError(_))));

    // 2. Truncated lossless file
    let spec = &MATRIX_SPECS[6]; // wav_16_44100
    let fix = generate_fixture(spec);
    let raw = fs::read(&fix.path).expect("read valid wav");
    let trunc_path = dir.join("truncated_16_44100.wav");
    fs::write(&trunc_path, &raw[..raw.len() / 3]).expect("write truncated wav");
    let mut out2 = FileOutput::lockstep();
    let res2 = run_file_to_completion(&trunc_path, &mut out2, true);
    assert!(matches!(res2, Err(OutputError::DecodeError(_))));
}
