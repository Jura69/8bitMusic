// SPDX-License-Identifier: GPL-3.0-or-later

mod gapless_transport_cases;

use bitmusic_engine_core::{
    BackendKind, BitPerfectStatus, FileOutput, PacedOutput, Player, PlayerEvent, PlayerOptions,
    TrackId, TrackRef,
};
use bitmusic_test_fixtures::{
    committed_fixtures_dir,
    fixture_cache::fixture_cache_dir,
    flac_cli::{encode_wav_to_flac, read_flac_streaminfo_md5},
    prng::compute_native_pcm_md5,
    signal::prng_full_scale_signal,
    wav_writer::write_wav_pcm,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[test]
fn scenario_1_gapless_split_flac_unaligned_matches_whole_prng_md5() {
    let dir = fixture_cache_dir();
    let (l1, l2, l3) = (5_111usize, 5_223usize, 5_332usize);
    let total_frames = l1 + l2 + l3;
    let whole = prng_full_scale_signal(0xFA40_0001, total_frames, 2, 16);
    let expected_md5 = compute_native_pcm_md5(&whole, 16);

    let (w1, f1) = (dir.join("p4_s1_part1.wav"), dir.join("p4_s1_part1.flac"));
    let (w2, f2) = (dir.join("p4_s1_part2.wav"), dir.join("p4_s1_part2.flac"));
    let (w3, f3) = (dir.join("p4_s1_part3.wav"), dir.join("p4_s1_part3.flac"));
    write_wav_pcm(&w1, 44_100, 2, 16, &whole[..l1 * 2]).expect("w1");
    write_wav_pcm(&w2, 44_100, 2, 16, &whole[l1 * 2..(l1 + l2) * 2]).expect("w2");
    write_wav_pcm(&w3, 44_100, 2, 16, &whole[(l1 + l2) * 2..]).expect("w3");
    encode_wav_to_flac(&w1, &f1).expect("f1");
    encode_wav_to_flac(&w2, &f2).expect("f2");
    encode_wav_to_flac(&w3, &f3).expect("f3");

    let opts = PlayerOptions {
        backend: BackendKind::WasapiExclusive,
        ..PlayerOptions::default()
    };
    let player = Player::with_options(PacedOutput::new(256), opts).expect("player");
    let q = vec![
        TrackRef::new(1u64, &f1),
        TrackRef::new(2u64, &f2),
        TrackRef::new(3u64, &f3),
    ];
    player.load(q, 0).expect("load");
    player.play().expect("play");
    assert!(player.snapshot().duration_ms > 0);
    assert!(player.wait_until_stopped(Duration::from_secs(15)));

    assert_eq!(player.reopen_count(), 0);
    let reps = player.session_reports();
    assert_eq!(reps.len(), 1);
    let tap = reps[0].tap.as_ref().expect("tap");
    assert_eq!(
        (tap.data_frames, tap.silence_inside_data),
        (total_frames as u64, 0)
    );
    assert_eq!(tap.md5_native, expected_md5);
    assert_eq!(player.track_stream_frame_start(TrackId(1)), Some(0));
    assert_eq!(player.track_stream_frame_start(TrackId(2)), Some(l1 as u64));
    assert_eq!(
        player.track_stream_frame_start(TrackId(3)),
        Some((l1 + l2) as u64)
    );
    for id in [1u64, 2, 3] {
        assert_eq!(
            player.track_bit_perfect(TrackId(id)),
            Some(BitPerfectStatus::bit_perfect())
        );
    }
}

#[test]
fn scenario_2_prefetch_hides_300ms_decoder_open_delay_with_1s_ring() {
    let dir = fixture_cache_dir();
    let (f1_len, f2_len) = (22_050usize, 8_820usize);
    let whole = prng_full_scale_signal(0xFA40_0002, f1_len + f2_len, 2, 16);
    let expected_md5 = compute_native_pcm_md5(&whole, 16);

    let (w1, w2) = (dir.join("p4_s2_t1.wav"), dir.join("p4_s2_t2.wav"));
    write_wav_pcm(&w1, 44_100, 2, 16, &whole[..f1_len * 2]).expect("w1");
    write_wav_pcm(&w2, 44_100, 2, 16, &whole[f1_len * 2..]).expect("w2");

    let w2_target = w2.clone();
    let hook = Arc::new(move |p: &std::path::Path| {
        if p == w2_target.as_path() {
            Duration::from_millis(300)
        } else {
            Duration::ZERO
        }
    });
    let opts = PlayerOptions {
        backend: BackendKind::WasapiExclusive,
        ring_duration: Duration::from_secs(1),
        decoder_open_hook: Some(hook),
        ..PlayerOptions::default()
    };
    let player = Player::with_options(PacedOutput::new(512), opts).expect("player");
    let q = vec![TrackRef::new(10u64, &w1), TrackRef::new(20u64, &w2)];
    player.load(q, 0).expect("load");
    player.play().expect("play");
    assert!(player.wait_until_stopped(Duration::from_secs(10)));

    let reps = player.session_reports();
    let tap = reps[0].tap.as_ref().expect("tap");
    assert_eq!(
        (tap.data_frames, tap.silence_inside_data),
        ((f1_len + f2_len) as u64, 0)
    );
    assert_eq!(player.shared().underruns.load(Ordering::Relaxed), 0);
    assert_eq!(tap.md5_native, expected_md5);
    assert_eq!(
        player.track_bit_perfect(TrackId(20)),
        Some(BitPerfectStatus::bit_perfect())
    );
}

#[test]
fn scenario_3_slow_decoder_exceeding_ring_attributes_underrun_to_track_2() {
    let dir = fixture_cache_dir();
    let (f1_len, f2_len) = (5_512usize, 5_512usize);
    let s1 = prng_full_scale_signal(0xFA40_0003, f1_len, 2, 16);
    let s2 = prng_full_scale_signal(0xFA40_0004, f2_len, 2, 16);
    let (w1, w2) = (dir.join("p4_s3_t1.wav"), dir.join("p4_s3_t2.wav"));
    write_wav_pcm(&w1, 44_100, 2, 16, &s1).expect("w1");
    write_wav_pcm(&w2, 44_100, 2, 16, &s2).expect("w2");

    let w2_target = w2.clone();
    let hook = Arc::new(move |p: &std::path::Path| {
        if p == w2_target.as_path() {
            Duration::from_millis(320)
        } else {
            Duration::ZERO
        }
    });
    let opts = PlayerOptions {
        backend: BackendKind::WasapiExclusive,
        ring_duration: Duration::from_millis(60),
        decoder_open_hook: Some(hook),
        ..PlayerOptions::default()
    };
    let player = Player::with_options(PacedOutput::new(256), opts).expect("player");
    let q = vec![TrackRef::new(101u64, &w1), TrackRef::new(102u64, &w2)];
    player.load(q, 0).expect("load");
    player.play().expect("play");
    assert!(player.wait_until_stopped(Duration::from_secs(10)));

    assert!(player.shared().underruns.load(Ordering::Relaxed) >= 1);
    assert_eq!(player.track_underruns(TrackId(101)), 0);
    assert_eq!(
        player.track_bit_perfect(TrackId(101)),
        Some(BitPerfectStatus::bit_perfect())
    );
    assert!(player.track_underruns(TrackId(102)) >= 1);
    let bp2 = player.track_bit_perfect(TrackId(102)).expect("bp2");
    assert!(!bp2.ok);
    assert!(bp2.reasons.iter().any(|r| r.code() == "UNDERRUN"));
}

#[test]
fn scenario_4_format_change_16_44k1_to_24_96k_drains_and_reopens_cleanly() {
    let cdir = committed_fixtures_dir();
    let (f16, f24) = (
        cdir.join("flac_16_44100.flac"),
        cdir.join("flac_24_96000.flac"),
    );
    let md5_16 = read_flac_streaminfo_md5(&f16).expect("md5 16");
    let md5_24 = read_flac_streaminfo_md5(&f24).expect("md5 24");

    let player = Player::new(FileOutput::lockstep()).expect("player");
    player
        .load(
            vec![TrackRef::new(1u64, &f16), TrackRef::new(2u64, &f24)],
            0,
        )
        .expect("load");
    player.play().expect("play");
    assert!(player.wait_until_stopped(Duration::from_secs(10)));

    assert_eq!(player.reopen_count(), 1);
    let reps = player.session_reports();
    assert_eq!(reps.len(), 2);
    let (t1, t2) = (reps[0].tap.as_ref().unwrap(), reps[1].tap.as_ref().unwrap());
    assert_eq!((t1.data_frames, t1.md5_native), (8_820, md5_16));
    assert_eq!((t2.data_frames, t2.md5_native), (9_600, md5_24));
    assert!(player.drain_events().iter().any(|e| matches!(
        e,
        PlayerEvent::FormatReopened { format, .. } if format.rate == 96_000 && format.valid_bits == 24
    )));
}
