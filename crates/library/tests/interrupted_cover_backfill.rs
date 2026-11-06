// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_library::*;
use bitmusic_test_fixtures::{cover_fixtures::*, fixture_cache::fixture_cache_dir};
use bitmusic_test_fixtures::{signal::hw_safe_signal, tagged_fixtures::*};
use rusqlite::{Connection, params};
use std::{fs, path::Path, path::PathBuf, sync::Mutex};

static TEST_LOCK: Mutex<()> = Mutex::new(());

fn env(name: &str) -> (PathBuf, PathBuf, CoverContext) {
    let r = fixture_cache_dir()
        .join("interrupted_cover_backfill")
        .join(name);
    let _ = fs::remove_dir_all(&r);
    fs::create_dir_all(&r).unwrap();
    (r.clone(), r.join("lib.db"), CoverContext::new(r.join("c")))
}

fn library_with_tracks(root: &Path, db: &Path, ctx: &CoverContext, names: &[&str]) -> i64 {
    let music = root.join("m");
    fs::create_dir_all(&music).unwrap();
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    for name in names {
        let tags = FixtureTags::sample(name, "Art", "Alb");
        write_tagged_wav(&music.join(name), 44_100, 2, 16, &sig, &tags).unwrap();
    }
    fs::write(music.join("cover.png"), build_rgb_png(64, 64, 90, 30, 160)).unwrap();
    let conn = open_and_migrate(db).unwrap();
    let fid = add_folder(&conn, &music).unwrap();
    scan_folder(db, fid, ctx, |_, _| {}).unwrap();
    conn.execute("UPDATE tracks SET cover_scanned = 0, cover_id = NULL;", [])
        .unwrap();
    fid
}

fn state(conn: &Connection, name: &str) -> (i64, Option<String>, i64) {
    let sql = "SELECT cover_scanned, cover_id, quarantined FROM tracks WHERE path LIKE ?1;";
    conn.query_row(sql, [format!("%{name}")], |r| {
        Ok((r.get(0)?, r.get(1)?, r.get(2)?))
    })
    .unwrap()
}

fn journal_rows(conn: &Connection) -> i64 {
    conn.query_row("SELECT COUNT(*) FROM scan_journal;", [], |r| r.get(0))
        .unwrap()
}

#[test]
fn rescan_after_an_interrupted_cover_pass_gives_up_the_cover_instead_of_quarantining() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, ctx) = env("rescan_after_interrupt");
    let fid = library_with_tracks(&root, &db, &ctx, &["a.wav", "b.wav"]);
    let conn = Connection::open(&db).unwrap();
    let left_over = conn
        .query_row(
            "SELECT path FROM tracks WHERE path LIKE '%a.wav';",
            [],
            |r| r.get::<_, String>(0),
        )
        .unwrap();
    let jsql = "INSERT INTO scan_journal(path, started_at) VALUES (?1, ?2);";
    conn.execute(jsql, params![left_over, 0]).unwrap();

    let rep = scan_folder(&db, fid, &ctx, |_, _| {}).unwrap();
    assert_eq!(rep.quarantined_count, 0);
    assert_eq!(state(&conn, "a.wav"), (1, None, 0));
    assert_eq!(state(&conn, "b.wav").0, 1);
    assert!(state(&conn, "b.wav").1.is_some());
    assert_eq!(journal_rows(&conn), 0);
}

#[test]
fn a_panic_while_reading_a_picture_only_drops_that_cover() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, ctx) = env("panic_in_picture");
    let fid = library_with_tracks(&root, &db, &ctx, &["ok.wav", "poison.wav"]);
    set_panic_on_filename(Some("poison.wav"));
    let report = backfill_pending_covers(&db, &ctx, 100, |_, _| {});
    set_panic_on_filename(None);
    assert_eq!(report.unwrap().processed, 2);
    let conn = Connection::open(&db).unwrap();
    assert_eq!(state(&conn, "poison.wav"), (1, None, 0));
    assert!(state(&conn, "ok.wav").1.is_some());
    assert_eq!(journal_rows(&conn), 0);

    let rep = scan_folder(&db, fid, &ctx, |_, _| {}).unwrap();
    assert_eq!(rep.quarantined_count, 0);
    assert_eq!(state(&conn, "poison.wav"), (1, None, 0));
}

#[test]
fn an_unwritable_cover_cache_leaves_tracks_pending_until_it_works_again() {
    let _g = TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (root, db, _) = env("cache_unavailable");
    let blocked = root.join("covers-blocked");
    fs::write(&blocked, b"not a directory").unwrap();
    let broken = CoverContext::new(&blocked);
    let music = root.join("m");
    fs::create_dir_all(&music).unwrap();
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    let tags = FixtureTags::sample("n.wav", "Art", "Alb");
    write_tagged_wav(&music.join("n.wav"), 44_100, 2, 16, &sig, &tags).unwrap();
    fs::write(music.join("cover.png"), build_rgb_png(64, 64, 40, 120, 90)).unwrap();
    let conn = open_and_migrate(&db).unwrap();
    let fid = add_folder(&conn, &music).unwrap();

    scan_folder(&db, fid, &broken, |_, _| {}).unwrap();
    assert_eq!(state(&conn, "n.wav"), (0, None, 0));
    let first = backfill_pending_covers(&db, &broken, 100, |_, _| {}).unwrap();
    assert_eq!((first.processed, first.updated_with_cover), (1, 0));
    assert_eq!(state(&conn, "n.wav"), (0, None, 0));
    assert_eq!(journal_rows(&conn), 0);

    let working = CoverContext::new(root.join("covers"));
    let second = backfill_pending_covers(&db, &working, 100, |_, _| {}).unwrap();
    assert_eq!(second.updated_with_cover, 1);
    let (scanned, cover_id, _) = state(&conn, "n.wav");
    assert_eq!(scanned, 1);
    assert!(has_all_cover_files(&working.covers_dir, &cover_id.unwrap()));
}
