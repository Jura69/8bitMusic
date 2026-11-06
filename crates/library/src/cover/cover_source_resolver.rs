// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_store::{CoverContext, CoverStoreOutcome, store_cover};
use crate::cover::cover_picture_select::{MAX_COVER_BYTES, is_acceptable_cover_bytes};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const STEMS: &[&str] = &["cover", "folder", "front"];
const EXTS: &[&str] = &["jpg", "jpeg", "png"];

#[derive(Debug, Default)]
pub struct FolderSidecarMemo {
    inner: Mutex<HashMap<PathBuf, Option<PathBuf>>>,
}

impl FolderSidecarMemo {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn sidecar_path_for_dir(&self, dir: &Path) -> Option<PathBuf> {
        if let Ok(guard) = self.inner.lock()
            && let Some(cached) = guard.get(dir)
        {
            return cached.clone();
        }
        let found = find_sidecar_in_dir(dir);
        if let Ok(mut guard) = self.inner.lock() {
            guard.insert(dir.to_path_buf(), found.clone());
        }
        found
    }
}

fn sidecar_rank(path: &Path) -> Option<(usize, usize)> {
    let stem = path.file_stem()?.to_str()?;
    let ext = path.extension()?.to_str()?;
    let s_rank = STEMS.iter().position(|s| stem.eq_ignore_ascii_case(s))?;
    let e_rank = EXTS.iter().position(|e| ext.eq_ignore_ascii_case(e))?;
    Some((s_rank, e_rank))
}

fn find_sidecar_in_dir(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<((usize, usize), PathBuf)> = None;
    for entry in entries.filter_map(Result::ok) {
        let p = entry.path();
        let Some(rank) = sidecar_rank(&p) else {
            continue;
        };
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_COVER_BYTES as u64 {
            continue;
        }
        if best.as_ref().is_none_or(|(br, _)| rank < *br) {
            best = Some((rank, p));
        }
    }
    best.map(|(_, p)| p)
}

#[must_use]
pub fn resolve_cover_bytes(
    track_path: &Path,
    embedded: Option<Vec<u8>>,
    memo: &FolderSidecarMemo,
) -> Option<Vec<u8>> {
    if let Some(bytes) = embedded
        && is_acceptable_cover_bytes(&bytes)
    {
        return Some(bytes);
    }
    let dir = track_path.parent()?;
    let sidecar_path = memo.sidecar_path_for_dir(dir)?;
    let meta = fs::metadata(&sidecar_path).ok()?;
    if meta.len() == 0 || meta.len() > MAX_COVER_BYTES as u64 {
        return None;
    }
    let bytes = fs::read(&sidecar_path).ok()?;
    is_acceptable_cover_bytes(&bytes).then_some(bytes)
}

#[must_use]
pub fn resolve_and_store_cover(
    track_path: &Path,
    embedded: Option<Vec<u8>>,
    memo: &FolderSidecarMemo,
    ctx: &CoverContext,
) -> CoverStoreOutcome {
    match resolve_cover_bytes(track_path, embedded, memo) {
        Some(bytes) => store_cover(ctx, &bytes),
        None => CoverStoreOutcome::Unusable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidecar_rank_matches_case_insensitively_in_priority_order() {
        assert_eq!(sidecar_rank(Path::new("cover.jpg")), Some((0, 0)));
        assert_eq!(sidecar_rank(Path::new("Folder.JPG")), Some((1, 0)));
        assert_eq!(sidecar_rank(Path::new("FRONT.PNG")), Some((2, 2)));
        assert_eq!(sidecar_rank(Path::new("artwork.jpg")), None);
        assert_eq!(sidecar_rank(Path::new("cover.webp")), None);
    }
}
