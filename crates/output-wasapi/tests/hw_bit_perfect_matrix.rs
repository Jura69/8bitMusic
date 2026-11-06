// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(feature = "hw-tests")]

use bitmusic_engine_core::{
    AudioOutput, BitPerfectStatus, Candidate, DeviceFormat, Encoding, OpenOptions, OutputError,
    OutputShared, Player, TrackRef, VolumeCaps, VolumeLockReason, run_file_with_candidate,
};
use bitmusic_output_wasapi::{
    WasapiExclusiveOutput, build_probe_wave_format, query_endpoint_volume_caps,
};
use bitmusic_test_fixtures::{
    fixture_cache::{ensure_cached_file, fixture_cache_dir},
    flac_cli::{encode_wav_to_flac, read_flac_streaminfo_md5},
    signal::{assert_hw_safe_peak, compute_pcm_md5, hw_safe_signal},
    wav_writer::write_wav_pcm,
};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const fn pcm_fmt(rate: u32, cb: u8, vb: u8) -> DeviceFormat {
    DeviceFormat {
        rate,
        channels: 2,
        container_bytes: cb,
        valid_bits: vb,
        encoding: Encoding::Pcm,
    }
}
const fn pcm_cand(rate: u32, cb: u8, vb: u8) -> Candidate {
    Candidate {
        format: pcm_fmt(rate, cb, vb),
        bit_perfect_possible: true,
    }
}
fn parse_hw_device_env(val: Option<String>) -> Result<String, &'static str> {
    match val {
        Some(s) if !s.trim().is_empty() => Ok(s.trim().to_owned()),
        _ => Err("BITMUSIC_HW_DEVICE must be set to a valid WASAPI Endpoint ID for hw-tests"),
    }
}
fn require_hw_device() -> String {
    bitmusic_output_wasapi::assert_xi1_endpoint_unity_for_hw();
    parse_hw_device_env(std::env::var("BITMUSIC_HW_DEVICE").ok()).unwrap()
}

struct HwFlacFixture {
    path: PathBuf,
    frames: usize,
    expected_md5: [u8; 16],
}

fn ensure_hw_safe_flac(rate: u32, bits: u8, seed: u64) -> HwFlacFixture {
    let frames = rate as usize;
    let samples = if bits == 8 {
        let s8: Vec<i32> = hw_safe_signal(seed, rate, frames, 2, 16)
            .into_iter()
            .map(|s| s / 256)
            .collect();
        assert_hw_safe_peak(&s8, 8);
        s8
    } else if bits == 32 {
        let mut s32 = hw_safe_signal(seed, rate, frames, 2, 32);
        for r in s32.iter_mut().skip(1).step_by(2) {
            *r = 0;
        }
        assert_hw_safe_peak(&s32, 32);
        s32
    } else {
        hw_safe_signal(seed, rate, frames, 2, bits)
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
fn env_guard_rejects_missing_or_empty_device_id() {
    assert!(parse_hw_device_env(None).is_err());
    assert!(parse_hw_device_env(Some("   ".into())).is_err());
    assert_eq!(parse_hw_device_env(Some(" d1 ".into())).unwrap(), "d1");
}

#[test]
fn xi1_rejects_24_in_32_and_float32_and_locks_narrow_hw_volume() {
    let dev_id = require_hw_device();
    let mut out = WasapiExclusiveOutput::for_device(&dev_id);
    assert!(!out.supports(&pcm_fmt(96_000, 4, 24)).expect("4B/24"));
    let wf_32_24 = build_probe_wave_format(96_000, 2, 32, 24, false);
    let wf_f32 = build_probe_wave_format(96_000, 2, 32, 32, true);
    assert!(!out.supports_raw_wave_format(&wf_32_24).expect("raw 32/24"));
    assert!(!out.supports_raw_wave_format(&wf_f32).expect("raw float32"));
    let caps = query_endpoint_volume_caps(Some(&dev_id)).expect("query XI1 volume caps");
    match caps {
        VolumeCaps::Locked {
            reason: VolumeLockReason::RangeTooSmall { span_db, .. },
        } => assert!(span_db > 0.2 && span_db < 1.0),
        other => panic!("expected Locked(RangeTooSmall) on XI1, got {other:?}"),
    }
    assert_eq!(out.set_hardware_volume(0.0), Err(OutputError::VolumeLocked));
    let fix_24_96 = ensure_hw_safe_flac(96_000, 24, 0x5AFE_0024_9600);
    let player = Player::new(WasapiExclusiveOutput::for_device(&dev_id)).expect("spawn player");
    let q = vec![TrackRef::new(1, &fix_24_96.path)];
    player.load(q, 0).unwrap();
    player.play().expect("play 24/96");
    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    let snap = player.snapshot();
    assert_eq!(snap.bit_perfect, BitPerfectStatus::bit_perfect());
    assert_eq!(snap.volume_caps, caps);
}

#[test]
fn xi1_device_in_use_preserves_consumer_and_stopped_flush_acks_promptly() {
    let dev_id = require_hw_device();
    let fmt = pcm_fmt(48_000, 2, 16);
    let (_prod1, cons1) = rtrb::RingBuffer::<u8>::new(4096);
    let shared1 = Arc::new(OutputShared::new());
    let mut out1 = WasapiExclusiveOutput::for_device(&dev_id);
    out1.open(&fmt, cons1, Arc::clone(&shared1), OpenOptions::default())
        .expect("open primary exclusive session");
    match out1.volume_caps() {
        VolumeCaps::Locked {
            reason: VolumeLockReason::RangeTooSmall { span_db, .. },
        } => assert!(span_db < 1.0),
        other => panic!("expected Locked(RangeTooSmall) on XI1, got {other:?}"),
    }
    let (mut prod2, cons2) = rtrb::RingBuffer::<u8>::new(256);
    prod2.push(0x42).expect("push test byte");
    let mut out2 = WasapiExclusiveOutput::for_device(&dev_id);
    let shared2 = Arc::new(OutputShared::new());
    let fail = out2.open(&fmt, cons2, shared2, OpenOptions::default());
    let fail = fail.expect_err("second exclusive open must fail");
    assert_eq!(fail.error, OutputError::DeviceInUse);
    assert_eq!(fail.consumer.slots(), 1);
    shared1.flush_epoch_req.store(7, Ordering::Release);
    let deadline = Instant::now() + Duration::from_millis(100);
    while shared1.flush_epoch_ack.load(Ordering::Acquire) != 7 {
        assert!(Instant::now() < deadline, "flush_epoch_ack timeout");
        std::thread::sleep(Duration::from_millis(2));
    }
    out1.close().expect("close primary session");
}

#[test]
fn xi1_unaligned_period_recovers_and_full_11_combination_matrix_is_bit_perfect() {
    let dev_id = require_hw_device();
    let fix_48k = ensure_hw_safe_flac(48_000, 16, 0x5AFE_0016_4800);
    let mut out_u = WasapiExclusiveOutput::for_device(&dev_id).with_period_hns(33_333);
    let c48 = pcm_cand(48_000, 2, 16);
    let rep_u = run_file_with_candidate(&fix_48k.path, c48, &mut out_u, true, None)
        .expect("unaligned period playback must recover");
    assert_eq!(rep_u.session.tap.unwrap().md5_native, fix_48k.expected_md5);
    assert_eq!(rep_u.shared.underruns.load(Ordering::Relaxed), 0);

    let cases: [(u32, u8, u8, u8, u64); 11] = [
        (44_100, 16, 2, 16, 0x5AFE_0016_4410),
        (48_000, 16, 2, 16, 0x5AFE_0016_4800),
        (96_000, 24, 3, 24, 0x5AFE_0024_9600),
        (96_000, 24, 4, 32, 0x5AFE_0024_9600),
        (192_000, 24, 3, 24, 0x5AFE_0024_1920),
        (192_000, 24, 4, 32, 0x5AFE_0024_1920),
        (384_000, 32, 4, 32, 0x5AFE_0032_3840),
        (768_000, 32, 4, 32, 0x5AFE_0032_7680),
        (96_000, 20, 3, 24, 0x5AFE_0020_9600),
        (96_000, 20, 4, 32, 0x5AFE_0020_9600),
        (44_100, 8, 2, 16, 0x5AFE_0008_4410),
    ];

    for (rate, src_bits, cb, vb, seed) in cases {
        let fix = ensure_hw_safe_flac(rate, src_bits, seed);
        let mut out = WasapiExclusiveOutput::for_device(&dev_id);
        let rep = run_file_with_candidate(&fix.path, pcm_cand(rate, cb, vb), &mut out, true, None)
            .unwrap_or_else(|e| panic!("failed {src_bits}/{rate} in {cb}B/{vb}: {e}"));
        let tap = rep.session.tap.expect("tap report");
        assert_eq!(tap.md5_native, fix.expected_md5);
        assert_eq!(Some(tap.md5_native), rep.streaminfo_md5);
        assert_eq!(tap.data_frames, fix.frames as u64);
        assert_eq!(tap.padding_violations + tap.silence_inside_data, 0);
        let errs = rep.shared.underruns.load(Ordering::Relaxed)
            + rep.shared.write_failures.load(Ordering::Relaxed);
        assert_eq!(errs, 0);
    }
}
