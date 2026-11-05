// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(all(windows, feature = "hw-tests"))]

use bitmusic_engine_core::{
    AudioOutput, BackendKind, Candidate, DeviceFormat, DsdMode, Encoding, NegotiateCtx,
    OpenOptions, OutputError, OutputShared, analyze_source, negotiate, run_file_with_candidate,
};
use bitmusic_output_asio::{
    AsioOutput,
    ffi_iasio_vtable::{ASE_NOT_PRESENT, ASE_SUCCESS, ASIOSTDSDInt8MSB1, ASIOSTInt32LSB},
    query_asio_driver_details,
};
use bitmusic_test_fixtures::{
    dff_writer::write_dff_file,
    dsd_reference::{compute_dsd_md5, compute_reference_dop_md5},
    dsf_writer::write_dsf_file,
    fixture_cache::fixture_cache_dir,
    sigma_delta_modulator::{hw_safe_dsd_stream, measure_dsd_baseband_peak},
    signal::{compute_pcm_md5, hw_safe_signal},
    wav_writer::write_wav_pcm,
};
use std::sync::Arc;
use std::sync::atomic::Ordering;

const XI1_ASIO_DRIVER: &str = "ONIX_XI1 ASIO";

#[test]
fn hw_asio_native_dsd64_to_dsd512_dop_and_dsd1024_recovery_on_xi1() {
    let details =
        query_asio_driver_details(Some(XI1_ASIO_DRIVER)).expect("probe ONIX_XI1 ASIO details");
    println!(
        "[ASIO DSD Probe] driver=\"{}\" CanDo=0x{:08X} Set=0x{:08X} Get=0x{:08X} dsd_st={:?} rates={:?} restore=0x{:08X}",
        details.driver_name_reported,
        details.can_do_dsd_status as u32,
        details.set_dsd_status as u32,
        details.get_io_format_status as u32,
        details.dsd_output_sample_type,
        details.supported_dsd_rates,
        details.restored_pcm_status as u32
    );
    assert_eq!(details.output_sample_type, ASIOSTInt32LSB);
    assert_eq!(details.can_do_dsd_status, ASE_SUCCESS);
    assert_eq!(details.set_dsd_status, ASE_SUCCESS);
    assert_eq!(details.get_io_format_status, ASE_NOT_PRESENT);
    assert!(details.dsd_supported);
    assert_eq!(details.dsd_output_sample_type, Some(ASIOSTDSDInt8MSB1));
    assert_eq!(
        details.supported_dsd_rates,
        vec![2_822_400, 5_644_800, 11_289_600, 22_579_200]
    );
    assert_eq!(details.restored_pcm_status, ASE_SUCCESS);

    let dir = fixture_cache_dir().join("hw_asio_dsd_tests");
    std::fs::create_dir_all(&dir).expect("create fixture dir");

    // 1. Native DSD64, DSD128, DSD256, DSD512 (sampleType == 33 verified after createBuffers)
    let native_tiers: [(&str, u32, usize, bool); 4] = [
        ("asio_native_dsd64.dsf", 2_822_400, 35_280, false),
        ("asio_native_dsd128.dsf", 5_644_800, 70_560, false),
        ("asio_native_dsd256.dff", 11_289_600, 141_120, true),
        ("asio_native_dsd512.dsf", 22_579_200, 282_240, false),
    ];

    for (name, dsd_rate, byte_frames, is_dff) in native_tiers {
        let path = dir.join(name);
        let safe_dsd = hw_safe_dsd_stream(0x5AFE_0002, dsd_rate, byte_frames, 2);
        assert!(measure_dsd_baseband_peak(&safe_dsd, 2) <= 0.016);
        if is_dff {
            write_dff_file(&path, dsd_rate, 2, &safe_dsd).unwrap();
        } else {
            write_dsf_file(&path, dsd_rate, 2, false, &safe_dsd).unwrap();
        }

        let spec = analyze_source(&path).unwrap();
        let ctx = NegotiateCtx {
            backend: BackendKind::Asio,
            dsd_mode: DsdMode::Native,
            dop_enabled_for_device: true,
            device_is_wrapper: false,
        };
        let cands = negotiate(&spec.format, &ctx).unwrap();
        let mut out = AsioOutput::for_driver(XI1_ASIO_DRIVER);
        let cand = cands
            .into_iter()
            .find(|c| out.supports(&c.format).unwrap_or(false))
            .expect("ONIX_XI1 ASIO must support NativeDsd candidate");
        assert_eq!(cand.format.encoding, Encoding::NativeDsd);

        let exp_md5 = compute_dsd_md5(&safe_dsd);
        let rep = run_file_with_candidate(&path, cand, &mut out, true, None)
            .expect("play Native DSD on ONIX_XI1 ASIO");
        let tap = rep.session.tap.expect("tap report");
        let underruns = rep.shared.underruns.load(Ordering::Relaxed);
        println!(
            "[ASIO Native DSD] file={name} rate={dsd_rate}Hz frames={} md5_native={:02x?} underruns={underruns}",
            tap.data_frames,
            &tap.md5_native[..4]
        );
        assert_eq!(tap.md5_native, exp_md5);
        assert_eq!(tap.md5_device_raw, exp_md5);
        assert_eq!(tap.padding_violations, 0);
        assert_eq!(tap.silence_inside_data, 0);
        assert_eq!(underruns, 0);
    }

    // 2. ASIO DoP (4B/32, ASIOSTInt32LSB) for DSD64, DSD128, DSD256
    for (name, dsd_rate, byte_frames) in [
        ("asio_dop_dsd64.dsf", 2_822_400u32, 35_280usize),
        ("asio_dop_dsd128.dsf", 5_644_800, 70_560),
        ("asio_dop_dsd256.dsf", 11_289_600, 141_120),
    ] {
        let path = dir.join(name);
        let safe_dsd = hw_safe_dsd_stream(0x5AFE_0003, dsd_rate, byte_frames, 2);
        write_dsf_file(&path, dsd_rate, 2, false, &safe_dsd).unwrap();
        let spec = analyze_source(&path).unwrap();
        let ctx = NegotiateCtx {
            backend: BackendKind::Asio,
            dsd_mode: DsdMode::Dop,
            dop_enabled_for_device: true,
            device_is_wrapper: false,
        };
        let mut out = AsioOutput::for_driver(XI1_ASIO_DRIVER);
        let cand = negotiate(&spec.format, &ctx)
            .unwrap()
            .into_iter()
            .find(|c| out.supports(&c.format).unwrap_or(false))
            .expect("ONIX_XI1 ASIO must support DoP 4B/32");
        assert_eq!(
            (cand.format.encoding, cand.format.container_bytes),
            (Encoding::Dop, 4)
        );
        let (exp_nat, exp_raw) = (
            compute_dsd_md5(&safe_dsd),
            compute_reference_dop_md5(&safe_dsd, 2, 4),
        );
        let rep = run_file_with_candidate(&path, cand, &mut out, true, None).unwrap();
        let tap = rep.session.tap.unwrap();
        let underruns = rep.shared.underruns.load(Ordering::Relaxed);
        println!(
            "[ASIO DoP 4B/32] file={name} rate={dsd_rate}Hz dop_rate={}Hz frames={} marker_viol={} underruns={underruns}",
            cand.format.rate, tap.data_frames, tap.marker_violations
        );
        assert_eq!((tap.md5_native, tap.md5_device_raw), (exp_nat, exp_raw));
        assert_eq!(
            (tap.marker_violations, tap.padding_violations, underruns),
            (0, 0, 0)
        );
    }

    // 3. DSD1024 rejection + immediate PCM 44.1 kHz recovery
    let dsd1024_fmt = DeviceFormat {
        rate: 45_158_400,
        channels: 2,
        container_bytes: 1,
        valid_bits: 8,
        encoding: Encoding::NativeDsd,
    };
    let mut out = AsioOutput::for_driver(XI1_ASIO_DRIVER);
    assert!(!out.supports(&dsd1024_fmt).unwrap());
    let (_prod, cons) = rtrb::RingBuffer::new(1024);
    let fail = out
        .open(
            &dsd1024_fmt,
            cons,
            Arc::new(OutputShared::new()),
            OpenOptions::default(),
        )
        .expect_err("DSD1024 must be rejected cleanly");
    assert_eq!(fail.error, OutputError::FormatNotSupported(dsd1024_fmt));

    let pcm_path = dir.join("asio_pcm_recovery_44k1.wav");
    let pcm_sig = hw_safe_signal(0x1122, 44_100, 8_820, 2, 24);
    write_wav_pcm(&pcm_path, 44_100, 2, 24, &pcm_sig).unwrap();
    let pcm_cand = Candidate {
        format: DeviceFormat {
            rate: 44_100,
            channels: 2,
            container_bytes: 4,
            valid_bits: 32,
            encoding: Encoding::Pcm,
        },
        bit_perfect_possible: true,
    };
    let rep_pcm = run_file_with_candidate(&pcm_path, pcm_cand, &mut out, true, None)
        .expect("PCM after DSD1024");
    let tap_pcm = rep_pcm.session.tap.unwrap();
    assert_eq!(tap_pcm.md5_native, compute_pcm_md5(&pcm_sig, 24));
    assert_eq!(rep_pcm.shared.underruns.load(Ordering::Relaxed), 0);
}
