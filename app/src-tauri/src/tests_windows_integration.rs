// SPDX-License-Identifier: GPL-3.0-or-later

//! Phase 8 Windows integration tests covering Test Scenario Matrix rows 1–11.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::external_track_import::{process_open_batch, setup_startup_queue_or_argv};
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::open_requests::{
    MAX_OPEN_PATHS_BATCH, OpenRequestState, extract_cli_paths, normalize_canonical_path,
    validate_open_paths,
};
use crate::bridge::queue_persistence::{
    format_stopped_at_vi, persist_queue_snapshot, poll_persistence_subscriber,
};
use crate::bridge::smtc_bridge::{
    SmtcAction as Act, apply_smtc_action, build_smtc_cover_url, map_smtc_event,
};
use crate::commands::*;
use crate::settings::app_settings::{BackendChoice, DsdModeChoice};
use bitmusic_engine_core::{OutputError, PlayerState};
use bitmusic_library::{
    CoverContext, SUPPORTED_EXTENSIONS, TrackPathStatus, load_persisted_queue,
    lookup_track_path_status, update_playback_progress,
};
use bitmusic_test_fixtures::signal::prng_signal_with_effective_bits;
use bitmusic_test_fixtures::tagged_fixtures::{FixtureTags, write_tagged_wav};
use std::{fs, path::Path, path::PathBuf, time::Duration, time::Instant};

fn mk_wav(path: &Path, title: &str, frames: usize) {
    let samples = prng_signal_with_effective_bits(0x7788, frames, 2, 16, 16);
    let tags = FixtureTags::sample(title, "Nghệ Sĩ P8", "Album P8");
    write_tagged_wav(path, 1_000, 2, 16, &samples, &tags).expect("write wav");
}

fn init_env(tag: &str) -> (PathBuf, LibraryHandle, EngineHandle, CoverContext) {
    let raw = std::env::temp_dir().join(format!("bitmusic_p8_{tag}"));
    let _ = fs::remove_dir_all(&raw);
    fs::create_dir_all(raw.join("covers")).expect("dir");
    let dir = normalize_canonical_path(raw.canonicalize().expect("canon"));
    let lib = LibraryHandle::open(dir.join("lib.sqlite3")).expect("lib");
    let eng = EngineHandle::new_mock(dir.join("settings.json")).expect("eng");
    let (null_b, null_id, dop) = (BackendChoice::Null, Some("null".into()), DsdModeChoice::Dop);
    core_output_devices(&eng, null_b).expect("list null");
    core_output_select(&eng, null_b, null_id, dop).expect("select null");
    (dir.clone(), lib, eng, CoverContext::new(dir.join("covers")))
}

#[test]
fn rows_1_to_5_and_11_open_with_external_quarantine_tokens_ipc_and_assoc() {
    let (dir, lib, eng, cov) = init_env("r1_5_11");
    let (ext_dir, drop_dir) = (dir.join("ext"), dir.join("dropped_album"));
    fs::create_dir_all(&ext_dir).unwrap();
    fs::create_dir_all(&drop_dir).unwrap();
    let (f1, f_quar) = (ext_dir.join("ext_song.wav"), ext_dir.join("quar.wav"));
    mk_wav(&f1, "Bài Ngoài 1", 2_000);
    mk_wav(&f_quar, "Bài Cách Ly", 2_000);
    mk_wav(&drop_dir.join("01.wav"), "Dropped Track", 1_000);

    let quar_canon = validate_open_paths(std::slice::from_ref(&f_quar)).audio_files[0].clone();
    let q_sql = "INSERT INTO tracks (path, mtime, size, title, artist, album, album_artist, duration_ms, sample_rate, channels, codec, lossless, quarantined) VALUES (?1, 1, 100, 'Quar', '', '', '', 0, 1000, 2, 'QUARANTINED', 0, 1);";
    let qp = quar_canon.to_string_lossy();
    lib.with_conn(|c| Ok(c.execute(q_sql, [qp.as_ref()])?))
        .unwrap();

    let (qs, f1s) = (f_quar.to_string_lossy().into(), f1.to_string_lossy().into());
    let argv = vec!["8bitMusic.exe".into(), qs, f1s];
    let (os, _rx) = OpenRequestState::new();
    let batch = validate_open_paths(&extract_cli_paths(&argv, None));
    let ids = process_open_batch(batch, &eng, &lib, &cov, &os, lock_app_scan).unwrap();
    let pend = core_pending_open_requests(&os);
    assert!(ids.len() == 1 && pend.restored_queue_ids == ids && !pend.notices.is_empty());

    assert_eq!(core_library_tracks(&lib, None, 0, 50).unwrap().total, 0);
    let f1c = validate_open_paths(&[f1]).audio_files[0].clone();
    let is_ext = |e| matches!(lib.with_conn(|c| lookup_track_path_status(c, &f1c)), Ok(TrackPathStatus::Active { external, .. }) if external == e);
    assert!(is_ext(true));
    core_library_add_folder(&lib, &ext_dir, &cov, |_, _| {}).unwrap();
    assert!(is_ext(false) && core_library_tracks(&lib, None, 0, 50).unwrap().total == 1);

    assert!(os.enqueue_raw_paths(std::slice::from_ref(&drop_dir)));
    let tok = core_pending_open_requests(&os).folder_prompts[0].token;
    let add_drop = |t| core_library_add_dropped_folder(&lib, &cov, &os, t, |_, _| {});
    assert_eq!(add_drop(tok).unwrap().total_files_seen, 1);
    let dis_tok = os.tokens().issue(drop_dir.clone()).token;
    assert!(core_library_dismiss_dropped_folder(&os, dis_tok));
    assert!(core_pending_open_requests(&os).folder_prompts.is_empty());
    let exp = os.tokens().issue_with_ttl(drop_dir, Duration::ZERO).token;
    assert!(add_drop(tok).is_err() && add_drop(exp).is_err() && add_drop(999_999).is_err());

    let txt = dir.join("note.txt");
    fs::write(&txt, b"not audio").unwrap();
    assert!(validate_open_paths(&[txt]).notices[0].contains("Định dạng không được hỗ trợ"));
    let many: Vec<PathBuf> = (0..505).map(|i| dir.join(format!("{i}.wav"))).collect();
    assert!(validate_open_paths(&many).notices[0].contains(&MAX_OPEN_PATHS_BATCH.to_string()));
    for src in [
        include_str!("commands/compat_commands.rs"),
        include_str!("commands/library_commands.rs"),
        include_str!("commands/library_scan_commands.rs"),
        include_str!("commands/open_commands.rs"),
        include_str!("commands/output_commands.rs"),
        include_str!("commands/player_commands.rs"),
        include_str!("commands/playlist_commands.rs"),
    ] {
        for chunk in src.split("#[tauri::command]").skip(1) {
            let sig = chunk.split('{').next().unwrap_or("");
            assert!(!sig.contains("Path") && !sig.contains("path:"));
        }
    }

    let conf: serde_json::Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let assoc = &conf["bundle"]["fileAssociations"][0];
    let arr = assoc["ext"].as_array().unwrap();
    let exts: Vec<&str> = arr.iter().filter_map(|v| v.as_str()).collect();
    assert_eq!(
        (assoc["role"].as_str(), exts.as_slice()),
        (Some("Viewer"), SUPPORTED_EXTENSIONS)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn rows_6_7_8_9_10_queue_restore_stopped_offset_fanout_smtc_and_argv_override() {
    let (dir, lib, eng, cov) = init_env("r678910");
    let mdir = dir.join("music");
    fs::create_dir_all(&mdir).unwrap();
    let (w1, w2, w3) = (mdir.join("1.wav"), mdir.join("2.wav"), mdir.join("3.wav"));
    for (p, t) in [(&w1, "T1"), (&w2, "T2"), (&w3, "T3")] {
        mk_wav(p, t, 50_000);
    }
    core_library_add_folder(&lib, &mdir, &cov, |_, _| {}).unwrap();
    let page = core_library_tracks(&lib, None, 0, 10).unwrap();
    let tracks: Vec<i64> = page.items.into_iter().map(|t| t.id).collect();

    let (rx_smtc, rx_persist) = (eng.fanout().subscribe(), eng.fanout().subscribe());
    core_player_load(&eng, &lib, &tracks, 1).unwrap();
    let _ = eng.drain_player_events();
    assert!(rx_smtc.try_recv().is_ok() && rx_persist.try_recv().is_ok());
    let mut last_p = Instant::now() - Duration::from_secs(11);
    poll_persistence_subscriber(&rx_persist, &eng, &lib, &mut last_p);
    lib.with_conn(|c| update_playback_progress(c, Some(1), 42_000))
        .unwrap();
    let saved = lib.with_conn(|c| load_persisted_queue(c)).unwrap();
    assert_eq!(saved.unwrap().position_ms, 42_000);

    let (_, _, eng2, _) = init_env("r678910_b");
    let (open2, _) = OpenRequestState::new();
    setup_startup_queue_or_argv(&[], &eng2, &lib, &cov, &open2, lock_app_scan);
    let snap = core_player_snapshot(&eng2, &lib);
    assert_eq!((eng2.open_attempts(), snap.position_ms), (0, 42_000));
    assert_eq!(snap.device_label, Some(format_stopped_at_vi(42_000)));
    core_player_seek(&eng2, 99_000).unwrap();
    assert_eq!(core_player_snapshot(&eng2, &lib).position_ms, 50_000);
    core_player_seek(&eng2, 10_000).unwrap();
    let pos2 = core_player_snapshot(&eng2, &lib).position_ms;
    assert_eq!((eng2.open_attempts(), pos2), (0, 10_000));
    eng2.set_mock_open_error_for_test(Some(OutputError::DeviceInUse));
    assert!(core_player_play(&eng2).is_err());
    assert_eq!(core_player_snapshot(&eng2, &lib).position_ms, 10_000);
    eng2.set_mock_open_error_for_test(None);
    core_player_play(&eng2).unwrap();
    let pos_play = eng2.player().snapshot().position_ms;
    assert!(eng2.open_attempts() == 2 && (10_000..40_000).contains(&pos_play));
    core_player_stop(&eng2).unwrap();

    fs::remove_file(&w2).unwrap();
    let (open3, _) = OpenRequestState::new();
    setup_startup_queue_or_argv(&[], &eng2, &lib, &cov, &open3, lock_app_scan);
    let (pend3, pend3_again) = (
        core_pending_open_requests(&open3),
        core_pending_open_requests(&open3),
    );
    assert!(pend3.restored_queue_ids.len() == 2 && !pend3.notices.is_empty());
    assert!(pend3_again.restored_queue_ids.is_empty());
    let w3s = std::slice::from_ref(&w3);
    setup_startup_queue_or_argv(w3s, &eng2, &lib, &cov, &open3, lock_app_scan);
    assert_eq!(eng2.queue_state().items().len(), 1);

    let cid = "0123456789abcdef0123456789abcdef";
    fs::write(cov.covers_dir.join(format!("{cid}-l.jpg")), b"jpg").unwrap();
    let url = build_smtc_cover_url(&cov.covers_dir, Some(cid)).unwrap();
    assert!(url.starts_with("file://") && !url.starts_with("file:///") && !url.contains(r"\\?\"));
    use souvlaki::{MediaControlEvent as E, MediaPosition, SeekDirection as D};
    let set_ev = E::SetPosition(MediaPosition(Duration::from_secs(7)));
    assert_eq!(map_smtc_event(&E::Play), Some(Act::Play));
    assert_eq!(
        map_smtc_event(&E::Seek(D::Backward)),
        Some(Act::SeekRelativeMs(-5_000))
    );
    assert_eq!(map_smtc_event(&set_ev), Some(Act::SeekAbsoluteMs(7_000)));
    assert_eq!(map_smtc_event(&E::Raise), None);
    apply_smtc_action(&eng2, Act::Pause).unwrap();
    assert_eq!(eng2.player().snapshot().state, PlayerState::Paused);
    let _ = persist_queue_snapshot(&eng2, &lib);
    let _ = fs::remove_dir_all(&dir);
}
