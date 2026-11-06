// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_store::{CoverContext, CoverRecord, CoverStoreOutcome};
use crate::cover::cover_source_resolver::{FolderSidecarMemo, resolve_and_store_cover};
use crate::scan::folder_scanner::ScanReport;
use crate::scan::folder_scanner_db::now_unix_secs;
use crate::scan::scan_classification::BackfillItem;
use crate::scan::tag_reader::read_embedded_picture;
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, Transaction, params};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

type BackfillOutcome = Result<CoverStoreOutcome, Box<dyn std::any::Any + Send>>;

pub(crate) const COVER_JOURNAL_CHUNK: usize = 16;

pub(crate) fn mark_cover_attempt_failed(
    tx: &Transaction<'_>,
    track_id: i64,
    path: &str,
) -> Result<(), LibraryError> {
    tx.execute(
        "UPDATE tracks SET cover_id = NULL, cover_scanned = 1 WHERE id = ?1;",
        [track_id],
    )?;
    tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [path])?;
    Ok(())
}

pub(crate) fn mark_interrupted_cover_attempts(
    conn: &mut Connection,
    items: &[(i64, String)],
) -> Result<(), LibraryError> {
    if items.is_empty() {
        return Ok(());
    }
    let tx = conn.transaction()?;
    for (track_id, path) in items {
        mark_cover_attempt_failed(&tx, *track_id, path)?;
    }
    Ok(tx.commit()?)
}

pub(crate) fn upsert_cover_record(
    tx: &Transaction<'_>,
    cov: &CoverRecord,
) -> Result<(), LibraryError> {
    let sql = "INSERT OR IGNORE INTO covers (id, dominant_color, source_width, source_height, created_at) \
               VALUES (?1, ?2, ?3, ?4, ?5);";
    let (w, h, now) = (
        i64::from(cov.source_width),
        i64::from(cov.source_height),
        now_unix_secs(),
    );
    tx.execute(sql, params![cov.id, cov.dominant_color, w, h, now])?;
    Ok(())
}

fn backfill_chunk_parallel(
    chunk: &[BackfillItem],
    ctx: &CoverContext,
    memo: &FolderSidecarMemo,
) -> Vec<BackfillOutcome> {
    let workers = std::thread::available_parallelism()
        .map_or(2, |n| n.get().min(4))
        .min(chunk.len().max(1));
    let next_idx = AtomicUsize::new(0);
    let results: Mutex<Vec<(usize, BackfillOutcome)>> = Mutex::new(Vec::with_capacity(chunk.len()));
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| {
                loop {
                    let idx = next_idx.fetch_add(1, Ordering::Relaxed);
                    if idx >= chunk.len() {
                        break;
                    }
                    let path = &chunk[idx].1;
                    let res = catch_unwind(AssertUnwindSafe(|| {
                        let embedded = read_embedded_picture(path);
                        resolve_and_store_cover(path, embedded, memo, ctx)
                    }));
                    results.lock().expect("backfill lock").push((idx, res));
                }
            });
        }
    });
    let mut vec = results.into_inner().expect("backfill inner");
    vec.sort_by_key(|(idx, _)| *idx);
    vec.into_iter().map(|(_, r)| r).collect()
}

pub(crate) fn run_cover_backfill_batches<F: FnMut(usize, usize)>(
    conn: &mut Connection,
    items: &[BackfillItem],
    ctx: &CoverContext,
    memo: &FolderSidecarMemo,
    rep: &mut ScanReport,
    processed: &mut usize,
    on_progress: &mut F,
) -> Result<(), LibraryError> {
    let total = rep.total_files_seen;
    for chunk in items.chunks(COVER_JOURNAL_CHUNK) {
        let now = now_unix_secs();
        let jtx = conn.transaction()?;
        for (_, _, ps) in chunk {
            let jsql = "INSERT OR REPLACE INTO scan_journal(path, started_at) VALUES (?1, ?2);";
            jtx.execute(jsql, params![ps, now])?;
        }
        jtx.commit()?;

        let outcomes = backfill_chunk_parallel(chunk, ctx, memo);
        let tx = conn.transaction()?;
        for ((track_id, _, ps), outcome) in chunk.iter().zip(outcomes) {
            match outcome {
                Ok(CoverStoreOutcome::CacheUnavailable) => {
                    tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [ps])?;
                }
                Ok(stored_or_unusable) => {
                    let cov_opt = stored_or_unusable.into_record();
                    if let Some(ref cov) = cov_opt {
                        upsert_cover_record(&tx, cov)?;
                    }
                    let cid = cov_opt.as_ref().map(|c| c.id.as_str());
                    tx.execute(
                        "UPDATE tracks SET cover_id = ?1, cover_scanned = 1 WHERE id = ?2;",
                        params![cid, track_id],
                    )?;
                    tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [ps])?;
                    rep.tags_read_count += 1;
                }
                Err(_) => mark_cover_attempt_failed(&tx, *track_id, ps)?,
            }
            *processed += 1;
        }
        tx.commit()?;
        on_progress(*processed, total);
    }
    Ok(())
}
