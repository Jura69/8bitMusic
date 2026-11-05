// SPDX-License-Identifier: GPL-3.0-or-later

//! Tauri commands and runtime event handlers for draining buffered external open requests
//! (`pending_open_requests`), confirming dropped folders via one-time 60-second `u64` tokens
//! (`library_add_dropped_folder`), single-instance forwarding, OS drag-drop, and exit persistence.
//! No command in this module accepts a filesystem path from the webview.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::external_track_import::{setup_startup_queue_or_argv, spawn_open_paths_worker};
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::open_requests::{OpenRequestState, PendingOpenRequestsDto, extract_cli_paths};
use crate::bridge::queue_persistence::persist_queue_snapshot;
use crate::commands::library_commands::run_blocking;
use crate::commands::library_scan_commands::{core_library_add_folder, emit_scan, lock_app_scan};
use crate::wire::dto::ScanReportDto;
use bitmusic_library::CoverContext;
use serde_json::json;
use std::path::Path;
use tauri::{
    App, AppHandle, DragDropEvent, Emitter, Manager, RunEvent, State, Window, WindowEvent,
};

/// Returns and drains pending open notices, active dropped-folder prompts, and startup restored
/// queue metadata buffered before or after the webview mounted.
#[must_use]
pub fn core_pending_open_requests(open_state: &OpenRequestState) -> PendingOpenRequestsDto {
    open_state.drain_pending()
}

/// Consumes a one-time `60 s` dropped-folder `token` and scans the associated canonical folder into
/// the library under the process-wide scan mutex.
pub fn core_library_add_dropped_folder<F: FnMut(usize, usize)>(
    lib: &LibraryHandle,
    covers: &CoverContext,
    open_state: &OpenRequestState,
    token: u64,
    on_progress: F,
) -> Result<ScanReportDto, String> {
    let folder_path = open_state.tokens().consume(token)?;
    core_library_add_folder(lib, &folder_path, covers, on_progress)
}

pub fn core_library_dismiss_dropped_folder(open_state: &OpenRequestState, token: u64) -> bool {
    open_state.dismiss_folder_token(token)
}

#[tauri::command]
pub fn pending_open_requests(
    open_state: State<'_, OpenRequestState>,
) -> Result<PendingOpenRequestsDto, String> {
    Ok(core_pending_open_requests(open_state.inner()))
}

#[tauri::command]
pub fn library_dismiss_dropped_folder(open_state: State<'_, OpenRequestState>, token: u64) -> bool {
    core_library_dismiss_dropped_folder(open_state.inner(), token)
}

#[tauri::command]
pub async fn library_add_dropped_folder(
    app: AppHandle,
    lib: State<'_, LibraryHandle>,
    covers: State<'_, CoverContext>,
    open_state: State<'_, OpenRequestState>,
    token: u64,
) -> Result<ScanReportDto, String> {
    let l = lib.inner().clone();
    let c = covers.inner().clone();
    let o = open_state.inner().clone();
    run_blocking(move || {
        core_library_add_dropped_folder(&l, &c, &o, token, |pr, tot| emit_scan(&app, pr, tot))
    })
    .await
}

/// Callback registered with `tauri-plugin-single-instance`: focuses the main window and enqueues
/// any file/folder paths from the second instance's `argv`.
pub fn handle_second_instance(app: &AppHandle, argv: Vec<String>, cwd: String) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
    }
    let paths = extract_cli_paths(&argv, (!cwd.is_empty()).then(|| Path::new(&cwd)));
    if !paths.is_empty()
        && let Some(open_state) = app.try_state::<OpenRequestState>()
    {
        let _ = open_state.enqueue_raw_paths(&paths);
        let _ = app.emit(
            "open-requests-updated",
            json!({ "source": "single-instance" }),
        );
    }
}

/// Handles `WindowEvent::DragDrop(DragDropEvent::Drop)` on the main window.
pub fn handle_window_drag_drop(window: &Window, event: &WindowEvent) {
    if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event
        && let Some(open_state) = window.app_handle().try_state::<OpenRequestState>()
    {
        let _ = open_state.enqueue_raw_paths(paths);
        let _ = window
            .app_handle()
            .emit("open-requests-updated", json!({ "source": "drag-drop" }));
    }
}

/// Persists queue and playback position when `RunEvent::ExitRequested` fires.
pub fn handle_run_event(app_handle: &AppHandle, event: &RunEvent) {
    if let RunEvent::ExitRequested { .. } = event
        && let (Some(e), Some(l)) = (
            app_handle.try_state::<EngineHandle>(),
            app_handle.try_state::<LibraryHandle>(),
        )
    {
        let _ = persist_queue_snapshot(&e, &l);
    }
}

/// Initializes `OpenRequestState`, runs startup `argv`-vs-restore coordination, and spawns
/// `"bitmusic-open-paths"` and `"bitmusic-smtc"`.
pub fn init_open_and_smtc_workers(
    app: &App,
    engine_handle: &EngineHandle,
    lib_handle: &LibraryHandle,
    cover_ctx: &CoverContext,
) -> OpenRequestState {
    let (open_state, open_rx) = OpenRequestState::new();
    let argv: Vec<String> = std::env::args().collect();
    let cwd = std::env::current_dir().ok();
    let startup_paths = extract_cli_paths(&argv, cwd.as_deref());
    setup_startup_queue_or_argv(
        &startup_paths,
        engine_handle,
        lib_handle,
        cover_ctx,
        &open_state,
        lock_app_scan,
    );
    spawn_open_paths_worker(
        app.handle().clone(),
        open_rx,
        engine_handle.clone(),
        lib_handle.clone(),
        cover_ctx.clone(),
        open_state.clone(),
        lock_app_scan,
    );
    #[cfg(target_os = "windows")]
    if let Some(hwnd) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) {
        crate::bridge::smtc_bridge::spawn_smtc_bridge(
            hwnd.0 as isize,
            engine_handle.clone(),
            lib_handle.clone(),
            cover_ctx.clone(),
        );
    }
    open_state
}
