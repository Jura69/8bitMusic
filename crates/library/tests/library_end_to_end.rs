// SPDX-License-Identifier: GPL-3.0-or-later

//! End-to-end integration tests covering all 13 Phase 8 library scenarios updated for Schema V2.

use bitmusic_library::*;
use bitmusic_test_fixtures::{fixture_cache::fixture_cache_dir, signal::hw_safe_signal};
use bitmusic_test_fixtures::{tagged_fixtures::*, wav_writer::*};
use std::{fs, path::PathBuf, sync::Mutex, sync::MutexGuard};

static E2E_LOCK: Mutex<()> = Mutex::new(());

fn fresh_test_dir(name: &str) -> (MutexGuard<'static, ()>, PathBuf) {
    let g = E2E_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = fixture_cache_dir().join("phase08_tests").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create test dir");
    (g, dir)
}

#[test]
fn scan_formats_measured_spec_fts_rescan_and_untagged_fallback() {
    let (_g, root) = fresh_test_dir("scan_and_fts");
    let (db_path, music) = (root.join("library.db"), root.join("music"));
    let ctx = CoverContext::new(root.join("covers"));
    fs::create_dir_all(&music).unwrap();
    let wav_p = music.join("01_mismatch.wav");
    let sig24 = hw_safe_signal(101, 44_100, 4_410, 2, 24);
    write_wav_extensible_custom(&wav_p, 44_100, 2, 24, 16, None, &sig24).unwrap();
    let tag1 = FixtureTags::sample("Alpha \"Quote\" Song", "Artist One", "Album A");
    apply_lofty_tags(&wav_p, &tag1).unwrap();
    let sig96 = hw_safe_signal(202, 96_000, 9_600, 2, 24);
    let tag2 = FixtureTags::sample("Beta NEAR(x)", "Artist One", "Album A");
    write_tagged_flac(&music.join("02.flac"), 96_000, 2, 24, &sig96, &tag2).unwrap();
    let dsd = vec![0x69u8; 2 * 4096];
    let tag3 = FixtureTags::sample("Gamma DSD64", "DSD Master", "DSD Album");
    write_tagged_dsf(&music.join("03.dsf"), 2_822_400, 2, true, &dsd, &tag3).unwrap();
    let diin = Some(("Delta DFF DIIN", "DFF Artist"));
    write_tagged_dff(&music.join("04.dff"), 2_822_400, 2, &dsd, diin, None).unwrap();
    let sig16 = hw_safe_signal(303, 48_000, 4_800, 2, 16);
    write_wav_pcm(&music.join("05_untagged_piece.wav"), 48_000, 2, 16, &sig16).unwrap();

    let conn = open_and_migrate(&db_path).unwrap();
    let fid = add_folder(&conn, &music).unwrap();
    reset_tags_read_count();
    let rep1 = scan_folder(&db_path, fid, &ctx, |_, _| {}).unwrap();
    assert_eq!((rep1.total_files_seen, rep1.tags_read_count), (5, 5));
    assert_eq!(count_tracks(&conn).unwrap(), 5);

    let tracks = list_tracks(&conn, 0, 50).unwrap();
    let by_codec = |c: &str| tracks.iter().find(|t| t.codec == c).unwrap();
    let wav_t = tracks.iter().find(|t| t.sample_rate == 44_100).unwrap();
    assert_eq!(wav_t.bit_depth, Some(24));
    assert!(wav_t.effective_bits.unwrap() > 16 && wav_t.spec_mismatch);
    let flac_t = by_codec("FLAC");
    assert_eq!((flac_t.sample_rate, flac_t.bit_depth), (96_000, Some(24)));
    assert!(flac_t.lossless);
    let (dsf_t, dff_t) = (by_codec("DSF"), by_codec("DFF"));
    assert_eq!(
        (dsf_t.dsd_rate, dff_t.dsd_rate),
        (Some(2_822_400), Some(2_822_400))
    );
    assert_eq!(
        (&*dsf_t.title, &*dff_t.title),
        ("Gamma DSD64", "Delta DFF DIIN")
    );
    let untag_t = tracks.iter().find(|t| t.sample_rate == 48_000).unwrap();
    assert_eq!(untag_t.title, "05_untagged_piece");

    for q in "\"Quote\"|Beta *|NEAR(x)|Gamma OR|Alpha -|\" * - (".split('|') {
        let res = search_tracks(&conn, q, 0, 20).expect("FTS5 query must not fail");
        assert!(!matches!(q, "\"Quote\"" | "Beta *" | "NEAR(x)") || !res.is_empty());
    }
    assert_eq!(list_albums(&conn, 0, 10).unwrap().len(), 4);
    assert_eq!(list_artists(&conn, 0, 10).unwrap().len(), 4);
    let alb = list_tracks_by_album(&conn, "Artist One", "Album A", 0, 10).unwrap();
    assert_eq!(alb.len(), 2);

    reset_tags_read_count();
    let rep2 = scan_all_folders(&db_path, &ctx, |_, _| {}).unwrap();
    assert_eq!((rep2.tags_read_count, tags_read_count()), (0, 0));
    assert_eq!(rep2.skipped_unchanged_count, 5);
}

#[test]
fn migrations_backup_newer_version_quarantine_and_concurrent_reads() {
    let (_g, root) = fresh_test_dir("migrations_and_quarantine");
    let (db_path, music) = (root.join("lib.db"), root.join("music"));
    let ctx = CoverContext::new(root.join("covers"));
    fs::create_dir_all(&music).unwrap();
    let mut conn = open_and_migrate(&db_path).unwrap();
    add_folder(&conn, &music).unwrap();

    let v3 = [
        MIGRATIONS[0],
        MIGRATIONS[1],
        "ALTER TABLE playlists ADD COLUMN notes TEXT;",
    ];
    migrate_with_list(&mut conn, &db_path, &v3).unwrap();
    let bak_conn = rusqlite::Connection::open(backup_db_path(&db_path, 2)).unwrap();
    let ver_sql = "PRAGMA user_version;";
    let bak_ver: i32 = bak_conn.query_row(ver_sql, [], |r| r.get(0)).unwrap();
    let new_ver: i32 = conn.query_row(ver_sql, [], |r| r.get(0)).unwrap();
    assert_eq!((bak_ver, new_ver), (2, 3));
    drop(conn);

    let newer_db = root.join("newer.db");
    let nc = rusqlite::Connection::open(&newer_db).unwrap();
    nc.execute_batch("CREATE TABLE d(x INT); PRAGMA user_version = 99;")
        .unwrap();
    drop(nc);
    let bytes_before = fs::read(&newer_db).unwrap();
    let err = open_and_migrate(&newer_db).unwrap_err();
    assert!(matches!(err, LibraryError::DatabaseFromNewerVersion { .. }));
    assert_eq!(fs::read(&newer_db).unwrap(), bytes_before);

    let db2 = root.join("quarantine.db");
    let conn2 = open_and_migrate(&db2).unwrap();
    let fid2 = add_folder(&conn2, &music).unwrap();
    let sig = hw_safe_signal(55, 44_100, 4_410, 2, 16);
    write_wav_pcm(&music.join("good.wav"), 44_100, 2, 16, &sig).unwrap();
    write_wav_pcm(&music.join("poison.wav"), 44_100, 2, 16, &sig).unwrap();

    set_panic_on_filename(Some("poison.wav"));
    let db2_clone = db2.clone();
    std::thread::scope(|s| {
        let reader = s.spawn(move || {
            let rconn = open_connection(&db2_clone).unwrap();
            for _ in 0..10 {
                let _ = list_tracks(&rconn, 0, 50).unwrap();
                let _ = search_tracks(&rconn, "good", 0, 50).unwrap();
            }
        });
        let rep_crash = scan_folder(&db2, fid2, &ctx, |_, _| {}).unwrap();
        assert_eq!(rep_crash.tags_read_count, 1);
        reader.join().unwrap();
    });
    let rep_next = scan_folder(&db2, fid2, &ctx, |_, _| {}).unwrap();
    set_panic_on_filename(None);
    assert_eq!(rep_next.quarantined_count, 1);
    assert_eq!(count_tracks(&conn2).unwrap(), 1);
    assert!(search_tracks(&conn2, "poison", 0, 10).unwrap().is_empty());
}

#[test]
fn playlist_missing_folder_relink_reorder_and_m3u8_export() {
    let (_g, root) = fresh_test_dir("playlists_and_m3u8");
    let (db_path, music) = (root.join("pl.db"), root.join("music"));
    let ctx = CoverContext::new(root.join("covers"));
    fs::create_dir_all(&music).unwrap();
    let sig = hw_safe_signal(77, 44_100, 44_100, 2, 16);
    let (p1, p2, p3) = (
        music.join("t1.wav"),
        music.join("t2.wav"),
        music.join("t3.wav"),
    );
    let bad_tag = FixtureTags::sample("Song1\r\n#injected", "Art1\nEvil", "Alb");
    let tag_s2 = FixtureTags::sample("Song2", "Art2", "Alb");
    let tag_s3 = FixtureTags::sample("Song3", "Art3", "Alb");
    write_tagged_wav(&p1, 44_100, 2, 16, &sig, &bad_tag).unwrap();
    write_tagged_wav(&p2, 44_100, 2, 16, &sig, &tag_s2).unwrap();
    write_tagged_wav(&p3, 44_100, 2, 16, &sig, &tag_s3).unwrap();

    let mut conn = open_and_migrate(&db_path).unwrap();
    let fid = add_folder(&conn, &music).unwrap();
    scan_folder(&db_path, fid, &ctx, |_, _| {}).unwrap();
    let tracks = list_tracks(&conn, 0, 10).unwrap();
    let tids: Vec<i64> = tracks.iter().map(|t| t.id).collect();

    let pid = create_playlist(&conn, "Favorites").unwrap();
    let iids = add_tracks_to_playlist(&mut conn, pid, &tids).unwrap();
    move_playlist_item(&mut conn, pid, iids[2], 0).unwrap();
    let items = list_playlist_items(&conn, pid).unwrap();
    let positions: Vec<usize> = items.iter().map(|i| i.position).collect();
    assert_eq!((positions, items[0].item_id), (vec![0, 1, 2], iids[2]));

    fs::remove_file(&p2).unwrap();
    let rep_del = scan_folder(&db_path, fid, &ctx, |_, _| {}).unwrap();
    assert_eq!(rep_del.missing_marked_count, 1);
    let after_del = list_playlist_items(&conn, pid).unwrap();
    assert!(after_del.iter().any(|i| i.path == p2 && i.missing));
    write_tagged_wav(&p2, 44_100, 2, 16, &sig, &tag_s2).unwrap();

    remove_folder(&mut conn, fid).unwrap();
    let after_rm = list_playlist_items(&conn, pid).unwrap();
    assert!(after_rm.iter().all(|i| i.track_id.is_none() && i.missing));
    let fid_new = add_folder(&conn, &music).unwrap();
    scan_folder(&db_path, fid_new, &ctx, |_, _| {}).unwrap();
    let relinked = list_playlist_items(&conn, pid).unwrap();
    assert!(relinked.iter().all(|i| i.track_id.is_some() && !i.missing));

    remove_playlist_item(&mut conn, iids[1]).unwrap();
    assert!(export_playlist_m3u8(&conn, pid, &root.join("bad.txt")).is_err());
    let m3u8_path = root.join("playlists").join("fav.m3u8");
    export_playlist_m3u8(&conn, pid, &m3u8_path).unwrap();
    let raw = fs::read(&m3u8_path).unwrap();
    assert!(raw.starts_with(b"#EXTM3U\n") && !raw.starts_with(&[0xEF, 0xBB, 0xBF]));
    let text = String::from_utf8(raw).unwrap();
    assert!(!text.contains('\r') && !text.contains("\n#injected"));
    assert!(text.contains(r"..\music\t1.wav"));
}
