// SPDX-License-Identifier: GPL-3.0-or-later

//! Phase 7 integration and unit tests covering Scenarios 16, 17, 19, 20 and A–I.

use crate::bridge::compat_actions::CompatAction as Act;
use crate::bridge::effective_output::resolve_effective_output;
use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::commands::{
    core_output_apply_compat_action as apply_act, core_output_apply_compat_action_str as apply_str,
    core_output_select as sel_out, core_player_play as play_cmd, core_player_snapshot as snap_cmd,
};
use crate::settings::app_settings::{AppSettings, BackendChoice as Bc, DsdModeChoice as Dm};
use crate::wire::incompat_payload::{IncompatPayload, VOLUME_WARNING_VI, map_incompat};
use bitmusic_engine_core::*;
use bitmusic_output_asio::{
    fake_asio_driver::{FakeAsioDriver, FakeDriverConfig},
    ffi_iasio_vtable::ASIOSTFloat32LSB,
};
use bitmusic_output_wasapi::{EndpointState as EpSt, WasapiDeviceEvent as DevEv};
use bitmusic_test_fixtures::dsf_writer::write_dsf_file;
use bitmusic_test_fixtures::{signal::hw_safe_signal, wav_writer::write_wav_pcm};
use std::{fs, sync::atomic::Ordering::Release, time::Duration};

const XI1_ID: &str = "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}";

#[test]
fn scenario_a_and_i_wire_contract_per_backend_actions_and_v01_settings_json() {
    let f = DeviceFormat {
        rate: 384_000,
        channels: 2,
        container_bytes: 3,
        valid_bits: 24,
        encoding: Encoding::Pcm,
    };
    let (u, ux, s, c) = ("use_shared", "use_exclusive", "skip_track", "choose_device");
    let (r, o) = ("retry", "open_sound_settings");
    let fmt_e = OutputError::FormatNotSupported(f);
    let ex_e = OutputError::ExclusiveDisabled;
    let busy_e = OutputError::DeviceInUse;
    let lost_e = OutputError::DeviceInvalidated;
    let drv_e = OutputError::DriverRejected { hresult: -1 };
    let ev_e = OutputError::EventsNotFiring;
    let flt_e = OutputError::AsioFloatOnly;
    let dsd_e = OutputError::NegotiationFailed(NegotiateError::DsdRequiresExclusive);
    let wx = BackendKind::WasapiExclusive;
    let (ws, asio) = (BackendKind::WasapiShared, BackendKind::Asio);
    for (err, bk, k, acts) in [
        (&fmt_e, wx, "format_unsupported", &[u, s, c][..]),
        (&fmt_e, ws, "format_unsupported", &[s, c][..]),
        (&fmt_e, asio, "format_unsupported", &[s, c][..]),
        (&ex_e, wx, "exclusive_disabled", &[o, u, r, c][..]),
        (&busy_e, wx, "device_busy", &[r, u, c][..]),
        (&busy_e, asio, "device_busy", &[r, c][..]),
        (&lost_e, asio, "device_lost", &[c, r][..]),
        (&drv_e, wx, "driver_error", &[r, u, c][..]),
        (&drv_e, asio, "driver_error", &[r, c][..]),
        (&ev_e, wx, "events_not_firing", &[u, r, c][..]),
        (&ev_e, asio, "events_not_firing", &[r, c][..]),
        (&flt_e, asio, "asio_float_only", &[c][..]),
        (&dsd_e, ws, "dsd_requires_exclusive", &[ux, s, c][..]),
        (&dsd_e, asio, "dsd_requires_exclusive", &[s, c][..]),
    ] {
        let p = map_incompat(err, bk, Some(XI1_ID)).unwrap();
        assert_eq!(
            (p.kind.as_str(), p.volume_warning_vi.as_str()),
            (k, VOLUME_WARNING_VI)
        );
        assert_eq!(p.actions, acts);
        assert!(!p.details.is_empty() && !p.actions.iter().any(|a| a == "use_polling"));
        assert!(bk == wx || !p.actions.iter().any(|a| a == u));
        assert!(bk == ws || !p.actions.iter().any(|a| a == ux));
        assert!(p.actions.iter().all(|a| Act::parse_wire(a).is_ok()));
    }
    let sample = map_incompat(&fmt_e, wx, Some("ep-1")).unwrap();
    let val = serde_json::to_value(&sample).unwrap();
    assert!(val["details"].is_array() && val["volume_warning_vi"].is_string());
    assert_eq!(
        serde_json::from_value::<IncompatPayload>(val).unwrap(),
        sample
    );

    let v01 = r#"{"backend":"wasapi_exclusive","device_id":"ep-1","dsd_mode":"dop","dop_enabled_devices":["ep-1"]}"#;
    let s01: AppSettings = serde_json::from_str(v01).unwrap();
    assert_eq!(s01.backend, Bc::WasapiExclusive);
    assert!(s01.is_dop_enabled_for(Some("ep-1")) && s01.shared_devices.is_empty());
}

#[test]
fn scenarios_b_to_h_and_rows_19_20_full_lifecycle() {
    let dir = std::env::temp_dir().join("bitmusic_p7_compat_scenarios_all");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let (wav1, wav2, dsf) = (dir.join("t1.wav"), dir.join("t2.wav"), dir.join("t3.dsf"));
    let sig = hw_safe_signal(0x7001, 44_100, 44_100 * 2, 2, 16);
    write_wav_pcm(&wav1, 44_100, 2, 16, &sig).unwrap();
    write_wav_pcm(&wav2, 48_000, 2, 16, &sig).unwrap();
    write_dsf_file(&dsf, 2_822_400, 2, true, &vec![0x69; 8192]).unwrap();

    let sf = dir.join("settings.json");
    let lib = LibraryHandle::open(dir.join("lib.sqlite3")).unwrap();
    let eng = EngineHandle::new_mock(&sf).unwrap();
    eng.register_mock_device("default-ep", "USB DAC", true);
    eng.register_mock_device("ep-spk", "Speakers", false);
    eng.register_mock_device(XI1_ID, "XI1", false);
    eng.register_mock_device("Fake ASIO Driver", "Fake ASIO", false);
    let wtx = eng.install_mock_device_watch();
    eng.player()
        .load(vec![TrackRef::new(1, &wav1), TrackRef::new(2, &wav2)], 0)
        .unwrap();

    eng.set_mock_open_error_for_test(Some(OutputError::ExclusiveDisabled));
    assert!(play_cmd(&eng).is_err());
    let snap_b = snap_cmd(&eng, &lib);
    assert!(snap_b.device_id.is_none());
    assert_eq!(snap_b.effective_device_id.as_deref(), Some("default-ep"));
    assert_eq!(snap_b.last_incompat.unwrap().kind, "exclusive_disabled");
    assert_eq!(eng.drain_pending_incompat().len(), 1);
    assert!(apply_str(&eng, "use_polling", None).is_err());
    assert!(apply_act(&eng, Act::UseShared, Some("unlisted-ep".into())).is_err());

    eng.set_mock_open_error_for_test(None);
    apply_act(&eng, Act::SkipTrack, None).unwrap();
    assert_eq!(eng.player().snapshot().track_id.map(|t| t.0), Some(2));
    let ev_def = DevEv::DefaultRenderChanged {
        device_id: Some("ep-spk".into()),
    };
    wtx.send(ev_def).unwrap();
    let lbl = eng.poll_device_watch().default_label_updated;
    assert_eq!(lbl.as_deref(), Some("Speakers"));
    assert_eq!(eng.effective_device_id().as_deref(), Some("default-ep"));
    assert_eq!(eng.player().snapshot().state, PlayerState::Playing);

    sel_out(&eng, snap_b.backend, snap_b.device_id, Dm::Native).unwrap();
    let disk: AppSettings = serde_json::from_str(&fs::read_to_string(&sf).unwrap()).unwrap();
    assert!(disk.device_id.is_none());

    apply_act(&eng, Act::UseShared, None).unwrap();
    assert_eq!(eng.player().snapshot().state, PlayerState::Stopped);
    assert!(eng.settings().device_id.is_none());
    assert_eq!(eng.settings().shared_devices, ["default-ep"]);
    let eff_def = resolve_effective_output(&eng.settings(), Some("default-ep"));
    assert_eq!(eff_def.backend, BackendKind::WasapiShared);

    eng.register_mock_device("default-ep", "USB DAC", true);
    play_cmd(&eng).unwrap();
    let snap_e = snap_cmd(&eng, &lib);
    assert!(snap_e.effective_backend == "wasapi_shared" && !snap_e.bit_perfect.ok);

    let is_err = |e: &PlayerEvent| matches!(e, PlayerEvent::OutputError { .. });
    let count_inv = |evs: Vec<PlayerEvent>| evs.iter().filter(|e| is_err(e)).count();
    let sh_err = &eng.player().shared().error_code;
    let ev_rm = DevEv::Removed {
        device_id: "default-ep".into(),
    };
    wtx.send(ev_rm.clone()).unwrap();
    eng.poll_device_watch();
    sh_err.fetch_or(OutputErrorFlags::DeviceInvalidated, Release);
    std::thread::sleep(Duration::from_millis(35));
    assert_eq!(count_inv(eng.drain_player_events()), 1);

    let ev_add = DevEv::StateChanged {
        device_id: "default-ep".into(),
        state: EpSt::Active,
    };
    wtx.send(ev_add).unwrap();
    let prompt = eng.poll_device_watch().reconnected.unwrap();
    assert_eq!(prompt.label_vi, "Phát tiếp trên USB DAC");
    assert_eq!(eng.player().snapshot().state, PlayerState::Error);

    play_cmd(&eng).unwrap();
    let _ = eng.drain_player_events();
    sh_err.fetch_or(OutputErrorFlags::DeviceInvalidated, Release);
    std::thread::sleep(Duration::from_millis(35));
    wtx.send(ev_rm).unwrap();
    eng.poll_device_watch();
    assert_eq!(count_inv(eng.drain_player_events()), 1);

    let fcfg = FakeDriverConfig {
        sample_type: ASIOSTFloat32LSB,
        ..FakeDriverConfig::default()
    };
    eng.set_asio_factory_for_test(Some(FakeAsioDriver::into_factory(fcfg)));
    sel_out(&eng, Bc::Asio, Some("Fake ASIO Driver".into()), Dm::Dop).unwrap();
    eng.player().load(vec![TrackRef::new(1, &wav1)], 0).unwrap();
    assert!(play_cmd(&eng).is_err());
    let inc_asio = eng.last_incompat().unwrap();
    assert!(inc_asio.kind == "asio_float_only" && inc_asio.actions == ["choose_device"]);
    eng.set_asio_factory_for_test(None);

    sel_out(&eng, Bc::WasapiExclusive, Some(XI1_ID.into()), Dm::Dop).unwrap();
    apply_act(&eng, Act::UseShared, Some(XI1_ID.into())).unwrap();
    eng.player().load(vec![TrackRef::new(3, &dsf)], 0).unwrap();
    let opens0 = eng.open_attempts();
    assert!(play_cmd(&eng).is_err() && eng.open_attempts() == opens0);
    assert_eq!(eng.last_incompat().unwrap().kind, "dsd_requires_exclusive");
    let _ = fs::remove_dir_all(&dir);
}
