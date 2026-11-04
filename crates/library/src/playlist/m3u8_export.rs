// SPDX-License-Identifier: GPL-3.0-or-later

//! UTF-8 (no BOM) `.m3u8` playlist exporter with control-char sanitization and `\` path resolution.

use crate::playlist::playlists::list_playlist_items;
use crate::store::schema_migrations::LibraryError;
use rusqlite::Connection;
use std::fs;
use std::path::Path;

/// Strips `\r`, `\n`, and all Unicode control characters (`char::is_control`) to prevent M3U8 line injection.
#[must_use]
pub fn sanitize_m3u8_text(input: &str) -> String {
    input.chars().filter(|c| !c.is_control()).collect()
}

fn split_drive_and_segments(raw: &str) -> (String, Vec<String>) {
    let norm = raw.replace('/', "\\");
    let norm = norm.strip_prefix("\\\\?\\").unwrap_or(&norm);
    let (prefix, rest) = if norm.len() >= 2 && norm.as_bytes()[1] == b':' {
        (norm[..2].to_ascii_uppercase(), &norm[2..])
    } else if let Some(after_unc) = norm.strip_prefix("\\\\") {
        let mut parts = after_unc.splitn(3, '\\');
        let srv = parts.next().unwrap_or("");
        let share = parts.next().unwrap_or("");
        let rem = parts.next().unwrap_or("");
        (
            format!(
                "\\\\{}\\{}",
                srv.to_ascii_lowercase(),
                share.to_ascii_lowercase()
            ),
            rem,
        )
    } else if let Some(stripped) = norm.strip_prefix('\\') {
        ("\\".to_string(), stripped)
    } else {
        (String::new(), norm)
    };
    let mut segs = Vec::new();
    for part in rest.split('\\') {
        match part {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s.to_string()),
        }
    }
    (prefix, segs)
}

/// Computes a Windows `\`-separated path for `track_path` relative to `m3u8_dir` when on the same
/// drive/root prefix, or an absolute `\`-normalized path when on a different drive.
#[must_use]
pub fn format_m3u8_entry_path(m3u8_dir: &Path, track_path: &Path) -> String {
    let dir_s = m3u8_dir.to_string_lossy();
    let trk_s = track_path.to_string_lossy();
    let (dir_pfx, dir_segs) = split_drive_and_segments(&dir_s);
    let (trk_pfx, trk_segs) = split_drive_and_segments(&trk_s);
    if !dir_pfx.is_empty() && dir_pfx == trk_pfx {
        let common = dir_segs
            .iter()
            .zip(trk_segs.iter())
            .take_while(|(a, b)| a.eq_ignore_ascii_case(b))
            .count();
        let mut rel = Vec::new();
        for _ in common..dir_segs.len() {
            rel.push("..".to_string());
        }
        for s in &trk_segs[common..] {
            rel.push(s.clone());
        }
        if rel.is_empty() {
            ".".to_string()
        } else {
            rel.join("\\")
        }
    } else if !trk_pfx.is_empty() {
        if trk_pfx == "\\" {
            format!("\\{}", trk_segs.join("\\"))
        } else {
            format!("{}\\{}", trk_pfx, trk_segs.join("\\"))
        }
    } else {
        trk_segs.join("\\")
    }
}

/// Validates that `dest_path` has a `.m3u8` extension (case-insensitive).
pub fn validate_m3u8_extension(dest_path: &Path) -> Result<(), LibraryError> {
    let ok = dest_path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("m3u8"));
    if !ok {
        return Err(LibraryError::InvalidM3u8Extension(
            dest_path.to_string_lossy().into_owned(),
        ));
    }
    Ok(())
}

/// Exports `playlist_id` to `dest_path` as UTF-8 without BOM (`#EXTM3U` at byte 0).
pub fn export_playlist_m3u8(
    conn: &Connection,
    playlist_id: i64,
    dest_path: &Path,
) -> Result<(), LibraryError> {
    validate_m3u8_extension(dest_path)?;
    if let Some(parent) = dest_path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    let m3u8_dir = dest_path.parent().unwrap_or_else(|| Path::new(""));
    let items = list_playlist_items(conn, playlist_id)?;
    let mut out = String::from("#EXTM3U\n");
    for item in items {
        let secs = item.duration_ms / 1000;
        let artist = sanitize_m3u8_text(&item.artist);
        let title = sanitize_m3u8_text(&item.title);
        let entry_path = sanitize_m3u8_text(&format_m3u8_entry_path(m3u8_dir, &item.path));
        out.push_str(&format!(
            "#EXTINF:{secs},{artist} - {title}\n{entry_path}\n"
        ));
    }
    fs::write(dest_path, out.as_bytes())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_and_relative_vs_absolute_paths_work() {
        assert_eq!(
            sanitize_m3u8_text("Bad\r\n#EXTINF:0,Injected\x07"),
            "Bad#EXTINF:0,Injected"
        );
        let dir = Path::new(r"C:\Music\Playlists");
        let same = Path::new(r"C:\Music\Albums\Rock\01.flac");
        let diff = Path::new(r"D:\Archive\DSD\02.dsf");
        assert_eq!(format_m3u8_entry_path(dir, same), r"..\Albums\Rock\01.flac");
        assert_eq!(format_m3u8_entry_path(dir, diff), r"D:\Archive\DSD\02.dsf");
    }
}
