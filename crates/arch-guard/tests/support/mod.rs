// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_arch_guard::manifest::Manifest;
use bitmusic_arch_guard::violation::Violation;
use bitmusic_arch_guard::{Repo, check, check_with_exceptions};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

pub const SPDX: &str = "// SPDX-License-Identifier: GPL-3.0-or-later\n";

pub struct TempRepo {
    pub root: PathBuf,
}

impl TempRepo {
    pub fn new() -> Self {
        static N: AtomicUsize = AtomicUsize::new(0);
        let n = N.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("arch-guard-self-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("create temp repo");
        Self { root }
    }

    pub fn write(&self, rel: &str, content: &str) -> &Self {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        fs::write(path, content).expect("write file");
        self
    }

    pub fn rs(&self, rel: &str, body: &str) -> &Self {
        self.write(rel, &format!("{SPDX}{body}"))
    }

    pub fn repo(&self, extra_manifest: &str) -> Repo {
        let text = format!("{BASE_MANIFEST}\n{extra_manifest}");
        Repo::with_manifest(&self.root, Manifest::parse(&text))
    }

    pub fn raw(&self, rule: &str, extra: &str) -> Vec<Violation> {
        check(&self.repo(extra), rule)
    }

    pub fn after(&self, rule: &str, extra: &str) -> Vec<Violation> {
        check_with_exceptions(&self.repo(extra), rule)
    }
}

impl Default for TempRepo {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TempRepo {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

pub fn assert_red(v: &[Violation], rule: &str, path: &str) {
    let hit = v.iter().find(|x| x.path == path);
    let shown = v
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let hit =
        hit.unwrap_or_else(|| panic!("{rule}: expected a violation in {path}, got:\n{shown}"));
    let msg = hit.to_string();
    assert!(
        msg.starts_with(&format!("[arch-guard:{rule}] {path}:")),
        "{msg}"
    );
    assert!(
        msg.contains(" Sửa: ") && msg.contains("architecture.toml ["),
        "{msg}"
    );
}

pub fn assert_clean(v: &[Violation]) {
    let shown = v
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(v.is_empty(), "expected no violations, got:\n{shown}");
}

const BASE_MANIFEST: &str = include_str!("base_manifest.toml");
