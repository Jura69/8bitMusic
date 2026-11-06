// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_store::{CoverContext, has_all_cover_files};
use crate::cover::cover_source_resolver::FolderSidecarMemo;
use crate::scan::cover_backfill::{mark_interrupted_cover_attempts, run_cover_backfill_batches};
use crate::scan::folder_scanner::ScanReport;
use crate::scan::scan_classification::{BackfillItem, file_mtime_and_size};
use crate::store::schema_migrations::{LibraryError, open_connection};
use rusqlite::Connection;
use std::collections::HashMap;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartupBackfillReport {
    pub processed: usize,
    pub updated_with_cover: usize,
    pub skipped_absent: usize,
    pub remaining: usize,
}

#[derive(Debug, Default)]
pub struct PendingCoverBackfill {
    present: Vec<BackfillItem>,
    skipped_absent: usize,
}

impl PendingCoverBackfill {
    #[must_use]
    pub fn len(&self) -> usize {
        self.present.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.present.is_empty()
    }

    #[must_use]
    pub fn skipped_absent(&self) -> usize {
        self.skipped_absent
    }
}

type CandidateRow = (i64, String, bool, Option<String>);

fn load_candidate_rows(conn: &Connection) -> Result<Vec<CandidateRow>, LibraryError> {
    let sql = "SELECT id, path, cover_scanned, cover_id FROM tracks \
               WHERE missing = 0 AND quarantined = 0 \
               AND path NOT IN (SELECT path FROM scan_journal) ORDER BY id;";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)? != 0,
            r.get::<_, Option<String>>(3)?,
        ))
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

fn resolve_interrupted_cover_attempts(conn: &mut Connection) -> Result<(), LibraryError> {
    let sql = "SELECT t.id, t.path, t.mtime, t.size FROM tracks t                JOIN scan_journal j ON j.path = t.path                WHERE t.missing = 0 AND t.quarantined = 0;";
    let rows: Vec<(i64, String, i64, i64)> = {
        let mut stmt = conn.prepare(sql)?;
        let mapped = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
        mapped.collect::<Result<Vec<_>, _>>()?
    };
    let unchanged: Vec<(i64, String)> = rows
        .into_iter()
        .filter(|(_, path, mtime, size)| {
            fs::metadata(path)
                .ok()
                .is_some_and(|meta| file_mtime_and_size(&meta) == (*mtime, *size))
        })
        .map(|(id, path, _, _)| (id, path))
        .collect();
    mark_interrupted_cover_attempts(conn, &unchanged)
}

fn select_pending_candidates(
    conn: &Connection,
    ctx: &CoverContext,
) -> Result<PendingCoverBackfill, LibraryError> {
    let mut cover_files_ok: HashMap<String, bool> = HashMap::new();
    let mut present = Vec::new();
    let mut skipped_absent = 0usize;
    for (id, path, cover_scanned, cover_id) in load_candidate_rows(conn)? {
        let cache_incomplete = cover_id.as_ref().is_some_and(|cid| {
            !*cover_files_ok
                .entry(cid.clone())
                .or_insert_with(|| has_all_cover_files(&ctx.covers_dir, cid))
        });
        if cover_scanned && !cache_incomplete {
            continue;
        }
        let file = PathBuf::from(&path);
        if file.is_file() {
            present.push((id, file, path));
        } else {
            skipped_absent += 1;
        }
    }
    Ok(PendingCoverBackfill {
        present,
        skipped_absent,
    })
}

fn count_tracks_with_cover(
    conn: &Connection,
    items: &[BackfillItem],
) -> Result<usize, LibraryError> {
    let mut stmt = conn.prepare("SELECT cover_id IS NOT NULL FROM tracks WHERE id = ?1;")?;
    let mut count = 0usize;
    for (id, _, _) in items {
        let has_cover: bool = stmt.query_row([id], |r| r.get(0))?;
        count += usize::from(has_cover);
    }
    Ok(count)
}

pub fn select_pending_cover_backfill(
    db_path: &Path,
    ctx: &CoverContext,
) -> Result<PendingCoverBackfill, LibraryError> {
    let mut conn = open_connection(db_path)?;
    resolve_interrupted_cover_attempts(&mut conn)?;
    select_pending_candidates(&conn, ctx)
}

pub fn backfill_pending_slice<F: FnMut(usize, usize)>(
    db_path: &Path,
    ctx: &CoverContext,
    pending: &PendingCoverBackfill,
    range: Range<usize>,
    mut on_progress: F,
) -> Result<StartupBackfillReport, LibraryError> {
    let total = pending.len();
    let (start, end) = (
        range.start.min(total),
        range.end.min(total).max(range.start.min(total)),
    );
    let batch = &pending.present[start..end];
    let mut conn = open_connection(db_path)?;
    let mut processed = start;
    if !batch.is_empty() {
        let mut rep = ScanReport {
            total_files_seen: total,
            ..Default::default()
        };
        run_cover_backfill_batches(
            &mut conn,
            batch,
            ctx,
            &FolderSidecarMemo::new(),
            &mut rep,
            &mut processed,
            &mut on_progress,
        )?;
    }
    Ok(StartupBackfillReport {
        processed: processed - start,
        updated_with_cover: count_tracks_with_cover(&conn, batch)?,
        skipped_absent: pending.skipped_absent,
        remaining: total - end,
    })
}

pub fn backfill_pending_covers<F: FnMut(usize, usize)>(
    db_path: &Path,
    ctx: &CoverContext,
    max_items: usize,
    on_progress: F,
) -> Result<StartupBackfillReport, LibraryError> {
    let pending = select_pending_cover_backfill(db_path, ctx)?;
    backfill_pending_slice(db_path, ctx, &pending, 0..max_items, on_progress)
}
