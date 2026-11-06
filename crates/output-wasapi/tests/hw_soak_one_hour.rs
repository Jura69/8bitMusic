// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(feature = "hw-tests")]

use bitmusic_engine_core::{BitPerfectStatus, Player, PlayerState, TrackId, TrackRef};
use bitmusic_output_wasapi::WasapiExclusiveOutput;
use bitmusic_test_fixtures::{
    fixture_cache::fixture_cache_dir,
    flac_cli::encode_wav_to_flac,
    signal::{assert_hw_safe_peak, hw_safe_signal},
    wav_writer::write_wav_pcm,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering::{Acquire, Relaxed};
use std::thread;
use std::time::{Duration, Instant};

fn require_hw_device() -> String {
    bitmusic_output_wasapi::assert_xi1_endpoint_unity_for_hw();
    match std::env::var("BITMUSIC_HW_DEVICE").ok() {
        Some(s) if !s.trim().is_empty() => s.trim().to_owned(),
        _ => panic!("BITMUSIC_HW_DEVICE must be set to a valid WASAPI Endpoint ID for hw-tests"),
    }
}

fn build_hw_safe_flac(name: &str, seed: u64, rate: u32, frames: usize, bits: u8) -> PathBuf {
    let dir = fixture_cache_dir();
    let wav = dir.join(format!("{name}.wav"));
    let flac = dir.join(format!("{name}.flac"));
    let samples = hw_safe_signal(seed, rate, frames, 2, bits);
    assert_hw_safe_peak(&samples, bits);
    write_wav_pcm(&wav, rate, 2, bits, &samples).expect("write wav");
    encode_wav_to_flac(&wav, &flac).expect("encode flac");
    flac
}

#[test]
#[ignore = "1-hour continuous gapless hardware soak test; run explicitly with --ignored --test-threads=1"]
fn hw_soak_one_hour_mixed_gapless_and_format_reopen_zero_underruns() {
    let device_id = require_hw_device();
    let soak_secs: u64 = std::env::var("BITMUSIC_SOAK_SECS")
        .ok()
        .and_then(|s| s.trim().parse().ok())
        .unwrap_or(3600);
    let track_secs = 6u64;
    let frames_per_track = (96_000 * track_secs) as usize;
    let num_tracks = (soak_secs.div_ceil(track_secs) as usize).max(2);

    let f24 = build_hw_safe_flac(
        "hw_soak_24_96k_6s",
        0x50A4_2496,
        96_000,
        frames_per_track,
        24,
    );
    let queue: Vec<TrackRef> = (1..=num_tracks)
        .map(|i| TrackRef::new(i as u64, &f24))
        .collect();

    let out = WasapiExclusiveOutput::new(Some(device_id));
    let player = Player::new(out).expect("spawn soak player");
    player.load(queue, 0).expect("load continuous soak queue");
    player.play().expect("play continuous soak queue");

    let start = Instant::now();
    let timeout = Duration::from_secs(num_tracks as u64 * track_secs + 60);
    let mut next_heartbeat_secs = 0u64;

    loop {
        let snap = player.snapshot();
        if matches!(snap.state, PlayerState::Stopped | PlayerState::Error) {
            assert_eq!(
                snap.state,
                PlayerState::Stopped,
                "soak ended in error state"
            );
            break;
        }
        assert_eq!(player.shared().error_code.load(Acquire), 0);
        assert_eq!(player.shared().underruns.load(Relaxed), 0);
        let elapsed = start.elapsed().as_secs();
        if elapsed >= next_heartbeat_secs {
            println!(
                "soak heartbeat: elapsed={}s, track={:?}, frames_played={}, underruns={}",
                elapsed,
                snap.track_id,
                player.shared().frames_played.load(Relaxed),
                player.shared().underruns.load(Relaxed),
            );
            next_heartbeat_secs = elapsed + 60;
        }
        assert!(start.elapsed() < timeout, "continuous soak timed out");
        thread::sleep(Duration::from_millis(500));
    }

    assert_eq!(
        player.reopen_count(),
        0,
        "continuous gapless soak must not reopen"
    );
    assert_eq!(player.shared().underruns.load(Relaxed), 0);
    let reps = player.session_reports();
    assert_eq!(reps.len(), 1);
    let tap = reps[0].tap.as_ref().expect("tap report");
    assert_eq!(tap.data_frames, (num_tracks * frames_per_track) as u64);
    assert_eq!(tap.silence_inside_data, 0);
    assert_eq!(tap.padding_violations, 0);
    for i in 1..=num_tracks {
        assert_eq!(
            player.track_bit_perfect(TrackId(i as u64)),
            Some(BitPerfectStatus::bit_perfect())
        );
    }
}
