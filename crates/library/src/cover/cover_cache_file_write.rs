// SPDX-License-Identifier: GPL-3.0-or-later

use crate::cover::cover_cache_store::cover_file_path;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_NONCE: AtomicU64 = AtomicU64::new(1);

pub(crate) fn write_unique_tmp_and_rename(
    covers_dir: &Path,
    id: &str,
    size: &str,
    data: &[u8],
) -> Option<()> {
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
