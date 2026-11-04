// SPDX-License-Identifier: GPL-3.0-or-later

//! Part of `lint_config_intact`: the frontend import boundary (`lib/api → lib/stores →
//! lib/components`, Tauri only in `lib/api`) lives in `app/eslint.config.js`. This asks ESLint
//! itself (`--print-config`) which rules are effective for one sample file per directory, so
//! a flat-config override that silently replaces options turns red. Without `node_modules`
//! the check is mandatory on Windows (CI installs them) and skipped with a warning elsewhere.

use crate::Repo;
use crate::manifest::EslintExpect;
use crate::violation::Violation;
use serde_json::Value;
use std::collections::BTreeMap;
use std::process::Command;

const RULE: &str = "lint_config_intact";
const CONFIG: &str = "app/eslint.config.js";

pub fn eslint_config(repo: &Repo) -> Vec<Violation> {
    let expects = &repo.manifest.eslint_expects;
    if expects.is_empty() {
        return Vec::new();
    }
    let app = repo.root.join("app");
    let eslint = app.join("node_modules/eslint/bin/eslint.js");
    if !eslint.is_file() {
        if cfg!(windows) {
            let what = "app/node_modules chưa cài nên không kiểm được cấu hình ESLint".to_owned();
            return vec![Violation::new(
                RULE,
                CONFIG,
                1,
                what,
                "chạy `npm ci` trong app/",
            )];
        }
        eprintln!("arch-guard: bỏ qua kiểm ESLint vì thiếu app/node_modules (không phải Windows)");
        return Vec::new();
    }
    let mut by_sample: BTreeMap<&str, Vec<&EslintExpect>> = BTreeMap::new();
    for e in expects {
        by_sample.entry(e.sample.as_str()).or_default().push(e);
    }
    let mut out = Vec::new();
    for (sample, group) in by_sample {
        let printed = Command::new("node")
            .current_dir(&app)
            .arg(&eslint)
            .args(["--print-config", sample])
            .output();
        let cfg = printed
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| serde_json::from_slice::<Value>(&o.stdout).ok());
        match cfg {
            Some(cfg) => out.extend(eslint_problems(sample, &cfg, &group)),
            None => {
                let what = format!("`eslint --print-config {sample}` thất bại");
                out.push(Violation::new(
                    RULE,
                    CONFIG,
                    1,
                    what,
                    "sửa eslint.config.js để ESLint chạy được",
                ));
            }
        }
    }
    out
}

fn is_error(level: &Value) -> bool {
    level == 2 || level == "error"
}

/// Problems with one sample's printed config against its expectations (pure; self-tested).
#[must_use]
pub fn eslint_problems(sample: &str, cfg: &Value, expects: &[&EslintExpect]) -> Vec<Violation> {
    let mut problems = Vec::new();
    let opts = &cfg["linterOptions"];
    if opts["noInlineConfig"] != true || !is_error(&opts["reportUnusedDisableDirectives"]) {
        problems.push(format!(
            "{sample}: linterOptions phải có noInlineConfig = true và reportUnusedDisableDirectives = error"
        ));
    }
    for e in expects {
        let rule = &cfg["rules"][e.rule.as_str()];
        if !is_error(&rule[0]) {
            problems.push(format!("{sample}: rule `{}` không ở mức error", e.rule));
            continue;
        }
        let text = rule.to_string();
        for frag in e.contains.iter().filter(|f| !text.contains(f.as_str())) {
            problems.push(format!("{sample}: rule `{}` thiếu `{frag}`", e.rule));
        }
    }
    problems
        .into_iter()
        .map(|what| {
            let fix = "khôi phục object ESLint của thư mục này (mỗi thư mục đúng một object)";
            Violation::new(RULE, CONFIG, 1, what, fix)
        })
        .collect()
}
