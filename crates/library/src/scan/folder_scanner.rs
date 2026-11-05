// SPDX-License-Identifier: GPL-3.0-or-later

//! Parallel folder scanner with `(mtime, size)` cache, `scan_journal` quarantine,
//! cover art extraction + backfill, and batch WAL writes.

use crate::cover::cover_cache_store::CoverContext;
use crate::cover::cover_source_resolver::FolderSidecarMemo;
use crate::scan::cover_backfill::run_cover_backfill_batches;
use crate::scan::folder_scanner_db::*;
use crate::scan::scan_classification::{
    apply_quarantine_and_restore, classify_discovered, discover_audio_files,
    mark_missing_and_relink,
};
use crate::store::schema_migrations::{LibraryError, open_connection};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

pub const BATCH_SIZE: usize = 500;
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "flac", "m4a", "alac", "wav", "aif", "aiff", "mp3", "aac", "ogg", "oga", "caf", "dsf", "dff",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryFolder {
    pub id: i64,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanReport {
    pub total_files_seen: usize,
    pub tags_read_count: usize,
    pub skipped_unchanged_count: usize,
    pub quarantined_count: usize,
    pub missing_marked_count: usize,
    pub relinked_playlist_items: usize,
}

#[must_use]
pub fn is_supported_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|ext| {
            SUPPORTED_EXTENSIONS
                .iter()
                .any(|s| ext.eq_ignore_ascii_case(s))
        })
}

pub fn add_folder(conn: &Connection, folder_path: &Path) -> Result<i64, LibraryError> {
    let s = folder_path.to_string_lossy();
    let sql = "INSERT INTO library_folders(path) VALUES (?1) \
               ON CONFLICT(path) DO UPDATE SET path = excluded.path RETURNING id;";
    Ok(conn.query_row(sql, [s.as_ref()], |r| r.get(0))?)
}

pub fn list_folders(conn: &Connection) -> Result<Vec<LibraryFolder>, LibraryError> {
    let mut s = conn.prepare("SELECT id, path FROM library_folders ORDER BY id ASC;")?;
    s.query_map([], |r| {
        Ok(LibraryFolder {
            id: r.get(0)?,
            path: PathBuf::from(r.get::<_, String>(1)?),
        })
    })?
    .collect::<Result<Vec<_>, _>>()
    .map_err(Into::into)
}

pub fn remove_folder(conn: &mut Connection, folder_id: i64) -> Result<(), LibraryError> {
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM tracks WHERE folder_id = ?1;", [folder_id])?;
    tx.execute("DELETE FROM library_folders WHERE id = ?1;", [folder_id])?;
    Ok(tx.commit()?)
}

pub fn scan_folder<F: FnMut(usize, usize)>(
    db_path: &Path,
    folder_id: i64,
    ctx: &CoverContext,
    mut on_progress: F,
) -> Result<ScanReport, LibraryError> {
    let mut conn = open_connection(db_path)?;
    let sql_f = "SELECT path FROM library_folders WHERE id = ?1;";
    let folder_str: String = conn
        .query_row(sql_f, [folder_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| LibraryError::NotFound(format!("folder_id {folder_id}")))?;
    let (journal, existing) = (load_journal_paths(&conn)?, load_existing_tracks(&conn)?);
    let discovered = discover_audio_files(&folder_str);
    let (total, mut processed) = (discovered.len(), 0usize);
    let mut rep = ScanReport {
        total_files_seen: total,
        ..Default::default()
    };
    let cls = classify_discovered(
        discovered,
        folder_id,
        &journal,
        &existing,
        ctx,
        &mut rep,
        &mut processed,
    );
    let backfill_ids: HashSet<i64> = cls.to_backfill.iter().map(|(id, _, _)| *id).collect();
    if apply_quarantine_and_restore(
        &mut conn,
        folder_id,
        &cls.to_quar,
        &cls.to_rest,
        &backfill_ids,
        &mut rep,
        &mut processed,
    )? {
        on_progress(processed, total);
    }

    let memo = FolderSidecarMemo::new();
    for chunk in cls.to_parse.chunks(BATCH_SIZE) {
        let (now, jtx) = (now_unix_secs(), conn.transaction()?);
        for (_, ps, _, _) in chunk {
            let jsql = "INSERT OR REPLACE INTO scan_journal(path, started_at) VALUES (?1, ?2);";
            jtx.execute(jsql, params![ps, now])?;
        }
        jtx.commit()?;
        let outcomes = parse_chunk_parallel(chunk, ctx, &memo);
        let tx = conn.transaction()?;
        for ((_, ps, mtime, size), outcome) in chunk.iter().zip(outcomes) {
            if let Ok(res) = outcome {
                match res {
                    Ok((tr, cov)) => {
                        let rl = upsert_analyzed_track(
                            &tx,
                            folder_id,
                            ps,
                            *mtime,
                            *size,
                            &tr,
                            cov.as_ref(),
                        )?;
                        (rep.relinked_playlist_items, rep.tags_read_count) =
                            (rep.relinked_playlist_items + rl, rep.tags_read_count + 1);
                    }
                    Err(_) => {
                        tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [ps])?;
                    }
                }
            }
            processed += 1;
        }
        tx.commit()?;
        on_progress(processed, total);
    }

    run_cover_backfill_batches(
        &mut conn,
        &cls.to_backfill,
        ctx,
        &memo,
        &mut rep,
        &mut processed,
        &mut on_progress,
    )?;

    mark_missing_and_relink(&mut conn, folder_id, &existing, &cls.seen, &mut rep)?;
    Ok(rep)
}

pub fn scan_all_folders<F: FnMut(usize, usize)>(
    db_path: &Path,
    ctx: &CoverContext,
    mut on_progress: F,
) -> Result<ScanReport, LibraryError> {
    let mut sum = ScanReport::default();
    for f in list_folders(&open_connection(db_path)?)? {
        let r = scan_folder(db_path, f.id, ctx, &mut on_progress)?;
        sum.total_files_seen += r.total_files_seen;
        sum.tags_read_count += r.tags_read_count;
        sum.skipped_unchanged_count += r.skipped_unchanged_count;
        sum.quarantined_count += r.quarantined_count;
        sum.missing_marked_count += r.missing_marked_count;
        sum.relinked_playlist_items += r.relinked_playlist_items;
    }
    Ok(sum)
}
