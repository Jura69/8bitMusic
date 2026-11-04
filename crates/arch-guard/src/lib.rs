// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

//! Structural architecture checks for the 8bitMusic workspace. Rules, zones, tokens and
//! exceptions live in `crates/arch-guard/architecture.toml`; run with
//! `cargo test -p bitmusic-arch-guard --locked` (identical locally and in CI).

pub mod code_text;
pub mod macro_paths;
pub mod manifest;
pub mod manifest_load;
pub mod module_resolver;
pub mod rules_app;
pub mod rules_attributes;
pub mod rules_config;
pub mod rules_config_files;
pub mod rules_crates;
pub mod rules_ddl;
pub mod rules_eslint;
pub mod rules_hearing;
pub mod rules_layering;
pub mod rules_lossless_no_float;
pub mod rules_rt_lint_attributes;
pub mod rules_tauri;
pub mod rules_text;
pub mod rust_paths;
pub mod source_files;
pub mod syntax_walker;
pub mod text_scan;
pub mod violation;
pub mod zones;

use manifest::Manifest;
use rust_paths::FileSyntax;
use source_files::{SourceFile, glob_match, list_all_files, load_rust_files};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use violation::{Violation, apply_exceptions};

/// Every rule name accepted in `[[exception]]` and reported in messages.
pub const RULES: &[&str] = &[
    "spdx_header",
    "file_length",
    "no_allow_attributes",
    "product_name",
    "crate_layering",
    "forbid_unsafe",
    "lint_config_intact",
    "zone_membership",
    "module_layering",
    "no_path_or_include",
    "shared_mode_confined",
    "ddl_confined",
    "decode_catch_unwind",
    "hearing_safety",
    "hearing_threshold_pinned",
    "tauri_command_registration",
    "app_output_import_confined",
    "zone_lint_attributes",
    "rt_functions_marked",
    "lossless_no_float",
    "exception_still_needed",
];

/// Snapshot of the checked tree: manifest, file list, sources and their syntax.
pub struct Repo {
    pub root: PathBuf,
    pub manifest: Manifest,
    /// Every non-ignored file (tracked and untracked), repo-relative.
    pub files: Vec<String>,
    /// Same list as a set, for exact-case lookups.
    pub file_set: BTreeSet<String>,
    pub rust: Vec<SourceFile>,
    syntax: Vec<Option<FileSyntax>>,
}

impl Repo {
    /// Opens `root` with its own `crates/arch-guard/architecture.toml`.
    #[must_use]
    pub fn open(root: &Path) -> Self {
        Self::with_manifest(root, Manifest::load(root))
    }

    #[must_use]
    pub fn with_manifest(root: &Path, manifest: Manifest) -> Self {
        let files = list_all_files(root);
        let rust = load_rust_files(root, &files);
        let syntax = rust.iter().map(|f| rust_paths::analyze(&f.text)).collect();
        let file_set = files.iter().cloned().collect();
        Self {
            root: root.to_path_buf(),
            manifest,
            files,
            file_set,
            rust,
            syntax,
        }
    }

    /// Parsed syntax of `self.rust[idx]`; `None` if the file does not parse.
    #[must_use]
    pub fn syntax(&self, idx: usize) -> Option<&FileSyntax> {
        self.syntax.get(idx).and_then(Option::as_ref)
    }

    /// Source of a repo-relative path, if loaded.
    #[must_use]
    pub fn source(&self, rel: &str) -> Option<(usize, &SourceFile)> {
        self.rust.iter().enumerate().find(|(_, f)| f.rel == rel)
    }

    /// True when `rel` is excluded from token scans (the rule files that define tokens).
    #[must_use]
    pub fn token_exempt(&self, rel: &str) -> bool {
        self.manifest
            .meta
            .token_scan_exclude
            .iter()
            .any(|g| glob_match(g, rel))
    }
}

/// Raw violations of one rule, before exceptions.
#[must_use]
pub fn check(repo: &Repo, rule: &str) -> Vec<Violation> {
    match rule {
        "spdx_header" => rules_text::spdx_header(repo),
        "file_length" => rules_text::file_length(repo),
        "no_allow_attributes" => rules_attributes::no_allow_attributes(repo),
        "product_name" => rules_app::product_name(repo),
        "crate_layering" => rules_crates::crate_layering(repo),
        "forbid_unsafe" => rules_text::forbid_unsafe(repo),
        "lint_config_intact" => rules_config::lint_config_intact(repo),
        "zone_membership" => rules_layering::zone_membership(repo),
        "module_layering" => rules_layering::module_layering(repo),
        "no_path_or_include" => rules_text::no_path_or_include(repo),
        "shared_mode_confined" => rules_text::shared_mode_confined(repo),
        "ddl_confined" => rules_ddl::ddl_confined(repo),
        "decode_catch_unwind" => rules_text::decode_catch_unwind(repo),
        "hearing_safety" => rules_hearing::hearing_safety(repo),
        "tauri_command_registration" => rules_tauri::tauri_command_registration(repo),
        "app_output_import_confined" => rules_layering::app_output_import_confined(repo),
        "zone_lint_attributes" => rules_rt_lint_attributes::zone_lint_attributes(repo),
        "rt_functions_marked" => rules_rt_lint_attributes::rt_functions_marked(repo),
        "lossless_no_float" => rules_lossless_no_float::lossless_no_float(repo),
        // `hearing_threshold_pinned` needs the fixture generators (dev-dependency) and runs
        // from `tests/`; `exception_still_needed` is computed by `exception_violations`.
        "hearing_threshold_pinned" | "exception_still_needed" => Vec::new(),
        other => panic!("unknown arch-guard rule `{other}`"),
    }
}

/// Violations of `rule` that no `[[exception]]` covers.
#[must_use]
pub fn check_with_exceptions(repo: &Repo, rule: &str) -> Vec<Violation> {
    apply_exceptions(check(repo, rule), &repo.manifest.exceptions).0
}

/// `exception_still_needed`: every `[[exception]]` must match exactly one raw violation.
#[must_use]
pub fn exception_violations(repo: &Repo) -> Vec<Violation> {
    let raw: Vec<Violation> = RULES.iter().flat_map(|r| check(repo, r)).collect();
    let (_, hits) = apply_exceptions(raw, &repo.manifest.exceptions);
    repo.manifest
        .exceptions
        .iter()
        .zip(hits)
        .filter(|(_, n)| *n != 1)
        .map(|(e, n)| {
            let what = format!(
                "ngoại lệ [{}] item `{}` khớp {n} vi phạm (phải đúng 1)",
                e.rule, e.item
            );
            Violation::new(
                "exception_still_needed",
                &e.path,
                0,
                what,
                "xóa ngoại lệ đã hết cần hoặc sửa `item`/`lint` cho khớp đúng một vi phạm",
            )
        })
        .collect()
}
