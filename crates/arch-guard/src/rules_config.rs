// SPDX-License-Identifier: GPL-3.0-or-later

//! `lint_config_intact`: the lint and build configuration that every other rule relies on
//! cannot be loosened quietly — workspace lint levels, members, per-crate `[lints]`, release
//! overflow checks, no stray `clippy.toml`/`.cargo/config*`, and the protected-path list.

use crate::Repo;
use crate::rules_config_files::{protected_list, stray_config_files};
use crate::violation::Violation;
use std::collections::BTreeSet;
use toml::Value;

const RULE: &str = "lint_config_intact";

pub(crate) fn v(path: &str, what: String, fix: &str) -> Violation {
    Violation::new(RULE, path, 1, what, fix)
}

pub fn lint_config_intact(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    let root_toml = match read_toml(repo, "Cargo.toml") {
        Ok(t) => t,
        Err(e) => return vec![v("Cargo.toml", e, "khôi phục Cargo.toml workspace")],
    };
    let cfg = &repo.manifest.lint_config;
    for (group, wanted) in [("rust", &cfg.rust), ("clippy", &cfg.clippy)] {
        for (lint, level) in wanted {
            let got = root_toml
                .get("workspace")
                .and_then(|w| w.get("lints"))
                .and_then(|l| l.get(group))
                .and_then(|g| g.get(lint));
            let got_level = got.and_then(|x| {
                x.as_str()
                    .or_else(|| x.get("level").and_then(Value::as_str))
            });
            if got_level != Some(level.as_str()) {
                let what = format!(
                    "[workspace.lints.{group}] {lint} = {got_level:?}, phải là \"{level}\""
                );
                out.push(v("Cargo.toml", what, "khôi phục mức lint tối thiểu"));
            }
        }
    }
    let members: BTreeSet<String> = root_toml
        .get("workspace")
        .and_then(|w| w.get("members"))
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let declared: BTreeSet<String> = repo
        .manifest
        .crates
        .iter()
        .map(|c| c.path.clone())
        .collect();
    if members != declared {
        let what = format!("workspace members {members:?} khác `[[crate]]` {declared:?}");
        out.push(v(
            "Cargo.toml",
            what,
            "thêm/bớt crate phải đi kèm `[[crate]]` trong architecture.toml",
        ));
    }
    let overflow = root_toml
        .get("profile")
        .and_then(|p| p.get("release"))
        .and_then(|r| r.get("overflow-checks"));
    if overflow.and_then(Value::as_bool) != Some(true) {
        out.push(v(
            "Cargo.toml",
            "profile.release.overflow-checks không bằng true".into(),
            "đặt lại true",
        ));
    }
    for c in &repo.manifest.crates {
        let rel = format!("{}/Cargo.toml", c.path);
        match read_toml(repo, &rel) {
            Err(e) => out.push(v(&rel, e, "khôi phục Cargo.toml của crate")),
            Ok(t) => out.extend(member_checks(&rel, &t)),
        }
    }
    out.extend(stray_config_files(repo));
    out.extend(protected_list(repo));
    out.extend(crate::rules_config_files::clippy_toml_entries(repo));
    out.extend(crate::rules_eslint::eslint_config(repo));
    out
}

fn read_toml(repo: &Repo, rel: &str) -> Result<Value, String> {
    let text = std::fs::read_to_string(repo.root.join(rel))
        .map_err(|e| format!("không đọc được {rel}: {e}"))?;
    toml::from_str::<Value>(&text).map_err(|e| format!("{rel} không hợp lệ: {e}"))
}

fn member_checks(rel: &str, t: &Value) -> Vec<Violation> {
    let mut out = Vec::new();
    let ws = t
        .get("lints")
        .and_then(|l| l.get("workspace"))
        .and_then(Value::as_bool);
    if ws != Some(true) {
        out.push(v(
            rel,
            "thiếu `[lints] workspace = true`".into(),
            "thêm `[lints] workspace = true`",
        ));
    }
    if t.get("package")
        .and_then(|p| p.get("autotests"))
        .and_then(Value::as_bool)
        == Some(false)
    {
        out.push(v(
            rel,
            "`autotests = false` tắt test tích hợp".into(),
            "bỏ `autotests = false`",
        ));
    }
    let mut targets: Vec<&Value> = t.get("lib").into_iter().collect();
    for key in ["bin", "test", "example", "bench"] {
        targets.extend(t.get(key).and_then(Value::as_array).into_iter().flatten());
    }
    if targets
        .iter()
        .any(|x| x.get("test").and_then(Value::as_bool) == Some(false))
    {
        out.push(v(
            rel,
            "target có `test = false`".into(),
            "bỏ `test = false`",
        ));
    }
    out
}
