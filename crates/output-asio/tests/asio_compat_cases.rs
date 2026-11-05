// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::*;
use bitmusic_output_asio::{
    driver_registry::{KNOWN_ASIO_WRAPPER_PATTERNS, is_asio_wrapper_driver},
    fake_asio_driver::*,
    ffi_iasio_vtable::*,
    rt_callbacks::asio_callbacks_table,
    sample_type_mapping::select_asio_buffer_size,
    *,
};
use bitmusic_test_fixtures::{
    dsf_writer::write_dsf_file, fixture_cache::fixture_cache_dir, prng::compute_native_pcm_md5,
    sigma_delta_modulator::hw_safe_dsd_stream, signal::hw_safe_signal, wav_writer::write_wav_pcm,
};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

static ASIO_LOCK: Mutex<()> = Mutex::new(());

fn write_wav(
    sub: &str,
    name: &str,
    seed: u64,
    frames: usize,
    bits: u8,
) -> (std::path::PathBuf, Vec<i32>) {
    let dir = fixture_cache_dir().join(sub);
    std::fs::create_dir_all(&dir).unwrap();
    let wav = dir.join(name);
    let sig = hw_safe_signal(seed, 48_000, frames, 2, bits);
    write_wav_pcm(&wav, 48_000, 2, bits, &sig).unwrap();
    (wav, sig)
}

#[test]
fn row_21_asio_wrapper_detection_and_pcm_unverified_asio_wrapper_status() {
    let _g = ASIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    assert_eq!(KNOWN_ASIO_WRAPPER_PATTERNS.len(), 7);
    let wrappers = "ASIO4ALL v2|asio4all v2.15|FlexASIO|flexasio|ASIO2WASAPI|ASIO2KS|KoordASIO|Generic Low Latency ASIO Driver|Realtek ASIO";
    assert!(wrappers.split('|').all(is_asio_wrapper_driver));
    assert!(!is_asio_wrapper_driver("ONIX_XI1 ASIO") && !is_asio_wrapper_driver(""));
    let (wav, _) = write_wav("asio_compat_r21", "pcm16_48k.wav", 0x2101, 14_400, 16);
    let mut w_cfg = FakeDriverConfig::wrapper("ASIO4ALL v2");
    w_cfg.callback_sleep = Some(Duration::from_millis(2));
    let out = fake_named_asio("ASIO4ALL v2", &w_cfg);
    assert!(out.device_is_wrapper() && out.device_is_wrapper());
    let calls = Arc::new(AtomicU64::new(0));
    let player = Player::new(CountingAsioOutput(out, Arc::clone(&calls))).unwrap();
    player.load(vec![TrackRef::new(1, &wav)], 0).unwrap();
    player.play().unwrap();
    let open_calls = calls.load(Ordering::Relaxed);
    std::thread::sleep(Duration::from_millis(70));
    let reason = NotBitPerfectReason::UnverifiedAsioWrapper;
    let ps = player.snapshot();
    assert!(ps.state == PlayerState::Playing && !ps.bit_perfect.ok);
    assert!(ps.bit_perfect.reasons.contains(&reason));
    assert_eq!(calls.load(Ordering::Relaxed), open_calls);
    assert!(player.wait_until_stopped(Duration::from_secs(5)));
    let bp = player.snapshot().bit_perfect;
    assert!(!bp.ok && bp.reasons.contains(&reason) && reason.code() == "UNVERIFIED_ASIO_WRAPPER");
    let mut bp_evs = 0;
    for e in player.drain_events() {
        if let PlayerEvent::BitPerfectChanged(s) = e {
            assert!(!s.ok && s.reasons.contains(&reason));
            bp_evs += 1;
        }
    }
    assert!(bp_evs > 0);
}

#[test]
fn row_22_and_scenarios_a_b_right_aligned_int32_16_18_20_24_and_no_truncation() {
    let _g = ASIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    for (st, vb, src_bits, seed) in [
        (ASIOSTInt32LSB16, 16u8, 16u8, 0x2416),
        (ASIOSTInt32LSB18, 18u8, 16u8, 0x2516),
        (ASIOSTInt32LSB20, 20u8, 16u8, 0x2616),
        (ASIOSTInt32LSB24, 24u8, 16u8, 0x2716),
        (ASIOSTInt32LSB24, 24u8, 24u8, 0x2724),
    ] {
        assert_eq!(asio_sample_type_to_pcm_container(st).unwrap(), (4, vb));
        let tag = format!("s_{st}_{src_bits}.wav");
        let (wav, sig) = write_wav("asio_compat_r22", &tag, seed, 2_400, src_bits);
        let cfg = FakeDriverConfig::right_aligned(st);
        let mut out = fake_asio(&cfg);
        let c = dev_cand(48_000, 4, vb, Encoding::Pcm);
        let rep = run_file_with_candidate(&wav, c, &mut out, true, None).unwrap();
        let tap = rep.session.tap.unwrap();
        assert_eq!(tap.md5_native, compute_native_pcm_md5(&sig, src_bits));
        assert_eq!(tap.padding_violations, 0);
        let (words, shift) = (cfg.captured_ch0_words.lock().unwrap(), 32 - vb);
        assert!(!words.is_empty() && words.iter().all(|&w| ((w << shift) >> shift) == w));
    }
    let mut out24 = fake_asio(&FakeDriverConfig::right_aligned(ASIOSTInt32LSB16));
    assert_rejects_format(&mut out24, dev_fmt(48_000, 4, 24, Encoding::Pcm));
    let fmt16 = dev_fmt(48_000, 4, 16, Encoding::Pcm);
    let err = open_err(&mut out24, fmt16, Some(24));
    assert_eq!(err, OutputError::FormatNotSupported(fmt16));
}

#[test]
fn row_23_float32_and_float64_asio_drivers_rejected_with_format_not_supported() {
    let _g = ASIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let fmt = dev_fmt(48_000, 4, 32, Encoding::Pcm);
    for st in [ASIOSTFloat32LSB, ASIOSTFloat64LSB] {
        assert!(asio_sample_type_to_pcm_container(st).is_err());
        let mut out = fake_asio(&FakeDriverConfig::float_only(st));
        assert_eq!(out.supports(&fmt), Err(OutputError::AsioFloatOnly));
        assert_eq!(open_err(&mut out, fmt, None), OutputError::AsioFloatOnly);
    }
}

#[test]
fn scenarios_c_and_d_wrapper_refuses_dsd_dop_and_native_without_opening_driver() {
    let dir = fixture_cache_dir().join("asio_compat_scen_cd");
    std::fs::create_dir_all(&dir).unwrap();
    let dsf = dir.join("wrap_dsd64.dsf");
    let raw = hw_safe_dsd_stream(0x2301, 2_822_400, 4_096, 2);
    write_dsf_file(&dsf, 2_822_400, 2, false, &raw).unwrap();
    let src = analyze_source(&dsf).unwrap().format;
    for dsd_mode in [DsdMode::Dop, DsdMode::Native] {
        let ctx = NegotiateCtx {
            backend: BackendKind::Asio,
            dsd_mode,
            dop_enabled_for_device: true,
            device_is_wrapper: true,
        };
        let res = negotiate(&src, &ctx);
        assert_eq!(res, Err(NegotiateError::DsdRequiresExclusive));
    }
    let cfg = FakeDriverConfig::wrapper("FlexASIO");
    let mut out = fake_named_asio("FlexASIO", &cfg);
    assert_rejects_format(&mut out, dev_fmt(176_400, 4, 32, Encoding::Dop));
    assert_rejects_format(&mut out, dev_fmt(2_822_400, 1, 8, Encoding::NativeDsd));
    assert_eq!(cfg.open_count.load(Ordering::Acquire), 0);
}

#[test]
fn row_24_and_scenario_e_reset_limiter_latencies_changed_overload_and_call_order() {
    let _g = ASIO_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (t0, secs) = (Instant::now(), Arc::new(AtomicU64::new(0)));
    let s_cl = Arc::clone(&secs);
    let mut lim = DriverResetLimiter::with_clock(move || {
        t0 + Duration::from_secs(s_cl.load(Ordering::Relaxed))
    });
    assert!(lim.record_reset() && lim.record_reset() && lim.record_reset());
    secs.store(9, Ordering::Relaxed);
    assert!(!lim.record_reset());
    secs.store(12, Ordering::Relaxed);
    assert!(lim.record_reset());
    let msg_cb = asio_callbacks_table().asio_message;
    for _ in 0..10 {
        // SAFETY: `asio_message` with `kAsioLatenciesChanged` is safe with null pointers.
        let rc = unsafe { msg_cb(kAsioLatenciesChanged, 0, null_mut(), null_mut()) };
        assert_eq!(rc, 1);
    }
    assert_eq!(select_asio_buffer_size(64, 2048, 300, -1, false), 512);
    assert_eq!(select_asio_buffer_size(64, 2048, 300, 32, false), 288);
    let (wav, _) = write_wav("asio_compat_r24", "storm_48k.wav", 0x2405, 48_000, 16);
    let p_sw = Player::new(fake_asio(&FakeDriverConfig::reset_storm(2, 3))).unwrap();
    p_sw.load(vec![TrackRef::new(1, &wav)], 0).unwrap();
    p_sw.play().unwrap();
    let dl = Instant::now() + Duration::from_secs(5);
    while p_sw.reopen_count() < 3 && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(5));
    }
    let set_cmd = PlayerCommand::SetOutput {
        backend: BackendKind::Asio,
        device_id: Some("Switched".into()),
        dsd_mode: DsdMode::Dop,
    };
    p_sw.send(set_cmd).unwrap();
    let flag = OutputErrorFlags::DriverResetRequest;
    p_sw.shared().set_error(flag);
    while p_sw.reopen_count() < 4 && Instant::now() < dl {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(p_sw.reopen_count() == 4 && p_sw.snapshot().state != PlayerState::Error);
    p_sw.stop().unwrap();
    let cfg = FakeDriverConfig::reset_storm(2, 5);
    let player = Player::new(fake_asio(&cfg)).unwrap();
    player.load(vec![TrackRef::new(1, &wav)], 0).unwrap();
    player.play().unwrap();
    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    assert_eq!(player.snapshot().state, PlayerState::Error);
    assert_eq!(player.reopen_count(), 3);
    let ev = PlayerEvent::OutputError {
        kind: OutputError::DriverResetLoop,
    };
    assert!(player.drain_events().contains(&ev));
    let ord = cfg.call_order.lock().unwrap();
    let tail = ["init", "setSampleRate", "getBufferSize", "createBuffers"];
    assert_eq!(&ord[ord.len() - 4..], tail);
}
