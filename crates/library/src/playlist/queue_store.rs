// SPDX-License-Identifier: GPL-3.0-or-later

//! Transactional persistence and startup restoration for the playback queue (`queue_items` +
//! `playback_state` from schema V2).

use crate::cover::cover_cache_store::CoverContext;
use crate::query::library_queries::get_track_by_id;
use crate::scan::external_track_db::import_external_files;
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, OptionalExtension, params};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// A single entry in the persisted playback queue (`queue_items`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedQueueItem {
    pub track_id: Option<i64>,
    pub path: PathBuf,
}

/// Raw persisted queue and transport state read from `queue_items` and `playback_state`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedQueueState {
    pub items: Vec<PersistedQueueItem>,
    pub current_index: Option<usize>,
    pub position_ms: u64,
    pub updated_at: i64,
}

/// A validated queue entry with a guaranteed non-quarantined `track_id` and existing file on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RestoredQueueTrack {
    pub track_id: i64,
    pub path: PathBuf,
}

/// Result of restoring the persisted queue on startup (`Stopped` at `position_ms`, skipping
/// missing or quarantined files).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QueueRestoreOutcome {
    pub tracks: Vec<RestoredQueueTrack>,
    pub start_index: usize,
    pub position_ms: u64,
    pub skipped_missing: Vec<PathBuf>,
}

fn unix_now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Atomically writes `queue_items` and `playback_state` (`id = 1`) in a single SQLite transaction.
pub fn save_queue_and_state(
    conn: &mut Connection,
    items: &[PersistedQueueItem],
    current_index: Option<usize>,
    position_ms: u64,
) -> Result<(), LibraryError> {
    let now = unix_now();
    let tx = conn.transaction()?;
    tx.execute("DELETE FROM queue_items;", [])?;
    {
        let sql = "INSERT INTO queue_items (position, track_id, path) VALUES (?1, ?2, ?3);";
        let mut stmt = tx.prepare(sql)?;
        for (pos, item) in items.iter().enumerate() {
            let ps = item.path.to_string_lossy();
            stmt.execute(params![pos as i64, item.track_id, ps.as_ref()])?;
        }
    }
    let idx_i64 = current_index.map(|i| i as i64);
    let state_sql = "INSERT INTO playback_state (id, current_index, position_ms, updated_at)
        VALUES (1, ?1, ?2, ?3)
        ON CONFLICT(id) DO UPDATE SET
            current_index = excluded.current_index,
            position_ms = excluded.position_ms,
            updated_at = excluded.updated_at;";
    tx.execute(state_sql, params![idx_i64, position_ms as i64, now])?;
    tx.commit()?;
    Ok(())
}

/// Updates `playback_state` (`id = 1`) without rewriting `queue_items`.
pub fn update_playback_progress(
    conn: &Connection,
    current_index: Option<usize>,
    position_ms: u64,
) -> Result<(), LibraryError> {
    let now = unix_now();
    let idx_i64 = current_index.map(|i| i as i64);
    let sql = "INSERT INTO playback_state (id, current_index, position_ms, updated_at)
        VALUES (1, ?1, ?2, ?3)
        ON CONFLICT(id) DO UPDATE SET
            current_index = excluded.current_index,
            position_ms = excluded.position_ms,
            updated_at = excluded.updated_at;";
    conn.execute(sql, params![idx_i64, position_ms as i64, now])?;
    Ok(())
}

/// Reads the persisted queue and playback state from SQLite (`None` if `queue_items` is empty).
pub fn load_persisted_queue(
    conn: &Connection,
) -> Result<Option<PersistedQueueState>, LibraryError> {
    let mut stmt = conn.prepare("SELECT track_id, path FROM queue_items ORDER BY position ASC;")?;
    let items: Vec<PersistedQueueItem> = stmt
        .query_map([], |r| {
            Ok(PersistedQueueItem {
                track_id: r.get(0)?,
                path: PathBuf::from(r.get::<_, String>(1)?),
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;
    if items.is_empty() {
        return Ok(None);
    }
    let state_sql =
        "SELECT current_index, position_ms, updated_at FROM playback_state WHERE id = 1;";
    let row = conn
        .query_row(state_sql, [], |r| {
            let idx: Option<i64> = r.get(0)?;
            let pos: i64 = r.get(1)?;
            let upd: i64 = r.get(2)?;
            Ok((
                idx.and_then(|i| usize::try_from(i).ok()),
                pos.max(0) as u64,
                upd,
            ))
        })
        .optional()?;
    let (current_index, position_ms, updated_at) = row.unwrap_or((Some(0), 0, 0));
    Ok(Some(PersistedQueueState {
        items,
        current_index,
        position_ms,
        updated_at,
    }))
}

/// Validates persisted queue entries against disk and `tracks`, skipping and reporting missing or
/// quarantined files while adjusting `start_index` and `position_ms`.
pub fn restore_valid_queue(
    conn: &mut Connection,
    ctx: &CoverContext,
) -> Result<QueueRestoreOutcome, LibraryError> {
    let Some(saved) = load_persisted_queue(conn)? else {
        return Ok(QueueRestoreOutcome::default());
    };
    let target_orig = saved.current_index.unwrap_or(0);
    let mut out = QueueRestoreOutcome::default();
    let mut mapped_current: Option<usize> = None;
    let mut fallback_index: Option<usize> = None;

    for (orig_idx, item) in saved.items.into_iter().enumerate() {
        if !item.path.is_file() {
            out.skipped_missing.push(item.path);
            continue;
        }
        let resolved_id = match item.track_id {
            Some(id) if get_track_by_id(conn, id)?.is_some() => Some(id),
            _ => {
                let rep = import_external_files(conn, std::slice::from_ref(&item.path), ctx)?;
                rep.imported.first().map(|t| t.id)
            }
        };
        let Some(track_id) = resolved_id else {
            out.skipped_missing.push(item.path);
            continue;
        };
        let new_idx = out.tracks.len();
        if orig_idx == target_orig {
            mapped_current = Some(new_idx);
        } else if orig_idx > target_orig && fallback_index.is_none() {
            fallback_index = Some(new_idx);
        }
        out.tracks.push(RestoredQueueTrack {
            track_id,
            path: item.path,
        });
    }
    if out.tracks.is_empty() {
        return Ok(out);
    }
    if let Some(idx) = mapped_current {
        out.start_index = idx;
        out.position_ms = saved.position_ms;
    } else {
        out.start_index = fallback_index.unwrap_or(out.tracks.len() - 1);
        out.position_ms = 0;
    }
    Ok(out)
}
