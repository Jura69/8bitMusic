// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(feature = "hw-tests")]

use bitmusic_engine_core::{
    AudioOutput, BackendKind, BitPerfectStatus, DsdMode, NegotiateCtx, Player, SourceFormat,
    SourceKind, TrackId, TrackRef, negotiate, run_file_with_candidate,
};
use bitmusic_output_asio::AsioOutput;
use bitmusic_test_fixtures::{
    fixture_cache::{ensure_cached_file, fixture_cache_dir},
    flac_cli::{encode_wav_to_flac, read_flac_streaminfo_md5},
    signal::{assert_hw_safe_peak, compute_pcm_md5, hw_safe_signal},
    wav_writer::write_wav_pcm,
};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

fn target_asio_driver() -> String {
    std::env::var("BITMUSIC_ASIO_DRIVER")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ONIX_XI1 ASIO".to_owned())
}

struct HwFlacFixture {
    path: PathBuf,
    frames: usize,
    expected_md5: [u8; 16],
}

fn ensure_hw_safe_flac(rate: u32, bits: u8, seed: u64) -> HwFlacFixture {
    let frames = rate as usize;
    let samples = if bits == 32 {
        // Keep R=0 so libFLAC chooses Independent (32-bit) subframes instead of 33-bit Side subframes
        // that trigger symphonia-core 0.6.1's `bit_width <= u32::BITS` assertion.
        let mut s32 = hw_safe_signal(seed, rate, frames, 2, 32);
        for r in s32.iter_mut().skip(1).step_by(2) {
            *r = 0;
        }
        assert_hw_safe_peak(&s32, 32);
        s32
    } else {
        let s = hw_safe_signal(seed, rate, frames, 2, bits);
        assert_hw_safe_peak(&s, bits);
        s
    };
    let expected_md5 = compute_pcm_md5(&samples, bits);
    let target = fixture_cache_dir()
        .join("hw_safe")
        .join(format!("hw_safe_v2_{bits}_{rate}.flac"));
    let path = ensure_cached_file(&target, |tmp| {
        let tmp_wav = tmp.with_extension("tmp.wav");
        write_wav_pcm(&tmp_wav, rate, 2, bits, &samples).map_err(|e| e.to_string())?;
        let res = encode_wav_to_flac(&tmp_wav, tmp);
        let _ = std::fs::remove_file(&tmp_wav);
        res
    })
    .expect("generate hw_safe FLAC fixture");
    assert_eq!(expected_md5, read_flac_streaminfo_md5(&path).unwrap());
    HwFlacFixture {
        path,
        frames,
        expected_md5,
    }
}

#[test]
fn xi1_asio_pcm_6_rate_matrix_is_bit_perfect_with_zero_underruns() {
    let drv = target_asio_driver();
    let cases: [(u32, u8, u64); 6] = [
        (44_100, 16, 0x5AFE_0016_4410),
        (48_000, 16, 0x5AFE_0016_4800),
        (96_000, 24, 0x5AFE_0024_9600),
        (192_000, 24, 0x5AFE_0024_1920),
        (384_000, 32, 0x5AFE_0032_3840),
        (768_000, 32, 0x5AFE_0032_7680),
    ];

    let ctx = NegotiateCtx {
        backend: BackendKind::Asio,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
        device_is_wrapper: false,
    };

    for (rate, src_bits, seed) in cases {
        let fix = ensure_hw_safe_flac(rate, src_bits, seed);
        let src_fmt = SourceFormat {
            rate,
            channels: 2,
            kind: SourceKind::Pcm { bits: src_bits },
        };
        let cands = negotiate(&src_fmt, &ctx).expect("negotiate ASIO PCM");
        let mut out = AsioOutput::for_driver(&drv);
        let chosen = cands
            .into_iter()
            .find(|c| out.supports(&c.format).expect("supports query"))
            .expect("XI1 ASIO must support 4B/32 candidate");
        assert_eq!(chosen.format.container_bytes, 4);
        assert_eq!(chosen.format.valid_bits, 32);

        let rep = run_file_with_candidate(&fix.path, chosen, &mut out, true, None)
            .unwrap_or_else(|e| panic!("ASIO playback failed for {src_bits}/{rate}: {e}"));
        let tap = rep.session.tap.expect("tap report");
        println!(
            "ASIO {src_bits}/{rate} -> container=4B/32 frames={} md5_native={:02x?} underruns={}",
            tap.data_frames,
            tap.md5_native,
            rep.shared.underruns.load(Ordering::Relaxed)
        );
        assert_eq!(
            tap.md5_native, fix.expected_md5,
            "PRNG MD5 mismatch at {src_bits}/{rate}"
        );
        assert_eq!(
            Some(tap.md5_native),
            rep.streaminfo_md5,
            "STREAMINFO MD5 mismatch at {src_bits}/{rate}"
        );
        assert_eq!(tap.data_frames, fix.frames as u64);
        assert_eq!(tap.padding_violations, 0);
        assert_eq!(tap.silence_inside_data, 0);
        assert_eq!(rep.shared.underruns.load(Ordering::Relaxed), 0);
        assert_eq!(rep.shared.write_failures.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn xi1_asio_two_tracks_gapless_24_96_matches_combined_md5_with_zero_silence() {
    let drv = target_asio_driver();
    let dir = fixture_cache_dir().join("hw_safe");
    std::fs::create_dir_all(&dir).expect("create hw_safe cache dir");
    let rate = 96_000u32;
    let bits = 24u8;
    // Unaligned split point (47_111 is not divisible by 4096) summing to 96_000 frames (1.0s)
    let lens = [47_111usize, 48_889usize];
    let total_frames: usize = lens.iter().sum();

    let whole = hw_safe_signal(0xA510_2496, rate, total_frames, 2, bits);
    assert_hw_safe_peak(&whole, bits);
    let expected_combined_md5 = compute_pcm_md5(&whole, bits);

    let mut tracks = Vec::with_capacity(2);
    let mut cursor = 0usize;
    for (idx, &frames) in lens.iter().enumerate() {
        let slice = &whole[cursor * 2..(cursor + frames) * 2];
        cursor += frames;
        let wav = dir.join(format!("hw_p5_asio_gapless_24_96_t{}.wav", idx + 1));
        let flac = dir.join(format!("hw_p5_asio_gapless_24_96_t{}.flac", idx + 1));
        write_wav_pcm(&wav, rate, 2, bits, slice).expect("write wav");
        encode_wav_to_flac(&wav, &flac).expect("encode flac");
        let _ = std::fs::remove_file(&wav);
        tracks.push(TrackRef::new((idx + 1) as u64, flac));
    }

    let out = AsioOutput::for_driver(&drv);
    let player = Player::new(out).expect("spawn Player with AsioOutput");
    player.load(tracks, 0).expect("load 2 tracks");
    player.play().expect("play 2 tracks");
    assert!(
        player.wait_until_stopped(Duration::from_secs(15)),
        "ASIO gapless playback timed out"
    );

    assert_eq!(
        player.reopen_count(),
        0,
        "same-format ASIO gapless must not reopen"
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
        player.track_bit_perfect(TrackId(1)),
        Some(BitPerfectStatus::bit_perfect())
    );
    assert_eq!(
        player.track_bit_perfect(TrackId(2)),
        Some(BitPerfectStatus::bit_perfect())
    );
}
