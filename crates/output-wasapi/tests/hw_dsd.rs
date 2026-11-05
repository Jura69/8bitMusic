// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(all(windows, feature = "hw-tests"))]

use bitmusic_engine_core::{
    AudioOutput, BackendKind, DsdMode, NegotiateCtx, NegotiateError, SourceFormat, SourceKind,
    analyze_source, is_known_dop_device, negotiate, run_file_with_candidate,
};
use bitmusic_output_wasapi::{
    WasapiExclusiveOutput, ensure_mta, is_known_dop_endpoint, open_render_device,
};
use bitmusic_test_fixtures::{
    dff_writer::write_dff_file,
    dsd_reference::{compute_dsd_md5, compute_reference_dop_md5},
    dsf_writer::write_dsf_file,
    fixture_cache::fixture_cache_dir,
    sigma_delta_modulator::{hw_safe_dsd_stream, measure_dsd_baseband_peak},
};
use std::sync::atomic::Ordering;

const XI1_ENDPOINT_ID: &str = "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}";

fn find_xi1_endpoint() -> String {
    ensure_mta().expect("MTA init");
    let (_, info) = open_render_device(Some(XI1_ENDPOINT_ID))
        .or_else(|_| open_render_device(None))
        .expect("open SHANLING ONIX Alpha XI1 WASAPI endpoint");
    assert!(
        is_known_dop_endpoint(&info.id) || is_known_dop_device(&info.friendly_name),
        "target endpoint must be recognized as DoP-capable: id={} name={}",
        info.id,
        info.friendly_name
    );
    info.id
}

#[test]
fn hw_wasapi_exclusive_dop_dsd64_dsd128_dsd256_on_xi1() {
    let dev_id = find_xi1_endpoint();
    let dir = fixture_cache_dir().join("hw_wasapi_dsd_tests");
    std::fs::create_dir_all(&dir).expect("create fixture dir");

    // 1. Verify opt-in gating and DSD512 rejection on WASAPI Exclusive
    let dsd64_src = SourceFormat {
        rate: 2_822_400,
        channels: 2,
        kind: SourceKind::Dsd {
            dsd_rate_hz: 2_822_400,
        },
    };
    assert_eq!(
        negotiate(
            &dsd64_src,
            &NegotiateCtx {
                backend: BackendKind::WasapiExclusive,
                dsd_mode: DsdMode::Dop,
                dop_enabled_for_device: false,
                device_is_wrapper: false,
            }
        ),
        Err(NegotiateError::DopNotEnabledForDevice)
    );
    let dsd512_src = SourceFormat {
        rate: 22_579_200,
        channels: 2,
        kind: SourceKind::Dsd {
            dsd_rate_hz: 22_579_200,
        },
    };
    assert_eq!(
        negotiate(
            &dsd512_src,
            &NegotiateCtx {
                backend: BackendKind::WasapiExclusive,
                dsd_mode: DsdMode::Dop,
                dop_enabled_for_device: true,
                device_is_wrapper: false,
            }
        ),
        Err(NegotiateError::DsdRateRequiresNativeAsio)
    );

    // 2. Play DSD64 (DSF LSB-first & MSB-first), DSD128 (DSF), and DSD256 (DFF) via DoP 3B/24
    let cases: [(&str, u32, usize, bool, bool); 4] = [
        ("xi1_dsd64_msb.dsf", 2_822_400, 17_640 * 2, false, false),
        ("xi1_dsd64_lsb.dsf", 2_822_400, 17_640 * 2, false, true),
        ("xi1_dsd128.dsf", 5_644_800, 35_280 * 2, false, false),
        ("xi1_dsd256.dff", 11_289_600, 70_560 * 2, true, false),
    ];

    for (name, dsd_rate, byte_frames, is_dff, lsb_first) in cases {
        let path = dir.join(name);
        let safe_dsd = hw_safe_dsd_stream(0x5AFE_0001, dsd_rate, byte_frames, 2);
        let peak = measure_dsd_baseband_peak(&safe_dsd, 2);
        assert!(peak <= 0.016, "hearing safety violation: peak={peak}");

        if is_dff {
            write_dff_file(&path, dsd_rate, 2, &safe_dsd).unwrap();
        } else {
            write_dsf_file(&path, dsd_rate, 2, lsb_first, &safe_dsd).unwrap();
        }

        let spec = analyze_source(&path).expect("analyze DSD source");
        let ctx = NegotiateCtx {
            backend: BackendKind::WasapiExclusive,
            dsd_mode: DsdMode::Dop,
            dop_enabled_for_device: true,
            device_is_wrapper: false,
        };
        let cands = negotiate(&spec.format, &ctx).expect("negotiate DoP");
        let mut out = WasapiExclusiveOutput::new(Some(dev_id.clone()));
        let cand = cands
            .into_iter()
            .find(|c| out.supports(&c.format).unwrap_or(false))
            .expect("XI1 must support DoP 3B/24 candidate");
        assert_eq!(cand.format.container_bytes, 3);
        assert_eq!(cand.format.valid_bits, 24);
        assert_eq!(cand.format.rate, dsd_rate / 16);

        let exp_native = compute_dsd_md5(&safe_dsd);
        let exp_raw = compute_reference_dop_md5(&safe_dsd, 2, 3);

        let rep = run_file_with_candidate(&path, cand, &mut out, true, None)
            .expect("play DoP on XI1 WASAPI Exclusive");
        let tap = rep.session.tap.expect("hash tap report");
        let underruns = rep.shared.underruns.load(Ordering::Relaxed);
        let write_failures = rep.shared.write_failures.load(Ordering::Relaxed);

        println!(
            "[WASAPI DoP] file={name} rate={}Hz dop_rate={}Hz frames={} md5_native={:02x?} md5_raw={:02x?} marker_viol={} pad_viol={} underruns={}",
            dsd_rate,
            cand.format.rate,
            tap.data_frames,
            &tap.md5_native[..4],
            &tap.md5_device_raw[..4],
            tap.marker_violations,
            tap.padding_violations,
            underruns
        );

        assert_eq!(tap.md5_native, exp_native, "md5_native mismatch for {name}");
        assert_eq!(
            tap.md5_device_raw, exp_raw,
            "md5_device_raw mismatch for {name}"
        );
        assert_eq!(tap.marker_violations, 0, "DoP marker violations for {name}");
        assert_eq!(tap.padding_violations, 0, "padding violations for {name}");
        assert_eq!(tap.silence_inside_data, 0, "silence inside data for {name}");
        assert_eq!(underruns, 0, "underruns for {name}");
        assert_eq!(write_failures, 0, "write failures for {name}");
    }
}
