// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::dropped_folder_tokens::{DroppedFolderPromptDto, DroppedFolderTokenStore};
use crate::wire::output_error_translation::{display_file_name, with_error_detail};
use bitmusic_library::is_supported_audio_file;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex};

pub const MAX_OPEN_PATHS_BATCH: usize = 500;

pub const OPEN_QUEUE_CAPACITY: usize = 32;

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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ValidatedOpenBatch {
    pub audio_files: Vec<PathBuf>,
    pub folders: Vec<PathBuf>,
    pub notices: Vec<String>,
}

#[must_use]
pub fn validate_open_paths(raw_paths: &[PathBuf]) -> ValidatedOpenBatch {
    let mut batch = ValidatedOpenBatch::default();
    let slice = if raw_paths.len() > MAX_OPEN_PATHS_BATCH {
        batch.notices.push(with_error_detail(
            &format!("Chỉ mở {MAX_OPEN_PATHS_BATCH} mục mỗi lần, phần còn lại bị bỏ qua."),
            format!("nhận {} mục", raw_paths.len()),
        ));
        &raw_paths[..MAX_OPEN_PATHS_BATCH]
    } else {
        raw_paths
    };
    for raw in slice {
        let Ok(canon_raw) = fs::canonicalize(raw) else {
            batch.notices.push(with_error_detail(
                &format!("Không tìm thấy {}.", display_file_name(raw)),
                raw.display(),
            ));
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
            batch.notices.push(with_error_detail(
                &format!(
                    "App chưa đọc được định dạng của {}.",
                    display_file_name(&canon)
                ),
                canon.display(),
            ));
        }
    }
    batch
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct PendingOpenRequestsDto {
    pub folder_prompts: Vec<DroppedFolderPromptDto>,
    pub notices: Vec<String>,
    pub restored_queue_ids: Vec<i64>,
    pub restored_index: Option<usize>,
    pub restored_position_ms: u64,
}

type RestoredSummary = (Vec<i64>, Option<usize>, u64);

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
            self.push_notice("App đang mở tệp khác, hãy thử lại sau giây lát.".to_string());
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
