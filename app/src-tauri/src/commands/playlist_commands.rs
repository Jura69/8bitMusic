// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri commands and testable Rust core functions for playlist CRUD, reordering, and M3U8 export.

use crate::bridge::library_handle::LibraryHandle;
use crate::commands::library_commands::run_blocking;
use crate::wire::dto::{PlaylistDto, PlaylistItemDto};
use bitmusic_library::{
    add_tracks_to_playlist, create_playlist, delete_playlist, export_playlist_m3u8,
    list_playlist_items, list_playlists, move_playlist_item, remove_playlist_item, rename_playlist,
};
use std::path::{Path, PathBuf};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

#[must_use]
pub fn ensure_m3u8_extension(mut path: PathBuf) -> PathBuf {
    let is_m3u8 = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u8"));
    if !is_m3u8 {
        path.set_extension("m3u8");
    }
    path
}

pub fn core_playlist_create(lib: &LibraryHandle, name: &str) -> Result<i64, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err("Tên playlist không được để trống.".to_string());
    }
    lib.with_conn(|c| create_playlist(c, trimmed))
}

pub fn core_playlist_rename(
    lib: &LibraryHandle,
    playlist_id: i64,
    new_name: &str,
) -> Result<(), String> {
    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err("Tên playlist mới không được để trống.".to_string());
    }
    lib.with_conn(|c| rename_playlist(c, playlist_id, trimmed))
}

pub fn core_playlist_delete(lib: &LibraryHandle, playlist_id: i64) -> Result<(), String> {
    lib.with_conn(|c| delete_playlist(c, playlist_id))
}

pub fn core_playlist_add_tracks(
    lib: &LibraryHandle,
    playlist_id: i64,
    track_ids: &[i64],
) -> Result<Vec<i64>, String> {
    lib.with_conn(|c| add_tracks_to_playlist(c, playlist_id, track_ids))
}

pub fn core_playlist_remove_item(lib: &LibraryHandle, item_id: i64) -> Result<(), String> {
    lib.with_conn(|c| remove_playlist_item(c, item_id))
}

pub fn core_playlist_move_item(
    lib: &LibraryHandle,
    playlist_id: i64,
    item_id: i64,
    new_position: usize,
) -> Result<(), String> {
    lib.with_conn(|c| move_playlist_item(c, playlist_id, item_id, new_position))
}

pub fn core_playlist_list(lib: &LibraryHandle) -> Result<Vec<PlaylistDto>, String> {
    let rows = lib.with_conn(|c| list_playlists(c))?;
    Ok(rows.into_iter().map(PlaylistDto::from).collect())
}

pub fn core_playlist_items(
    lib: &LibraryHandle,
    playlist_id: i64,
) -> Result<Vec<PlaylistItemDto>, String> {
    let rows = lib.with_conn(|c| list_playlist_items(c, playlist_id))?;
    Ok(rows.into_iter().map(PlaylistItemDto::from).collect())
}

pub fn core_playlist_export_m3u8(
    lib: &LibraryHandle,
    playlist_id: i64,
    raw_dest: &Path,
) -> Result<PathBuf, String> {
    let dest = ensure_m3u8_extension(raw_dest.to_path_buf());
    lib.with_conn(|c| export_playlist_m3u8(c, playlist_id, &dest))?;
    Ok(dest)
}

#[tauri::command]
pub async fn playlist_create(lib: State<'_, LibraryHandle>, name: String) -> Result<i64, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_create(&l, &name)).await
}

#[tauri::command]
pub async fn playlist_rename(
    lib: State<'_, LibraryHandle>,
    playlist_id: i64,
    new_name: String,
) -> Result<(), String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_rename(&l, playlist_id, &new_name)).await
}

#[tauri::command]
pub async fn playlist_delete(
    lib: State<'_, LibraryHandle>,
    playlist_id: i64,
) -> Result<(), String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_delete(&l, playlist_id)).await
}

#[tauri::command]
pub async fn playlist_add_tracks(
    lib: State<'_, LibraryHandle>,
    playlist_id: i64,
    track_ids: Vec<i64>,
) -> Result<Vec<i64>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_add_tracks(&l, playlist_id, &track_ids)).await
}

#[tauri::command]
pub async fn playlist_remove_item(
    lib: State<'_, LibraryHandle>,
    item_id: i64,
) -> Result<(), String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_remove_item(&l, item_id)).await
}

#[tauri::command]
pub async fn playlist_move_item(
    lib: State<'_, LibraryHandle>,
    playlist_id: i64,
    item_id: i64,
    new_position: usize,
) -> Result<(), String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_move_item(&l, playlist_id, item_id, new_position)).await
}

#[tauri::command]
pub async fn playlist_list(lib: State<'_, LibraryHandle>) -> Result<Vec<PlaylistDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_list(&l)).await
}

#[tauri::command]
pub async fn playlist_items(
    lib: State<'_, LibraryHandle>,
    playlist_id: i64,
) -> Result<Vec<PlaylistItemDto>, String> {
    let l = lib.inner().clone();
    run_blocking(move || core_playlist_items(&l, playlist_id)).await
}

/// Opens a native OS save dialog on the Rust side, enforces `.m3u8` extension, and exports UTF-8 M3U8.
#[tauri::command]
pub async fn playlist_export_m3u8(
    app: AppHandle,
    lib: State<'_, LibraryHandle>,
    playlist_id: i64,
) -> Result<Option<String>, String> {
    let l = lib.inner().clone();
    run_blocking(move || {
        let picked = app
            .dialog()
            .file()
            .add_filter("M3U8 Playlist", &["m3u8"])
            .set_file_name("playlist.m3u8")
            .blocking_save_file();
        let Some(FilePath::Path(raw_path)) = picked else {
            return Ok(None);
        };
        let saved = core_playlist_export_m3u8(&l, playlist_id, &raw_path)?;
        Ok(Some(saved.to_string_lossy().into_owned()))
    })
    .await
}
