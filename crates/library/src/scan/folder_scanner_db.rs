// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_store::{CoverContext, CoverStoreOutcome};
use crate::cover::cover_source_resolver::{FolderSidecarMemo, resolve_and_store_cover};
use crate::scan::cover_backfill::upsert_cover_record;
use crate::scan::tag_reader::{AnalyzedTrack, read_track_metadata_with_picture};
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, Transaction, params};
use std::collections::{HashMap, HashSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub(crate) type ParseItem = (PathBuf, String, i64, i64);
pub(crate) type ParseSuccess = (AnalyzedTrack, CoverStoreOutcome);
pub(crate) type ParseOutcome =
    Result<Result<ParseSuccess, LibraryError>, Box<dyn std::any::Any + Send>>;

#[derive(Debug, Clone)]
pub(crate) struct ExistingTrackRow {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub mtime: i64,
    pub size: i64,
    pub missing: bool,
    pub quarantined: bool,
    pub cover_scanned: bool,
    pub cover_id: Option<String>,
    pub external: bool,
}

pub(crate) fn now_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

pub(crate) fn parse_chunk_parallel(
    chunk: &[ParseItem],
    ctx: &CoverContext,
    memo: &FolderSidecarMemo,
) -> Vec<ParseOutcome> {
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
                    let path = &chunk[idx].0;
                    let res = catch_unwind(AssertUnwindSafe(|| {
                        let (tr, embedded) = read_track_metadata_with_picture(path)?;
                        let cov = resolve_and_store_cover(path, embedded, memo, ctx);
                        Ok((tr, cov))
                    }));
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
    let sql = "SELECT id, folder_id, path, mtime, size, missing, quarantined, \
               cover_scanned, cover_id, external FROM tracks;";
    let mut stmt = conn.prepare(sql)?;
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
                cover_scanned: r.get::<_, i64>(7)? != 0,
                cover_id: r.get(8)?,
                external: r.get::<_, i64>(9)? != 0,
            },
        ))
    })?;
    rows.collect::<Result<HashMap<_, _>, _>>()
        .map_err(Into::into)
}

pub(crate) fn upsert_analyzed_track(
    tx: &Transaction<'_>,
    folder_id: i64,
    path: &str,
    mtime: i64,
    size: i64,
    tr: &AnalyzedTrack,
    cover: &CoverStoreOutcome,
) -> Result<usize, LibraryError> {
    let cov = match cover {
        CoverStoreOutcome::Stored(record) => Some(record),
        CoverStoreOutcome::Unusable | CoverStoreOutcome::CacheUnavailable => None,
    };
    let cover_scanned = *cover != CoverStoreOutcome::CacheUnavailable;
    if let Some(c) = cov {
        upsert_cover_record(tx, c)?;
    }
    let cid = cov.map(|c| c.id.as_str());
    let t = &tr.tags;
    let (dur, sr, ch, mm, ll) = (
        tr.duration_ms as i64,
        i64::from(tr.sample_rate),
        i64::from(tr.channels),
        i64::from(tr.spec_mismatch),
        i64::from(tr.lossless),
    );
    let (bd, eb, dsd) = (
        tr.bit_depth.map(i64::from),
        tr.effective_bits.map(i64::from),
        tr.dsd_rate.map(i64::from),
    );
    let sql = "INSERT INTO tracks (
            folder_id, path, mtime, size, title, artist, album, album_artist,
            track_no, disc_no, year, genre, duration_ms, sample_rate, bit_depth,
            effective_bits, spec_mismatch, channels, codec, dsd_rate, lossless,
            cover_id, cover_scanned, external, missing, quarantined
        ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, 0, 0, 0)
        ON CONFLICT(path) DO UPDATE SET
            folder_id = excluded.folder_id, mtime = excluded.mtime, size = excluded.size,
            title = excluded.title, artist = excluded.artist, album = excluded.album,
            album_artist = excluded.album_artist, track_no = excluded.track_no,
            disc_no = excluded.disc_no, year = excluded.year, genre = excluded.genre,
            duration_ms = excluded.duration_ms, sample_rate = excluded.sample_rate,
            bit_depth = excluded.bit_depth, effective_bits = excluded.effective_bits,
            spec_mismatch = excluded.spec_mismatch, channels = excluded.channels,
            codec = excluded.codec, dsd_rate = excluded.dsd_rate, lossless = excluded.lossless,
            cover_id = excluded.cover_id, cover_scanned = excluded.cover_scanned, external = 0, missing = 0, quarantined = 0;";
    tx.execute(
        sql,
        params![
            folder_id,
            path,
            mtime,
            size,
            t.title,
            t.artist,
            t.album,
            t.album_artist,
            t.track_no,
            t.disc_no,
            t.year,
            t.genre,
            dur,
            sr,
            bd,
            eb,
            mm,
            ch,
            tr.codec,
            dsd,
            ll,
            cid,
            i64::from(cover_scanned)
        ],
    )?;
    tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [path])?;
    let relinked = tx.execute(
        "UPDATE playlist_items SET track_id = (SELECT id FROM tracks WHERE path = ?1 AND quarantined = 0)
         WHERE path = ?1 AND track_id IS NULL;",
        [path],
    )?;
    Ok(relinked)
}
