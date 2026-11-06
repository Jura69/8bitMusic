// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_file_write::write_unique_tmp_and_rename;
use crate::cover::cover_image_processing::process_cover_image;
use crate::cover::cover_picture_select::is_acceptable_cover_bytes;
use md5::{Digest, Md5};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverRecord {
    pub id: String,
    pub dominant_color: String,
    pub source_width: u32,
    pub source_height: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoverStoreOutcome {
    Stored(CoverRecord),
    Unusable,
    CacheUnavailable,
}

impl CoverStoreOutcome {
    #[must_use]
    pub fn into_record(self) -> Option<CoverRecord> {
        match self {
            Self::Stored(record) => Some(record),
            Self::Unusable | Self::CacheUnavailable => None,
        }
    }
}

type InFlightCell = Arc<OnceLock<CoverStoreOutcome>>;

#[derive(Debug, Default)]
pub struct CoverInFlight {
    map: Mutex<HashMap<String, InFlightCell>>,
}

impl CoverInFlight {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn acquire_cell(&self, covers_dir: &Path, id: &str) -> InFlightCell {
        let mut guard = self.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(existing) = guard.get(id) {
            if existing.get().is_some() && !has_all_cover_files(covers_dir, id) {
                guard.remove(id);
            } else {
                return Arc::clone(existing);
            }
        }
        let cell = Arc::new(OnceLock::new());
        guard.insert(id.to_string(), Arc::clone(&cell));
        cell
    }

    fn remove_if_same(&self, id: &str, cell: &InFlightCell) {
        let mut guard = self.map.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(cur) = guard.get(id)
            && Arc::ptr_eq(cur, cell)
        {
            guard.remove(id);
        }
    }
}

#[derive(Debug, Clone)]
pub struct CoverContext {
    pub covers_dir: PathBuf,
    pub in_flight: Arc<CoverInFlight>,
}

impl CoverContext {
    #[must_use]
    pub fn new(covers_dir: impl Into<PathBuf>) -> Self {
        Self {
            covers_dir: covers_dir.into(),
            in_flight: Arc::new(CoverInFlight::new()),
        }
    }

    #[must_use]
    pub fn with_in_flight(covers_dir: impl Into<PathBuf>, in_flight: Arc<CoverInFlight>) -> Self {
        Self {
            covers_dir: covers_dir.into(),
            in_flight,
        }
    }
}

#[must_use]
pub fn compute_cover_id(bytes: &[u8]) -> String {
    let digest = Md5::digest(bytes);
    let mut out = String::with_capacity(32);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

#[must_use]
pub fn is_valid_cover_id(id: &str) -> bool {
    id.len() == 32
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

#[must_use]
pub fn is_valid_cover_size(size: &str) -> bool {
    matches!(size, "xs" | "s" | "l")
}

#[must_use]
pub fn cover_file_path(covers_dir: &Path, id: &str, size: &str) -> Option<PathBuf> {
    if !is_valid_cover_id(id) || !is_valid_cover_size(size) {
        return None;
    }
    Some(covers_dir.join(format!("{id}-{size}.jpg")))
}

#[must_use]
pub fn has_all_cover_files(covers_dir: &Path, id: &str) -> bool {
    ["xs", "s", "l"].into_iter().all(|sz| {
        cover_file_path(covers_dir, id, sz)
            .and_then(|p| fs::metadata(p).ok())
            .is_some_and(|m| m.is_file() && m.len() > 0)
    })
}

fn decode_and_store(covers_dir: &Path, id: &str, bytes: &[u8]) -> CoverStoreOutcome {
    if fs::create_dir_all(covers_dir).is_err() {
        return CoverStoreOutcome::CacheUnavailable;
    }
    let Some(proc) = process_cover_image(bytes) else {
        return CoverStoreOutcome::Unusable;
    };
    for (size, data) in [
        ("xs", &proc.xs_jpeg),
        ("s", &proc.s_jpeg),
        ("l", &proc.l_jpeg),
    ] {
        if write_unique_tmp_and_rename(covers_dir, id, size, data).is_none() {
            return CoverStoreOutcome::CacheUnavailable;
        }
    }
    CoverStoreOutcome::Stored(CoverRecord {
        id: id.to_string(),
        dominant_color: proc.dominant_color,
        source_width: proc.source_width,
        source_height: proc.source_height,
    })
}

#[must_use]
pub fn store_cover(ctx: &CoverContext, bytes: &[u8]) -> CoverStoreOutcome {
    if !is_acceptable_cover_bytes(bytes) {
        return CoverStoreOutcome::Unusable;
    }
    let id = compute_cover_id(bytes);
    let cell = ctx.in_flight.acquire_cell(&ctx.covers_dir, &id);
    let res = cell
        .get_or_init(|| decode_and_store(&ctx.covers_dir, &id, bytes))
        .clone();
    if !matches!(res, CoverStoreOutcome::Stored(_)) {
        ctx.in_flight.remove_if_same(&id, &cell);
    }
    res
}

#[must_use]
pub fn ensure_cover(ctx: &CoverContext, bytes: &[u8]) -> Option<CoverRecord> {
    store_cover(ctx, bytes).into_record()
}
