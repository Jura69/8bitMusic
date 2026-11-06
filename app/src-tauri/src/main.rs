// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

mod bridge;
pub mod commands;
mod protocol;
mod settings;
mod wire;

pub use bridge::{
    compat_actions, device_watch_bridge, dropped_folder_tokens, dynamic_output, effective_output,
    engine_bridge, engine_event_fanout, external_track_import, library_handle, open_requests,
    playback_ticker, queue_persistence, smtc_bridge,
};
pub use protocol::cover_protocol;
pub use settings::app_settings;
pub use wire::{
    bit_perfect_reason_translation, dto, dto_library, dto_snapshot, incompat_payload,
    output_error_translation, spec_formatting,
};

#[cfg(all(test, feature = "hw-tests"))]
mod hw_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_compat;
#[cfg(test)]
mod tests_endpoint_volume_guard;
#[cfg(test)]
mod tests_endpoint_volume_guard_engine;
#[cfg(test)]
mod tests_error_detail_split;
#[cfg(test)]
mod tests_output_choice_sequence;
#[cfg(test)]
mod tests_reason_code_fixture;
#[cfg(test)]
mod tests_startup_cover_backfill;
#[cfg(test)]
mod tests_windows_integration;

use crate::bridge::endpoint_volume_guard::spawn_endpoint_volume_guard;
use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::playback_ticker::{PlaybackSubscriberState, spawn_playback_ticker};
use crate::bridge::startup_cover_backfill_worker::spawn_startup_cover_backfill;
use crate::commands::*;
use crate::protocol::cover_protocol::handle_cover_uri_scheme;
use std::path::PathBuf;
use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

fn resolve_app_data_dir(app: &tauri::App) -> PathBuf {
    app.path()
        .app_local_data_dir()
        .or_else(|_| app.path().app_data_dir())
        .unwrap_or_else(|_| std::env::temp_dir().join("8bitMusic"))
}

pub(crate) fn open_startup_handles<F: FnOnce(String)>(
    db_path: PathBuf,
    settings_path: PathBuf,
    on_fatal: F,
) -> Option<(LibraryHandle, EngineHandle)> {
    let lib_handle = match LibraryHandle::open(db_path) {
        Ok(h) => h,
        Err(msg) => {
            on_fatal(msg);
            return None;
        }
    };
    let engine_handle = match EngineHandle::new(settings_path) {
        Ok(h) => h,
        Err(msg) => {
            on_fatal(msg);
            return None;
        }
    };
    Some((lib_handle, engine_handle))
}

fn show_fatal_dialog_and_exit(app: &tauri::App, message: String) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.hide();
    }
    let handle = app.handle().clone();
    app.dialog()
        .message(message.replace(
            output_error_translation::ERROR_DETAIL_SEPARATOR,
            "

",
        ))
        .title("8bitMusic — Lỗi khởi động")
        .kind(MessageDialogKind::Error)
        .buttons(MessageDialogButtons::Ok)
        .show(move |_| handle.exit(1));
}

fn main() {
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(handle_second_instance))
        .plugin(tauri_plugin_dialog::init())
        .register_asynchronous_uri_scheme_protocol("cover", handle_cover_uri_scheme)
        .on_window_event(handle_window_event)
        .setup(|app| {
            let data_dir = resolve_app_data_dir(app);
            let _ = std::fs::create_dir_all(&data_dir);
            let (db_path, settings_path) = (
                data_dir.join("library.sqlite3"),
                data_dir.join("settings.json"),
            );
            let covers_dir = data_dir.join("covers");
            let _ = std::fs::create_dir_all(&covers_dir);
            let cover_ctx = bitmusic_library::CoverContext::new(covers_dir);
            let Some((lib_handle, engine_handle)) =
                open_startup_handles(db_path, settings_path, |m| {
                    show_fatal_dialog_and_exit(app, m)
                })
            else {
                return Ok(());
            };
            let open_state =
                init_open_and_smtc_workers(app, &engine_handle, &lib_handle, &cover_ctx);
            spawn_startup_cover_backfill(
                app.handle().clone(),
                lib_handle.clone(),
                cover_ctx.clone(),
                lock_app_scan,
            );
            spawn_endpoint_volume_guard(app.handle().clone(), engine_handle.clone());
            let sub_state = PlaybackSubscriberState::new();
            spawn_playback_ticker(
                app.handle().clone(),
                engine_handle.clone(),
                lib_handle.clone(),
                sub_state.clone(),
            );
            app.manage(cover_ctx);
            app.manage(lib_handle);
            app.manage(engine_handle);
            app.manage(sub_state);
            app.manage(open_state);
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
            output_apply_compat_action,
            endpoint_volume_status,
            endpoint_volume_set_lock,
            endpoint_volume_link,
            endpoint_volume_choices,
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
            pending_open_requests,
            library_add_dropped_folder,
            library_dismiss_dropped_folder,
        ])
        .build(tauri::generate_context!());

    match app {
        Ok(built) => built.run(|app_handle, ev| handle_run_event(app_handle, &ev)),
        Err(err) => {
            eprintln!("8bitMusic runtime error: {err}");
            std::process::exit(1);
        }
    }
}
