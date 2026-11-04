// SPDX-License-Identifier: GPL-3.0-or-later

//! SQLite connection setup, WAL pragmas, `VACUUM INTO` backup, and `PRAGMA user_version` migrations.

use crate::store::schema_v2_covers_queue::SCHEMA_V2;
use rusqlite::Connection;
use std::fmt;
use std::path::{Path, PathBuf};

/// Typed errors returned by `bitmusic-library`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LibraryError {
    DatabaseFromNewerVersion {
        db_version: i32,
        supported_version: i32,
    },
    InvalidM3u8Extension(String),
    NotFound(String),
    Sqlite(String),
    Io(String),
    Engine(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DatabaseFromNewerVersion {
                db_version,
                supported_version,
            } => write!(
                f,
                "database user_version {db_version} > supported {supported_version}"
            ),
            Self::InvalidM3u8Extension(p) => write!(f, "invalid M3U8 file extension: {p}"),
            Self::NotFound(msg) => write!(f, "not found: {msg}"),
            Self::Sqlite(msg) => write!(f, "sqlite error: {msg}"),
            Self::Io(msg) => write!(f, "io error: {msg}"),
            Self::Engine(msg) => write!(f, "engine error: {msg}"),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<rusqlite::Error> for LibraryError {
    fn from(e: rusqlite::Error) -> Self {
        Self::Sqlite(e.to_string())
    }
}

impl From<std::io::Error> for LibraryError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

const SCHEMA_V1: &str = "
CREATE TABLE library_folders (id INTEGER PRIMARY KEY, path TEXT NOT NULL UNIQUE);
CREATE TABLE tracks (
    id INTEGER PRIMARY KEY,
    folder_id INTEGER REFERENCES library_folders(id) ON DELETE SET NULL,
    path TEXT NOT NULL UNIQUE,
    mtime INTEGER NOT NULL,
    size INTEGER NOT NULL,
    title TEXT NOT NULL,
    artist TEXT NOT NULL,
    album TEXT NOT NULL,
    album_artist TEXT NOT NULL,
    track_no INTEGER,
    disc_no INTEGER,
    year INTEGER,
    genre TEXT,
    duration_ms INTEGER NOT NULL,
    sample_rate INTEGER NOT NULL,
    bit_depth INTEGER,
    effective_bits INTEGER,
    spec_mismatch INTEGER NOT NULL DEFAULT 0,
    channels INTEGER NOT NULL,
    codec TEXT NOT NULL,
    dsd_rate INTEGER,
    lossless INTEGER NOT NULL,
    missing INTEGER NOT NULL DEFAULT 0,
    quarantined INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX idx_tracks_folder ON tracks(folder_id);
CREATE INDEX idx_tracks_album ON tracks(quarantined, album_artist, album, disc_no, track_no, title);
CREATE INDEX idx_tracks_artist ON tracks(quarantined, artist, album, disc_no, track_no);
CREATE VIRTUAL TABLE tracks_fts USING fts5(
    title, artist, album, album_artist, genre, content='tracks', content_rowid='id'
);
CREATE TRIGGER tracks_ai AFTER INSERT ON tracks BEGIN
    INSERT INTO tracks_fts(rowid, title, artist, album, album_artist, genre)
    VALUES (new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
END;
CREATE TRIGGER tracks_ad AFTER DELETE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, album_artist, genre)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist, old.genre);
END;
CREATE TRIGGER tracks_au AFTER UPDATE ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, album_artist, genre)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist, old.genre);
    INSERT INTO tracks_fts(rowid, title, artist, album, album_artist, genre)
    VALUES (new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
END;
CREATE TABLE playlists (
    id INTEGER PRIMARY KEY, name TEXT NOT NULL, created_at INTEGER NOT NULL, updated_at INTEGER NOT NULL
);
CREATE TABLE playlist_items (
    item_id INTEGER PRIMARY KEY,
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    position INTEGER NOT NULL,
    track_id INTEGER REFERENCES tracks(id) ON DELETE SET NULL,
    path TEXT NOT NULL
);
CREATE INDEX idx_playlist_items_pos ON playlist_items(playlist_id, position);
CREATE TABLE scan_journal (path TEXT PRIMARY KEY, started_at INTEGER NOT NULL);
";

pub const MIGRATIONS: &[&str] = &[SCHEMA_V1, SCHEMA_V2];
pub const LATEST_VERSION: i32 = MIGRATIONS.len() as i32;

#[must_use]
pub fn backup_db_path(db_path: &Path, old_version: i32) -> PathBuf {
    PathBuf::from(format!("{}.bak-v{old_version}", db_path.display()))
}

pub fn configure_connection(conn: &Connection) -> Result<(), LibraryError> {
    conn.execute_batch(
        "PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;",
    )?;
    Ok(())
}

pub fn open_connection(db_path: &Path) -> Result<Connection, LibraryError> {
    let conn = Connection::open(db_path)?;
    configure_connection(&conn)?;
    Ok(conn)
}

pub fn open_and_migrate(db_path: &Path) -> Result<Connection, LibraryError> {
    if let Some(parent) = db_path.parent()
        && !parent.as_os_str().is_empty()
    {
        std::fs::create_dir_all(parent)?;
    }
    let mut conn = Connection::open(db_path)?;
    conn.execute_batch("PRAGMA busy_timeout=5000; PRAGMA foreign_keys=ON;")?;
    migrate_with_list(&mut conn, db_path, MIGRATIONS)?;
    Ok(conn)
}

pub fn migrate_with_list(
    conn: &mut Connection,
    db_path: &Path,
    migrations: &[&str],
) -> Result<(), LibraryError> {
    let db_version: i32 = conn.query_row("PRAGMA user_version;", [], |r| r.get(0))?;
    let supported_version = migrations.len() as i32;
    if db_version > supported_version {
        return Err(LibraryError::DatabaseFromNewerVersion {
            db_version,
            supported_version,
        });
    }
    configure_connection(conn)?;
    if db_version > 0 && db_version < supported_version {
        let bak = backup_db_path(db_path, db_version);
        if bak.exists() {
            std::fs::remove_file(&bak)?;
        }
        conn.execute("VACUUM INTO ?1;", [bak.to_string_lossy().as_ref()])?;
    }
    for (idx, sql) in migrations.iter().enumerate().skip(db_version as usize) {
        let tx = conn.transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", (idx + 1) as i32)?;
        tx.commit()?;
    }
    Ok(())
}
