// SPDX-License-Identifier: GPL-3.0-or-later

//! Paginated catalog browse queries (albums, artists, tracks) hiding `quarantined = 1` entries.

use crate::schema_migrations::LibraryError;
use rusqlite::{Connection, OptionalExtension, Row, params};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryTrack {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub path: PathBuf,
    pub mtime: i64,
    pub size: i64,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub album_artist: String,
    pub track_no: Option<u32>,
    pub disc_no: Option<u32>,
    pub year: Option<u32>,
    pub genre: Option<String>,
    pub duration_ms: u64,
    pub sample_rate: u32,
    pub bit_depth: Option<u8>,
    pub effective_bits: Option<u8>,
    pub spec_mismatch: bool,
    pub channels: u16,
    pub codec: String,
    pub dsd_rate: Option<u32>,
    pub lossless: bool,
    pub missing: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumSummary {
    pub album_artist: String,
    pub album: String,
    pub year: Option<u32>,
    pub track_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistSummary {
    pub artist: String,
    pub album_count: usize,
    pub track_count: usize,
}

pub(crate) const TRACK_SELECT_COLS: &str = "t.id, t.folder_id, t.path, t.mtime, t.size, \
    t.title, t.artist, t.album, t.album_artist, t.track_no, t.disc_no, t.year, t.genre, \
    t.duration_ms, t.sample_rate, t.bit_depth, t.effective_bits, t.spec_mismatch, \
    t.channels, t.codec, t.dsd_rate, t.lossless, t.missing";

fn opt_int<T: TryFrom<i64>>(r: &Row<'_>, idx: usize) -> rusqlite::Result<Option<T>> {
    Ok(r.get::<_, Option<i64>>(idx)?
        .and_then(|v| T::try_from(v).ok()))
}

pub(crate) fn map_track_row(r: &Row<'_>) -> rusqlite::Result<LibraryTrack> {
    Ok(LibraryTrack {
        id: r.get(0)?,
        folder_id: r.get(1)?,
        path: PathBuf::from(r.get::<_, String>(2)?),
        mtime: r.get(3)?,
        size: r.get(4)?,
        title: r.get(5)?,
        artist: r.get(6)?,
        album: r.get(7)?,
        album_artist: r.get(8)?,
        track_no: opt_int(r, 9)?,
        disc_no: opt_int(r, 10)?,
        year: opt_int(r, 11)?,
        genre: r.get(12)?,
        duration_ms: r.get::<_, i64>(13)?.max(0) as u64,
        sample_rate: r.get::<_, i64>(14)?.max(0) as u32,
        bit_depth: opt_int(r, 15)?,
        effective_bits: opt_int(r, 16)?,
        spec_mismatch: r.get::<_, i64>(17)? != 0,
        channels: r.get::<_, i64>(18)?.max(0) as u16,
        codec: r.get(19)?,
        dsd_rate: opt_int(r, 20)?,
        lossless: r.get::<_, i64>(21)? != 0,
        missing: r.get::<_, i64>(22)? != 0,
    })
}

pub fn count_tracks(conn: &Connection) -> Result<usize, LibraryError> {
    let q = "SELECT COUNT(*) FROM tracks WHERE quarantined = 0;";
    Ok(conn.query_row(q, [], |r| r.get::<_, i64>(0))?.max(0) as usize)
}

pub fn get_track_by_id(conn: &Connection, id: i64) -> Result<Option<LibraryTrack>, LibraryError> {
    let q = format!("SELECT {TRACK_SELECT_COLS} FROM tracks t WHERE t.id=?1 AND t.quarantined=0;");
    Ok(conn.query_row(&q, [id], map_track_row).optional()?)
}

pub fn get_track_by_path(
    conn: &Connection,
    p: &Path,
) -> Result<Option<LibraryTrack>, LibraryError> {
    let q =
        format!("SELECT {TRACK_SELECT_COLS} FROM tracks t WHERE t.path=?1 AND t.quarantined=0;");
    let s = p.to_string_lossy();
    Ok(conn.query_row(&q, [s.as_ref()], map_track_row).optional()?)
}

fn query_rows<P, T, F>(conn: &Connection, sql: &str, p: P, f: F) -> Result<Vec<T>, LibraryError>
where
    P: rusqlite::Params,
    F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
{
    let mut s = conn.prepare(sql)?;
    let rows = s.query_map(p, f)?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

pub fn list_tracks(
    conn: &Connection,
    offset: usize,
    limit: usize,
) -> Result<Vec<LibraryTrack>, LibraryError> {
    let sql = format!(
        "SELECT {TRACK_SELECT_COLS} FROM tracks t WHERE t.quarantined = 0 \
         ORDER BY t.album_artist ASC, t.album ASC, COALESCE(t.disc_no, 1) ASC, \
         COALESCE(t.track_no, 0) ASC, t.title ASC, t.id ASC LIMIT ?1 OFFSET ?2;"
    );
    let p = params![limit as i64, offset as i64];
    query_rows(conn, &sql, p, map_track_row)
}

pub fn list_tracks_by_album(
    conn: &Connection,
    album_artist: &str,
    album: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<LibraryTrack>, LibraryError> {
    let sql = format!(
        "SELECT {TRACK_SELECT_COLS} FROM tracks t \
         WHERE t.quarantined = 0 AND t.album_artist = ?1 AND t.album = ?2 \
         ORDER BY COALESCE(t.disc_no, 1) ASC, COALESCE(t.track_no, 0) ASC, t.title ASC, t.id ASC \
         LIMIT ?3 OFFSET ?4;"
    );
    let p = params![album_artist, album, limit as i64, offset as i64];
    query_rows(conn, &sql, p, map_track_row)
}

pub fn list_tracks_by_artist(
    conn: &Connection,
    artist: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<LibraryTrack>, LibraryError> {
    let sql = format!(
        "SELECT {TRACK_SELECT_COLS} FROM tracks t \
         WHERE t.quarantined = 0 AND (t.artist = ?1 OR t.album_artist = ?1) \
         ORDER BY t.album ASC, COALESCE(t.disc_no, 1) ASC, COALESCE(t.track_no, 0) ASC, \
         t.title ASC, t.id ASC LIMIT ?2 OFFSET ?3;"
    );
    let p = params![artist, limit as i64, offset as i64];
    query_rows(conn, &sql, p, map_track_row)
}

pub fn list_albums(
    conn: &Connection,
    offset: usize,
    limit: usize,
) -> Result<Vec<AlbumSummary>, LibraryError> {
    let sql = "SELECT album_artist, album, MAX(year), COUNT(*) FROM tracks WHERE quarantined = 0 \
               GROUP BY album_artist, album ORDER BY album_artist ASC, album ASC LIMIT ?1 OFFSET ?2;";
    query_rows(conn, sql, params![limit as i64, offset as i64], |r| {
        Ok(AlbumSummary {
            album_artist: r.get(0)?,
            album: r.get(1)?,
            year: opt_int(r, 2)?,
            track_count: r.get::<_, i64>(3)?.max(0) as usize,
        })
    })
}

pub fn list_artists(
    conn: &Connection,
    offset: usize,
    limit: usize,
) -> Result<Vec<ArtistSummary>, LibraryError> {
    let sql = "SELECT artist, COUNT(DISTINCT album), COUNT(*) FROM tracks WHERE quarantined = 0 \
               GROUP BY artist ORDER BY artist ASC LIMIT ?1 OFFSET ?2;";
    query_rows(conn, sql, params![limit as i64, offset as i64], |r| {
        Ok(ArtistSummary {
            artist: r.get(0)?,
            album_count: r.get::<_, i64>(1)?.max(0) as usize,
            track_count: r.get::<_, i64>(2)?.max(0) as usize,
        })
    })
}
