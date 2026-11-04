// SPDX-License-Identifier: GPL-3.0-or-later

//! Maps a repo-relative `.rs` path to its crate and zone, and module paths to files.
//! Implicit zones: `tests/**`, `examples/**`, `benches/**`, `build.rs` and the crate root.

use crate::manifest::{CrateRule, Manifest, ZoneRule};
use crate::source_files::glob_match;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneKind<'a> {
    Declared(&'a ZoneRule),
    /// `src/lib.rs` / `src/main.rs`: facade and composition root.
    Root,
    /// `tests/`, `examples/`, `benches/`, `build.rs`.
    Implicit,
}

#[derive(Debug, Clone)]
pub struct FileZone<'a> {
    pub krate: &'a CrateRule,
    /// Path relative to the crate directory, e.g. `src/rt/rt_silence.rs`.
    pub in_crate: String,
    pub kind: ZoneKind<'a>,
}

impl FileZone<'_> {
    /// Zone name used in messages: declared name, `root` or `test`.
    #[must_use]
    pub fn name(&self) -> &str {
        match self.kind {
            ZoneKind::Declared(z) => &z.name,
            ZoneKind::Root => "root",
            ZoneKind::Implicit => "test",
        }
    }

    /// True for code that is test-only by location (implicit or `test = true` zones).
    #[must_use]
    pub fn is_test(&self) -> bool {
        match self.kind {
            ZoneKind::Declared(z) => z.test,
            ZoneKind::Root => false,
            ZoneKind::Implicit => true,
        }
    }
}

/// Crate owning `rel` (longest matching directory prefix).
#[must_use]
pub fn owning_crate<'a>(m: &'a Manifest, rel: &str) -> Option<&'a CrateRule> {
    m.crates
        .iter()
        .filter(|c| rel.starts_with(&format!("{}/", c.path)))
        .max_by_key(|c| c.path.len())
}

/// Classifies `rel`; `Err` explains why it belongs to no zone or to several.
pub fn classify<'a>(m: &'a Manifest, rel: &str) -> Result<FileZone<'a>, String> {
    let krate = owning_crate(m, rel).ok_or_else(|| "không thuộc crate nào".to_owned())?;
    let in_crate = rel[krate.path.len() + 1..].to_owned();
    let implicit = ["tests/", "examples/", "benches/"]
        .iter()
        .any(|p| in_crate.starts_with(p))
        || in_crate == "build.rs";
    let kind = if implicit {
        ZoneKind::Implicit
    } else if in_crate == "src/lib.rs" || in_crate == "src/main.rs" {
        ZoneKind::Root
    } else {
        let hits: Vec<&ZoneRule> = m
            .zones
            .iter()
            .filter(|z| z.krate == krate.name && z.globs.iter().any(|g| glob_match(g, &in_crate)))
            .collect();
        match hits.as_slice() {
            [one] => ZoneKind::Declared(one),
            [] => return Err("không khớp zone nào".to_owned()),
            many => {
                let names: Vec<&str> = many.iter().map(|z| z.name.as_str()).collect();
                return Err(format!("khớp nhiều zone: {}", names.join(", ")));
            }
        }
    };
    Ok(FileZone {
        krate,
        in_crate,
        kind,
    })
}

/// Module path of a crate-relative source file: `src/a/b.rs` → `[a, b]`, `src/a/mod.rs` → `[a]`.
#[must_use]
pub fn module_path(in_crate: &str) -> Option<Vec<String>> {
    let inner = in_crate.strip_prefix("src/")?.strip_suffix(".rs")?;
    if inner == "lib" || inner == "main" {
        return Some(Vec::new());
    }
    let mut segs: Vec<String> = inner.split('/').map(str::to_owned).collect();
    if segs.last().is_some_and(|s| s == "mod") {
        segs.pop();
    }
    Some(segs)
}

/// Repo-relative file defining module `segs` of the crate at `crate_dir`, looked up in the
/// exact-case file list (a case-insensitive filesystem would accept `Player.rs` for
/// `player.rs`).
#[must_use]
pub fn module_file(files: &BTreeSet<String>, crate_dir: &str, segs: &[String]) -> Option<String> {
    if segs.is_empty() {
        return ["src/lib.rs", "src/main.rs"]
            .iter()
            .map(|f| format!("{crate_dir}/{f}"))
            .find(|f| files.contains(f));
    }
    let joined = segs.join("/");
    [
        format!("{crate_dir}/src/{joined}.rs"),
        format!("{crate_dir}/src/{joined}/mod.rs"),
    ]
    .into_iter()
    .find(|f| files.contains(f))
}

/// Longest prefix of `segs` that names an existing module file, with that file.
#[must_use]
pub fn deepest_module(
    files: &BTreeSet<String>,
    crate_dir: &str,
    segs: &[String],
) -> (usize, Option<String>) {
    let mut best = (0usize, module_file(files, crate_dir, &[]));
    for n in 1..=segs.len() {
        match module_file(files, crate_dir, &segs[..n]) {
            Some(f) => best = (n, Some(f)),
            None => break,
        }
    }
    best
}
