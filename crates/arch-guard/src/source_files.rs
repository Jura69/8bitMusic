// SPDX-License-Identifier: GPL-3.0-or-later

use crate::code_text::{strip_comments, strip_comments_and_strings};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct SourceFile {
    pub rel: String,
    pub text: String,
    pub code: String,
    pub bare: String,
}

impl SourceFile {
    #[must_use]
    pub fn from_text(rel: &str, text: String) -> Self {
        let code = strip_comments(&text);
        let bare = strip_comments_and_strings(&text);
        Self {
            rel: rel.to_owned(),
            text,
            code,
            bare,
        }
    }

    #[must_use]
    pub fn line_count(&self) -> usize {
        let newlines = self.text.bytes().filter(|&b| b == b'\n').count();
        newlines + usize::from(!self.text.is_empty() && !self.text.ends_with('\n'))
    }
}

#[must_use]
pub fn list_all_files(root: &Path) -> Vec<String> {
    let mut files = git_ls_files(root).unwrap_or_else(|| walk(root));
    files.retain(|rel| root.join(rel).is_file());
    files.sort();
    files.dedup();
    files
}

#[must_use]
pub fn load_rust_files(root: &Path, all_files: &[String]) -> Vec<SourceFile> {
    all_files
        .iter()
        .filter(|rel| rel.ends_with(".rs"))
        .filter_map(|rel| {
            let text = fs::read_to_string(root.join(rel)).ok()?;
            Some(SourceFile::from_text(rel, text.replace("\r\n", "\n")))
        })
        .collect()
}

fn git_ls_files(root: &Path) -> Option<Vec<String>> {
    if !root.join(".git").exists() {
        return None;
    }
    let out = Command::new("git")
        .arg("-C")
        .arg(root)
        .args([
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    Some(
        text.split('\0')
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

fn walk(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if !matches!(name.as_str(), ".git" | "target" | "node_modules") {
                    stack.push(path);
                }
            } else if let Ok(rel) = path.strip_prefix(root) {
                out.push(rel.to_string_lossy().replace('\\', "/"));
            }
        }
    }
    out
}

#[must_use]
pub fn glob_match(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').collect();
    let segs: Vec<&str> = path.split('/').collect();
    match_segments(&pat, &segs)
}

fn match_segments(pat: &[&str], segs: &[&str]) -> bool {
    match pat.split_first() {
        None => segs.is_empty(),
        Some((&"**", rest)) => (0..=segs.len()).any(|skip| match_segments(rest, &segs[skip..])),
        Some((first, rest)) => segs
            .split_first()
            .is_some_and(|(seg, tail)| match_one(first, seg) && match_segments(rest, tail)),
    }
}

fn match_one(pat: &str, s: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pat.chars().collect(), s.chars().collect());
    let (mut pi, mut ti, mut star, mut mark) = (0usize, 0usize, None, 0usize);
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            mark = ti;
            pi += 1;
        } else if let Some(sp) = star {
            pi = sp + 1;
            mark += 1;
            ti = mark;
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}
