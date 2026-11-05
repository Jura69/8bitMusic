// SPDX-License-Identifier: GPL-3.0-or-later

use crate::loudness_guard::verify_file_loudness;
use bitmusic_engine_core::{
    AudioOutput, BackendKind, DsdMode, NegotiateCtx, is_known_dop_device, negotiate,
    run_file_with_candidate,
};
use bitmusic_output_wasapi::{
    WasapiExclusiveOutput, build_probe_wave_format, ensure_mta, list_render_devices,
    open_render_device, query_endpoint_volume, query_endpoint_volume_caps,
};
use std::path::Path;
use std::sync::atomic::Ordering;

const PROBE_RATES: [u32; 10] = [
    44_100, 48_000, 88_200, 96_000, 176_400, 192_000, 352_800, 384_000, 705_600, 768_000,
];

const PROBE_CONTAINERS: [(&str, u16, u16, bool); 5] = [
    ("16/16", 16, 16, false),
    ("24/24", 24, 24, false),
    ("32/24", 32, 24, false),
    ("32/32", 32, 32, false),
    ("float32", 32, 32, true),
];

pub fn cmd_list() -> Result<(), String> {
    let devices = list_render_devices().map_err(|e| e.to_string())?;
    println!("Active WASAPI Render Endpoints ({}):", devices.len());
    for d in &devices {
        let default_tag = if d.is_default { " [DEFAULT]" } else { "" };
        let caps_str = query_endpoint_volume_caps(Some(&d.id))
            .map(|c| format!(" volume_caps={c:?}"))
            .unwrap_or_default();
        println!(
            "  - id={} name=\"{}\"{}{}",
            d.id, d.friendly_name, default_tag, caps_str
        );
    }
    Ok(())
}

pub fn cmd_wasapi_formats(device_id: Option<&str>) -> Result<(), String> {
    ensure_mta().map_err(|e| e.to_string())?;
    let (dev, info) = open_render_device(device_id).map_err(|e| e.to_string())?;
    let client = dev.get_iaudioclient().map_err(|e| e.to_string())?;
    let (def_p, min_p) = client.get_device_period().map_err(|e| e.to_string())?;
    println!(
        "Device: id={} name=\"{}\" default={}",
        info.id, info.friendly_name, info.is_default
    );
    println!(
        "DevicePeriod: default={:.1}us min={:.1}us",
        def_p as f64 / 10.0,
        min_p as f64 / 10.0
    );

    if let Ok(v) = query_endpoint_volume(&dev) {
        let span = v.max_db - v.min_db;
        println!(
            "EndpointVolume: support_flags=0x{:08x} min={:.4}dB max={:.4}dB step={:.5}dB span={:.4}dB caps={:?}",
            v.support_mask, v.min_db, v.max_db, v.step_db, span, v.caps
        );
    }

    let probe = WasapiExclusiveOutput::new(Some(info.id));
    println!(
        "{:<10} {:<8} {:<8} {:<8} {:<8} {:<8}",
        "Rate(Hz)", "16/16", "24/24", "32/24", "32/32", "float32"
    );
    for rate in PROBE_RATES {
        let mut cells = Vec::with_capacity(5);
        for &(_, store, valid, is_f) in &PROBE_CONTAINERS {
            let wf = build_probe_wave_format(rate, 2, store, valid, is_f);
            let ok = probe.supports_raw_wave_format(&wf).unwrap_or(false);
            cells.push(if ok { "OK" } else { "NO" });
        }
        println!(
            "{:<10} {:<8} {:<8} {:<8} {:<8} {:<8}",
            rate, cells[0], cells[1], cells[2], cells[3], cells[4]
        );
    }
    Ok(())
}

fn normalize_container_override(raw: u8) -> Result<u8, String> {
    match raw {
        2 | 16 => Ok(2),
        3 | 24 => Ok(3),
        4 | 32 => Ok(4),
        other => Err(format!(
            "unsupported --container value {other} (expected 16/24/32 or 2/3/4)"
        )),
    }
}

fn hex_md5(bytes: &[u8; 16]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn cmd_play(
    device_id: Option<&str>,
    file: &Path,
    container_override: Option<u8>,
    check_hash: bool,
    allow_loud: bool,
) -> Result<(), String> {
    let loud = verify_file_loudness(file, allow_loud)?;
    println!(
        "MeasuredSpec: format={:?} effective_bits={:?} total_frames={} mismatches={:?}",
        loud.measured.format,
        loud.measured.effective_bits,
        loud.measured.total_frames,
        loud.measured.mismatches
    );
    println!(
        "Loudness: peak={:.2}dBFS max_abs={} ceiling={} ({}-bit)",
        loud.peak_dbfs, loud.max_abs, loud.ceiling, loud.true_bits
    );

    let want_cb = container_override
        .map(normalize_container_override)
        .transpose()?;
    let dop_ok = device_id.map_or_else(
        || {
            let _ = ensure_mta();
            open_render_device(None)
                .map(|(_, info)| {
                    is_known_dop_device(&info.id) || is_known_dop_device(&info.friendly_name)
                })
                .unwrap_or(false)
        },
        is_known_dop_device,
    );
    let ctx = NegotiateCtx {
        backend: BackendKind::WasapiExclusive,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: dop_ok,
        device_is_wrapper: false,
    };
    let cands = negotiate(&loud.measured.format, &ctx).map_err(|e| e.to_string())?;

    let mut out = WasapiExclusiveOutput::new(device_id.map(str::to_owned));
    let mut chosen = None;
    for c in cands {
        if want_cb.is_some_and(|cb| c.format.container_bytes != cb) {
            continue;
        }
        if out.supports(&c.format).map_err(|e| e.to_string())? {
            chosen = Some(c);
            break;
        }
    }
    let cand = chosen.ok_or_else(|| "no supported WASAPI Exclusive candidate found".to_string())?;
    println!(
        "Selected Candidate: {:?} bit_perfect_possible={}",
        cand.format, cand.bit_perfect_possible
    );

    let rep = run_file_with_candidate(file, cand, &mut out, check_hash, None)
        .map_err(|e| e.to_string())?;
    if let Some(s_md5) = rep.streaminfo_md5 {
        println!("streaminfo_md5 = {}", hex_md5(&s_md5));
    }
    let underruns = rep.shared.underruns.load(Ordering::Relaxed);
    let write_failures = rep.shared.write_failures.load(Ordering::Relaxed);
    if let Some(ref tap) = rep.session.tap {
        println!("md5_native     = {}", hex_md5(&tap.md5_native));
        println!("md5_device_raw = {}", hex_md5(&tap.md5_device_raw));
        println!(
            "tap: data_frames={} padding_violations={} marker_violations={} silence_inside_data={} underruns={} write_failures={}",
            tap.data_frames,
            tap.padding_violations,
            tap.marker_violations,
            tap.silence_inside_data,
            underruns,
            write_failures
        );
        if check_hash {
            if underruns != 0
                || tap.padding_violations != 0
                || tap.marker_violations != 0
                || tap.silence_inside_data != 0
                || write_failures != 0
            {
                return Err("bit-perfect telemetry check failed".into());
            }
            if let Some(s_md5) = rep.streaminfo_md5
                && tap.md5_native != s_md5
            {
                return Err(format!(
                    "MD5 mismatch: md5_native={} != streaminfo_md5={}",
                    hex_md5(&tap.md5_native),
                    hex_md5(&s_md5)
                ));
            }
        }
    }
    Ok(())
}
