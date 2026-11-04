// SPDX-License-Identifier: GPL-3.0-or-later

//! Physical hardware integration tests (`[HW]`) for Phase 9 (`EngineHandle` + `LibraryHandle`)
//! targeting SHANLING ONIX Alpha XI1 (`--features hw-tests -- --test-threads=1`).

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::commands::*;
use crate::settings::app_settings::{BackendChoice, DsdModeChoice, XI1_ASIO_NAME, XI1_WASAPI_ID};
use bitmusic_engine_core::{AudioOutput, DeviceFormat, Encoding, OpenOptions, OutputShared};
use bitmusic_output_wasapi::WasapiExclusiveOutput;
use bitmusic_test_fixtures::committed_hw_safe_fixture;
use bitmusic_test_fixtures::sigma_delta_modulator::hw_safe_dsd_stream;
use bitmusic_test_fixtures::signal::hw_safe_signal;
use bitmusic_test_fixtures::tagged_fixtures::{FixtureTags, write_tagged_dsf, write_tagged_flac};
use std::fs;
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

fn query_current_process_cpu_seconds() -> Option<f64> {
    let pid = std::process::id();
    let script = format!("(Get-Process -Id {pid}).TotalProcessorTime.TotalSeconds");
    let out = Command::new("powershell")
        .args(["-NoProfile", "-Command", &script])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
}

#[test]
fn xi1_hw_full_ui_bridge_scenarios_and_cpu_budget() {
    let dir = std::env::temp_dir().join("bitmusic_p9_hw_xi1_test");
    let _ = fs::remove_dir_all(&dir);
    let music_dir = dir.join("music");
    fs::create_dir_all(&music_dir).expect("create music dir");

    // 1. Generate hearing-safe (<= -40 dBFS) FLAC album (2 gapless tracks, 24/96) + DSD128 DSF + copy MP3
    let (flac_a, flac_b) = (music_dir.join("01_a.flac"), music_dir.join("02_b.flac"));
    let sig_a = hw_safe_signal(0x9001, 96_000, 96_000 * 2, 2, 24);
    let sig_b = hw_safe_signal(0x9002, 96_000, 96_000 * 2, 2, 24);
    let mut tags1 = FixtureTags::sample("XI1 Movement I", "8bitMusic Studio", "ONIX Suite");
    tags1.track_no = Some(1);
    let mut tags2 = FixtureTags::sample("XI1 Movement II", "8bitMusic Studio", "ONIX Suite");
    tags2.track_no = Some(2);
    write_tagged_flac(&flac_a, 96_000, 2, 24, &sig_a, &tags1).expect("write flac 1");
    write_tagged_flac(&flac_b, 96_000, 2, 24, &sig_b, &tags2).expect("write flac 2");

    let dsf_path = music_dir.join("03_xi1_dsd128.dsf");
    let dsd_bytes = hw_safe_dsd_stream(0x9003, 5_644_800, 705_600, 2);
    let tags_dsd = FixtureTags::sample("XI1 DSD128 Native", "8bitMusic Studio", "ONIX DSD");
    write_tagged_dsf(&dsf_path, 5_644_800, 2, true, &dsd_bytes, &tags_dsd).expect("write dsf");
    let mp3_src = committed_hw_safe_fixture("mp3_lame_44100.mp3");
    fs::copy(&mp3_src, music_dir.join("04_lossy_44100.mp3")).expect("copy mp3");

    // 2. Scan folder into LibraryHandle
    let lib = LibraryHandle::open(dir.join("lib.sqlite3")).expect("open lib");
    let cover_ctx = bitmusic_library::CoverContext::new(dir.join("covers"));
    let scan_rep =
        core_library_add_folder(&lib, &music_dir, &cover_ctx, |_, _| {}).expect("scan folder");
    assert_eq!(scan_rep.total_files_seen, 4);

    let items = core_library_tracks(&lib, None, 0, 20)
        .expect("list tracks")
        .items;
    let id_flac1 = items
        .iter()
        .find(|t| t.title == "XI1 Movement I")
        .unwrap()
        .id;
    let id_flac2 = items
        .iter()
        .find(|t| t.title == "XI1 Movement II")
        .unwrap()
        .id;
    let id_dsd = items.iter().find(|t| t.codec == "DSF").unwrap().id;
    let id_mp3 = items.iter().find(|t| t.codec == "MP3").unwrap().id;

    let engine = EngineHandle::new(dir.join("settings.json")).expect("init engine");

    // 3. WASAPI Exclusive on XI1: play full 2-track FLAC album gaplessly
    let wasapi_devs =
        core_output_devices(&engine, BackendChoice::WasapiExclusive).expect("wasapi devs");
    assert!(wasapi_devs.iter().any(|d| d.id == XI1_WASAPI_ID));
    let (wasapi, xi1_w) = (BackendChoice::WasapiExclusive, Some(XI1_WASAPI_ID.into()));
    core_output_select(&engine, wasapi, xi1_w.clone(), DsdModeChoice::Dop).expect("select WASAPI");

    core_player_load(&engine, &lib, &[id_flac1, id_flac2], 0).expect("load flac album");
    core_player_play(&engine).expect("play flac album");
    thread::sleep(Duration::from_millis(350));
    let snap_flac = core_player_snapshot(&engine, &lib);
    assert!(snap_flac.bit_perfect.ok);
    assert_eq!(snap_flac.bit_perfect.badge_label, "Bit-perfect");
    assert!(snap_flac.volume_caps.locked);
    assert_eq!(
        snap_flac.volume_caps.reason_code.as_deref(),
        Some("RANGE_TOO_SMALL")
    );
    assert_eq!(
        snap_flac.device_label.as_deref(),
        Some("24-bit packed 96 kHz, WASAPI Exclusive")
    );
    assert!(engine.player().wait_until_stopped(Duration::from_secs(10)));
    assert_eq!(engine.player().reopen_count(), 0);

    // 4. MP3 on XI1 WASAPI: yellow badge "Không bit-perfect" with reason "Nguồn lossy"
    core_player_load(&engine, &lib, &[id_mp3], 0).expect("load mp3");
    core_player_play(&engine).expect("play mp3");
    thread::sleep(Duration::from_millis(200));
    let snap_mp3 = core_player_snapshot(&engine, &lib);
    assert!(!snap_mp3.bit_perfect.ok);
    assert_eq!(snap_mp3.bit_perfect.badge_label, "Không bit-perfect");
    assert!(
        snap_mp3
            .bit_perfect
            .reasons_vi
            .iter()
            .any(|r| r == "Nguồn lossy")
    );
    assert!(engine.player().wait_until_stopped(Duration::from_secs(5)));

    // 5. DeviceBusy check: hold XI1 exclusive externally and verify clear error without shared fallback
    {
        let mut holder = WasapiExclusiveOutput::for_device(XI1_WASAPI_ID);
        let fmt = DeviceFormat {
            rate: 48_000,
            channels: 2,
            container_bytes: 3,
            valid_bits: 24,
            encoding: Encoding::Pcm,
        };
        let (_p, c) = rtrb::RingBuffer::new(48_000 * 6);
        let sh = Arc::new(OutputShared::new());
        holder
            .open(&fmt, c, sh, OpenOptions::default())
            .expect("holder open");
        holder.start().expect("holder start");
        core_player_load(&engine, &lib, &[id_flac1], 0).expect("load while busy");
        let err = core_player_play(&engine).expect_err("must fail when XI1 is held exclusive");
        assert!(err.contains("độc quyền"), "unexpected busy error: {err}");
        let _ = holder.close();
    }

    // 6. Switch backend to ASIO ("ONIX_XI1 ASIO") and play DSF DSD128 in Native mode
    let asio_devs = core_output_devices(&engine, BackendChoice::Asio).expect("asio devs");
    let xi1_asio = asio_devs
        .iter()
        .find(|d| d.id == XI1_ASIO_NAME)
        .expect("ONIX_XI1 ASIO");
    assert!(xi1_asio.dll_path.as_deref().is_some_and(|p| !p.is_empty()));
    let (asio, xi1_a) = (BackendChoice::Asio, Some(XI1_ASIO_NAME.into()));
    core_output_select(&engine, asio, xi1_a, DsdModeChoice::Native).expect("select ASIO Native");

    core_player_load(&engine, &lib, &[id_dsd], 0).expect("load dsf");
    core_player_play(&engine).expect("play dsf native");
    thread::sleep(Duration::from_millis(300));
    let snap_dsd = core_player_snapshot(&engine, &lib);
    assert!(snap_dsd.bit_perfect.ok);
    assert_eq!(
        snap_dsd.device_label.as_deref(),
        Some("DSD128 Native, ASIO")
    );
    assert!(engine.player().wait_until_stopped(Duration::from_secs(6)));

    // 7. Measure CPU during 60s continuous playback (< 2% logical processor budget)
    core_output_devices(&engine, wasapi).expect("re-list WASAPI");
    core_output_select(&engine, wasapi, xi1_w, DsdModeChoice::Dop).expect("re-select WASAPI");
    let tracks_q: Vec<i64> = [id_flac1, id_flac2].into_iter().cycle().take(30).collect();
    core_player_load(&engine, &lib, &tracks_q, 0).expect("load 60s cpu queue");
    let (cpu0, t0) = (
        query_current_process_cpu_seconds().unwrap_or(0.0),
        Instant::now(),
    );
    core_player_play(&engine).expect("play 60s cpu queue");
    assert!(engine.player().wait_until_stopped(Duration::from_secs(75)));
    let wall_s = t0.elapsed().as_secs_f64().max(1.0);
    let cpu1 = query_current_process_cpu_seconds().unwrap_or(cpu0);
    let cores = thread::available_parallelism().map_or(1, |n| n.get()) as f64;
    let cpu_pct = ((cpu1 - cpu0).max(0.0) / (wall_s * cores)) * 100.0;
    println!("XI1 60s playback CPU: {cpu_pct:.3}% over {wall_s:.2}s ({cores} logical cores)");
    assert!(
        cpu_pct < 2.0,
        "CPU usage {cpu_pct:.3}% exceeded 2.0% budget"
    );

    let _ = fs::remove_dir_all(&dir);
}
