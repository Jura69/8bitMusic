// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BitPerfectStatus, FileOutput, ItunSmpb, NonBitPerfectReason, PacedOutput, Player, TrackId,
    TrackRef, inject_itunsmpb_into_m4a, parse_itunsmpb_hex, probe_m4a_itunsmpb,
    run_file_to_completion,
};
use bitmusic_test_fixtures::{
    COMMITTED_AAC_44100_FRAMES, COMMITTED_MP3_44100_FRAMES, committed_fixtures_dir,
    fixture_cache::fixture_cache_dir, prng::compute_native_pcm_md5, signal::prng_full_scale_signal,
    wav_writer::write_wav_pcm,
};
use std::fs;
use std::thread;
use std::time::Duration;

#[test]
fn scenario_7_two_consecutive_mp3_lame_tracks_trim_delay_and_padding() {
    let mp3 = committed_fixtures_dir().join("mp3_lame_44100.mp3");
    let mut out1 = FileOutput::lockstep();
    let single = run_file_to_completion(&mp3, &mut out1, false).expect("single mp3");
    let single_frames = single.session.tap.expect("tap").data_frames;
    assert_eq!(single_frames, COMMITTED_MP3_44100_FRAMES as u64);

    let player = Player::new(FileOutput::lockstep()).expect("player");
    player
        .load(
            vec![TrackRef::new(71u64, &mp3), TrackRef::new(72u64, &mp3)],
            0,
        )
        .expect("load");
    player.play().expect("play");
    assert!(player.wait_until_stopped(Duration::from_secs(10)));

    let reps = player.session_reports();
    assert_eq!(reps[0].tap.as_ref().unwrap().data_frames, single_frames * 2);
    assert_eq!(
        player.track_bit_perfect(TrackId(71)),
        Some(BitPerfectStatus::not_bit_perfect(
            NonBitPerfectReason::LossyOrFloatSource
        ))
    );
}

#[test]
fn scenario_8_two_aac_m4a_with_itunsmpb_trim_exact_frames_and_defensive_malformed() {
    let raw_m4a = committed_fixtures_dir().join("aac_lc_44100.m4a");
    let raw_bytes = fs::read(&raw_m4a).expect("read m4a");

    assert!(probe_m4a_itunsmpb(&raw_m4a).is_none());
    let mut out1 = FileOutput::lockstep();
    let untrimmed = run_file_to_completion(&raw_m4a, &mut out1, false).expect("untrimmed");
    assert!(untrimmed.session.tap.unwrap().data_frames > COMMITTED_AAC_44100_FRAMES as u64);
    assert!(parse_itunsmpb_hex("00000000 NOT_HEX 000001DE 0000000000005622").is_none());

    let hex_str = " 00000000 00000400 000001DE 0000000000005622 00000000";
    let tagged_bytes = inject_itunsmpb_into_m4a(&raw_bytes, hex_str).expect("inject iTunSMPB");
    let dir = fixture_cache_dir();
    let (a1, a2) = (dir.join("p4_s8_aac1.m4a"), dir.join("p4_s8_aac2.m4a"));
    fs::write(&a1, &tagged_bytes).expect("write a1");
    fs::write(&a2, &tagged_bytes).expect("write a2");
    assert_eq!(
        probe_m4a_itunsmpb(&a1),
        Some(ItunSmpb {
            encoder_delay: 1024,
            padding_frames: 478,
            original_sample_count: COMMITTED_AAC_44100_FRAMES as u64,
        })
    );

    let player = Player::new(FileOutput::lockstep()).expect("player");
    player
        .load(
            vec![TrackRef::new(81u64, &a1), TrackRef::new(82u64, &a2)],
            0,
        )
        .expect("load");
    player.play().expect("play");
    assert!(player.wait_until_stopped(Duration::from_secs(10)));

    let reps = player.session_reports();
    let tap = reps[0].tap.as_ref().expect("tap");
    assert_eq!(
        (tap.data_frames, tap.silence_inside_data),
        ((COMMITTED_AAC_44100_FRAMES * 2) as u64, 0)
    );
}

#[test]
fn scenario_9_queue_boundaries_next_previous_and_mid_track_seek() {
    let dir = fixture_cache_dir();
    let samples = prng_full_scale_signal(0xFA40_0009, 44_100, 2, 16);
    let wav = dir.join("p4_s9_1s.wav");
    write_wav_pcm(&wav, 44_100, 2, 16, &samples).expect("wav");

    let player = Player::new(FileOutput::lockstep()).expect("player");
    player.next_track().expect("next empty");
    player.previous_track().expect("prev empty");

    player
        .load(
            vec![TrackRef::new(91u64, &wav), TrackRef::new(92u64, &wav)],
            0,
        )
        .expect("load");
    player.previous_track().expect("prev at start");
    assert_eq!(player.snapshot().track_id, Some(TrackId(91)));
    player.next_track().expect("next to 92");
    assert_eq!(player.snapshot().track_id, Some(TrackId(92)));
    player.next_track().expect("next at end");
    assert_eq!(player.snapshot().track_id, Some(TrackId(92)));

    let player_seek = Player::new(PacedOutput::new(256)).expect("player_seek");
    player_seek
        .load(vec![TrackRef::new(93u64, &wav)], 0)
        .expect("load");
    player_seek.play().expect("play");
    thread::sleep(Duration::from_millis(50));
    player_seek
        .seek(Duration::from_millis(500))
        .expect("seek 500ms");
    assert!(player_seek.wait_until_stopped(Duration::from_secs(10)));
    let tap = player_seek.session_reports()[0].tap.expect("tap");
    assert_eq!(tap.data_frames, 22_050);
    assert_eq!(
        tap.md5_native,
        compute_native_pcm_md5(&samples[22_050 * 2..], 16)
    );
}
