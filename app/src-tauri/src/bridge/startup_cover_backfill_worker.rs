// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::library_handle::LibraryHandle;
use crate::wire::dto::ScanProgressPayload;
use bitmusic_library::{
    BATCH_SIZE, CoverContext, backfill_pending_slice, select_pending_cover_backfill,
};
use serde_json::json;
use std::sync::MutexGuard;
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Runtime};

pub const LIBRARY_COVERS_UPDATED_EVENT: &str = "library-covers-updated";
const PAUSE_BETWEEN_BATCHES: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StartupBackfillOutcome {
    pub processed: usize,
    pub updated_with_cover: usize,
}

pub fn run_startup_cover_backfill<P, D>(
    lib: &LibraryHandle,
    ctx: &CoverContext,
    batch_size: usize,
    lock_fn: fn() -> MutexGuard<'static, ()>,
    mut on_progress: P,
    on_done: D,
) -> StartupBackfillOutcome
where
    P: FnMut(usize, usize),
    D: FnOnce(usize),
{
    let mut outcome = StartupBackfillOutcome::default();
    let selected = {
        let _scan_guard = lock_fn();
        select_pending_cover_backfill(lib.db_path(), ctx)
    };
    let pending = match selected {
        Ok(pending) => pending,
        Err(err) => {
            eprintln!("8bitMusic startup cover backfill failed: {err}");
            return outcome;
        }
    };
    let total = pending.len();
    let mut start = 0usize;
    while start < total {
        let end = (start + batch_size.max(1)).min(total);
        let result = {
            let _scan_guard = lock_fn();
            backfill_pending_slice(lib.db_path(), ctx, &pending, start..end, &mut on_progress)
        };
        match result {
            Ok(report) => {
                outcome.processed += report.processed;
                outcome.updated_with_cover += report.updated_with_cover;
            }
            Err(err) => {
                eprintln!("8bitMusic startup cover backfill failed: {err}");
                break;
            }
        }
        start = end;
        if start < total {
            thread::sleep(PAUSE_BETWEEN_BATCHES);
        }
    }
    if outcome.processed > 0 {
        on_done(outcome.updated_with_cover);
    }
    outcome
}

pub fn spawn_startup_cover_backfill<R: Runtime>(
    app: AppHandle<R>,
    lib: LibraryHandle,
    ctx: CoverContext,
    lock_fn: fn() -> MutexGuard<'static, ()>,
) {
    let _ = thread::Builder::new()
        .name("bitmusic-cover-backfill".into())
        .spawn(move || {
            run_startup_cover_backfill(
                &lib,
                &ctx,
                BATCH_SIZE,
                lock_fn,
                |processed, total| {
                    let _ = app.emit("scan-progress", ScanProgressPayload { processed, total });
                },
                |updated| {
                    let _ = app.emit(LIBRARY_COVERS_UPDATED_EVENT, json!({ "updated": updated }));
                },
            );
        });
}
