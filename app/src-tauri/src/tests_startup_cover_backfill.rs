// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::startup_cover_backfill_worker::{
    StartupBackfillOutcome, run_startup_cover_backfill,
};
use bitmusic_library::{BATCH_SIZE, CoverContext, add_folder, scan_folder};
use bitmusic_test_fixtures::cover_fixtures::build_rgb_png;
use bitmusic_test_fixtures::signal::hw_safe_signal;
use bitmusic_test_fixtures::tagged_fixtures::{FixtureTags, write_tagged_wav};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, mpsc};
use std::time::Duration;
use std::{fs, thread};

static SERIAL: Mutex<()> = Mutex::new(());
static WORKER_SCAN_LOCK: Mutex<()> = Mutex::new(());
static LOCK_ACQUISITIONS: AtomicUsize = AtomicUsize::new(0);

fn counting_scan_lock() -> MutexGuard<'static, ()> {
    LOCK_ACQUISITIONS.fetch_add(1, Ordering::SeqCst);
    WORKER_SCAN_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn library_with_unscanned_covers(name: &str, tracks: usize) -> (LibraryHandle, CoverContext) {
    let dir = std::env::temp_dir()
        .join("bitmusic_startup_cover_backfill")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    let music = dir.join("music");
    fs::create_dir_all(&music).unwrap();
    let sig = hw_safe_signal(11, 44_100, 256, 2, 16);
    let tags = FixtureTags::sample("T", "Art", "Alb");
    for i in 0..tracks {
        let path = music.join(format!("t{i}.wav"));
        write_tagged_wav(&path, 44_100, 2, 16, &sig, &tags).unwrap();
    }
    fs::write(music.join("cover.png"), build_rgb_png(64, 64, 180, 60, 40)).unwrap();
    let lib = LibraryHandle::open(dir.join("lib.db")).unwrap();
    let ctx = CoverContext::new(dir.join("covers"));
    let fid = lib.with_conn(|c| add_folder(c, &music)).unwrap();
    scan_folder(lib.db_path(), fid, &ctx, |_, _| {}).unwrap();
    lib.with_conn(|c| {
        let sql = "UPDATE tracks SET cover_scanned = 0, cover_id = NULL;";
        c.execute(sql, []).map_err(Into::into)
    })
    .unwrap();
    (lib, ctx)
}

#[test]
fn startup_backfill_worker_reports_done_once_and_stays_silent_on_next_start() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (lib, ctx) = library_with_unscanned_covers("done_once", 3);
    let (mut progress, mut done) = (Vec::new(), Vec::new());
    let first = run_startup_cover_backfill(
        &lib,
        &ctx,
        BATCH_SIZE,
        counting_scan_lock,
        |p, t| progress.push((p, t)),
        |n| done.push(n),
    );
    let expected = StartupBackfillOutcome {
        processed: 3,
        updated_with_cover: 3,
    };
    assert_eq!(first, expected);
    assert_eq!(done, vec![3]);
    assert_eq!(progress.last(), Some(&(3, 3)));

    let mut second_done = Vec::new();
    let second = run_startup_cover_backfill(
        &lib,
        &ctx,
        BATCH_SIZE,
        counting_scan_lock,
        |_, _| {},
        |n| second_done.push(n),
    );
    assert_eq!(second, StartupBackfillOutcome::default());
    assert!(second_done.is_empty());
}

#[test]
fn startup_backfill_worker_waits_for_held_scan_lock_and_relocks_per_batch() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let (lib, ctx) = library_with_unscanned_covers("per_batch_lock", 3);
    LOCK_ACQUISITIONS.store(0, Ordering::SeqCst);
    let held = WORKER_SCAN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (tx, rx) = mpsc::channel();
    let worker = thread::spawn(move || {
        let mut progress = Vec::new();
        let outcome = run_startup_cover_backfill(
            &lib,
            &ctx,
            1,
            counting_scan_lock,
            |p, t| progress.push((p, t)),
            |n| tx.send(n).unwrap(),
        );
        (outcome, progress)
    });
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err());
    drop(held);
    assert_eq!(rx.recv_timeout(Duration::from_secs(30)), Ok(3));
    let (outcome, progress) = worker.join().unwrap();
    assert_eq!(outcome.processed, 3);
    assert_eq!(progress, vec![(1, 3), (2, 3), (3, 3)]);
    assert_eq!(LOCK_ACQUISITIONS.load(Ordering::SeqCst), 3);
}
