// SPDX-License-Identifier: GPL-3.0-or-later

//! Content-addressed cover art cache (`<covers_dir>/<md5>-<xs|s|l>.jpg`),
//! process-wide `CoverInFlight` deduplication (`OnceLock`), and atomic unique-temp file writes.

use crate::cover::cover_image_processing::process_cover_image;
use crate::cover::cover_picture_select::is_acceptable_cover_bytes;
use md5::{Digest, Md5};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

static TMP_NONCE: AtomicU64 = AtomicU64::new(1);

/// Small metadata record returned by worker threads after ensuring cache files exist on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoverRecord {
    pub id: String,
    pub dominant_color: String,
    pub source_width: u32,
    pub source_height: u32,
}

type InFlightCell = Arc<OnceLock<Option<CoverRecord>>>;

/// Process-wide deduplication map (`id -> OnceLock<Option<CoverRecord>>`) shared across scans.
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

/// Context passed into library scan operations holding the resolved cache directory and in-flight map.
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

/// Computes the 32-character lowercase hex MD5 digest of `bytes`.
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

/// Validates `id` (`32` lowercase hex chars) and `size` (`xs|s|l`), returning `<covers_dir>/<id>-<size>.jpg`.
#[must_use]
pub fn cover_file_path(covers_dir: &Path, id: &str, size: &str) -> Option<PathBuf> {
    if !is_valid_cover_id(id) || !is_valid_cover_size(size) {
        return None;
    }
    Some(covers_dir.join(format!("{id}-{size}.jpg")))
}

/// Returns `true` iff all three size variants (`xs`, `s`, `l`) exist and are non-empty files.
#[must_use]
pub fn has_all_cover_files(covers_dir: &Path, id: &str) -> bool {
    ["xs", "s", "l"].into_iter().all(|sz| {
        cover_file_path(covers_dir, id, sz)
            .and_then(|p| fs::metadata(p).ok())
            .is_some_and(|m| m.is_file() && m.len() > 0)
    })
}

fn write_unique_tmp_and_rename(covers_dir: &Path, id: &str, size: &str, data: &[u8]) -> Option<()> {
    let final_path = cover_file_path(covers_dir, id, size)?;
    let pid = std::process::id();
    let nonce = TMP_NONCE.fetch_add(1, Ordering::Relaxed);
    let tid = format!("{:?}", std::thread::current().id());
    let tid_digits: String = tid.chars().filter(char::is_ascii_digit).collect();
    let tid_part = if tid_digits.is_empty() {
        "0"
    } else {
        &tid_digits
    };
    let tmp_name = format!("{id}-{size}.{pid}-{tid_part}-{nonce}.tmp");
    let tmp_path = covers_dir.join(tmp_name);
    let write_res = (|| -> std::io::Result<()> {
        let mut f = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp_path)?;
        f.write_all(data)?;
        f.flush()
    })();
    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
        return None;
    }
    if fs::rename(&tmp_path, &final_path).is_err() {
        let _ = fs::remove_file(&tmp_path);
        if !final_path.is_file() {
            return None;
        }
    }
    Some(())
}

fn decode_and_store(covers_dir: &Path, id: &str, bytes: &[u8]) -> Option<CoverRecord> {
    fs::create_dir_all(covers_dir).ok()?;
    let proc = process_cover_image(bytes)?;
    write_unique_tmp_and_rename(covers_dir, id, "xs", &proc.xs_jpeg)?;
    write_unique_tmp_and_rename(covers_dir, id, "s", &proc.s_jpeg)?;
    write_unique_tmp_and_rename(covers_dir, id, "l", &proc.l_jpeg)?;
    Some(CoverRecord {
        id: id.to_string(),
        dominant_color: proc.dominant_color,
        source_width: proc.source_width,
        source_height: proc.source_height,
    })
}

/// Hashes `bytes`, deduplicates via `ctx.in_flight`, decodes & writes `xs`/`s`/`l` JPEGs if needed,
/// and returns a compact [`CoverRecord`]. Removes failed entries from `in_flight`.
#[must_use]
pub fn ensure_cover(ctx: &CoverContext, bytes: &[u8]) -> Option<CoverRecord> {
    if !is_acceptable_cover_bytes(bytes) {
        return None;
    }
    let id = compute_cover_id(bytes);
    let cell = ctx.in_flight.acquire_cell(&ctx.covers_dir, &id);
    let res = cell
        .get_or_init(|| decode_and_store(&ctx.covers_dir, &id, bytes))
        .clone();
    if res.is_none() {
        ctx.in_flight.remove_if_same(&id, &cell);
    }
    res
}
