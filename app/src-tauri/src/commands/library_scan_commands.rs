// SPDX-License-Identifier: GPL-3.0-or-later

//! Folder mutation and scanning commands (`library_add_folder`, `library_remove_folder`, `library_rescan`)
//! serialized by an application-wide scan mutex and wired to `CoverContext`.

use crate::commands::library_commands::{LibState, run_blocking};
use crate::dto::{ScanProgressPayload, ScanReportDto};
use crate::library_handle::LibraryHandle;
use bitmusic_library::{
    CoverContext, CoverInFlight, add_folder, remove_folder, scan_all_folders, scan_folder,
};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::{DialogExt, FilePath};

type CoverState<'a> = State<'a, CoverContext>;

static APP_SCAN_MUTEX: Mutex<()> = Mutex::new(());
static DEFAULT_IN_FLIGHT: OnceLock<Arc<CoverInFlight>> = OnceLock::new();

/// Acquires the process-wide scan/import lock so at most one scan or external import runs at a time.
pub fn lock_app_scan() -> MutexGuard<'static, ()> {
    APP_SCAN_MUTEX.lock().unwrap_or_else(|e| e.into_inner())
}

fn default_cover_ctx_for_db(db_path: &Path) -> CoverContext {
    let base = db_path.parent().unwrap_or_else(|| Path::new("."));
    let covers_dir: PathBuf = base.join("covers");
    let in_flight = Arc::clone(DEFAULT_IN_FLIGHT.get_or_init(|| Arc::new(CoverInFlight::new())));
    CoverContext::with_in_flight(covers_dir, in_flight)
}

pub(crate) fn emit_scan(app: &AppHandle, processed: usize, total: usize) {
    let _ = app.emit("scan-progress", ScanProgressPayload { processed, total });
}

pub fn core_library_add_folder_with_covers<F: FnMut(usize, usize)>(
    lib: &LibraryHandle,
    folder_path: &Path,
    ctx: &CoverContext,
    on_progress: F,
) -> Result<ScanReportDto, String> {
    let _scan_guard = lock_app_scan();
    let folder_id = lib.with_conn(|c| add_folder(c, folder_path))?;
    scan_folder(lib.db_path(), folder_id, ctx, on_progress)
        .map(ScanReportDto::from)
        .map_err(|e| e.to_string())
}

pub fn core_library_add_folder<F: FnMut(usize, usize)>(
    lib: &LibraryHandle,
    folder_path: &Path,
    on_progress: F,
) -> Result<ScanReportDto, String> {
    let ctx = default_cover_ctx_for_db(lib.db_path());
    core_library_add_folder_with_covers(lib, folder_path, &ctx, on_progress)
}

pub fn core_library_remove_folder(lib: &LibraryHandle, folder_id: i64) -> Result<(), String> {
    let _scan_guard = lock_app_scan();
    lib.with_conn(|c| remove_folder(c, folder_id))
}

pub fn core_library_rescan_with_covers<F: FnMut(usize, usize)>(
    lib: &LibraryHandle,
    ctx: &CoverContext,
    on_progress: F,
) -> Result<ScanReportDto, String> {
    let _scan_guard = lock_app_scan();
    scan_all_folders(lib.db_path(), ctx, on_progress)
        .map(ScanReportDto::from)
        .map_err(|e| e.to_string())
}

pub fn core_library_rescan<F: FnMut(usize, usize)>(
    lib: &LibraryHandle,
    on_progress: F,
) -> Result<ScanReportDto, String> {
    let ctx = default_cover_ctx_for_db(lib.db_path());
    core_library_rescan_with_covers(lib, &ctx, on_progress)
}

/// Opens a native OS folder picker dialog on the Rust side (no path accepted from JS).
#[tauri::command]
pub async fn library_add_folder(
    app: AppHandle,
    lib: LibState<'_>,
    covers: CoverState<'_>,
) -> Result<Option<ScanReportDto>, String> {
    let l = lib.inner().clone();
    let c = covers.inner().clone();
    run_blocking(move || {
        let Some(FilePath::Path(p)) = app.dialog().file().blocking_pick_folder() else {
            return Ok(None);
        };
        core_library_add_folder_with_covers(&l, &p, &c, |pr, tot| emit_scan(&app, pr, tot))
            .map(Some)
    })
    .await
}

#[tauri::command]
pub async fn library_remove_folder(lib: LibState<'_>, folder_id: i64) -> Result<(), String> {
    let l = lib.inner().clone();
    run_blocking(move || core_library_remove_folder(&l, folder_id)).await
}

#[tauri::command]
pub async fn library_rescan(
    app: AppHandle,
    lib: LibState<'_>,
    covers: CoverState<'_>,
) -> Result<ScanReportDto, String> {
    let l = lib.inner().clone();
    let c = covers.inner().clone();
    run_blocking(move || {
        core_library_rescan_with_covers(&l, &c, |pr, tot| emit_scan(&app, pr, tot))
    })
    .await
}
