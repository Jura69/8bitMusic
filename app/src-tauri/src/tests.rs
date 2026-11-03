// SPDX-License-Identifier: GPL-3.0-or-later

use crate::app_settings::{BackendChoice, DsdModeChoice};
use crate::commands::*;
use crate::engine_bridge::EngineHandle;
use crate::library_handle::LibraryHandle;
use crate::playback_ticker::build_playback_tick;
use crate::spec_formatting::{
    format_device_label, format_source_label, format_spec_mismatch, translate_bit_perfect_reason,
};
use bitmusic_engine_core::{
    BackendKind, DeviceFormat, Encoding, NotBitPerfectReason, SourceFormat, SourceKind, SpecField,
    SpecMismatch,
};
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
    assert_eq!(
        format_source_label("FLAC", &src20, Some(20), Some(16)),
        "FLAC 20/96 (thực tế 16-bit)"
    );
    let mm = SpecMismatch {
        field: SpecField::BitsPerSample,
        declared: 20,
        measured: 24,
    };
    assert_eq!(
        format_spec_mismatch(&mm),
        "Header khai báo 20-bit, dữ liệu dùng 24-bit"
    );

    let dev_wasapi = DeviceFormat {
        rate: 96_000,
        channels: 2,
        container_bytes: 3,
        valid_bits: 24,
        encoding: Encoding::Pcm,
    };
    assert_eq!(
        format_device_label(&dev_wasapi, BackendKind::WasapiExclusive),
        "24-bit packed 96 kHz, WASAPI Exclusive"
    );

    let dev_asio_dsd = DeviceFormat {
        rate: 5_644_800,
        channels: 2,
        container_bytes: 1,
        valid_bits: 8,
        encoding: Encoding::NativeDsd,
    };
    assert_eq!(
        format_device_label(&dev_asio_dsd, BackendKind::Asio),
        "DSD128 Native, ASIO"
    );

    assert_eq!(
        translate_bit_perfect_reason(&NotBitPerfectReason::LossySource),
        "Nguồn lossy"
    );
    assert_eq!(
        translate_bit_perfect_reason(&NotBitPerfectReason::FloatSource),
        "Nguồn PCM số thực (float)"
    );
    assert!(
        translate_bit_perfect_reason(&NotBitPerfectReason::Underrun { count: 3 })
            .contains("Xảy ra hụt bộ đệm (underrun)")
    );
}

#[test]
fn full_library_playlist_m3u8_and_engine_bridge_lifecycle() {
    let dir = std::env::temp_dir().join("bitmusic_p9_bridge_unit_test");
    let _ = fs::remove_dir_all(&dir);
    let music_dir = dir.join("music");
    fs::create_dir_all(&music_dir).expect("create music_dir");

    let samples = prng_signal_with_effective_bits(0x9901, 4_800, 2, 24, 16);
    let wav_path = music_dir.join("01_padded_24_96.wav");
    let tags = FixtureTags::sample("Bản Nhạc Thử", "Nghệ Sĩ A", "Album B");
    write_tagged_wav(&wav_path, 96_000, 2, 24, &samples, &tags).expect("write tagged wav");

    let db_path = dir.join("lib.sqlite3");
    let settings_path = dir.join("settings.json");

    {
        let lib = LibraryHandle::open(&db_path).expect("open lib");
        let rep = core_library_add_folder(&lib, &music_dir, |_, _| {}).expect("scan folder");
        assert_eq!(rep.total_files_seen, 1);

        let albums = core_library_albums(&lib, 0, 50).expect("albums");
        assert_eq!(albums.len(), 1);
        assert_eq!(albums[0].album, "Album B");

        let artists = core_library_artists(&lib, 0, 50).expect("artists");
        assert_eq!(artists.len(), 1);

        let found = core_library_search(&lib, "Bản Nhạc", 0, 50).expect("search");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].format_label, "WAV 24/96 (thực tế 16-bit)");
        let track_id = found[0].id;

        let pid = core_playlist_create(&lib, "Đêm Nhạc").expect("create playlist");
        core_playlist_rename(&lib, pid, "Đêm Nhạc Hi-Res").expect("rename");
        core_playlist_add_tracks(&lib, pid, &[track_id]).expect("add track");
    }

    // Reopen LibraryHandle & EngineHandle to verify persistence across restarts
    let lib = LibraryHandle::open(&db_path).expect("reopen lib");
    let pls = core_playlist_list(&lib).expect("list playlists");
    assert_eq!(pls.len(), 1);
    assert_eq!(pls[0].name, "Đêm Nhạc Hi-Res");
    let items = core_playlist_items(&lib, pls[0].id).expect("playlist items");
    assert_eq!(items.len(), 1);

    let m3u_raw = dir.join("exported_playlist");
    let saved_m3u = core_playlist_export_m3u8(&lib, pls[0].id, &m3u_raw).expect("export m3u8");
    assert_eq!(saved_m3u.extension().and_then(|e| e.to_str()), Some("m3u8"));
    let m3u_text = fs::read_to_string(&saved_m3u).expect("read m3u8");
    assert!(m3u_text.starts_with("#EXTM3U\n"));
    assert!(m3u_text.contains("Nghệ Sĩ A - Bản Nhạc Thử"));

    let engine = EngineHandle::new(&settings_path).expect("init engine");
    // Un-enumerated device_id must be rejected
    assert!(
        core_output_select(
            &engine,
            BackendChoice::WasapiExclusive,
            Some("unlisted-device".into()),
            DsdModeChoice::Dop
        )
        .is_err()
    );

    let null_devs = core_output_devices(&engine, BackendChoice::Null).expect("list null");
    assert_eq!(null_devs.len(), 1);
    core_output_select(
        &engine,
        BackendChoice::Null,
        Some("null".into()),
        DsdModeChoice::Dop,
    )
    .expect("select null");

    let track_id = items[0].track_id.expect("track_id");
    core_player_load(&engine, &lib, &[track_id], 0).expect("load track");
    core_player_play(&engine).expect("play track");

    let snap = core_player_snapshot(&engine, &lib);
    assert_eq!(snap.track_id, Some(track_id));
    assert_eq!(
        snap.source_label.as_deref(),
        Some("WAV 24/96 (thực tế 16-bit)")
    );
    let tick = build_playback_tick(&engine);
    assert!(!tick.state.is_empty());

    assert!(engine.player().wait_until_stopped(Duration::from_secs(5)));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn capabilities_default_json_grants_all_allowlisted_commands_without_dialog_plugin() {
    let cap_raw = include_str!("../capabilities/default.json");
    let cap_json: serde_json::Value = serde_json::from_str(cap_raw).expect("parse default.json");
    let perms: Vec<&str> = cap_json["permissions"]
        .as_array()
        .expect("permissions array")
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    assert!(perms.contains(&"core:default"));
    let has_forbidden = perms
        .iter()
        .any(|p| p.starts_with("dialog:") || p.starts_with("fs:"));
    assert!(!has_forbidden);
    for line in include_str!("../build.rs").lines().map(str::trim) {
        if let Some(cmd) = line.strip_prefix('"').and_then(|s| s.strip_suffix("\",")) {
            let expected = format!("allow-{}", cmd.replace('_', "-"));
            assert!(perms.contains(&expected.as_str()), "missing {expected}");
        }
    }
}
