// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    AudioOutput, BackendKind, DeviceFormat, Encoding, OpenOptions, OutputError as OutErr,
    OutputErrorFlags as Flags, OutputShared, VolumeCaps, VolumeLockReason,
};
#[cfg(feature = "hw-tests")]
use bitmusic_engine_core::{
    NotBitPerfectReason as BpReason, Player, PlayerOptions, TrackId, TrackRef,
};
use bitmusic_output_wasapi::{
    DeviceWatchHandle, DisconnectReason, EndpointState, WasapiDeviceEvent as DevEv,
    WasapiSharedOutput, map_session_disconnect_reason,
};
#[cfg(feature = "hw-tests")]
use bitmusic_test_fixtures::{
    fixture_cache::{ensure_cached_file, fixture_cache_dir},
    flac_cli::{encode_wav_to_flac, read_flac_streaminfo_md5},
    signal::{assert_hw_safe_peak, compute_pcm_md5, hw_safe_signal},
    wav_writer::write_wav_pcm,
};
use std::sync::Arc;
use std::sync::atomic::Ordering::{Acquire, Release};
use std::time::{Duration, Instant};

const fn dev_fmt(rate: u32, cb: u8, vb: u8, encoding: Encoding) -> DeviceFormat {
    DeviceFormat {
        rate,
        channels: 2,
        container_bytes: cb,
        valid_bits: vb,
        encoding,
    }
}

#[test]
fn shared_output_supports_pcm_containers_and_rejects_dsd_on_supports_and_open() {
    let mut out = WasapiSharedOutput::new_mock(Some("mock-ep".into()));
    assert_eq!(out.backend(), BackendKind::WasapiShared);
    for (cb, vb) in [(2, 16), (3, 24), (4, 24), (4, 32)] {
        let fmt = dev_fmt(48_000, cb, vb, Encoding::Pcm);
        assert!(out.supports(&fmt).unwrap());
    }
    for fmt in [
        dev_fmt(48_000, 3, 16, Encoding::Pcm),
        dev_fmt(176_400, 3, 24, Encoding::Dop),
        dev_fmt(2_822_400, 1, 8, Encoding::NativeDsd),
    ] {
        assert!(!out.supports(&fmt).unwrap());
    }

    for enc in [Encoding::Dop, Encoding::NativeDsd] {
        let (mut prod, cons) = rtrb::RingBuffer::<u8>::new(64);
        prod.push(0x7F).unwrap();
        let sh = Arc::new(OutputShared::new());
        let fmt = dev_fmt(176_400, 3, 24, enc);
        let fail = out
            .open(&fmt, cons, sh, OpenOptions::default())
            .unwrap_err();
        assert_eq!(fail.error, OutErr::FormatNotSupported(fmt));
        assert_eq!(fail.consumer.slots(), 1);
    }

    let exp_caps = VolumeCaps::Locked {
        reason: VolumeLockReason::NonHardwareBackend,
    };
    assert_eq!(out.volume_caps(), exp_caps);
    assert_eq!(out.set_hardware_volume(-3.0), Err(OutErr::VolumeLocked));
}

#[test]
fn shared_output_mock_session_streams_pcm_and_session_disconnect_maps_each_reason() {
    assert_eq!(
        map_session_disconnect_reason(DisconnectReason::DeviceRemoval),
        Flags::DeviceInvalidated
    );
    assert_eq!(
        map_session_disconnect_reason(DisconnectReason::FormatChanged),
        Flags::DriverResetRequest
    );
    assert_eq!(
        map_session_disconnect_reason(DisconnectReason::ExclusiveModeOverride),
        Flags::DriverResetRequest
    );

    let mut out = WasapiSharedOutput::new_mock(Some("mock-ep".into()));
    let fmt = dev_fmt(48_000, 2, 16, Encoding::Pcm);
    let (mut prod, cons) = rtrb::RingBuffer::<u8>::new(480 * 4 * 8);
    prod.push_entire_slice(&vec![0x11u8; 480 * 4 * 4]).unwrap();
    let sh = Arc::new(OutputShared::new());
    out.open(&fmt, cons, Arc::clone(&sh), OpenOptions::default())
        .unwrap();
    out.start().unwrap();

    let t0 = Instant::now();
    while sh.data_frames.load(Acquire) < 480 {
        assert!(t0.elapsed() < Duration::from_millis(500));
        std::thread::sleep(Duration::from_millis(5));
    }

    for (reason, expected_flag) in [
        (DisconnectReason::DeviceRemoval, Flags::DeviceInvalidated),
        (DisconnectReason::FormatChanged, Flags::DriverResetRequest),
        (
            DisconnectReason::ExclusiveModeOverride,
            Flags::DriverResetRequest,
        ),
    ] {
        sh.error_code.store(0, Release);
        out.simulate_session_disconnect(reason);
        assert_eq!(sh.error_code.load(Acquire) & expected_flag, expected_flag);
    }
    sh.eos.store(true, Release);
    out.stop().unwrap();
    assert!(out.close().unwrap().tap.is_none());
}

#[test]
fn device_watch_mock_emits_hotplug_loss_reconnect_and_default_change() {
    let (watch, tx) = DeviceWatchHandle::new_mock();
    let id = "ep-xi1".to_string();
    tx.send(DevEv::Removed {
        device_id: id.clone(),
    })
    .unwrap();
    let st_ev = DevEv::StateChanged {
        device_id: id.clone(),
        state: EndpointState::Unplugged,
    };
    tx.send(st_ev).unwrap();
    tx.send(DevEv::Added { device_id: id }).unwrap();
    let def_ev = DevEv::DefaultRenderChanged {
        device_id: Some("ep-spk".into()),
    };
    tx.send(def_ev.clone()).unwrap();

    let evs = watch.drain_events();
    assert_eq!(evs.len(), 4);
    assert!(evs[0].is_loss_of("ep-xi1") && evs[1].is_loss_of("ep-xi1"));
    assert_eq!(evs[2].active_or_added_id(), Some("ep-xi1"));
    assert_eq!(evs[3], def_ev);
}

#[cfg(feature = "hw-tests")]
fn ensure_hw_safe_shared_flac(rate: u32, bits: u8, secs: usize, seed: u64) -> std::path::PathBuf {
    let samples = hw_safe_signal(seed, rate, rate as usize * secs, 2, bits);
    assert_hw_safe_peak(&samples, bits);
    let expected_md5 = compute_pcm_md5(&samples, bits);
    let name = format!("hw_safe_p7_shared_{bits}_{rate}_{secs}s.flac");
    let target = fixture_cache_dir().join("hw_safe").join(name);
    let path = ensure_cached_file(&target, |tmp| {
        let tmp_wav = tmp.with_extension("tmp.wav");
        write_wav_pcm(&tmp_wav, rate, 2, bits, &samples).map_err(|e| e.to_string())?;
        let res = encode_wav_to_flac(&tmp_wav, tmp);
        let _ = std::fs::remove_file(&tmp_wav);
        res
    })
    .unwrap();
    assert_eq!(expected_md5, read_flac_streaminfo_md5(&path).unwrap());
    path
}

#[cfg(feature = "hw-tests")]
#[test]
fn hw_shared_xi1_flac_16_44k1_and_24_192k_60s_zero_underruns() {
    let dev_id = std::env::var("BITMUSIC_HW_DEVICE")
        .unwrap()
        .trim()
        .to_owned();
    assert!(!dev_id.is_empty());
    let f16 = ensure_hw_safe_shared_flac(44_100, 16, 30, 0x5AFE_0716_4410);
    let f24 = ensure_hw_safe_shared_flac(192_000, 24, 30, 0x5AFE_0724_1920);
    let opts = PlayerOptions {
        backend: BackendKind::WasapiShared,
        device_id: Some(dev_id.clone()),
        dop_enabled_for_device: false,
        ..PlayerOptions::default()
    };
    let out = WasapiSharedOutput::new(Some(dev_id));
    let player = Player::with_options(out, opts).unwrap();
    player
        .load(vec![TrackRef::new(1, &f16), TrackRef::new(2, &f24)], 0)
        .unwrap();
    player.play().unwrap();

    std::thread::sleep(Duration::from_millis(500));
    let snap = player.snapshot();
    assert_eq!(snap.backend, BackendKind::WasapiShared);
    assert!(!snap.bit_perfect.ok);
    assert!(
        snap.bit_perfect
            .reasons
            .contains(&BpReason::NonExclusiveBackend)
    );
    assert!(player.wait_until_stopped(Duration::from_secs(80)));
    assert_eq!(player.track_underruns(TrackId(1)), 0);
    assert_eq!(player.track_underruns(TrackId(2)), 0);
}
