// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::playback_ticker::build_playback_tick;
use crate::commands::*;
use crate::open_startup_handles;
use crate::settings::app_settings::{BackendChoice, DsdModeChoice};
use crate::wire::bit_perfect_reason_translation::translate_bit_perfect_reason;
use crate::wire::dto::TrackFilterDto;
use crate::wire::output_error_translation::translate_output_error;
use crate::wire::spec_formatting::{
    format_device_label, format_source_label, format_spec_mismatch,
};
use bitmusic_engine_core::{
    BackendKind, DeviceFormat, Encoding, NotBitPerfectReason, OutputError, SourceFormat,
    SourceKind, SpecField, SpecMismatch,
};
use bitmusic_library::CoverContext;
use bitmusic_test_fixtures::cover_fixtures::build_rgb_png;
use bitmusic_test_fixtures::signal::prng_signal_with_effective_bits;
use bitmusic_test_fixtures::tagged_fixtures::{FixtureTags, write_tagged_wav};
use std::fs;
use std::time::Duration;

#[test]
fn spec_and_device_labels_and_vietnamese_reasons_match_guidelines() {
    let src20 = SourceFormat {
        rate: 96_000,
        channels: 2,
        kind: SourceKind::Pcm { bits: 24 },
    };
    let lbl = format_source_label("FLAC", &src20, Some(20), Some(16));
    assert_eq!(lbl, "FLAC 20/96 (thực tế 16-bit)");
    let mm = SpecMismatch {
        field: SpecField::BitsPerSample,
        declared: 20,
        measured: 24,
    };
    assert_eq!(
        format_spec_mismatch(&mm),
        "File ghi 20-bit nhưng dữ liệu thật là 24-bit"
    );
    let mk_dev = |rate, container_bytes, valid_bits, encoding| DeviceFormat {
        rate,
        channels: 2,
        container_bytes,
        valid_bits,
        encoding,
    };
    let dev_w = mk_dev(96_000, 3, 24, Encoding::Pcm);
    let dev_a = mk_dev(5_644_800, 1, 8, Encoding::NativeDsd);
    let lbl_w = format_device_label(&dev_w, BackendKind::WasapiExclusive);
    assert_eq!(lbl_w, "24-bit packed 96 kHz, Exclusive");
    assert_eq!(
        format_device_label(&dev_a, BackendKind::Asio),
        "DSD128 Native, ASIO"
    );
    let r_under = translate_bit_perfect_reason(&NotBitPerfectReason::Underrun { count: 3 });
    assert_eq!(
        translate_bit_perfect_reason(&NotBitPerfectReason::LossySource),
        "File nén mất dữ liệu (như MP3, AAC)"
    );
    let r_float = translate_bit_perfect_reason(&NotBitPerfectReason::FloatSource);
    assert_eq!(
        r_float,
        "File dạng số thực (float), app phải đổi trước khi gửi"
    );
    assert_eq!(r_under, "Âm thanh bị ngắt quãng 3 lần");
    let r_inv = translate_output_error(&OutputError::DeviceInvalidated);
    assert_eq!(r_inv, "Thiết bị đã bị rút hoặc tắt.\u{1F}DeviceInvalidated");
}

#[test]
fn full_library_playlist_m3u8_cover_dto_external_count_and_engine_bridge() {
    let dir = std::env::temp_dir().join("bitmusic_p2_bridge_unit_test");
    let _ = fs::remove_dir_all(&dir);
    let music_dir = dir.join("music");
    fs::create_dir_all(&music_dir).expect("create music_dir");

    let samples = prng_signal_with_effective_bits(0x9901, 4_800, 2, 24, 16);
    let wav_path = music_dir.join("01_padded_24_96.wav");
    let tags = FixtureTags::sample("Bản Nhạc Thử", "Nghệ Sĩ A", "Album B");
    write_tagged_wav(&wav_path, 96_000, 2, 24, &samples, &tags).expect("write tagged wav");
    let png = build_rgb_png(64, 64, 200, 80, 40);
    fs::write(music_dir.join("cover.png"), png).expect("cover");

    let (db_path, settings_path) = (dir.join("lib.sqlite3"), dir.join("settings.json"));
    let cover_ctx = CoverContext::new(dir.join("covers"));
    let lib = LibraryHandle::open(&db_path).expect("open lib");
    let rep = core_library_add_folder(&lib, &music_dir, &cover_ctx, |_, _| {}).expect("scan");
    assert_eq!(rep.total_files_seen, 1);

    let albums = core_library_albums(&lib, 0, 50).expect("albums");
    let alb_cid = albums[0].cover_id.clone();
    assert!(alb_cid.as_deref().is_some_and(|id| id.len() == 32));
    assert!(
        albums[0]
            .dominant_color
            .as_deref()
            .is_some_and(|c| c.starts_with('#'))
    );

    lib.with_conn(|c| {
        c.execute(
            "INSERT INTO tracks (path, mtime, size, title, artist, album, album_artist, duration_ms, sample_rate, channels, codec, lossless, external, cover_scanned) VALUES ('C:\\ext\\song.flac', 1, 100, 'Ext Song', 'Nghệ Sĩ A', 'Album B', 'Nghệ Sĩ A', 1000, 44100, 2, 'FLAC', 1, 1, 1);",
            [],
        )?;
        Ok(())
    })
    .expect("insert external track");

    let flt_alb: TrackFilterDto =
        serde_json::from_str(r#"{"album_artist":"Nghệ Sĩ A","album":"Album B"}"#).unwrap();
    let flt_art: TrackFilterDto = serde_json::from_str(r#"{"artist":"Nghệ Sĩ A"}"#).unwrap();
    for flt in [None, Some(flt_alb), Some(flt_art)] {
        let page = core_library_tracks(&lib, flt, 0, 50).expect("tracks page");
        assert_eq!((page.total, page.items.len()), (1, 1));
    }

    let track_id = core_library_search(&lib, "Bản Nhạc", 0, 50).expect("search")[0].id;
    let pid = core_playlist_create(&lib, "Đêm Nhạc").expect("create playlist");
    core_playlist_add_tracks(&lib, pid, &[track_id]).expect("add track");
    let saved_m3u = core_playlist_export_m3u8(&lib, pid, &dir.join("out")).expect("m3u8");
    assert!(
        fs::read_to_string(&saved_m3u)
            .unwrap()
            .starts_with("#EXTM3U\n")
    );

    let engine = EngineHandle::new(&settings_path).expect("init engine");
    core_output_devices(&engine, BackendChoice::Null).expect("list null");
    let sel = core_output_select(
        &engine,
        BackendChoice::Null,
        Some("null".into()),
        DsdModeChoice::Dop,
    );
    sel.expect("null");
    core_player_load(&engine, &lib, &[track_id], 0).expect("load track");
    core_player_play(&engine).expect("play track");

    let snap = core_player_snapshot(&engine, &lib);
    assert_eq!(snap.track.as_ref().unwrap().cover_id, alb_cid);
    assert!(snap.track.as_ref().unwrap().dominant_color.is_some());
    assert!(!build_playback_tick(&engine).state.is_empty());
    assert!(engine.player().wait_until_stopped(Duration::from_secs(5)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn newer_db_version_and_capabilities_allowlist_guard() {
    let dir = std::env::temp_dir().join("bitmusic_p2_newer_db_test");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create dir");
    let db_path = dir.join("newer_lib.sqlite3");
    let conn = rusqlite::Connection::open(&db_path).unwrap();
    conn.execute_batch("PRAGMA user_version = 99;").unwrap();
    drop(conn);
    let mut fatal = None;
    let res = open_startup_handles(db_path, dir.join("settings.json"), |m| fatal = Some(m));
    assert!(res.is_none());
    let expected_err = "Thư viện do bản 8bitMusic mới hơn tạo, hãy cài bản mới.";
    assert!(fatal.unwrap().contains(expected_err));
    let _ = fs::remove_dir_all(&dir);

    let raw_cap = include_str!("../capabilities/default.json");
    let cap_json: serde_json::Value = serde_json::from_str(raw_cap).expect("default.json");
    let perms: Vec<&str> = cap_json["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(perms.contains(&"core:default"));
    let bad = perms
        .iter()
        .any(|p| p.starts_with("dialog:") || p.starts_with("fs:") || p.starts_with("asset:"));
    assert!(!bad);
    for line in include_str!("../build.rs").lines().map(str::trim) {
        if let Some(cmd) = line.strip_prefix('"').and_then(|s| s.strip_suffix("\",")) {
            let expected = format!("allow-{}", cmd.replace('_', "-"));
            assert!(perms.contains(&expected.as_str()), "missing {expected}");
        }
    }
    let ctx: tauri::Context<tauri::Wry> = tauri::generate_context!();
    let csp = ctx
        .config()
        .app
        .security
        .csp
        .as_ref()
        .expect("csp")
        .to_string();
    let expected_csp = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: http://cover.localhost; connect-src 'self' ipc: http://ipc.localhost";
    assert_eq!(csp, expected_csp);
}
