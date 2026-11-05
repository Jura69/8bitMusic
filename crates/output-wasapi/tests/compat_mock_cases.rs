// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BackendKind, DeviceFormat, DsdMode, Encoding, NegotiateCtx, OutputError as OutErr,
    OutputErrorFlags as Flags, SourceFormat, SourceKind, clamp_hardware_volume,
};
use bitmusic_output_wasapi::{
    EndpointTransportKind, EventsWatchdog, ExclusiveEndpoint, FIRST_EVENT_GRACE_MS,
    MockExclusiveEndpoint as MockEp, WatchdogDecision as Wd, device_format_to_wave_format as to_wf,
    negotiate_on_endpoint as neg_ep, open_exclusive_with_retry as open_retry,
    probe_endpoint_exclusive_format as probe_fmt,
};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_BUFDURATION_PERIOD_NOT_EQUAL, AUDCLNT_E_BUFFER_SIZE_ERROR, AUDCLNT_E_DEVICE_IN_USE,
    AUDCLNT_E_DEVICE_INVALIDATED, AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED,
    AUDCLNT_E_INVALID_DEVICE_PERIOD, AUDCLNT_E_SERVICE_NOT_RUNNING,
};
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE as WF_EXT;

const fn pcm_src(rate: u32, bits: u8) -> SourceFormat {
    SourceFormat {
        rate,
        channels: 2,
        kind: SourceKind::Pcm { bits },
    }
}
const fn pcm_dev(rate: u32, cb: u8, vb: u8) -> DeviceFormat {
    DeviceFormat {
        rate,
        channels: 2,
        container_bytes: cb,
        valid_bits: vb,
        encoding: Encoding::Pcm,
    }
}
const fn excl_ctx() -> NegotiateCtx {
    NegotiateCtx {
        backend: BackendKind::WasapiExclusive,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: true,
        device_is_wrapper: false,
    }
}

#[test]
fn rows_1_2_3_4_negotiate_3b24_4b32_24in32_and_reject_32bit_downgrade() {
    let src24 = pcm_src(96_000, 24);
    let c1 = neg_ep(&src24, &excl_ctx(), &MockEp::xi1()).unwrap();
    assert_eq!((c1.format.container_bytes, c1.format.valid_bits), (3, 24));
    assert!(c1.bit_perfect_possible);

    let c2 = neg_ep(&src24, &excl_ctx(), &MockEp::dac_4b32_for_24bit()).unwrap();
    assert_eq!((c2.format.container_bytes, c2.format.valid_bits), (4, 32));
    assert!(c2.bit_perfect_possible);

    let mut rtk = MockEp::realtek_24_in_32_only();
    let c3 = neg_ep(&src24, &excl_ctx(), &rtk).unwrap();
    assert_eq!((c3.format.container_bytes, c3.format.valid_bits), (4, 24));
    assert!(c3.bit_perfect_possible);
    let init = open_retry(&mut rtk, &c3.format, None).unwrap();
    assert_eq!(init.wave_format.get_bitspersample(), 32);
    assert_eq!(init.wave_format.get_validbitspersample(), 24);

    let err32 = neg_ep(&pcm_src(96_000, 32), &excl_ctx(), &rtk).unwrap_err();
    assert_eq!(err32, OutErr::FormatNotSupported(pcm_dev(96_000, 4, 32)));
}

#[test]
fn rows_5_6_waveformatex_quirk_only_for_16bit_and_channel_mask_fallback() {
    let ep_wfex = MockEp::default().accept_waveformatex_only(16);
    let wf16 = to_wf(&pcm_dev(44_100, 2, 16)).unwrap();
    let m16 = probe_fmt(&ep_wfex, None, &wf16, true).unwrap().unwrap();
    assert_ne!(u32::from(m16.wave_fmt.Format.wFormatTag), WF_EXT);

    ep_wfex.probe_log.borrow_mut().clear();
    let wf24_32 = to_wf(&pcm_dev(96_000, 4, 24)).unwrap();
    assert!(probe_fmt(&ep_wfex, None, &wf24_32, true).unwrap().is_none());
    let log = ep_wfex.probe_log.borrow();
    assert!(log.iter().all(|(t, _, _, _)| u32::from(*t) == WF_EXT));

    let ep_m0 = MockEp::default().accept_extensible(24, 24, Some(0));
    let wf24 = to_wf(&pcm_dev(96_000, 3, 24)).unwrap();
    let m0 = probe_fmt(&ep_m0, None, &wf24, true).unwrap().unwrap();
    assert_eq!(m0.get_dwchannelmask(), 0);
}

#[test]
fn rows_7_8_aligned_buffer_and_default_period_retries_succeed() {
    let fmt = pcm_dev(48_000, 2, 16);
    let mut ep_min = MockEp::xi1();
    let res_min = open_retry(&mut ep_min, &fmt, Some(10_000)).unwrap();
    assert_eq!(res_min.period_hns, 30_000);

    let mut ep = MockEp::xi1().with_require_aligned_period(192, 40_000);
    let res7 = open_retry(&mut ep, &fmt, Some(30_000)).unwrap();
    assert_eq!((res7.period_hns, res7.buffer_frames), (40_000, 192));
    assert_eq!(
        (ep.recreate_calls, &ep.init_periods_hns[..]),
        (1, &[30_000, 40_000][..])
    );

    for hr in [
        AUDCLNT_E_INVALID_DEVICE_PERIOD.0,
        AUDCLNT_E_BUFFER_SIZE_ERROR.0,
        AUDCLNT_E_BUFDURATION_PERIOD_NOT_EQUAL.0,
    ] {
        let mut ep_p = MockEp::xi1().with_require_default_period(hr);
        let res8 = open_retry(&mut ep_p, &fmt, Some(30_000)).unwrap();
        assert_eq!((res8.period_hns, ep_p.recreate_calls), (100_000, 1));
        assert_eq!(ep_p.init_periods_hns, vec![30_000, 100_000]);
    }
}

#[test]
fn rows_9_10_device_in_use_retries_1_10_100ms_then_returns_device_in_use() {
    let fmt = pcm_dev(96_000, 3, 24);
    let busy = AUDCLNT_E_DEVICE_IN_USE.0;
    let mut ep_ok = MockEp::xi1().with_init_script([Err(busy), Err(busy), Ok(())]);
    open_retry(&mut ep_ok, &fmt, None).unwrap();
    assert_eq!(
        (ep_ok.recreate_calls, &ep_ok.backoff_sleeps_ms[..]),
        (2, &[1, 10][..])
    );

    let mut ep_f = MockEp::xi1().with_init_script([Err(busy), Err(busy), Err(busy), Err(busy)]);
    let err10 = open_retry(&mut ep_f, &fmt, None).unwrap_err();
    assert_eq!((err10, ep_f.recreate_calls), (OutErr::DeviceInUse, 3));
    assert_eq!(ep_f.backoff_sleeps_ms, vec![1, 10, 100]);
}

#[test]
fn rows_11_13_14_15_preserve_hresult_mappings_on_probe_and_initialize() {
    let fmt = pcm_dev(48_000, 2, 16);
    let mut ep11 = MockEp::xi1().with_init_script([Err(AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED.0)]);
    let err11 = open_retry(&mut ep11, &fmt, None).unwrap_err();
    assert_eq!((err11, ep11.recreate_calls), (OutErr::ExclusiveDisabled, 0));

    let ep13 = MockEp::xi1().with_probe_hresult(AUDCLNT_E_DEVICE_INVALIDATED.0);
    let err13 = neg_ep(&pcm_src(48_000, 16), &excl_ctx(), &ep13).unwrap_err();
    assert_eq!(err13, OutErr::DeviceInvalidated);

    let mut ep14 = MockEp::xi1().with_init_script([Err(AUDCLNT_E_SERVICE_NOT_RUNNING.0)]);
    let err14 = open_retry(&mut ep14, &fmt, None).unwrap_err();
    assert_eq!(err14, OutErr::ServiceUnavailable);

    let hr = -2004287439i32;
    let mut ep15 = MockEp::xi1().with_init_script([Err(hr)]);
    let err15 = open_retry(&mut ep15, &fmt, None).unwrap_err();
    assert_eq!(err15, OutErr::DriverRejected { hresult: hr });
}

#[test]
fn row_12_events_watchdog_distinguishes_events_not_firing_from_rt_stalled() {
    let mut wd = EventsWatchdog::new(100);
    assert_eq!(
        wd.on_timeout(FIRST_EVENT_GRACE_MS - 10),
        Wd::ContinueWaiting
    );
    assert_eq!(wd.on_timeout(10), Wd::QueryClockAfterGrace);
    assert_eq!(wd.classify_after_grace(Some(580)), Flags::EventsNotFiring);
    assert_eq!(wd.classify_after_grace(Some(100)), Flags::RtStalled);

    wd.reset(0);
    wd.on_event_fired();
    assert!(wd.first_event_received());
    assert_eq!(wd.on_timeout(20), Wd::ContinueWaiting);
    assert_eq!(wd.on_timeout(20), Wd::ContinueWaiting);
    assert_eq!(wd.on_timeout(20), Wd::SteadyStateStalled);
}

#[test]
fn rows_18_25_bluetooth_lossy_transport_and_volume_clamped_untouched_on_open() {
    let mut bt = MockEp::bluetooth("BTHENUM");
    let fmt = pcm_dev(48_000, 2, 16);
    open_retry(&mut bt, &fmt, None).unwrap();
    assert_eq!(bt.transport_kind(), EndpointTransportKind::BluetoothLossy);
    assert!(bt.transport_kind().is_lossy_transport());

    let mut ep_v = MockEp::xi1().with_volume_range(0x1, -60.0, 6.0, 0.5);
    open_retry(&mut ep_v, &fmt, None).unwrap();
    assert!(ep_v.volume_set_calls.is_empty());
    let caps = ep_v.volume_caps();
    assert_eq!(clamp_hardware_volume(&caps, 4.5).unwrap(), 0.0);
    assert_eq!(ep_v.set_hardware_volume(3.0).unwrap(), 0.0);
}
