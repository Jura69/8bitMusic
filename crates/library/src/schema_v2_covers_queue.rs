// SPDX-License-Identifier: GPL-3.0-or-later

//! SQLite V2 schema migration (`user_version` 1 -> 2): `covers` table, `tracks` cover/external columns,
//! narrowed `tracks_au` FTS5 trigger, and `queue_items` / `playback_state` persistence tables.

pub const SCHEMA_V2: &str = "
CREATE TABLE covers (
    id TEXT PRIMARY KEY,
    dominant_color TEXT NOT NULL,
    source_width INTEGER NOT NULL,
    source_height INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
ALTER TABLE tracks ADD COLUMN cover_id TEXT REFERENCES covers(id) ON DELETE SET NULL;
ALTER TABLE tracks ADD COLUMN cover_scanned INTEGER NOT NULL DEFAULT 0;
ALTER TABLE tracks ADD COLUMN external INTEGER NOT NULL DEFAULT 0;
CREATE INDEX idx_tracks_cover ON tracks(cover_id);
DROP TRIGGER tracks_au;
CREATE TRIGGER tracks_au AFTER UPDATE OF title, artist, album, album_artist, genre ON tracks BEGIN
    INSERT INTO tracks_fts(tracks_fts, rowid, title, artist, album, album_artist, genre)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.album_artist, old.genre);
    INSERT INTO tracks_fts(rowid, title, artist, album, album_artist, genre)
    VALUES (new.id, new.title, new.artist, new.album, new.album_artist, new.genre);
END;
CREATE TABLE queue_items (
    position INTEGER PRIMARY KEY,
    track_id INTEGER REFERENCES tracks(id) ON DELETE SET NULL,
    path TEXT NOT NULL
);
CREATE TABLE playback_state (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    current_index INTEGER,
    position_ms INTEGER NOT NULL DEFAULT 0,
    updated_at INTEGER NOT NULL
);
";
