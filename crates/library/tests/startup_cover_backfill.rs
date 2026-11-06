// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_library::*;
use bitmusic_test_fixtures::{cover_fixtures::*, fixture_cache::fixture_cache_dir};
use bitmusic_test_fixtures::{signal::hw_safe_signal, tagged_fixtures::*};
use lofty::picture::{MimeType, PictureType};
use rusqlite::{Connection, OptionalExtension, params};
use std::{fs, path::Path, path::PathBuf, sync::Mutex, time::UNIX_EPOCH};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn env(name: &str) -> (PathBuf, PathBuf, CoverContext) {
    let r = fixture_cache_dir()
        .join("startup_cover_backfill")
        .join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(&r).unwrap();
    (r.clone(), r.join("lib.db"), CoverContext::new(r.join("c")))
}

fn wav_plain(path: &Path) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    let t = FixtureTags::sample("T", "Art", "Alb");
    write_tagged_wav(path, 44_100, 2, 16, &sig, &t).unwrap();
}

fn wav_embedded(path: &Path, png: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    let t = FixtureTags::sample("T", "Art", "Alb");
    let pic = (PictureType::CoverFront, MimeType::Png, png.to_vec());
    write_wav_with_covers(path, &sig, &t, &[pic]).unwrap();
}

fn insert_track(c: &Connection, fid: i64, p: &Path, missing: i64, quarantined: i64) {
    let mt = fs::metadata(p).ok().and_then(|m| m.modified().ok());
    let ms = mt
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(1, |d| d.as_millis() as i64);
    let sz = fs::metadata(p).map_or(1, |m| m.len() as i64);
    let sql = "INSERT INTO tracks (folder_id,path,mtime,size,title,artist,album,album_artist,duration_ms,sample_rate,channels,codec,lossless,missing,quarantined) VALUES (?1,?2,?3,?4,'T','Art','Alb','Art',23,44100,2,'WAV',1,?5,?6);";
    let ps = p.to_string_lossy();
    c.execute(sql, params![fid, &*ps, ms, sz, missing, quarantined])
        .unwrap();
}

fn cover_state(c: &Connection, p: &Path) -> (i64, Option<String>) {
    let sql = "SELECT cover_scanned, cover_id FROM tracks WHERE path = ?1;";
    let ps = p.to_string_lossy();
    c.query_row(sql, [&*ps], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
}

fn run(db: &Path, ctx: &CoverContext, max: usize) -> StartupBackfillReport {
    backfill_pending_covers(db, ctx, max, |_, _| {}).unwrap()
}

#[test]
fn v1_upgrade_backfill_covers_present_and_gives_up_interrupted_cover_attempts() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, ctx) = env("v1_upgrade");
    let (png_a, png_b) = (
        build_rgb_png(96, 96, 200, 40, 30),
        build_rgb_png(96, 96, 20, 90, 210),
    );
    let embedded = root.join("emb").join("e1.wav");
    let sidecar = root.join("side").join("s1.wav");
    let flagged_missing = root.join("side").join("miss.wav");
    let flagged_quarantined = root.join("side").join("quar.wav");
    let imageless = root.join("none").join("n1.wav");
    let journaled = root.join("none").join("jour.wav");
    let journaled_changed = root.join("none").join("changed.wav");
    let absent = root.join("none").join("gone.wav");
    wav_embedded(&embedded, &png_a);
    for p in [
        &sidecar,
        &flagged_missing,
        &flagged_quarantined,
        &imageless,
        &journaled,
        &journaled_changed,
    ] {
        wav_plain(p);
    }
    fs::write(root.join("side").join("cover.png"), &png_b).unwrap();
    let mut c1 = Connection::open(&db).unwrap();
    migrate_with_list(&mut c1, &db, &MIGRATIONS[..1]).unwrap();
    let fid = add_folder(&c1, &root).unwrap();
    for p in [
        &embedded,
        &sidecar,
        &imageless,
        &journaled,
        &journaled_changed,
        &absent,
    ] {
        insert_track(&c1, fid, p, 0, 0);
    }
    insert_track(&c1, fid, &flagged_missing, 1, 0);
    insert_track(&c1, fid, &flagged_quarantined, 0, 1);
    drop(c1);
    let conn = open_and_migrate(&db).unwrap();
    let jsql = "INSERT INTO scan_journal(path, started_at) VALUES (?1, 0);";
    for p in [&journaled, &journaled_changed] {
        conn.execute(jsql, [&*p.to_string_lossy()]).unwrap();
    }
    let csql = "UPDATE tracks SET mtime = 1 WHERE path = ?1;";
    conn.execute(csql, [&*journaled_changed.to_string_lossy()])
        .unwrap();

    let r1 = run(&db, &ctx, 100);
    let expected = StartupBackfillReport {
        processed: 3,
        updated_with_cover: 2,
        skipped_absent: 1,
        remaining: 0,
    };
    assert_eq!(r1, expected);
    let (id_a, id_b) = (compute_cover_id(&png_a), compute_cover_id(&png_b));
    assert_eq!(cover_state(&conn, &embedded), (1, Some(id_a.clone())));
    assert_eq!(cover_state(&conn, &sidecar), (1, Some(id_b.clone())));
    assert!(has_all_cover_files(&ctx.covers_dir, &id_a));
    assert!(has_all_cover_files(&ctx.covers_dir, &id_b));
    assert_eq!(cover_state(&conn, &imageless), (1, None));
    assert_eq!(cover_state(&conn, &journaled), (1, None));
    for untouched in [
        &absent,
        &journaled_changed,
        &flagged_missing,
        &flagged_quarantined,
    ] {
        assert_eq!(cover_state(&conn, untouched), (0, None));
    }
    let jcheck = "SELECT path FROM scan_journal WHERE path = ?1;";
    let journal_row = |p: &Path| -> Option<String> {
        conn.query_row(jcheck, [&*p.to_string_lossy()], |r| r.get(0))
            .optional()
            .unwrap()
    };
    assert!(journal_row(&journaled).is_none());
    assert!(journal_row(&journaled_changed).is_some());

    let r2 = run(&db, &ctx, 100);
    let idle = StartupBackfillReport {
        processed: 0,
        updated_with_cover: 0,
        skipped_absent: 1,
        remaining: 0,
    };
    assert_eq!(r2, idle);
}

#[test]
fn startup_backfill_drains_in_bounded_batches_and_recreates_missing_cache_files() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, ctx) = env("batches_and_cache");
    let png = build_rgb_png(96, 96, 30, 160, 60);
    let dir = root.join("album");
    let paths: Vec<PathBuf> = (1..=5).map(|i| dir.join(format!("t{i}.wav"))).collect();
    for p in &paths {
        wav_plain(p);
    }
    fs::write(dir.join("folder.png"), &png).unwrap();
    let conn = open_and_migrate(&db).unwrap();
    let fid = add_folder(&conn, &root).unwrap();
    for p in &paths {
        insert_track(&conn, fid, p, 0, 0);
    }

    let mut seen_totals = Vec::new();
    let first =
        backfill_pending_covers(&db, &ctx, 2, |done, total| seen_totals.push((done, total)))
            .unwrap();
    assert_eq!((first.processed, first.remaining), (2, 3));
    assert_eq!(seen_totals, vec![(2, 5)]);
    let second = run(&db, &ctx, 2);
    assert_eq!((second.processed, second.remaining), (2, 1));
    let third = run(&db, &ctx, 2);
    assert_eq!(
        (third.processed, third.updated_with_cover, third.remaining),
        (1, 1, 0)
    );
    let id = compute_cover_id(&png);
    for p in &paths {
        assert_eq!(cover_state(&conn, p), (1, Some(id.clone())));
    }
    assert_eq!(run(&db, &ctx, 2).processed, 0);

    fs::remove_file(cover_file_path(&ctx.covers_dir, &id, "l").unwrap()).unwrap();
    assert!(!has_all_cover_files(&ctx.covers_dir, &id));
    let rebuilt = run(&db, &ctx, 100);
    assert_eq!((rebuilt.processed, rebuilt.updated_with_cover), (5, 5));
    assert!(has_all_cover_files(&ctx.covers_dir, &id));
    assert_eq!(run(&db, &ctx, 100).processed, 0);
}
