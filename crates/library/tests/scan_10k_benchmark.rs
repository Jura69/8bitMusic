// SPDX-License-Identifier: GPL-3.0-or-later

//! 10,000-track library scan, incremental rescan, 200-row paginated browse, and FTS5 benchmark.

use bitmusic_library::{
    add_folder, count_tracks, list_albums, list_artists, list_tracks, open_and_migrate,
    reset_tags_read_count, scan_folder, search_tracks, tags_read_count,
};
use bitmusic_test_fixtures::{
    fixture_cache::fixture_cache_dir,
    signal::hw_safe_signal,
    tagged_fixtures::{FixtureTags, write_tagged_dsf, write_tagged_wav},
};
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const TOTAL_TRACKS: usize = 10_000;
const ALBUM_DIRS: usize = 50;
const TRACKS_PER_DIR: usize = TOTAL_TRACKS / ALBUM_DIRS;

#[test]
#[ignore]
fn benchmark_scan_10k_tracks_and_page_200_queries() {
    let bench_root = fixture_cache_dir().join("phase08_bench_10k");
    let _ = fs::remove_dir_all(&bench_root);
    let music_root = bench_root.join("music");
    let tpl_dir = bench_root.join("templates");
    fs::create_dir_all(&music_root).expect("create music_root");
    fs::create_dir_all(&tpl_dir).expect("create tpl_dir");

    let wav_tpl = tpl_dir.join("tpl.wav");
    let sig = hw_safe_signal(9001, 44_100, 64, 2, 16);
    write_tagged_wav(
        &wav_tpl,
        44_100,
        2,
        16,
        &sig,
        &FixtureTags::sample("Benchmark Quartets Op.1", "Ensemble 8bit", "Complete Works"),
    )
    .expect("write template wav");
    let wav_bytes = fs::read(&wav_tpl).expect("read template wav");

    let dsf_tpl = tpl_dir.join("tpl.dsf");
    let dsd_bytes = vec![0x69u8; 2 * 64];
    write_tagged_dsf(
        &dsf_tpl,
        2_822_400,
        2,
        true,
        &dsd_bytes,
        &FixtureTags::sample("DSD Nocturne Benchmark", "Ensemble 8bit", "DSD Sessions"),
    )
    .expect("write template dsf");
    let dsf_file_bytes = fs::read(&dsf_tpl).expect("read template dsf");

    let gen_start = Instant::now();
    for d in 0..ALBUM_DIRS {
        fs::create_dir_all(music_root.join(format!("album_{d:02}"))).expect("create album dir");
    }
    let next_dir = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..8 {
            let (m_root, wb, db) = (&music_root, &wav_bytes, &dsf_file_bytes);
            let nd = &next_dir;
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

    reset_tags_read_count();
    let scan_start = Instant::now();
    let rep1 = scan_folder(&db_path, folder_id, |_, _| {}).expect("scan 10k");
    let scan_elapsed = scan_start.elapsed();

    assert_eq!(rep1.total_files_seen, TOTAL_TRACKS);
    assert_eq!(rep1.tags_read_count, TOTAL_TRACKS);
    assert_eq!(tags_read_count(), TOTAL_TRACKS);
    assert_eq!(count_tracks(&conn).unwrap(), TOTAL_TRACKS);
    assert!(
        scan_elapsed < Duration::from_secs(120),
        "10k scan took {:?} (>= 120s target)",
        scan_elapsed
    );

    reset_tags_read_count();
    let rescan_start = Instant::now();
    let rep2 = scan_folder(&db_path, folder_id, |_, _| {}).expect("rescan 10k");
    let rescan_elapsed = rescan_start.elapsed();
    assert_eq!(rep2.tags_read_count, 0);
    assert_eq!(tags_read_count(), 0);
    assert_eq!(rep2.skipped_unchanged_count, TOTAL_TRACKS);

    let page_start = Instant::now();
    let page = list_tracks(&conn, 5_000, 200).expect("list_tracks 200 page");
    let page_elapsed = page_start.elapsed();
    assert_eq!(page.len(), 200);

    let albums_start = Instant::now();
    let albums = list_albums(&conn, 0, 200).expect("list_albums");
    let albums_elapsed = albums_start.elapsed();
    assert!(!albums.is_empty());

    let artists_start = Instant::now();
    let artists = list_artists(&conn, 0, 200).expect("list_artists");
    let artists_elapsed = artists_start.elapsed();
    assert!(!artists.is_empty());

    let fts_start = Instant::now();
    let hits = search_tracks(&conn, "Benchmark Quartets", 0, 200).expect("search_tracks FTS5");
    let fts_elapsed = fts_start.elapsed();
    assert_eq!(hits.len(), 200);

    println!(
        "BENCH_10K: fixture_gen_ms={gen_ms}, initial_scan_ms={}, rescan_unchanged_ms={}, \
         page_200_offset_5000_us={}, albums_query_us={}, artists_query_us={}, fts_200_us={}",
        scan_elapsed.as_millis(),
        rescan_elapsed.as_millis(),
        page_elapsed.as_micros(),
        albums_elapsed.as_micros(),
        artists_elapsed.as_micros(),
        fts_elapsed.as_micros()
    );

    drop(conn);
    let _ = fs::remove_dir_all(&bench_root);
}
