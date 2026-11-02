// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Returns the workspace root directory.
#[must_use]
pub fn workspace_root() -> PathBuf {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(Path::parent)
        .expect("workspace root above crates/test-fixtures")
        .to_path_buf()
}

fn check_executable(bin: &Path) -> Option<String> {
    let output = Command::new(bin).arg("--version").output().ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if text.is_empty() {
        Some(String::from_utf8_lossy(&output.stderr).trim().to_string())
    } else {
        Some(text)
    }
}

/// Locates the official `flac` CLI binary and returns `(path, version_string)`.
///
/// Fails with actionable setup instructions if `flac` is missing (never skips tests).
#[must_use]
pub fn require_flac_cli() -> (PathBuf, String) {
    if let Some(env_bin) = std::env::var_os("BITMUSIC_FLAC_BIN") {
        let p = PathBuf::from(env_bin);
        if let Some(ver) = check_executable(&p) {
            return (p, ver);
        }
    }

    let local_win = workspace_root()
        .join("target")
        .join("tools")
        .join("flac-1.5.0")
        .join("flac-1.5.0-win")
        .join("Win64")
        .join("flac.exe");
    if local_win.is_file()
        && let Some(ver) = check_executable(&local_win)
    {
        return (local_win, ver);
    }

    let path_bin = PathBuf::from(if cfg!(windows) { "flac.exe" } else { "flac" });
    if let Some(ver) = check_executable(&path_bin) {
        return (path_bin, ver);
    }

    panic!(
        "Official `flac` CLI binary not found! Tests must not skip.\n\
         - On Windows, run: powershell -ExecutionPolicy Bypass -File tools/fetch-flac.ps1\n\
         - On Ubuntu/Debian, run: sudo apt-get update && sudo apt-get install -y flac\n\
         - Or set BITMUSIC_FLAC_BIN=/path/to/flac"
    );
}

/// Encodes a WAV file into a FLAC file using the official `flac` CLI (`--lax --verify -8`).
pub fn encode_wav_to_flac(wav_path: &Path, flac_path: &Path) -> Result<(), String> {
    let (bin, _) = require_flac_cli();
    let output = Command::new(&bin)
        .arg("--silent")
        .arg("--lax")
        .arg("--verify")
        .arg("-8")
        .arg("--force")
        .arg("-o")
        .arg(flac_path)
        .arg(wav_path)
        .output()
        .map_err(|e| format!("failed to spawn {}: {e}", bin.display()))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "flac CLI failed (status {:?}): stdout={stdout} stderr={stderr}",
            output.status.code()
        ));
    }
    Ok(())
}

/// Reads the 16-byte uncompressed PCM MD5 signature directly from the FLAC STREAMINFO block.
pub fn read_flac_streaminfo_md5(flac_path: &Path) -> io::Result<[u8; 16]> {
    let mut f = File::open(flac_path)?;
    let mut header = [0u8; 42];
    f.read_exact(&mut header)?;
    if &header[0..4] != b"fLaC" {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "missing fLaC magic header",
        ));
    }
    let block_type = header[4] & 0x7F;
    let block_len = u32::from_be_bytes([0, header[5], header[6], header[7]]);
    if block_type != 0 || block_len != 34 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "first FLAC metadata block is not a 34-byte STREAMINFO",
        ));
    }
    let mut md5 = [0u8; 16];
    md5.copy_from_slice(&header[26..42]);
    Ok(md5)
}
