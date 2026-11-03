// SPDX-License-Identifier: GPL-3.0-or-later

//! 10,000-track cover-enabled library scan, v0.1->v0.2 cover backfill, unchanged rescan,
//! paginated query benchmark, and 500 x 15 MiB cover Peak RSS test.

use bitmusic_library::*;
use bitmusic_test_fixtures::{cover_fixtures::*, fixture_cache::fixture_cache_dir};
use bitmusic_test_fixtures::{signal::hw_safe_signal, tagged_fixtures::FixtureTags};
use lofty::picture::{MimeType, PictureType};
use std::fs;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const TOTAL_TRACKS: usize = 10_000;
const ALBUM_DIRS: usize = 50;
const TRACKS_PER_DIR: usize = TOTAL_TRACKS / ALBUM_DIRS;
static BENCH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn measure_peak_rss_mib() -> u64 {
    #[cfg(target_os = "windows")]
    {
        let c = format!("(Get-Process -Id {}).PeakWorkingSet64", std::process::id());
        let args = ["-NoProfile", "-Command", &c];
        let o = Command::new("powershell").args(args).output().ok();
        let s = o
            .and_then(|x| String::from_utf8(x.stdout).ok())
            .unwrap_or_default();
        s.trim().parse::<u64>().map_or(0, |b| b / (1024 * 1024))
    }
    #[cfg(not(target_os = "windows"))]
    {
        let s = fs::read_to_string("/proc/self/status").unwrap_or_default();
        let l = s
            .lines()
            .find(|l| l.starts_with("VmHWM:") || l.starts_with("VmRSS:"));
        let kb = l
            .and_then(|x| x.split_whitespace().nth(1))
            .and_then(|k| k.parse::<u64>().ok());
        kb.map_or(0, |k| k / 1024)
    }
}

#[test]
#[ignore]
fn benchmark_scan_10k_tracks_and_page_200_queries() {
    let _g = BENCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let bench_root = fixture_cache_dir().join("phase01_bench_10k");
    let _ = fs::remove_dir_all(&bench_root);
    let (music_root, tpl_dir) = (bench_root.join("music"), bench_root.join("templates"));
    let covers_dir = bench_root.join("covers");
    fs::create_dir_all(&music_root).expect("create music_root");
    fs::create_dir_all(&tpl_dir).expect("create tpl_dir");

    let cover_png = build_rgb_png(300, 300, 210, 65, 45);
    let (wav_tpl, dsf_tpl) = (tpl_dir.join("tpl.wav"), tpl_dir.join("tpl.dsf"));
    let sig = hw_safe_signal(9001, 44_100, 64, 2, 16);
    let wt = FixtureTags::sample("Benchmark Quartets Op.1", "Ensemble 8bit", "Complete Works");
    let pics = [(PictureType::CoverFront, MimeType::Png, cover_png.clone())];
    write_wav_with_covers(&wav_tpl, &sig, &wt, &pics).expect("write template wav");
    let wav_bytes = fs::read(&wav_tpl).expect("read template wav");

    let dt = FixtureTags::sample("DSD Nocturne Benchmark", "Ensemble 8bit", "DSD Sessions");
    write_dsf_with_apic(&dsf_tpl, &dt, cover_png, "image/png").expect("write template dsf");
    let dsf_file_bytes = fs::read(&dsf_tpl).expect("read template dsf");

    let gen_start = Instant::now();
    for d in 0..ALBUM_DIRS {
        fs::create_dir_all(music_root.join(format!("album_{d:02}"))).expect("create album dir");
    }
    let next_dir = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..8 {
            let (m_root, wb, db, nd) = (&music_root, &wav_bytes, &dsf_file_bytes, &next_dir);
            s.spawn(move || {
                loop {
                    let d = nd.fetch_add(1, Ordering::Relaxed);
                    if d >= ALBUM_DIRS {
                        break;
                    }
                    let sub = m_root.join(format!("album_{d:02}"));
                    for t in 0..TRACKS_PER_DIR {
                        let idx = d * TRACKS_PER_DIR + t;
                        if idx.is_multiple_of(5) {
                            fs::write(sub.join(format!("track_{idx:05}.dsf")), db).unwrap();
                        } else {
                            fs::write(sub.join(format!("track_{idx:05}.wav")), wb).unwrap();
                        }
                    }
                }
            });
        }
    });
    let gen_ms = gen_start.elapsed().as_millis();

    let db_path = bench_root.join("bench_10k.db");
    let conn = open_and_migrate(&db_path).expect("open bench db");
    let folder_id = add_folder(&conn, &music_root).expect("add folder");
    let ctx = CoverContext::new(&covers_dir);

    reset_tags_read_count();
    let scan_start = Instant::now();
    let rep1 = scan_folder(&db_path, folder_id, &ctx, |_, _| {}).expect("scan 10k");
    let scan_elapsed = scan_start.elapsed();
    assert_eq!(rep1.total_files_seen, TOTAL_TRACKS);
    assert_eq!(rep1.tags_read_count, TOTAL_TRACKS);
    assert_eq!(count_tracks(&conn).unwrap(), TOTAL_TRACKS);
    assert!(scan_elapsed < Duration::from_secs(120));

    conn.execute_batch("UPDATE tracks SET cover_id = NULL, cover_scanned = 0; DELETE FROM covers;")
        .unwrap();
    let _ = fs::remove_dir_all(&covers_dir);
    let ctx_bf = CoverContext::new(&covers_dir);
    reset_analyze_count();
    reset_tags_read_count();
    let bf_start = Instant::now();
    let rep_bf = scan_folder(&db_path, folder_id, &ctx_bf, |_, _| {}).expect("backfill 10k");
    let bf_elapsed = bf_start.elapsed();
    assert_eq!((analyze_count(), rep_bf.tags_read_count), (0, TOTAL_TRACKS));

    reset_tags_read_count();
    reset_analyze_count();
    reset_cover_decode_count();
    let rescan_start = Instant::now();
    let rep2 = scan_folder(&db_path, folder_id, &ctx_bf, |_, _| {}).expect("rescan 10k");
    let rescan_elapsed = rescan_start.elapsed();
    assert_eq!((rep2.tags_read_count, tags_read_count()), (0, 0));
    assert_eq!(cover_decode_count(), 0);
    assert_eq!(rep2.skipped_unchanged_count, TOTAL_TRACKS);
    assert!(rescan_elapsed.as_millis() <= 174);

    let (t0, page) = (Instant::now(), list_tracks(&conn, 5_000, 200).unwrap());
    let page_us = t0.elapsed().as_micros();
    assert!(page.len() == 200 && page.iter().all(|t| t.cover_id.is_some()));

    let (t1, albums) = (Instant::now(), list_albums(&conn, 0, 200).unwrap());
    let albums_us = t1.elapsed().as_micros();
    assert!(!albums.is_empty() && albums.iter().all(|a| a.cover_id.is_some()));

    let (t2, artists) = (Instant::now(), list_artists(&conn, 0, 200).unwrap());
    let artists_us = t2.elapsed().as_micros();
    assert!(!artists.is_empty());

    let t3 = Instant::now();
    let hits = search_tracks(&conn, "Benchmark Quartets", 0, 200).unwrap();
    let fts_us = t3.elapsed().as_micros();
    assert_eq!(hits.len(), 200);

    let (s1, s_bf, s2) = (
        scan_elapsed.as_millis(),
        bf_elapsed.as_millis(),
        rescan_elapsed.as_millis(),
    );
    println!(
        "BENCH_10K_V2: fixture_gen_ms={gen_ms}, initial_scan_ms={s1}, backfill_scan_ms={s_bf}, rescan_unchanged_ms={s2}, page_200_offset_5000_us={page_us}, albums_query_us={albums_us}, artists_query_us={artists_us}, fts_200_us={fts_us}"
    );
    drop(conn);
    let _ = fs::remove_dir_all(&bench_root);
}

#[test]
#[ignore]
fn rss_500_tracks_with_15mib_covers_under_600mib() {
    let _g = BENCH_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let root = fixture_cache_dir().join("phase01_rss_500x15m");
    let _ = fs::remove_dir_all(&root);
    let (music, covers, db_path) = (root.join("music"), root.join("covers"), root.join("rss.db"));
    fs::create_dir_all(&music).unwrap();
    let png_15m = build_15mib_valid_png(140);
    assert!(png_15m.len() >= 15 * 1024 * 1024 && png_15m.len() <= MAX_COVER_BYTES);
    let sig = hw_safe_signal(707, 44_100, 64, 2, 16);
    let tpl = root.join("tpl_15m.wav");
    let ht = FixtureTags::sample("Heavy Cover Track", "Heavy Artist", "Heavy Album");
    let pics = [(PictureType::CoverFront, MimeType::Png, png_15m)];
    write_wav_with_covers(&tpl, &sig, &ht, &pics).unwrap();
    for i in 0..500 {
        let dst = music.join(format!("heavy_{i:03}.wav"));
        if fs::hard_link(&tpl, &dst).is_err() {
            fs::copy(&tpl, &dst).unwrap();
        }
    }
    let conn = open_and_migrate(&db_path).unwrap();
    let fid = add_folder(&conn, &music).unwrap();
    let rep = scan_folder(&db_path, fid, &CoverContext::new(&covers), |_, _| {}).unwrap();
    let peak_mib = measure_peak_rss_mib();
    println!(
        "BENCH_RSS_500X15M: total_files={}, peak_rss_mib={peak_mib}",
        rep.total_files_seen
    );
    assert!(rep.total_files_seen == 500 && peak_mib > 0 && peak_mib < 600);
    drop(conn);
    let _ = fs::remove_dir_all(&root);
}
