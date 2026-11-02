// SPDX-License-Identifier: GPL-3.0-or-later

use crate::flac_cli::{require_flac_cli, workspace_root};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

pub const GENERATOR_VERSION: &str = "v1";

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

fn sanitize_tag(input: &str) -> String {
    input
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect()
}

/// Returns the versioned fixture cache directory:
/// `target/fixtures/<GENERATOR_VERSION>-<flac_version>/`.
#[must_use]
pub fn fixture_cache_dir() -> PathBuf {
    let (_, raw_ver) = require_flac_cli();
    let ver = sanitize_tag(&raw_ver);
    let dir = workspace_root()
        .join("target")
        .join("fixtures")
        .join(format!("{GENERATOR_VERSION}-{ver}"));
    fs::create_dir_all(&dir).expect("failed to create target/fixtures cache directory");
    dir
}

/// Atomically materializes `target_path` by invoking `builder` on a temporary file in the same
/// directory and renaming it into place.
pub fn ensure_cached_file<F>(target_path: &Path, builder: F) -> Result<PathBuf, String>
where
    F: FnOnce(&Path) -> Result<(), String>,
{
    if let Ok(meta) = fs::metadata(target_path)
        && meta.is_file()
        && meta.len() > 0
    {
        return Ok(target_path.to_path_buf());
    }

    let parent = target_path
        .parent()
        .ok_or_else(|| "target path has no parent directory".to_string())?;
    fs::create_dir_all(parent).map_err(|e| format!("create_dir_all failed: {e}"))?;

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = target_path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("fixture.bin");
    let tmp_path = parent.join(format!(".tmp-{pid}-{seq}-{file_name}"));

    if let Err(err) = builder(&tmp_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }

    if let Err(err) = fs::rename(&tmp_path, target_path) {
        let _ = fs::remove_file(&tmp_path);
        if target_path.is_file() {
            return Ok(target_path.to_path_buf());
        }
        return Err(format!(
            "failed to rename {} to {}: {err}",
            tmp_path.display(),
            target_path.display()
        ));
    }

    Ok(target_path.to_path_buf())
}
