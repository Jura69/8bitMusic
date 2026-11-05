// SPDX-License-Identifier: GPL-3.0-or-later

//! One-time 60-second capability tokens for folders dropped from Windows Explorer so the webview
//! never sends raw filesystem paths over IPC (`library_add_dropped_folder(token: u64)`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Time-to-live (`60 s`) for a dropped-folder confirmation token.
pub const DROPPED_FOLDER_TOKEN_TTL: Duration = Duration::from_secs(60);

/// Mask keeping `u64` tokens within IEEE-754 exact integer range (`1 ..= 2^53 - 1`) for JS IPC.
pub const JS_SAFE_TOKEN_MASK: u64 = (1u64 << 53) - 1;

static TOKEN_NONCE: AtomicU64 = AtomicU64::new(1);

/// Wire DTO sent to the frontend to ask `"Thêm thư mục '<display_name>' vào thư viện?"` without
/// exposing or round-tripping the raw path through JS commands.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DroppedFolderPromptDto {
    pub token: u64,
    pub display_name: String,
    pub expires_in_ms: u64,
}

#[derive(Debug, Clone)]
struct TokenEntry {
    folder_path: PathBuf,
    display_name: String,
    issued_at: Instant,
    ttl: Duration,
}

/// Thread-safe store mapping one-time `u64` tokens to canonical folder paths on the Rust side.
#[derive(Clone, Default)]
pub struct DroppedFolderTokenStore {
    entries: Arc<Mutex<HashMap<u64, TokenEntry>>>,
}

fn generate_random_token(existing: &HashMap<u64, TokenEntry>) -> u64 {
    loop {
        let mut hasher = RandomState::new().build_hasher();
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64);
        hasher.write_u64(nanos);
        hasher.write_u64(TOKEN_NONCE.fetch_add(1, Relaxed));
        let candidate = hasher.finish() & JS_SAFE_TOKEN_MASK;
        if candidate != 0 && !existing.contains_key(&candidate) {
            return candidate;
        }
    }
}

fn folder_display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty())
        .map_or_else(|| path.to_string_lossy().into_owned(), str::to_owned)
}

impl DroppedFolderTokenStore {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Issues a new one-time token with the standard `60 s` TTL for `folder_path`.
    pub fn issue(&self, folder_path: PathBuf) -> DroppedFolderPromptDto {
        self.issue_with_ttl(folder_path, DROPPED_FOLDER_TOKEN_TTL)
    }

    /// Issues a one-time token with an explicit `ttl` (used by tests to verify TTL expiry).
    pub fn issue_with_ttl(&self, folder_path: PathBuf, ttl: Duration) -> DroppedFolderPromptDto {
        let now = Instant::now();
        let display_name = folder_display_name(&folder_path);
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, v| now.saturating_duration_since(v.issued_at) < v.ttl);
        let token = generate_random_token(&guard);
        guard.insert(
            token,
            TokenEntry {
                folder_path,
                display_name: display_name.clone(),
                issued_at: now,
                ttl,
            },
        );
        DroppedFolderPromptDto {
            token,
            display_name,
            expires_in_ms: ttl.as_millis() as u64,
        }
    }

    /// Consumes a token at most once; rejects unknown, already-used, or expired tokens.
    pub fn consume(&self, token: u64) -> Result<PathBuf, String> {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, v| now.saturating_duration_since(v.issued_at) < v.ttl);
        guard
            .remove(&token)
            .map(|e| e.folder_path)
            .ok_or_else(|| "Thẻ xác nhận thư mục đã hết hạn hoặc không hợp lệ.".to_string())
    }

    /// Discards a token when the user dismisses the prompt in the UI.
    pub fn dismiss(&self, token: u64) -> bool {
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.remove(&token).is_some()
    }

    /// Returns all currently active (non-expired) folder prompts.
    #[must_use]
    pub fn active_prompts(&self) -> Vec<DroppedFolderPromptDto> {
        let now = Instant::now();
        let mut guard = self.entries.lock().unwrap_or_else(|e| e.into_inner());
        guard.retain(|_, v| now.saturating_duration_since(v.issued_at) < v.ttl);
        let mut out: Vec<DroppedFolderPromptDto> = guard
            .iter()
            .map(|(&token, e)| {
                let elapsed = now.saturating_duration_since(e.issued_at);
                let rem = e.ttl.saturating_sub(elapsed).as_millis() as u64;
                DroppedFolderPromptDto {
                    token,
                    display_name: e.display_name.clone(),
                    expires_in_ms: rem,
                }
            })
            .collect();
        out.sort_by_key(|p| p.token);
        out
    }
}
