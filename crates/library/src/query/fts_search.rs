// SPDX-License-Identifier: GPL-3.0-or-later

//! FTS5 query sanitizer and full-text track search (`tracks_fts MATCH ?1`).

use crate::query::library_queries::{LibraryTrack, TRACK_SELECT_COLS, map_track_row};
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, params};

/// Sanitizes an arbitrary user search string into a safe SQLite FTS5 prefix-phrase query.
///
/// Splits by whitespace, strips control characters, doubles internal `"` characters (`"` -> `""`),
/// and wraps each token as `"<token>"*` (e.g. `foo "bar" NEAR(a)` -> `"foo"* """bar"""* "NEAR(a)"*`).
/// Returns `None` if no non-empty tokens remain.
#[must_use]
pub fn sanitize_fts5_query(raw: &str) -> Option<String> {
    let cleaned: String = raw.chars().filter(|c| !c.is_control()).collect();
    let mut parts = Vec::new();
    for word in cleaned.split_whitespace() {
        if word.is_empty() {
            continue;
        }
        let escaped = word.replace('"', "\"\"");
        parts.push(format!("\"{escaped}\"*"));
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join(" "))
    }
}

/// Searches non-quarantined, non-external tracks via FTS5 `MATCH` with bound parameters and pagination.
pub fn search_tracks(
    conn: &Connection,
    raw_query: &str,
    offset: usize,
    limit: usize,
) -> Result<Vec<LibraryTrack>, LibraryError> {
    let Some(fts_query) = sanitize_fts5_query(raw_query) else {
        return Ok(Vec::new());
    };
    let sql = format!(
        "SELECT {TRACK_SELECT_COLS}
         FROM tracks_fts f
         JOIN tracks t ON t.id = f.rowid
         LEFT JOIN covers c ON c.id = t.cover_id
         WHERE tracks_fts MATCH ?1 AND t.quarantined = 0 AND t.external = 0
         ORDER BY f.rank ASC, t.id ASC
         LIMIT ?2 OFFSET ?3;"
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(
        params![fts_query, limit as i64, offset as i64],
        map_track_row,
    )?;
    rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_fts5_query_escapes_quotes_and_operators() {
        assert_eq!(sanitize_fts5_query("   \t\r\n "), None);
        assert_eq!(
            sanitize_fts5_query("foo \"bar\" NEAR(a)"),
            Some("\"foo\"* \"\"\"bar\"\"\"* \"NEAR(a)\"*".to_string())
        );
        assert_eq!(
            sanitize_fts5_query("OR - * \""),
            Some("\"OR\"* \"-\"* \"*\"* \"\"\"\"*".to_string())
        );
    }
}
