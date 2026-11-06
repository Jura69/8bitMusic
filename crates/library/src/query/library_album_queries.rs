// SPDX-License-Identifier: GPL-3.0-or-later

use crate::query::library_queries::{opt_int, query_rows};
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, params};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlbumSummary {
    pub album_artist: String,
    pub album: String,
    pub year: Option<u32>,
    pub track_count: usize,
    pub cover_id: Option<String>,
    pub dominant_color: Option<String>,
    pub latest_track_id: i64,
    pub has_dsd: bool,
    pub all_lossy: bool,
    pub hi_res: bool,
}

pub fn list_albums(
    conn: &Connection,
    offset: usize,
    limit: usize,
) -> Result<Vec<AlbumSummary>, LibraryError> {
    let sql = "
        SELECT
            b.album_artist,
            b.album,
            b.max_year,
            b.cnt,
            b.chosen_cover_id,
            c.dominant_color,
            b.latest_id,
            b.has_dsd,
            b.any_lossless,
            b.hi_res
        FROM (
            SELECT
                a.*,
                (
                    SELECT t2.cover_id
                    FROM tracks t2
                    WHERE t2.quarantined = 0
                      AND t2.external = 0
                      AND t2.album_artist = a.album_artist
                      AND t2.album = a.album
                      AND t2.cover_id IS NOT NULL
                    ORDER BY COALESCE(t2.disc_no, 1) ASC,
                             COALESCE(t2.track_no, 0) ASC,
                             t2.title ASC,
                             t2.id ASC
                    LIMIT 1
                ) AS chosen_cover_id
            FROM (
                SELECT
                    album_artist,
                    album,
                    MAX(year) AS max_year,
                    COUNT(*) AS cnt,
                    MAX(id) AS latest_id,
                    MAX(dsd_rate IS NOT NULL) AS has_dsd,
                    MAX(lossless) AS any_lossless,
                    MAX(lossless = 1 AND dsd_rate IS NULL
                        AND (COALESCE(effective_bits, bit_depth) >= 24 OR sample_rate > 48000)) AS hi_res
                FROM tracks
                WHERE quarantined = 0 AND external = 0
                GROUP BY album_artist, album
                ORDER BY album_artist ASC, album ASC
                LIMIT ?1 OFFSET ?2
            ) a
        ) b
        LEFT JOIN covers c ON c.id = b.chosen_cover_id
        ORDER BY b.album_artist ASC, b.album ASC;";
    query_rows(conn, sql, params![limit as i64, offset as i64], |r| {
        Ok(AlbumSummary {
            album_artist: r.get(0)?,
            album: r.get(1)?,
            year: opt_int(r, 2)?,
            track_count: r.get::<_, i64>(3)?.max(0) as usize,
            cover_id: r.get(4)?,
            dominant_color: r.get(5)?,
            latest_track_id: r.get(6)?,
            has_dsd: r.get::<_, i64>(7)? != 0,
            all_lossy: r.get::<_, i64>(8)? == 0,
            hi_res: r.get::<_, i64>(9)? != 0,
        })
    })
}
