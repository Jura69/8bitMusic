// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_store::{CoverContext, has_all_cover_files};
use crate::scan::folder_scanner::{ScanReport, is_supported_audio_file};
use crate::scan::folder_scanner_db::{ExistingTrackRow, ParseItem};
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, Transaction, params};
use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;
use walkdir::WalkDir;

pub(crate) type BackfillItem = (i64, PathBuf, String);

pub(crate) struct ClassifiedScan {
    pub seen: HashSet<String>,
    pub to_quar: Vec<(String, i64, i64)>,
    pub to_rest: Vec<i64>,
    pub to_parse: Vec<ParseItem>,
    pub to_backfill: Vec<BackfillItem>,
    pub to_cover_fail: Vec<(i64, String)>,
}

pub(crate) fn file_mtime_and_size(meta: &Metadata) -> (i64, i64) {
    let mt = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
    (mt.map_or(0, |d| d.as_millis() as i64), meta.len() as i64)
}

pub(crate) fn discover_audio_files(folder_str: &str) -> Vec<ParseItem> {
    let mut discovered = Vec::new();
    for e in WalkDir::new(folder_str).into_iter().filter_map(Result::ok) {
        if e.file_type().is_file()
            && is_supported_audio_file(e.path())
            && let Ok(meta) = e.metadata()
        {
            let (mtime, size) = file_mtime_and_size(&meta);
            let p = e.path().to_path_buf();
            discovered.push((p.clone(), p.to_string_lossy().into_owned(), mtime, size));
        }
    }
    discovered
}

pub(crate) fn classify_discovered(
    discovered: Vec<ParseItem>,
    folder_id: i64,
    journal: &HashSet<String>,
    existing: &HashMap<String, ExistingTrackRow>,
    ctx: &CoverContext,
    rep: &mut ScanReport,
    processed: &mut usize,
) -> ClassifiedScan {
    let mut seen = HashSet::with_capacity(discovered.len());
    let mut to_quar = Vec::new();
    let mut to_rest = Vec::new();
    let mut to_parse = Vec::new();
    let mut to_backfill = Vec::new();
    let mut to_cover_fail = Vec::new();
    let mut cover_files_ok: HashMap<String, bool> = HashMap::new();
    for (p, ps, mtime, size) in discovered {
        seen.insert(ps.clone());
        let in_journal = journal.contains(&ps);
        let unchanged_present = existing
            .get(&ps)
            .is_some_and(|ex| !ex.quarantined && ex.mtime == mtime && ex.size == size);
        if in_journal && !unchanged_present {
            to_quar.push((ps, mtime, size));
        } else if let Some(ex) = existing.get(&ps) {
            if ex.quarantined {
                rep.quarantined_count += 1;
                *processed += 1;
            } else if ex.mtime == mtime && ex.size == size {
                let needs_restore = ex.missing || ex.folder_id != Some(folder_id) || ex.external;
                if needs_restore {
                    to_rest.push(ex.id);
                }
                if in_journal {
                    to_cover_fail.push((ex.id, ps));
                    if !needs_restore {
                        rep.skipped_unchanged_count += 1;
                        *processed += 1;
                    }
                    continue;
                }
                let files_missing = ex.cover_id.as_ref().is_some_and(|cid| {
                    !*cover_files_ok
                        .entry(cid.clone())
                        .or_insert_with(|| has_all_cover_files(&ctx.covers_dir, cid))
                });
                if !ex.cover_scanned || files_missing {
                    to_backfill.push((ex.id, p, ps));
                } else if !needs_restore {
                    rep.skipped_unchanged_count += 1;
                    *processed += 1;
                }
            } else {
                to_parse.push((p, ps, mtime, size));
            }
        } else {
            to_parse.push((p, ps, mtime, size));
        }
    }
    ClassifiedScan {
        seen,
        to_quar,
        to_rest,
        to_parse,
        to_backfill,
        to_cover_fail,
    }
}

fn quarantine_from_journal(
    tx: &Transaction<'_>,
    folder_id: i64,
    path: &str,
    mtime: i64,
    size: i64,
) -> Result<(), LibraryError> {
    tx.execute(
        "INSERT INTO tracks (folder_id, path, mtime, size, title, artist, album, album_artist,
            duration_ms, sample_rate, channels, codec, lossless, missing, quarantined)
        VALUES (?1, ?2, ?3, ?4, ?2, '', '', '', 0, 0, 0, 'QUARANTINED', 0, 0, 1)
        ON CONFLICT(path) DO UPDATE SET
            folder_id = excluded.folder_id, mtime = excluded.mtime, size = excluded.size, quarantined = 1;",
        params![folder_id, path, mtime, size],
    )?;
    tx.execute("DELETE FROM scan_journal WHERE path = ?1;", [path])?;
    Ok(())
}

fn relink_all_orphaned_playlist_items(tx: &Transaction<'_>) -> Result<usize, LibraryError> {
    let n = tx.execute(
        "UPDATE playlist_items SET track_id = (
             SELECT t.id FROM tracks t WHERE t.path = playlist_items.path AND t.quarantined = 0 AND t.missing = 0
         ) WHERE track_id IS NULL AND EXISTS (
             SELECT 1 FROM tracks t WHERE t.path = playlist_items.path AND t.quarantined = 0 AND t.missing = 0
         );",
        [],
    )?;
    Ok(n)
}

pub(crate) fn apply_quarantine_and_restore(
    conn: &mut Connection,
    folder_id: i64,
    to_quar: &[(String, i64, i64)],
    to_rest: &[i64],
    backfill_ids: &HashSet<i64>,
    rep: &mut ScanReport,
    processed: &mut usize,
) -> Result<bool, LibraryError> {
    if to_quar.is_empty() && to_rest.is_empty() {
        return Ok(false);
    }
    let tx = conn.transaction()?;
    for (ps, mtime, size) in to_quar {
        quarantine_from_journal(&tx, folder_id, ps, *mtime, *size)?;
        rep.quarantined_count += 1;
        *processed += 1;
    }
    for id in to_rest {
        let u = "UPDATE tracks SET missing = 0, external = 0, folder_id = ?1 WHERE id = ?2;";
        tx.execute(u, params![folder_id, id])?;
        if !backfill_ids.contains(id) {
            rep.skipped_unchanged_count += 1;
            *processed += 1;
        }
    }
    rep.relinked_playlist_items += relink_all_orphaned_playlist_items(&tx)?;
    tx.commit()?;
    Ok(true)
}

pub(crate) fn mark_missing_and_relink(
    conn: &mut Connection,
    folder_id: i64,
    existing: &HashMap<String, ExistingTrackRow>,
    seen: &HashSet<String>,
    rep: &mut ScanReport,
) -> Result<(), LibraryError> {
    let mtx = conn.transaction()?;
    for (ps, ex) in existing {
        if ex.folder_id == Some(folder_id) && !ex.quarantined && !seen.contains(ps) {
            mtx.execute("UPDATE tracks SET missing = 1 WHERE id = ?1;", [ex.id])?;
            rep.missing_marked_count += usize::from(!ex.missing);
        }
    }
    rep.relinked_playlist_items += relink_all_orphaned_playlist_items(&mtx)?;
    mtx.commit()?;
    Ok(())
}
