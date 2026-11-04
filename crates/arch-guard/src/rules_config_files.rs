// SPDX-License-Identifier: GPL-3.0-or-later

//! File-level parts of `lint_config_intact`: no `clippy.toml`/`.clippy.toml` outside the
//! root (a nested one replaces the root config), no `.cargo/config*` (rustflags,
//! `CLIPPY_CONF_DIR`), and the protected-path list keeps its mandatory entries.

use crate::Repo;
use crate::rules_config::v;
use crate::violation::Violation;
use std::collections::BTreeSet;

pub(crate) fn stray_config_files(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for rel in &repo.files {
        let name = rel.rsplit('/').next().unwrap_or(rel);
        if (name == "clippy.toml" || name == ".clippy.toml") && rel != "clippy.toml" {
            let what = format!("`{rel}` thay hoàn toàn cấu hình clippy gốc");
            out.push(v(
                rel,
                what,
                "xóa file; mọi cấu hình clippy nằm ở `clippy.toml` gốc",
            ));
        }
        if rel.split('/').any(|seg| seg == ".cargo") {
            out.push(v(
                rel,
                format!("`{rel}` có thể đổi rustflags/CLIPPY_CONF_DIR"),
                "xóa `.cargo/` khỏi repo",
            ));
        }
    }
    let mut dirs = vec![String::new()];
    dirs.extend(repo.manifest.crates.iter().map(|c| format!("{}/", c.path)));
    for d in dirs {
        for f in [".cargo/config", ".cargo/config.toml"] {
            let rel = format!("{d}{f}");
            if repo.root.join(&rel).exists() && !repo.files.contains(&rel) {
                out.push(v(
                    &rel,
                    format!("`{rel}` (bị ignore) đổi cấu hình cargo"),
                    "xóa file",
                ));
            }
        }
    }
    out
}

pub(crate) fn protected_list(repo: &Repo) -> Vec<Violation> {
    let cfg = &repo.manifest.lint_config;
    let rel = cfg.protected_paths_file.as_str();
    let Ok(text) = std::fs::read_to_string(repo.root.join(rel)) else {
        return vec![v(
            rel,
            "thiếu danh sách protected path".into(),
            "khôi phục file từ base ref",
        )];
    };
    let have: BTreeSet<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    cfg.protected_minimum
        .iter()
        .filter(|m| !have.contains(m.as_str()))
        .map(|m| {
            v(
                rel,
                format!("thiếu mục bắt buộc `{m}`"),
                "khôi phục mục đã xóa",
            )
        })
        .collect()
}

/// The root `clippy.toml` keeps every disallowed path the RT zones rely on.
pub fn clippy_toml_entries(repo: &Repo) -> Vec<Violation> {
    let required = &repo.manifest.lint_config.clippy_toml_required;
    if required.is_empty() {
        return Vec::new();
    }
    let text = std::fs::read_to_string(repo.root.join("clippy.toml")).unwrap_or_default();
    required
        .iter()
        .filter(|p| !text.contains(&format!("path = \"{p}\"")))
        .map(|p| {
            v(
                "clippy.toml",
                format!("thiếu mục disallowed `{p}`"),
                "khôi phục mục RT đã xóa",
            )
        })
        .collect()
}
