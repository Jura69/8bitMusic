// SPDX-License-Identifier: GPL-3.0-or-later

//! Lightweight validation and bounded queuing for external file/folder open requests (`Open with`,
//! CLI `argv`, second-instance forwarding, and OS `DragDropEvent::Drop`).

use crate::bridge::dropped_folder_tokens::{DroppedFolderPromptDto, DroppedFolderTokenStore};
use bitmusic_library::is_supported_audio_file;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};

/// Maximum number of paths accepted in a single open or drag-drop batch (Requirement 6).
pub const MAX_OPEN_PATHS_BATCH: usize = 500;

/// Capacity of the bounded channel feeding the `"bitmusic-open-paths"` background worker.
pub const OPEN_QUEUE_CAPACITY: usize = 32;

/// Strips the Windows extended-length prefix (`\\?\UNC\` or `\\?\`) produced by
/// `std::fs::canonicalize` so canonical paths match `WalkDir` and WinRT `StorageFile`.
#[must_use]
pub fn normalize_canonical_path(path: PathBuf) -> PathBuf {
    let s = path.to_string_lossy();
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        return PathBuf::from(rest);
    }
    path
}

/// Extracts candidate file/folder paths from process or second-instance `argv` (skipping `argv[0]`
/// and any `-` flags, resolving relative paths against `cwd` when provided).
#[must_use]
pub fn extract_cli_paths(argv: &[String], cwd: Option<&Path>) -> Vec<PathBuf> {
    argv.iter()
        .skip(1)
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && !s.starts_with('-'))
        .map(|arg| {
            let p = PathBuf::from(arg);
            match (p.is_relative(), cwd) {
                (true, Some(base)) => base.join(p),
                _ => p,
            }
        })
        .collect()
}

/// Validated open batch ready for the `"bitmusic-open-paths"` worker.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidatedOpenBatch {
    pub audio_files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub notices: Vec<String>,
}

/// Performs fast, event-loop-safe validation: caps batch size at `500`, canonicalizes paths, and
/// partitions into supported audio files (`SUPPORTED_EXTENSIONS`) and directories.
#[must_use]
pub fn validate_open_paths(raw_paths: &[PathBuf]) -> ValidatedOpenBatch {
    let mut batch = ValidatedOpenBatch::default();
    let slice = if raw_paths.len() > MAX_OPEN_PATHS_BATCH {
        batch.notices.push(format!(
            "Đã giới hạn {MAX_OPEN_PATHS_BATCH} mục mỗi lần mở (nhận {} mục).",
            raw_paths.len()
        ));
        &raw_paths[..MAX_OPEN_PATHS_BATCH]
    } else {
        raw_paths
    };
    for raw in slice {
        let Ok(canon_raw) = fs::canonicalize(raw) else {
            batch
                .notices
                .push(format!("Tệp hoặc thư mục không tồn tại: {}", raw.display()));
            continue;
        };
        let canon = normalize_canonical_path(canon_raw);
        if canon.is_dir() {
            if !batch.folders.contains(&canon) {
                batch.folders.push(canon);
            }
        } else if canon.is_file() && is_supported_audio_file(&canon) {
            if !batch.audio_files.contains(&canon) {
                batch.audio_files.push(canon);
            }
        } else {
            batch
                .notices
                .push(format!("Định dạng không được hỗ trợ: {}", canon.display()));
        }
    }
    batch
}

/// Snapshot of pending open requests, folder confirmation prompts, notices, and restored queue
/// pulled by the frontend via `pending_open_requests()` on mount or event notification.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingOpenRequestsDto {
    pub folder_prompts: Vec<DroppedFolderPromptDto>,
    pub notices: Vec<String>,
    pub restored_queue_ids: Vec<i64>,
    pub restored_index: Option<usize>,
    pub restored_position_ms: u64,
}

type RestoredSummary = (Vec<i64>, Option<usize>, u64);

/// Shared state holding the bounded worker channel, dropped-folder token store, user notices, and
/// startup queue summary for pre-mount buffering.
#[derive(Clone)]
pub struct OpenRequestState {
    tx: SyncSender<ValidatedOpenBatch>,
    tokens: DroppedFolderTokenStore,
    notices: Arc<Mutex<Vec<String>>>,
    restored: Arc<Mutex<RestoredSummary>>,
}

impl OpenRequestState {
    #[must_use]
    pub fn new() -> (Self, Receiver<ValidatedOpenBatch>) {
        let (tx, rx) = mpsc::sync_channel(OPEN_QUEUE_CAPACITY);
        let state = Self {
            tx,
            tokens: DroppedFolderTokenStore::new(),
            notices: Arc::default(),
            restored: Arc::new(Mutex::new((Vec::new(), None, 0))),
        };
        (state, rx)
    }

    #[must_use]
    pub fn tokens(&self) -> &DroppedFolderTokenStore {
        &self.tokens
    }

    pub fn push_notice(&self, msg: impl Into<String>) {
        if let Ok(mut g) = self.notices.lock() {
            g.push(msg.into());
        }
    }

    pub fn set_restored(&self, ids: Vec<i64>, index: Option<usize>, position_ms: u64) {
        if let Ok(mut g) = self.restored.lock() {
            *g = (ids, index, position_ms);
        }
    }

    /// Validates `raw_paths`, issues tokens for dropped folders, records notices, and enqueues the
    /// batch via `try_send` without blocking the UI/event loop.
    pub fn enqueue_raw_paths(&self, raw_paths: &[PathBuf]) -> bool {
        let mut batch = validate_open_paths(raw_paths);
        for folder in std::mem::take(&mut batch.folders) {
            let _ = self.tokens.issue(folder);
        }
        for n in std::mem::take(&mut batch.notices) {
            self.push_notice(n);
        }
        if batch.audio_files.is_empty() {
            return true;
        }
        if self.tx.try_send(batch).is_err() {
            self.push_notice("Hàng đợi mở tệp đang bận, vui lòng thử lại.".to_string());
            return false;
        }
        true
    }

    pub fn dismiss_folder_token(&self, token: u64) -> bool {
        self.tokens.dismiss(token)
    }

    #[must_use]
    pub fn drain_pending(&self) -> PendingOpenRequestsDto {
        let notices = self
            .notices
            .lock()
            .map_or_else(|_| Vec::new(), |mut g| std::mem::take(&mut *g));
        let (restored_queue_ids, restored_index, restored_position_ms) = self
            .restored
            .lock()
            .map_or_else(|_| (Vec::new(), None, 0), |mut g| std::mem::take(&mut *g));
        PendingOpenRequestsDto {
            folder_prompts: self.tokens.active_prompts(),
            notices,
            restored_queue_ids,
            restored_index,
            restored_position_ms,
        }
    }
}
