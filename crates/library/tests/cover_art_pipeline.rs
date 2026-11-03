// SPDX-License-Identifier: GPL-3.0-or-later

//! Integration tests for Phase 1 Schema V2 migration and cover art pipeline (Scenarios 1-17).

use bitmusic_library::{compute_cover_id as cid, *};
use bitmusic_test_fixtures::{cover_fixtures::*, fixture_cache::fixture_cache_dir};
use bitmusic_test_fixtures::{signal::hw_safe_signal, tagged_fixtures::*};
use lofty::picture::{MimeType, PictureType};
use rusqlite::{Connection, params};
use std::{fs, path::Path, path::PathBuf, sync::Arc, sync::Mutex, thread, time::UNIX_EPOCH};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn env(name: &str) -> (PathBuf, PathBuf, CoverContext) {
    let r = fixture_cache_dir().join("phase01_cover_tests").join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(&r).unwrap();
    let ctx = CoverContext::with_in_flight(r.join("c"), Arc::new(CoverInFlight::new()));
    (r.clone(), r.join("lib.db"), ctx)
}
fn scan(db: &Path, ctx: &CoverContext, fid: i64) -> ScanReport {
    scan_folder(db, fid, ctx, |_, _| {}).unwrap()
}
fn tags(t: &str, b: &str) -> FixtureTags {
    FixtureTags::sample(t, "Art", b)
}
fn pic(pt: PictureType, b: &[u8]) -> CoverPic {
    (pt, MimeType::Png, b.to_vec())
}
fn wav(dir: &Path, f: &str, alb: &str, no: u32, b: &[u8]) {
    let mut t = tags(f, alb);
    t.track_no = Some(no);
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    write_wav_with_covers(&dir.join(f), &sig, &t, &[pic(PictureType::CoverFront, b)]).unwrap();
}
fn wav_plain(dir: &Path, f: &str, title: &str, alb: &str) {
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    write_tagged_wav(&dir.join(f), 44_100, 2, 16, &sig, &tags(title, alb)).unwrap();
}
fn ins_v1(c: &Connection, fid: i64, dir: &Path, f: &str, ms: i64, q: i64) {
    let p = dir.join(f);
    let mt = fs::metadata(&p).ok().and_then(|m| m.modified().ok());
    let dur = mt.and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    let m = dur.map_or(1, |d| d.as_millis() as i64);
    let sz = fs::metadata(&p).map_or(1, |m| m.len() as i64);
    let sql = "INSERT INTO tracks (folder_id,path,mtime,size,title,artist,album,album_artist,duration_ms,sample_rate,channels,codec,lossless,missing,quarantined) VALUES (?1,?2,?3,?4,?5,'Art','AlbV1','Art',23,44100,2,'WAV',1,?6,?7);";
    let ps = p.to_string_lossy();
    c.execute(sql, params![fid, &*ps, m, sz, f, ms, q]).unwrap();
}

#[test]
fn s01_to_s08_formats_priority_sidecar_dedupe_concurrency_and_safety() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, ctx) = env("s01_to_08");
    let pf = build_rgb_png(120, 90, 220, 40, 60);
    let po = build_rgb_png(64, 64, 30, 180, 90);
    let jpg = build_minimal_jpeg(0x42);
    let (d1, d2, d3) = (root.join("f1"), root.join("f2"), root.join("f3"));
    fs::create_dir_all(&d1).unwrap();
    fs::write(d1.join("cover.jpg"), &jpg).unwrap();
    let pf_arr = [pic(PictureType::CoverFront, &pf)];
    let po_arr = [pic(PictureType::Other, &po)];
    let fp = [po_arr[0].clone(), pf_arr[0].clone()];
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    write_flac_with_covers(&d1.join("1.flac"), &sig, &tags("T1", "B1"), &fp).unwrap();
    let (mp3, m4a) = ("mp3_lame_44100.mp3", "alac_16_44100.m4a");
    let (t2, t3, t4) = (tags("T2", "B2"), tags("T3", "B3"), tags("T4", "B4"));
    write_committed_copy_with_covers(mp3, &d2.join("2.mp3"), &t2, &pf_arr).unwrap();
    write_committed_copy_with_covers(m4a, &d2.join("3.m4a"), &t3, &po_arr).unwrap();
    write_dsf_with_apic(&d2.join("4.dsf"), &t4, pf.clone(), "image/png").unwrap();
    wav_plain(&d3, "5.wav", "T5", "B5");
    fs::write(d3.join("Folder.JPG"), &jpg).unwrap();
    let conn = open_and_migrate(&db).unwrap();
    let add = |d: &Path| add_folder(&conn, d).unwrap();
    for dir in [&d1, &d2, &d3] {
        scan(&db, &ctx, add(dir));
    }
    let trs = list_tracks(&conn, 0, 20).unwrap();
    let (f_id, o_id, s_id) = (cid(&pf), cid(&po), cid(&jpg));
    let find_t = |t: &str| trs.iter().find(|x| x.title == t).unwrap();
    let cov = |t: &str| find_t(t).cover_id.as_deref();
    assert!(has_all_cover_files(&ctx.covers_dir, &f_id));
    assert_eq!([cov("T1"), cov("T2"), cov("T4")], [Some(&*f_id); 3]);
    assert_eq!((cov("T3"), cov("T5")), (Some(&*o_id), Some(&*s_id)));
    assert_eq!(find_t("T5").dominant_color.as_deref(), Some("#181D27"));
    let (d4, d5, d6) = (root.join("d4"), root.join("d5"), root.join("d6"));
    let img_sh = build_rgb_png(300, 200, 20, 140, 240);
    for i in 0..12 {
        let f = format!("{i:02}.wav");
        wav(&d4, &f, "Sh", i + 1, &img_sh);
        wav(&d5, &f, "Sh", i + 1, &img_sh);
    }
    let (fa, fb) = (add(&d4), add(&d5));
    reset_cover_decode_count();
    thread::scope(|s| {
        let a = s.spawn(|| scan(&db, &ctx, fa));
        let b = s.spawn(|| scan(&db, &ctx, fb));
        let _ = (a.join().unwrap(), b.join().unwrap());
    });
    assert_eq!(cover_decode_count(), 1);
    let mut entries = fs::read_dir(&ctx.covers_dir).unwrap().flatten();
    assert!(!entries.any(|x| x.path().extension().is_some_and(|ext| ext == "tmp")));
    wav(&d6, "01.wav", "Bad", 1, &build_oversized_dim_png_60000());
    wav(&d6, "02.wav", "Bad", 2, &build_truncated_jpeg());
    wav(&d6, "03.wav", "Bad", 3, b"not_jpeg_at_all");
    wav(&d6, "04.wav", "Bad", 4, &build_20mib_blob());
    reset_cover_decode_count();
    let r_bad = scan(&db, &ctx, add(&d6));
    assert_eq!((r_bad.total_files_seen, r_bad.quarantined_count), (4, 0));
    assert_eq!(cover_decode_count(), 2);
    let bad_trs = list_tracks_by_album(&conn, "Art", "Bad", 0, 10).unwrap();
    assert!(bad_trs.iter().all(|t| t.cover_id.is_none()));
}

#[test]
fn s09_to_s12_v1_migration_backfill_quarantine_and_missing_cache_recreate() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, ctx) = env("s09_10_11_12");
    let m = root.join("m");
    let png = build_rgb_png(160, 160, 200, 90, 30);
    let mut c1 = Connection::open(&db).unwrap();
    migrate_with_list(&mut c1, &db, &MIGRATIONS[..1]).unwrap();
    let fid = add_folder(&c1, &m).unwrap();
    for i in 1..=3 {
        let f = format!("t{i}.wav");
        wav(&m, &f, "AlbV1", i, &png);
        ins_v1(&c1, fid, &m, &f, 0, 0);
    }
    wav_plain(&m, "quar.wav", "Q", "AlbV1");
    ins_v1(&c1, fid, &m, "quar.wav", 0, 1);
    ins_v1(&c1, fid, &m, "ghost.wav", 1, 0);
    drop(c1);
    let conn = open_and_migrate(&db).unwrap();
    assert!(backup_db_path(&db, 1).is_file());
    set_panic_on_filename(Some("quar.wav"));
    reset_analyze_count();
    reset_tags_read_count();
    let r1 = scan(&db, &ctx, fid);
    set_panic_on_filename(None);
    assert_eq!((analyze_count(), tags_read_count()), (0, 3));
    assert_eq!(r1.quarantined_count, 1);
    let id = cid(&png);
    let trs = list_tracks(&conn, 0, 10).unwrap();
    let ok: Vec<_> = trs.iter().filter(|t| !t.missing).collect();
    assert!(ok.len() == 3 && ok.iter().all(|t| t.cover_id.as_deref() == Some(&*id)));
    assert!(trs.iter().find(|t| t.missing).unwrap().cover_id.is_none());
    reset_tags_read_count();
    reset_cover_decode_count();
    let r2 = scan(&db, &ctx, fid);
    assert_eq!((tags_read_count(), cover_decode_count()), (0, 0));
    assert_eq!(r2.skipped_unchanged_count, 3);
    fs::remove_file(cover_file_path(&ctx.covers_dir, &id, "l").unwrap()).unwrap();
    assert!(!has_all_cover_files(&ctx.covers_dir, &id));
    scan(&db, &ctx, fid);
    assert!(has_all_cover_files(&ctx.covers_dir, &id));
}

#[test]
fn s13_to_s17_albums_external_path_validation_and_fts_trigger() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, ctx) = env("s13_to_17");
    let (m, ext_dir, cdir) = (root.join("m"), root.join("ext"), &ctx.covers_dir);
    let vid = "0123456789abcdef0123456789abcdef";
    assert!(cover_file_path(cdir, vid, "xs").is_some());
    assert!(cover_file_path(cdir, vid, "xl").is_none());
    for b in "../x|0123456789ABCDEF0123456789abcdef|short".split('|') {
        assert!(cover_file_path(cdir, b, "s").is_none());
    }
    let img2 = build_rgb_png(80, 80, 200, 20, 40);
    let img3 = build_rgb_png(80, 80, 20, 200, 40);
    wav_plain(&m, "01.wav", "T1_NoCov", "AlbOrder");
    wav(&m, "02.wav", "AlbOrder", 2, &img2);
    wav(&m, "03.wav", "AlbOrder", 3, &img3);
    wav_plain(&m, "04.wav", "Solo", "EmptyAlb");
    let conn = open_and_migrate(&db).unwrap();
    scan(&db, &ctx, add_folder(&conn, &m).unwrap());
    let albums = list_albums(&conn, 0, 10).unwrap();
    let ac = |n: &str| albums.iter().find(|a| a.album == n)?.cover_id.clone();
    assert_eq!((ac("AlbOrder"), ac("EmptyAlb")), (Some(cid(&img2)), None));
    let ext_wav = ext_dir.join("ext_song.wav");
    wav_plain(&ext_dir, "ext_song.wav", "ext_song.wav", "ExtAlb");
    ins_v1(&conn, 1, &ext_dir, "ext_song.wav", 0, 0);
    let ext_id = conn.last_insert_rowid();
    let sql_ext = "UPDATE tracks SET folder_id = NULL, external = 1 WHERE id = ?1;";
    conn.execute(sql_ext, [ext_id]).unwrap();
    let q_ext = |c: &Connection| search_tracks(c, "ext_song", 0, 10).unwrap().len();
    assert_eq!((count_tracks(&conn).unwrap(), q_ext(&conn)), (4, 0));
    assert_eq!(list_tracks_by_artist(&conn, "Art", 0, 10).unwrap().len(), 4);
    let by_alb = list_tracks_by_album(&conn, "Art", "AlbV1", 0, 10).unwrap();
    assert!(by_alb.is_empty() && get_track_by_id(&conn, ext_id).unwrap().is_some());
    assert!(get_track_by_path(&conn, &ext_wav).unwrap().is_some());
    scan(&db, &ctx, add_folder(&conn, &ext_dir).unwrap());
    assert_eq!((count_tracks(&conn).unwrap(), q_ext(&conn)), (5, 1));
    let u = "UPDATE tracks SET cover_id = NULL WHERE id = ?1;";
    let before = conn.total_changes();
    conn.execute(u, [ext_id]).unwrap();
    assert_eq!(conn.total_changes() - before, 1);
}
