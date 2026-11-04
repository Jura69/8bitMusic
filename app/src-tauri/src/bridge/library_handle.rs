// SPDX-License-Identifier: GPL-3.0-or-later

//! Thread-safe `LibraryHandle` managing the SQLite catalog connection and scanner database path.

use crate::wire::dto::{QuarantinedTrackDto, TrackDto, TrackFilterDto, TracksPageDto};
use crate::wire::spec_formatting::{format_source_label, format_spec_mismatch};
use bitmusic_engine_core::{SourceFormat, SpecField, TrackRef, analyze_source};
use bitmusic_library::{
    LibraryError, LibraryTrack, count_tracks, get_track_by_id, list_tracks, list_tracks_by_album,
    list_tracks_by_artist, open_and_migrate,
};
use rusqlite::{Connection, params};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

#[must_use]
pub fn inspect_track_spec_warnings(track: &LibraryTrack) -> (Vec<String>, Option<u8>) {
    let Ok(ms) = analyze_source(&track.path) else {
        return (Vec::new(), None);
    };
    let db = ms
        .mismatches
        .iter()
        .find(|m| m.field == SpecField::BitsPerSample)
        .map(|m| m.declared as u8);
    let warnings = ms.mismatches.iter().map(format_spec_mismatch).collect();
    (warnings, db)
}

#[must_use]
pub fn resolve_source_label(
    sf: Option<&SourceFormat>,
    td: Option<&TrackDto>,
    declared_bits: Option<u8>,
) -> Option<String> {
    match (sf, td) {
        (Some(s), Some(t)) => Some(format_source_label(
            &t.codec,
            s,
            declared_bits.or(t.bit_depth),
            t.effective_bits,
        )),
        (Some(s), None) => Some(format_source_label("PCM", s, declared_bits, None)),
        (None, Some(t)) => Some(t.format_label.clone()),
        (None, None) => None,
    }
}

#[derive(Clone)]
pub struct LibraryHandle {
    db_path: PathBuf,
    conn: Arc<Mutex<Connection>>,
}

#[must_use]
pub fn format_library_open_error(err: &LibraryError) -> String {
    match err {
        LibraryError::DatabaseFromNewerVersion {
            db_version,
            supported_version,
        } => format!(
            "Thư viện được tạo bởi bản mới hơn; xem hướng dẫn khôi phục (phiên bản DB: {db_version}, phiên bản hỗ trợ: {supported_version})."
        ),
        LibraryError::Sqlite(msg) => {
            format!("Không thể mở hoặc nâng cấp cơ sở dữ liệu thư viện (SQLite: {msg}).")
        }
        LibraryError::Io(msg) => {
            format!("Lỗi đọc/ghi tệp cơ sở dữ liệu thư viện ({msg}).")
        }
        other => format!("Không thể khởi tạo thư viện nhạc: {other}"),
    }
}

impl LibraryHandle {
    pub fn open(db_path: impl Into<PathBuf>) -> Result<Self, String> {
        let db_path = db_path.into();
        let conn = open_and_migrate(&db_path).map_err(|e| format_library_open_error(&e))?;
        Ok(Self {
            db_path,
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    #[must_use]
    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn with_conn<T, F>(&self, f: F) -> Result<T, String>
    where
        F: FnOnce(&mut Connection) -> Result<T, LibraryError>,
    {
        let mut guard = self
            .conn
            .lock()
            .map_err(|_| "library lock poisoned".to_string())?;
        f(&mut guard).map_err(|e| e.to_string())
    }

    pub fn track_by_id(&self, id: i64) -> Result<Option<LibraryTrack>, String> {
        self.with_conn(|c| get_track_by_id(c, id))
    }

    pub fn resolve_track_refs(&self, track_ids: &[i64]) -> Result<Vec<TrackRef>, String> {
        self.with_conn(|c| {
            let mut out = Vec::with_capacity(track_ids.len());
            for &id in track_ids {
                if id < 0 {
                    return Err(LibraryError::NotFound(format!("invalid track_id {id}")));
                }
                let tr = get_track_by_id(c, id)?
                    .ok_or_else(|| LibraryError::NotFound(format!("track_id {id}")))?;
                out.push(TrackRef::new(id as u64, tr.path));
            }
            Ok(out)
        })
    }

    pub fn query_tracks_page(
        &self,
        filter: Option<TrackFilterDto>,
        offset: usize,
        limit: usize,
    ) -> Result<TracksPageDto, String> {
        let flt = filter.unwrap_or_default();
        let clamped_limit = limit.clamp(1, 1000);
        self.with_conn(|c| {
            let (total, rows) = if let (Some(aa), Some(al)) =
                (flt.album_artist.as_deref(), flt.album.as_deref())
            {
                let cnt: i64 = c.query_row(
                    "SELECT COUNT(*) FROM tracks WHERE quarantined = 0 AND external = 0 AND album_artist = ?1 AND album = ?2;",
                    params![aa, al],
                    |r| r.get(0),
                )?;
                let r = list_tracks_by_album(c, aa, al, offset, clamped_limit)?;
                (cnt.max(0) as usize, r)
            } else if let Some(ar) = flt.artist.as_deref() {
                let cnt: i64 = c.query_row(
                    "SELECT COUNT(*) FROM tracks WHERE quarantined = 0 AND external = 0 AND (artist = ?1 OR album_artist = ?1);",
                    params![ar],
                    |r| r.get(0),
                )?;
                let r = list_tracks_by_artist(c, ar, offset, clamped_limit)?;
                (cnt.max(0) as usize, r)
            } else {
                let cnt = count_tracks(c)?;
                let r = list_tracks(c, offset, clamped_limit)?;
                (cnt, r)
            };
            Ok(TracksPageDto {
                total,
                offset,
                limit: clamped_limit,
                items: rows.into_iter().map(TrackDto::from).collect(),
            })
        })
    }

    pub fn list_quarantined(&self) -> Result<Vec<QuarantinedTrackDto>, String> {
        self.with_conn(|c| {
            let mut stmt = c.prepare(
                "SELECT id, path, folder_id, size FROM tracks WHERE quarantined = 1 ORDER BY id ASC;",
            )?;
            let rows = stmt.query_map([], |r| {
                let raw_path: String = r.get(1)?;
                let file_name = Path::new(&raw_path)
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or(raw_path);
                Ok(QuarantinedTrackDto {
                    id: r.get(0)?,
                    file_name,
                    folder_id: r.get(2)?,
                    size: r.get(3)?,
                })
            })?;
            rows.collect::<Result<Vec<_>, _>>().map_err(Into::into)
        })
    }
}
