// SPDX-License-Identifier: GPL-3.0-or-later

//! Parallel folder scanner with `(mtime, size)` cache, `scan_journal` quarantine, and batch WAL writes.

use crate::folder_scanner_db::*;
use crate::schema_migrations::{LibraryError, open_connection};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};
use walkdir::WalkDir;

pub const BATCH_SIZE: usize = 500;
pub const SUPPORTED_EXTENSIONS: &[&str] = &[
    "flac", "m4a", "alac", "wav", "aif", "aiff", "mp3", "aac", "dsf", "dff",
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
    mut on_progress: F,
) -> Result<ScanReport, LibraryError> {
    let mut conn = open_connection(db_path)?;
    let sql_f = "SELECT path FROM library_folders WHERE id = ?1;";
    let folder_str: String = conn
        .query_row(sql_f, [folder_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| LibraryError::NotFound(format!("folder_id {folder_id}")))?;
    let (journal, existing) = (load_journal_paths(&conn)?, load_existing_tracks(&conn)?);
    let mut discovered = Vec::new();
    for e in WalkDir::new(&folder_str).into_iter().filter_map(Result::ok) {
        if e.file_type().is_file()
            && is_supported_audio_file(e.path())
            && let Ok(meta) = e.metadata()
        {
            let mt = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            let (mtime, size) = (mt.map_or(0, |d| d.as_millis() as i64), meta.len() as i64);
            let p = e.path().to_path_buf();
            discovered.push((p.clone(), p.to_string_lossy().into_owned(), mtime, size));
        }
    }
    let (total, mut processed) = (discovered.len(), 0usize);
    let mut rep = ScanReport {
        total_files_seen: total,
        ..Default::default()
    };
    let mut seen = HashSet::with_capacity(total);
    let (mut to_quar, mut to_rest, mut to_parse) = (Vec::new(), Vec::new(), Vec::new());
    for (p, ps, mtime, size) in discovered {
        seen.insert(ps.clone());
        if journal.contains(&ps) {
            to_quar.push((ps, mtime, size));
        } else if let Some(ex) = existing.get(&ps) {
            if ex.quarantined {
                (rep.quarantined_count, processed) = (rep.quarantined_count + 1, processed + 1);
            } else if ex.mtime == mtime && ex.size == size {
                if ex.missing || ex.folder_id != Some(folder_id) {
                    to_rest.push(ex.id);
                } else {
                    (rep.skipped_unchanged_count, processed) =
                        (rep.skipped_unchanged_count + 1, processed + 1);
                }
            } else {
                to_parse.push((p, ps, mtime, size));
            }
        } else {
            to_parse.push((p, ps, mtime, size));
        }
    }
    if !to_quar.is_empty() || !to_rest.is_empty() {
        let tx = conn.transaction()?;
        for (ps, mtime, size) in &to_quar {
            quarantine_from_journal(&tx, folder_id, ps, *mtime, *size)?;
            (rep.quarantined_count, processed) = (rep.quarantined_count + 1, processed + 1);
        }
        for id in &to_rest {
            let u = "UPDATE tracks SET missing = 0, folder_id = ?1 WHERE id = ?2;";
            tx.execute(u, params![folder_id, id])?;
            (rep.skipped_unchanged_count, processed) =
                (rep.skipped_unchanged_count + 1, processed + 1);
        }
        rep.relinked_playlist_items += relink_all_orphaned_playlist_items(&tx)?;
        tx.commit()?;
        on_progress(processed, total);
    }
    for chunk in to_parse.chunks(BATCH_SIZE) {
        let (now, jtx) = (now_unix_secs(), conn.transaction()?);
        for (_, ps, _, _) in chunk {
            let jsql = "INSERT OR REPLACE INTO scan_journal(path, started_at) VALUES (?1, ?2);";
            jtx.execute(jsql, params![ps, now])?;
        }
        jtx.commit()?;
        let outcomes = parse_chunk_parallel(chunk);
        let tx = conn.transaction()?;
        for ((_, ps, mtime, size), outcome) in chunk.iter().zip(outcomes) {
            if let Ok(res) = outcome {
                match res {
                    Ok(tr) => {
                        let rl = upsert_analyzed_track(&tx, folder_id, ps, *mtime, *size, &tr)?;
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
    let mtx = conn.transaction()?;
    for (ps, ex) in &existing {
        if ex.folder_id == Some(folder_id) && !ex.quarantined && !seen.contains(ps) {
            mtx.execute("UPDATE tracks SET missing = 1 WHERE id = ?1;", [ex.id])?;
            rep.missing_marked_count += usize::from(!ex.missing);
        }
    }
    rep.relinked_playlist_items += relink_all_orphaned_playlist_items(&mtx)?;
    mtx.commit()?;
    Ok(rep)
}

pub fn scan_all_folders<F: FnMut(usize, usize)>(
    db_path: &Path,
    mut on_progress: F,
) -> Result<ScanReport, LibraryError> {
    let mut sum = ScanReport::default();
    for f in list_folders(&open_connection(db_path)?)? {
        let r = scan_folder(db_path, f.id, &mut on_progress)?;
        sum.total_files_seen += r.total_files_seen;
        sum.tags_read_count += r.tags_read_count;
        sum.skipped_unchanged_count += r.skipped_unchanged_count;
        sum.quarantined_count += r.quarantined_count;
        sum.missing_marked_count += r.missing_marked_count;
        sum.relinked_playlist_items += r.relinked_playlist_items;
    }
    Ok(sum)
}
