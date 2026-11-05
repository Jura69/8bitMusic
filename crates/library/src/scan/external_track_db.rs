// SPDX-License-Identifier: GPL-3.0-or-later

//! On-demand external track import (`external = 1, folder_id = NULL`) for `Open with`, CLI `argv`,
//! and OS drag-drop of files outside library folders, including quarantined-row detection.

use crate::cover::cover_cache_store::{CoverContext, CoverRecord, ensure_cover};
use crate::cover::cover_source_resolver::{FolderSidecarMemo, resolve_cover_bytes};
use crate::scan::cover_backfill::upsert_cover_record;
use crate::scan::tag_reader::{AnalyzedTrack, read_track_metadata_with_picture};
use crate::store::schema_migrations::LibraryError;
use rusqlite::{Connection, OptionalExtension, params};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// Status of a file path in `tracks` when queried without filtering out `quarantined`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackPathStatus {
    Active {
        id: i64,
        external: bool,
        missing: bool,
    },
    Quarantined(i64),
    NotFound,
}

/// Successfully resolved or imported track ready for `player_load`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExternalImportedTrack {
    pub id: i64,
    pub path: PathBuf,
}

/// Summary of importing a batch of external audio files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ExternalImportReport {
    pub imported: Vec<ExternalImportedTrack>,
    pub skipped_quarantined: Vec<PathBuf>,
    pub failed: Vec<(PathBuf, String)>,
}

/// Queries `tracks` by `path` WITHOUT filtering `quarantined = 0` so quarantined rows can be
/// detected and skipped before `INSERT .. ON CONFLICT(path)` would touch them.
pub fn lookup_track_path_status(
    conn: &Connection,
    path: &Path,
) -> Result<TrackPathStatus, LibraryError> {
    let sql = "SELECT id, external, missing, quarantined FROM tracks WHERE path = ?1;";
    let row = conn
        .query_row(sql, [path.to_string_lossy().as_ref()], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)? != 0,
                r.get::<_, i64>(2)? != 0,
                r.get::<_, i64>(3)? != 0,
            ))
        })
        .optional()?;
    Ok(match row {
        Some((id, _, _, true)) => TrackPathStatus::Quarantined(id),
        Some((id, external, missing, false)) => TrackPathStatus::Active {
            id,
            external,
            missing,
        },
        None => TrackPathStatus::NotFound,
    })
}

/// Inserts or updates a non-quarantined track opened from outside library folders (`external = 1`,
/// `folder_id = NULL` on insert; preserves existing `folder_id` and `external = 0` if in folder).
pub fn upsert_external_track(
    conn: &mut Connection,
    path: &Path,
    mtime: i64,
    size: i64,
    tr: &AnalyzedTrack,
    cov: Option<&CoverRecord>,
) -> Result<i64, LibraryError> {
    let tx = conn.transaction()?;
    if let Some(c) = cov {
        upsert_cover_record(&tx, c)?;
    }
    let (cid, ps, t) = (cov.map(|c| c.id.as_str()), path.to_string_lossy(), &tr.tags);
    let (dur, sr, ch) = (
        tr.duration_ms as i64,
        i64::from(tr.sample_rate),
        i64::from(tr.channels),
    );
    let (mm, ll) = (i64::from(tr.spec_mismatch), i64::from(tr.lossless));
    let (bd, eb, dsd) = (
        tr.bit_depth.map(i64::from),
        tr.effective_bits.map(i64::from),
        tr.dsd_rate.map(i64::from),
    );
    let sql = "INSERT INTO tracks (
            folder_id, path, mtime, size, title, artist, album, album_artist, track_no, disc_no,
            year, genre, duration_ms, sample_rate, bit_depth, effective_bits, spec_mismatch,
            channels, codec, dsd_rate, lossless, cover_id, cover_scanned, external, missing, quarantined
        ) VALUES (NULL, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, 1, 1, 0, 0)
        ON CONFLICT(path) DO UPDATE SET
            mtime = excluded.mtime, size = excluded.size, title = excluded.title,
            artist = excluded.artist, album = excluded.album, album_artist = excluded.album_artist,
            track_no = excluded.track_no, disc_no = excluded.disc_no, year = excluded.year,
            genre = excluded.genre, duration_ms = excluded.duration_ms, sample_rate = excluded.sample_rate,
            bit_depth = excluded.bit_depth, effective_bits = excluded.effective_bits,
            spec_mismatch = excluded.spec_mismatch, channels = excluded.channels, codec = excluded.codec,
            dsd_rate = excluded.dsd_rate, lossless = excluded.lossless,
            cover_id = COALESCE(excluded.cover_id, tracks.cover_id), cover_scanned = 1,
            external = CASE WHEN tracks.folder_id IS NULL THEN 1 ELSE 0 END, missing = 0
        WHERE tracks.quarantined = 0 RETURNING id;";
    let p = params![
        ps.as_ref(),
        mtime,
        size,
        t.title,
        t.artist,
        t.album,
        t.album_artist,
        t.track_no,
        t.disc_no,
        t.year,
        t.genre,
        dur,
        sr,
        bd,
        eb,
        mm,
        ch,
        tr.codec,
        dsd,
        ll,
        cid
    ];
    let id: i64 = tx.query_row(sql, p, |r| r.get(0))?;
    let relink_sql =
        "UPDATE playlist_items SET track_id = ?1 WHERE path = ?2 AND track_id IS NULL;";
    tx.execute(relink_sql, params![id, ps.as_ref()])?;
    tx.commit()?;
    Ok(id)
}

/// Imports a batch of external files: reuses existing non-missing DB rows (both library and
/// `external = 1`), skips and reports `quarantined = 1` rows, and parses + inserts new files under
/// `catch_unwind`.
pub fn import_external_files(
    conn: &mut Connection,
    paths: &[PathBuf],
    ctx: &CoverContext,
) -> Result<ExternalImportReport, LibraryError> {
    let (mut rep, memo) = (ExternalImportReport::default(), FolderSidecarMemo::new());
    for path in paths {
        match lookup_track_path_status(conn, path)? {
            TrackPathStatus::Quarantined(_) => rep.skipped_quarantined.push(path.clone()),
            TrackPathStatus::Active {
                id, missing: false, ..
            } => {
                rep.imported.push(ExternalImportedTrack {
                    id,
                    path: path.clone(),
                });
            }
            TrackPathStatus::Active { missing: true, .. } | TrackPathStatus::NotFound => {
                let Ok(meta) = fs::metadata(path) else {
                    rep.failed
                        .push((path.clone(), "metadata read failed".into()));
                    continue;
                };
                let mt = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
                let (mtime, size) = (mt.map_or(0, |d| d.as_millis() as i64), meta.len() as i64);
                let parsed = catch_unwind(AssertUnwindSafe(|| {
                    let (tr, embedded) = read_track_metadata_with_picture(path)?;
                    let cov = resolve_cover_bytes(path, embedded, &memo)
                        .and_then(|bytes| ensure_cover(ctx, &bytes));
                    Ok::<_, LibraryError>((tr, cov))
                }));
                match parsed {
                    Ok(Ok((tr, cov))) => {
                        let id = upsert_external_track(conn, path, mtime, size, &tr, cov.as_ref())?;
                        rep.imported.push(ExternalImportedTrack {
                            id,
                            path: path.clone(),
                        });
                    }
                    Ok(Err(e)) => rep.failed.push((path.clone(), e.to_string())),
                    Err(_) => rep.failed.push((path.clone(), "parser panic".into())),
                }
            }
        }
    }
    Ok(rep)
}
