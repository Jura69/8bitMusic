// SPDX-License-Identifier: GPL-3.0-or-later
// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

pub mod app_settings;
pub mod commands;
pub mod dto;
pub mod dto_snapshot;
pub mod dynamic_output;
pub mod engine_bridge;
pub mod library_handle;
pub mod playback_ticker;
pub mod spec_formatting;

#[cfg(test)]
mod tests;

#[cfg(all(test, feature = "hw-tests"))]
mod hw_tests;

use crate::commands::*;
use crate::engine_bridge::EngineHandle;
use crate::library_handle::LibraryHandle;
use crate::playback_ticker::{PlaybackSubscriberState, spawn_playback_ticker};
use std::path::PathBuf;
use tauri::Manager;

fn resolve_app_data_dir(app: &tauri::App) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .or_else(|_| app.path().app_data_dir())
        .unwrap_or_else(|_| std::env::temp_dir().join("8bitMusic"))
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let data_dir = resolve_app_data_dir(app);
            let _ = std::fs::create_dir_all(&data_dir);
            let db_path = data_dir.join("library.sqlite3");
            let settings_path = data_dir.join("settings.json");
            let covers_dir = data_dir.join("covers");
            let _ = std::fs::create_dir_all(&covers_dir);
            let cover_ctx = bitmusic_library::CoverContext::new(covers_dir);

            let lib_handle = LibraryHandle::open(db_path)
                .map_err(|e| std::io::Error::other(format!("library init failed: {e}")))?;
            let engine_handle = EngineHandle::new(settings_path)
                .map_err(|e| std::io::Error::other(format!("engine init failed: {e}")))?;
            let sub_state = PlaybackSubscriberState::new();

            spawn_playback_ticker(
                app.handle().clone(),
                engine_handle.clone(),
                sub_state.clone(),
            );

            app.manage(cover_ctx);
            app.manage(lib_handle);
            app.manage(engine_handle);
            app.manage(sub_state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            library_folders,
            library_add_folder,
            library_remove_folder,
            library_rescan,
            library_albums,
            library_artists,
            library_tracks,
            library_search,
            library_quarantined_tracks,
            playlist_create,
            playlist_rename,
            playlist_delete,
            playlist_add_tracks,
            playlist_remove_item,
            playlist_move_item,
            playlist_list,
            playlist_items,
            playlist_export_m3u8,
            output_devices,
            output_select,
            output_set_dop_enabled,
            output_settings,
            player_snapshot,
            player_load,
            player_play,
            player_pause,
            player_resume,
            player_stop,
            player_next,
            player_previous,
            player_seek,
            player_set_volume,
            subscribe_playback,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
