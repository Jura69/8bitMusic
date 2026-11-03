// SPDX-License-Identifier: GPL-3.0-or-later

//! Database batch persistence and worker pool helpers for `folder_scanner`.

use crate::schema_migrations::LibraryError;
use crate::tag_reader::{AnalyzedTrack, read_track_metadata};
use rusqlite::{Connection, Transaction, params};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) type ParseItem = (PathBuf, String, i64, i64);
pub(crate) type ParseOutcome =
    Result<Result<AnalyzedTrack, LibraryError>, Box<dyn std::any::Any + Send>>;

#[derive(Debug, Clone)]
pub(crate) struct ExistingTrackRow {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub mtime: i64,
    pub size: i64,
    pub missing: bool,
    pub quarantined: bool,
}

pub(crate) fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub(crate) fn parse_chunk_parallel(chunk: &[ParseItem]) -> Vec<ParseOutcome> {
    let workers = std::thread::available_parallelism()
        .map_or(2, |n| n.get().min(4))
        .min(chunk.len().max(1));
    let next_idx = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, ParseOutcome)>> = Mutex::new(Vec::with_capacity(chunk.len()));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= chunk.len() {
                        break;
                    }
                    let res = catch_unwind(AssertUnwindSafe(|| read_track_metadata(&chunk[idx].0)));
                    results.lock().expect("results lock").push((idx, res));
                }
            });
        }
    });
    let mut vec = results.into_inner().expect("results inner");
    vec.sort_by_key(|(idx, _)| *idx);
    vec.into_iter().map(|(_, r)| r).collect()
}

pub(crate) fn load_journal_paths(conn: &Connection) -> Result<HashSet<String>, LibraryError> {
    let mut stmt = conn.prepare("SELECT path FROM scan_journal;")?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    rows.collect::<Result<HashSet<_>, _>>().map_err(Into::into)
}

pub(crate) fn load_existing_tracks(
    conn: &Connection,
) -> Result<HashMap<String, ExistingTrackRow>, LibraryError> {
    let mut stmt =
        conn.prepare("SELECT id, folder_id, path, mtime, size, missing, quarantined FROM tracks;")?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, String>(2)?,
            ExistingTrackRow {
                id: r.get(0)?,
                folder_id: r.get(1)?,
                mtime: r.get(3)?,
                size: r.get(4)?,
                missing: r.get::<_, i64>(5)? != 0,
                quarantined: r.get::<_, i64>(6)? != 0,
            },
        ))
    })?;
    rows.collect::<Result<HashMap<_, _>, _>>()
        .map_err(Into::into)
}

pub(crate) fn quarantine_from_journal(
    tx: &Transaction<'_>,
    folder_id: i64,
    path: &str,
    mtime: i64,
    size: i64,
) -> Result<(), LibraryError> {
    tx.execute(
        "INSERT INTO tracks (
            folder_id, path, mtime, size, title, artist, album, album_artist,
            duration_ms, sample_rate, channels, codec, lossless, missing, quarantined
        ) VALUES (?1, ?2, ?3, ?4, ?2, '', '', '', 0, 0, 0, 'QUARANTINED', 0, 0, 1)
        ON CONFLICT(path) DO UPDATE SET
            folder_id = excluded.folder_id, mtime = excluded.mtime,
            size = excluded.size, quarantined = 1;",
        params![folder_id, path, mtime, size],
    )?;
    tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [path])?;
    Ok(())
}

pub(crate) fn upsert_analyzed_track(
    tx: &Transaction<'_>,
    folder_id: i64,
    path: &str,
    mtime: i64,
    size: i64,
    tr: &AnalyzedTrack,
) -> Result<usize, LibraryError> {
    tx.execute(
        "INSERT INTO tracks (
            folder_id, path, mtime, size, title, artist, album, album_artist,
            track_no, disc_no, year, genre, duration_ms, sample_rate, bit_depth,
            effective_bits, spec_mismatch, channels, codec, dsd_rate, lossless, missing, quarantined
        ) VALUES (
            ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15,
            ?16, ?17, ?18, ?19, ?20, ?21, 0, 0
        )
        ON CONFLICT(path) DO UPDATE SET
            folder_id = excluded.folder_id, mtime = excluded.mtime, size = excluded.size,
            title = excluded.title, artist = excluded.artist, album = excluded.album,
            album_artist = excluded.album_artist, track_no = excluded.track_no,
            disc_no = excluded.disc_no, year = excluded.year, genre = excluded.genre,
            duration_ms = excluded.duration_ms, sample_rate = excluded.sample_rate,
            bit_depth = excluded.bit_depth, effective_bits = excluded.effective_bits,
            spec_mismatch = excluded.spec_mismatch, channels = excluded.channels,
            codec = excluded.codec, dsd_rate = excluded.dsd_rate, lossless = excluded.lossless,
            missing = 0, quarantined = 0;",
        params![
            folder_id,
            path,
            mtime,
            size,
            tr.tags.title,
            tr.tags.artist,
            tr.tags.album,
            tr.tags.album_artist,
            tr.tags.track_no,
            tr.tags.disc_no,
            tr.tags.year,
            tr.tags.genre,
            tr.duration_ms as i64,
            i64::from(tr.sample_rate),
            tr.bit_depth.map(i64::from),
            tr.effective_bits.map(i64::from),
            i64::from(tr.spec_mismatch),
            i64::from(tr.channels),
            tr.codec,
            tr.dsd_rate.map(i64::from),
            i64::from(tr.lossless),
        ],
    )?;
    tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [path])?;
    let relinked = tx.execute(
        "UPDATE playlist_items
         SET track_id = (SELECT id FROM tracks WHERE path = ?1 AND quarantined = 0)
         WHERE path = ?1 AND track_id IS NULL;",
        [path],
    )?;
    Ok(relinked)
}

pub(crate) fn relink_all_orphaned_playlist_items(
    tx: &Transaction<'_>,
) -> Result<usize, LibraryError> {
    let n = tx.execute(
        "UPDATE playlist_items
         SET track_id = (
             SELECT t.id FROM tracks t
             WHERE t.path = playlist_items.path AND t.quarantined = 0 AND t.missing = 0
         )
         WHERE track_id IS NULL
           AND EXISTS (
               SELECT 1 FROM tracks t
               WHERE t.path = playlist_items.path AND t.quarantined = 0 AND t.missing = 0
           );",
        [],
    )?;
    Ok(n)
}
