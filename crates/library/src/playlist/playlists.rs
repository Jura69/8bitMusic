// SPDX-License-Identifier: GPL-3.0-or-later

//! Playlist CRUD, multi-track append, item removal, and contiguous `0..n-1` reordering.

use crate::scan::folder_scanner_db::now_unix_secs;
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, OptionalExtension, Transaction, params};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Playlist {
    pub id: i64,
    pub name: String,
    pub created_at: i64,
    pub updated_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistItemEntry {
    pub item_id: i64,
    pub playlist_id: i64,
    pub position: usize,
    pub track_id: Option<i64>,
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_ms: u64,
    pub missing: bool,
}

pub fn create_playlist(conn: &Connection, name: &str) -> Result<i64, LibraryError> {
    let now = now_unix_secs();
    let sql =
        "INSERT INTO playlists(name, created_at, updated_at) VALUES (?1, ?2, ?2) RETURNING id;";
    Ok(conn.query_row(sql, params![name, now], |r| r.get(0))?)
}

pub fn rename_playlist(
    conn: &Connection,
    playlist_id: i64,
    new_name: &str,
) -> Result<(), LibraryError> {
    let n = conn.execute(
        "UPDATE playlists SET name = ?1, updated_at = ?2 WHERE id = ?3;",
        params![new_name, now_unix_secs(), playlist_id],
    )?;
    if n == 0 {
        return Err(LibraryError::NotFound(format!("playlist_id {playlist_id}")));
    }
    Ok(())
}

pub fn delete_playlist(conn: &Connection, playlist_id: i64) -> Result<(), LibraryError> {
    conn.execute("DELETE FROM playlists WHERE id = ?1;", [playlist_id])?;
    Ok(())
}

pub fn list_playlists(conn: &Connection) -> Result<Vec<Playlist>, LibraryError> {
    let sql = "SELECT id, name, created_at, updated_at FROM playlists ORDER BY id ASC;";
    let mut stmt = conn.prepare(sql)?;
    let rows = stmt.query_map([], |r| {
        Ok(Playlist {
            id: r.get(0)?,
            name: r.get(1)?,
            created_at: r.get(2)?,
            updated_at: r.get(3)?,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub fn add_tracks_to_playlist(
    conn: &mut Connection,
    playlist_id: i64,
    track_ids: &[i64],
) -> Result<Vec<i64>, LibraryError> {
    let tx = conn.transaction()?;
    let max_sql =
        "SELECT COALESCE(MAX(position) + 1, 0) FROM playlist_items WHERE playlist_id = ?1;";
    let base_pos: i64 = tx.query_row(max_sql, [playlist_id], |r| r.get(0))?;
    let mut item_ids = Vec::with_capacity(track_ids.len());
    for (next_pos, &tid) in (base_pos..).zip(track_ids) {
        let path: String = tx
            .query_row("SELECT path FROM tracks WHERE id = ?1;", [tid], |r| {
                r.get(0)
            })
            .optional()?
            .ok_or_else(|| LibraryError::NotFound(format!("track_id {tid}")))?;
        let ins = "INSERT INTO playlist_items(playlist_id, position, track_id, path) \
                   VALUES (?1, ?2, ?3, ?4) RETURNING item_id;";
        let item_id: i64 =
            tx.query_row(ins, params![playlist_id, next_pos, tid, path], |r| r.get(0))?;
        item_ids.push(item_id);
    }
    let up = "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;";
    tx.execute(up, params![now_unix_secs(), playlist_id])?;
    tx.commit()?;
    Ok(item_ids)
}

fn renumber_positions(
    tx: &Transaction<'_>,
    playlist_id: i64,
    ordered_ids: &[i64],
) -> Result<(), LibraryError> {
    for (pos, &id) in ordered_ids.iter().enumerate() {
        let sql = "UPDATE playlist_items SET position = ?1 WHERE item_id = ?2;";
        tx.execute(sql, params![pos as i64, id])?;
    }
    let up = "UPDATE playlists SET updated_at = ?1 WHERE id = ?2;";
    tx.execute(up, params![now_unix_secs(), playlist_id])?;
    Ok(())
}

pub fn remove_playlist_item(conn: &mut Connection, item_id: i64) -> Result<(), LibraryError> {
    let tx = conn.transaction()?;
    let q = "SELECT playlist_id FROM playlist_items WHERE item_id = ?1;";
    let pid: i64 = tx
        .query_row(q, [item_id], |r| r.get(0))
        .optional()?
        .ok_or_else(|| LibraryError::NotFound(format!("item_id {item_id}")))?;
    tx.execute("DELETE FROM playlist_items WHERE item_id = ?1;", [item_id])?;
    let ord = "SELECT item_id FROM playlist_items WHERE playlist_id = ?1 ORDER BY position ASC, item_id ASC;";
    let rem: Vec<i64> = tx
        .prepare(ord)?
        .query_map([pid], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    renumber_positions(&tx, pid, &rem)?;
    Ok(tx.commit()?)
}

pub fn move_playlist_item(
    conn: &mut Connection,
    playlist_id: i64,
    item_id: i64,
    new_position: usize,
) -> Result<(), LibraryError> {
    let tx = conn.transaction()?;
    let ord = "SELECT item_id FROM playlist_items WHERE playlist_id = ?1 ORDER BY position ASC, item_id ASC;";
    let mut ids: Vec<i64> = tx
        .prepare(ord)?
        .query_map([playlist_id], |r| r.get(0))?
        .collect::<Result<Vec<_>, _>>()?;
    let cur_idx = ids
        .iter()
        .position(|&id| id == item_id)
        .ok_or_else(|| LibraryError::NotFound(format!("item_id {item_id}")))?;
    ids.remove(cur_idx);
    ids.insert(new_position.min(ids.len()), item_id);
    renumber_positions(&tx, playlist_id, &ids)?;
    Ok(tx.commit()?)
}

pub fn list_playlist_items(
    conn: &Connection,
    playlist_id: i64,
) -> Result<Vec<PlaylistItemEntry>, LibraryError> {
    let mut stmt = conn.prepare(
        "SELECT pi.item_id, pi.playlist_id, pi.position, pi.track_id, pi.path,
                t.title, t.artist, t.album, t.duration_ms, t.missing
         FROM playlist_items pi LEFT JOIN tracks t ON t.id = pi.track_id
         WHERE pi.playlist_id = ?1 ORDER BY pi.position ASC, pi.item_id ASC;",
    )?;
    let rows = stmt.query_map([playlist_id], |r| {
        let path_str: String = r.get(4)?;
        let track_id: Option<i64> = r.get(3)?;
        let title = r.get::<_, Option<String>>(5)?.unwrap_or_else(|| {
            let p = Path::new(&path_str);
            p.file_stem()
                .or_else(|| p.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| path_str.clone())
        });
        let track_missing = r.get::<_, Option<i64>>(9)?.unwrap_or(1) != 0;
        Ok(PlaylistItemEntry {
            item_id: r.get(0)?,
            playlist_id: r.get(1)?,
            position: r.get::<_, i64>(2)?.max(0) as usize,
            track_id,
            path: PathBuf::from(path_str),
            title,
            artist: r.get::<_, Option<String>>(6)?.unwrap_or_default(),
            album: r.get::<_, Option<String>>(7)?.unwrap_or_default(),
            duration_ms: r.get::<_, Option<i64>>(8)?.unwrap_or(0).max(0) as u64,
            missing: track_id.is_none() || track_missing,
        })
    })?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}
