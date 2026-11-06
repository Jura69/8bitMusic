// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_store::{CoverContext, has_all_cover_files};
use crate::cover::cover_source_resolver::FolderSidecarMemo;
use crate::scan::cover_backfill::run_cover_backfill_batches;
use crate::scan::folder_scanner::ScanReport;
use crate::scan::scan_classification::BackfillItem;
use crate::store::schema_migrations::{LibraryError, open_connection};
use rusqlite::Connection;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartupBackfillReport {
    pub processed: usize,
    pub updated_with_cover: usize,
    pub skipped_absent: usize,
    pub remaining: usize,
}

struct PendingCoverCandidates {
    present: Vec<BackfillItem>,
    skipped_absent: usize,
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

fn select_pending_candidates(
    conn: &Connection,
    ctx: &CoverContext,
) -> Result<PendingCoverCandidates, LibraryError> {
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
    Ok(PendingCoverCandidates {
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

pub fn backfill_pending_covers<F: FnMut(usize, usize)>(
    db_path: &Path,
    ctx: &CoverContext,
    max_items: usize,
    mut on_progress: F,
) -> Result<StartupBackfillReport, LibraryError> {
    let mut conn = open_connection(db_path)?;
    let candidates = select_pending_candidates(&conn, ctx)?;
    let pending_total = candidates.present.len();
    let batch = &candidates.present[..pending_total.min(max_items)];
    let mut processed = 0usize;
    if !batch.is_empty() {
        let mut rep = ScanReport {
            total_files_seen: pending_total,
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
        processed,
        updated_with_cover: count_tracks_with_cover(&conn, batch)?,
        skipped_absent: candidates.skipped_absent,
        remaining: pending_total - batch.len(),
    })
}
