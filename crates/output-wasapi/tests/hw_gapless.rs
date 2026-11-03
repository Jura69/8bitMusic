// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(feature = "hw-tests")]

use bitmusic_engine_core::{BitPerfectStatus, Player, PlayerEvent, TrackId, TrackRef};
use bitmusic_output_wasapi::WasapiExclusiveOutput;
use bitmusic_test_fixtures::{
    fixture_cache::fixture_cache_dir,
    flac_cli::{encode_wav_to_flac, read_flac_streaminfo_md5},
    prng::compute_native_pcm_md5,
    signal::{assert_hw_safe_peak, hw_safe_signal},
    wav_writer::write_wav_pcm,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

fn require_hw_device() -> String {
    match std::env::var("BITMUSIC_HW_DEVICE").ok() {
        Some(s) if !s.trim().is_empty() => s.trim().to_owned(),
        _ => panic!("BITMUSIC_HW_DEVICE must be set to a valid WASAPI Endpoint ID for hw-tests"),
    }
}

fn write_hw_safe_flac(
    name: &str,
    seed: u64,
    rate: u32,
    frames: usize,
    bits: u8,
) -> (PathBuf, [u8; 16]) {
    let dir = fixture_cache_dir();
    let wav = dir.join(format!("{name}.wav"));
    let flac = dir.join(format!("{name}.flac"));
    let samples = hw_safe_signal(seed, rate, frames, 2, bits);
    assert_hw_safe_peak(&samples, bits);
    write_wav_pcm(&wav, rate, 2, bits, &samples).expect("write hw safe wav");
    encode_wav_to_flac(&wav, &flac).expect("encode hw safe flac");
    let md5 = read_flac_streaminfo_md5(&flac).expect("read flac streaminfo md5");
    assert_eq!(md5, compute_native_pcm_md5(&samples, bits));
    (flac, md5)
}

#[test]
fn hw_three_tracks_same_format_gapless_zero_reopen_zero_underrun() {
    let device_id = require_hw_device();
    let dir = fixture_cache_dir();
    let rate = 96_000u32;
    let bits = 24u8;
    // Unaligned track frame lengths (none divisible by 4096) summing to 96_000 frames (1.0 s at 24/96)
    let lens = [31_111usize, 33_223usize, 31_666usize];
    let total_frames: usize = lens.iter().sum();

    let whole = hw_safe_signal(0x4400_2496, rate, total_frames, 2, bits);
    assert_hw_safe_peak(&whole, bits);
    let expected_combined_md5 = compute_native_pcm_md5(&whole, bits);

    let mut tracks = Vec::with_capacity(3);
    let mut frame_cursor = 0usize;
    for (idx, &frames) in lens.iter().enumerate() {
        let slice = &whole[frame_cursor * 2..(frame_cursor + frames) * 2];
        frame_cursor += frames;
        let wav = dir.join(format!("hw_p4_gapless_24_96_t{}.wav", idx + 1));
        let flac = dir.join(format!("hw_p4_gapless_24_96_t{}.flac", idx + 1));
        write_wav_pcm(&wav, rate, 2, bits, slice).expect("write wav");
        encode_wav_to_flac(&wav, &flac).expect("encode flac");
        tracks.push(TrackRef::new((idx + 1) as u64, flac));
    }

    let out = WasapiExclusiveOutput::new(Some(device_id));
    let player = Player::new(out).expect("spawn player");
    player.load(tracks, 0).expect("load 3 tracks");
    player.play().expect("play 3 tracks");
    assert!(
        player.wait_until_stopped(Duration::from_secs(15)),
        "hardware gapless playback timed out"
    );

    assert_eq!(
        player.reopen_count(),
        0,
        "same-format gapless must not reopen"
    );
    assert_eq!(player.shared().underruns.load(Ordering::Relaxed), 0);
    let reps = player.session_reports();
    assert_eq!(reps.len(), 1);
    let tap = reps[0].tap.as_ref().expect("tap report");
    assert_eq!(tap.data_frames, total_frames as u64);
    assert_eq!(tap.silence_inside_data, 0);
    assert_eq!(tap.padding_violations, 0);
    assert_eq!(tap.md5_native, expected_combined_md5);
    assert_eq!(player.track_stream_frame_start(TrackId(1)), Some(0));
    assert_eq!(
        player.track_stream_frame_start(TrackId(2)),
        Some(lens[0] as u64)
    );
    assert_eq!(
        player.track_stream_frame_start(TrackId(3)),
        Some((lens[0] + lens[1]) as u64)
    );
    for id in [1u64, 2, 3] {
        assert_eq!(
            player.track_bit_perfect(TrackId(id)),
            Some(BitPerfectStatus::bit_perfect())
        );
    }
}

#[test]
fn hw_two_tracks_different_format_16_44k1_to_24_96k_reopens_cleanly() {
    let device_id = require_hw_device();
    let (f1, md5_1) = write_hw_safe_flac("hw_p4_fmt_16_44k1", 0x4400_0016, 44_100, 13_230, 16);
    let (f2, md5_2) = write_hw_safe_flac("hw_p4_fmt_24_96k", 0x4400_0024, 96_000, 28_800, 24);

    let out = WasapiExclusiveOutput::new(Some(device_id));
    let player = Player::new(out).expect("spawn player");
    player
        .load(vec![TrackRef::new(1u64, f1), TrackRef::new(2u64, f2)], 0)
        .expect("load 2 tracks");
    player.play().expect("play");
    assert!(
        player.wait_until_stopped(Duration::from_secs(20)),
        "hardware format change playback timed out"
    );

    assert_eq!(
        player.reopen_count(),
        1,
        "format change must reopen exactly once"
    );
    let reps = player.session_reports();
    assert_eq!(reps.len(), 2);

    let tap1 = reps[0].tap.as_ref().expect("session 1 tap");
    assert_eq!(tap1.data_frames, 13_230);
    assert_eq!(tap1.silence_inside_data, 0);
    assert_eq!(tap1.padding_violations, 0);
    assert_eq!(tap1.md5_native, md5_1);

    let tap2 = reps[1].tap.as_ref().expect("session 2 tap");
    assert_eq!(tap2.data_frames, 28_800);
    assert_eq!(tap2.silence_inside_data, 0);
    assert_eq!(tap2.padding_violations, 0);
    assert_eq!(tap2.md5_native, md5_2);

    let events = player.drain_events();
    let reopened = events.iter().find_map(|ev| match ev {
        PlayerEvent::FormatReopened { gap_ms, format } => Some((*gap_ms, *format)),
        _ => None,
    });
    let (gap_ms, fmt2) = reopened.expect("FormatReopened event must be emitted");
    println!("XI1 hardware FormatReopened gap_ms = {gap_ms} ms, format = {fmt2:?}");
    assert_eq!(fmt2.rate, 96_000);
    assert_eq!(fmt2.container_bytes, 3);
    assert_eq!(fmt2.valid_bits, 24);
}
