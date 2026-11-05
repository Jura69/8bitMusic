// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BackendKind, DsdMode, FileOutput, NegotiateCtx, SourceKind, negotiate, run_file_to_completion,
    run_file_with_candidate,
    sample_packing::{pack_left_aligned_i32, quantize_f32_to_left_aligned_i32},
};
use bitmusic_test_fixtures::{
    COMMITTED_MP3_44100_FRAMES, committed_fixtures_dir, fixture_cache::fixture_cache_dir,
    wav_writer::write_wav_f32,
};
use md5::{Digest, Md5};

#[test]
fn wav_float32_quantizes_to_4b32_and_3b24_with_bit_perfect_false() {
    let dir = fixture_cache_dir();
    let wav_path = dir.join("float32_48k_test.wav");
    let frames = 2_400usize;
    let channels = 2u16;
    let mut float_samples = Vec::with_capacity(frames * usize::from(channels));
    for i in 0..frames {
        let t = (i as f32) / 48_000.0;
        let l = (t * 440.0 * core::f32::consts::TAU).sin() * 0.25;
        let r = (t * 880.0 * core::f32::consts::TAU).cos() * 0.25;
        float_samples.push(l);
        float_samples.push(r);
    }
    write_wav_f32(&wav_path, 48_000, channels, &float_samples).expect("write wav f32");

    let src_fmt = bitmusic_engine_core::SourceFormat {
        rate: 48_000,
        channels: 2,
        kind: SourceKind::Float { bits: 32 },
    };
    assert!(!src_fmt.lossless());
    let ctx = NegotiateCtx {
        backend: BackendKind::File,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
        device_is_wrapper: false,
    };
    let cands = negotiate(&src_fmt, &ctx).expect("negotiate float32");
    assert_eq!(cands.len(), 2);
    assert_eq!(
        (cands[0].format.container_bytes, cands[0].format.valid_bits),
        (4, 32)
    );
    assert_eq!(
        (cands[1].format.container_bytes, cands[1].format.valid_bits),
        (3, 24)
    );
    assert!(!cands[0].bit_perfect_possible);
    assert!(!cands[1].bit_perfect_possible);

    for cand in cands {
        let cb = cand.format.container_bytes;
        let mut hasher = Md5::new();
        let mut buf = [0u8; 4];
        for &s in &float_samples {
            let q = quantize_f32_to_left_aligned_i32(s, cb);
            pack_left_aligned_i32(q, cb, &mut buf[..cb as usize]);
            hasher.update(&buf[..cb as usize]);
        }
        let expected_md5: [u8; 16] = hasher.finalize().into();

        let mut out = FileOutput::lockstep();
        let rep = run_file_with_candidate(&wav_path, cand, &mut out, false, None)
            .expect("run float32 wav");
        assert!(!rep.candidate.bit_perfect_possible);
        assert_eq!(rep.source_format.kind, SourceKind::Float { bits: 32 });
        let tap = rep.session.tap.expect("tap");
        assert_eq!(tap.data_frames, frames as u64);
        assert_eq!(tap.md5_native, expected_md5);
    }
}

#[test]
fn committed_mp3_and_aac_lossy_fixtures_never_report_bit_perfect() {
    let dir = committed_fixtures_dir();
    let mp3_path = dir.join("mp3_lame_44100.mp3");
    let aac_path = dir.join("aac_lc_44100.m4a");

    // 1. MP3 with LAME gapless tag: exact frame count = COMMITTED_MP3_44100_FRAMES (22050)
    let mut out_mp3_a = FileOutput::lockstep();
    let rep_mp3_a = run_file_to_completion(&mp3_path, &mut out_mp3_a, false).expect("decode mp3 a");
    assert_eq!(rep_mp3_a.source_format.kind, SourceKind::Lossy);
    assert!(!rep_mp3_a.source_format.lossless());
    assert!(!rep_mp3_a.candidate.bit_perfect_possible);
    assert_eq!(rep_mp3_a.candidate.format.container_bytes, 4);
    assert_eq!(rep_mp3_a.candidate.format.valid_bits, 32);
    let tap_mp3_a = rep_mp3_a.session.tap.expect("tap mp3 a");
    assert_eq!(tap_mp3_a.data_frames, COMMITTED_MP3_44100_FRAMES as u64);

    // Deterministic regression check across runs
    let mut out_mp3_b = FileOutput::lockstep();
    let rep_mp3_b = run_file_to_completion(&mp3_path, &mut out_mp3_b, false).expect("decode mp3 b");
    let tap_mp3_b = rep_mp3_b.session.tap.expect("tap mp3 b");
    assert_eq!(tap_mp3_a.md5_native, tap_mp3_b.md5_native);

    // 2. AAC LC in M4A container
    let mut out_aac_a = FileOutput::lockstep();
    let rep_aac_a = run_file_to_completion(&aac_path, &mut out_aac_a, false).expect("decode aac a");
    assert_eq!(rep_aac_a.source_format.kind, SourceKind::Lossy);
    assert!(!rep_aac_a.source_format.lossless());
    assert!(!rep_aac_a.candidate.bit_perfect_possible);
    assert_eq!(rep_aac_a.candidate.format.container_bytes, 4);
    assert_eq!(rep_aac_a.candidate.format.valid_bits, 32);
    let tap_aac_a = rep_aac_a.session.tap.expect("tap aac a");
    assert!(tap_aac_a.data_frames >= COMMITTED_MP3_44100_FRAMES as u64);

    let mut out_aac_b = FileOutput::lockstep();
    let rep_aac_b = run_file_to_completion(&aac_path, &mut out_aac_b, false).expect("decode aac b");
    let tap_aac_b = rep_aac_b.session.tap.expect("tap aac b");
    assert_eq!(tap_aac_a.md5_native, tap_aac_b.md5_native);
}
