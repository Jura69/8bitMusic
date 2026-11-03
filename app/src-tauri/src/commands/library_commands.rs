// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri commands and testable Rust core functions for music library browsing, FTS5 search,
//! folder management, and native folder-picker scanning.

use crate::dto::{
    AlbumDto, ArtistDto, FolderDto, QuarantinedTrackDto, ScanProgressPayload, ScanReportDto,
    TrackDto, TrackFilterDto, TracksPageDto,
};
use crate::library_handle::LibraryHandle;
use bitmusic_library::{
    add_folder, list_albums, list_artists, list_folders, remove_folder, scan_all_folders,
    scan_folder, search_tracks,
};
use std::path::Path;
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

type LibState<'a> = State<'a, LibraryHandle>;

pub fn core_library_folders(lib: &LibraryHandle) -> Result<Vec<FolderDto>, String> {
    let folders = lib.with_conn(|c| list_folders(c))?;
    Ok(folders
        .into_iter()
        .map(|f| FolderDto {
            id: f.id,
            display_path: f.path.to_string_lossy().into_owned(),
        })
        .collect())
}

pub fn core_library_add_folder<F: FnMut(usize, usize)>(
    lib: &LibraryHandle,
    folder_path: &Path,
    on_progress: F,
) -> Result<ScanReportDto, String> {
    let folder_id = lib.with_conn(|c| add_folder(c, folder_path))?;
    scan_folder(lib.db_path(), folder_id, on_progress)
        .map(ScanReportDto::from)
        .map_err(|e| e.to_string())
}

pub fn core_library_remove_folder(lib: &LibraryHandle, folder_id: i64) -> Result<(), String> {
    lib.with_conn(|c| remove_folder(c, folder_id))
}

pub fn core_library_rescan<F: FnMut(usize, usize)>(
    lib: &LibraryHandle,
    on_progress: F,
) -> Result<ScanReportDto, String> {
    scan_all_folders(lib.db_path(), on_progress)
        .map(ScanReportDto::from)
        .map_err(|e| e.to_string())
}

pub fn core_library_albums(
    lib: &LibraryHandle,
    off: usize,
    lim: usize,
) -> Result<Vec<AlbumDto>, String> {
    let rows = lib.with_conn(|c| list_albums(c, off, lim.clamp(1, 2000)))?;
    Ok(rows.into_iter().map(AlbumDto::from).collect())
}

pub fn core_library_artists(
    lib: &LibraryHandle,
    off: usize,
    lim: usize,
) -> Result<Vec<ArtistDto>, String> {
    let rows = lib.with_conn(|c| list_artists(c, off, lim.clamp(1, 2000)))?;
    Ok(rows.into_iter().map(ArtistDto::from).collect())
}

pub fn core_library_tracks(
    lib: &LibraryHandle,
    filter: Option<TrackFilterDto>,
    offset: usize,
    limit: usize,
) -> Result<TracksPageDto, String> {
    lib.query_tracks_page(filter, offset, limit)
}

pub fn core_library_search(
    lib: &LibraryHandle,
    q: &str,
    off: usize,
    lim: usize,
) -> Result<Vec<TrackDto>, String> {
    let rows = lib.with_conn(|c| search_tracks(c, q, off, lim.clamp(1, 500)))?;
    Ok(rows.into_iter().map(TrackDto::from).collect())
}

pub fn core_library_quarantined_tracks(
    lib: &LibraryHandle,
) -> Result<Vec<QuarantinedTrackDto>, String> {
    lib.list_quarantined()
}

pub(crate) async fn run_blocking<T, F>(f: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(f)
        .await
        .map_err(|e| e.to_string())?
}

fn emit_scan(app: &AppHandle, processed: usize, total: usize) {
    let _ = app.emit("scan-progress", ScanProgressPayload { processed, total });
}

#[tauri::command]
pub async fn library_folders(lib: LibState<'_>) -> Result<Vec<FolderDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_folders(&l)).await
}

/// Opens a native OS folder picker dialog on the Rust side (no path accepted from JS).
#[tauri::command]
pub async fn library_add_folder(
    app: AppHandle,
    lib: LibState<'_>,
) -> Result<Option<ScanReportDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || {
        let Some(FilePath::Path(p)) = app.dialog().file().blocking_pick_folder() else {
            return Ok(None);
        };
        core_library_add_folder(&l, &p, |pr, tot| emit_scan(&app, pr, tot)).map(Some)
    })
    .await
}

#[tauri::command]
pub async fn library_remove_folder(lib: LibState<'_>, folder_id: i64) -> Result<(), String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_remove_folder(&l, folder_id)).await
}

#[tauri::command]
pub async fn library_rescan(app: AppHandle, lib: LibState<'_>) -> Result<ScanReportDto, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_rescan(&l, |pr, tot| emit_scan(&app, pr, tot))).await
}

#[tauri::command]
pub async fn library_albums(
    lib: LibState<'_>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<Vec<AlbumDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_albums(&l, offset.unwrap_or(0), limit.unwrap_or(500))).await
}

#[tauri::command]
pub async fn library_artists(
    lib: LibState<'_>,
    offset: Option<usize>,
    limit: Option<usize>,
) -> Result<Vec<ArtistDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_artists(&l, offset.unwrap_or(0), limit.unwrap_or(500))).await
}

#[tauri::command]
pub async fn library_tracks(
    lib: LibState<'_>,
    filter: Option<TrackFilterDto>,
    offset: usize,
    limit: usize,
) -> Result<TracksPageDto, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_tracks(&l, filter, offset, limit)).await
}

#[tauri::command]
pub async fn library_search(
    lib: LibState<'_>,
    q: String,
    offset: usize,
    limit: usize,
) -> Result<Vec<TrackDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_search(&l, &q, offset, limit)).await
}

#[tauri::command]
pub async fn library_quarantined_tracks(
    lib: LibState<'_>,
) -> Result<Vec<QuarantinedTrackDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_quarantined_tracks(&l)).await
}
