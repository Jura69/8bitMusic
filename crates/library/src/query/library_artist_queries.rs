// SPDX-License-Identifier: GPL-3.0-or-later

use crate::query::library_queries::query_rows;
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, params};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtistSummary {
    pub artist: String,
    pub album_count: usize,
    pub track_count: usize,
    pub cover_id: Option<String>,
    pub dominant_color: Option<String>,
}

pub fn list_artists(
    conn: &Connection,
    offset: usize,
    limit: usize,
) -> Result<Vec<ArtistSummary>, LibraryError> {
    let sql = "
        SELECT
            a.album_artist,
            a.album_count,
            a.cnt,
            a.chosen_cover_id,
            c.dominant_color
        FROM (
            SELECT
                g.*,
                (
                    SELECT t2.cover_id
                    FROM tracks t2
                    WHERE t2.quarantined = 0
                      AND t2.external = 0
                      AND t2.album_artist = g.album_artist
                      AND t2.cover_id IS NOT NULL
                    ORDER BY t2.album ASC,
                             COALESCE(t2.disc_no, 1) ASC,
                             COALESCE(t2.track_no, 0) ASC,
                             t2.title ASC,
                             t2.id ASC
                    LIMIT 1
                ) AS chosen_cover_id
            FROM (
                SELECT album_artist, COUNT(DISTINCT album) AS album_count, COUNT(*) AS cnt
                FROM tracks
                WHERE quarantined = 0 AND external = 0
                GROUP BY album_artist
                ORDER BY album_artist ASC
                LIMIT ?1 OFFSET ?2
            ) g
        ) a
        LEFT JOIN covers c ON c.id = a.chosen_cover_id
        ORDER BY a.album_artist ASC;";
    query_rows(conn, sql, params![limit as i64, offset as i64], |r| {
        Ok(ArtistSummary {
            artist: r.get(0)?,
            album_count: r.get::<_, i64>(1)?.max(0) as usize,
            track_count: r.get::<_, i64>(2)?.max(0) as usize,
            cover_id: r.get(3)?,
            dominant_color: r.get(4)?,
        })
    })
}
