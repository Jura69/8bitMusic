// SPDX-License-Identifier: GPL-3.0-or-later

//! `crate_layering` over `cargo metadata`: workspace crates depend only on lower tiers, `dev`
//! crates are only dev-dependencies, engine-core's external deps stay inside its allowlist
//! (all targets, `cfg(windows)` included) and banned packages are not reachable transitively.

use crate::Repo;
use crate::manifest::Manifest;
use crate::violation::Violation;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::process::Command;

const RULE: &str = "crate_layering";

pub fn crate_layering(repo: &Repo) -> Vec<Violation> {
    match cargo_metadata(&repo.root) {
        Ok(meta) => check_metadata(&repo.manifest, &meta),
        Err(e) => vec![Violation::new(
            RULE,
            "Cargo.toml",
            1,
            e,
            "sửa workspace để `cargo metadata` chạy được",
        )],
    }
}

/// Runs `cargo metadata` (locked when a lockfile exists, offline for path-only temp trees).
pub fn cargo_metadata(root: &Path) -> Result<Value, String> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let mut cmd = Command::new(cargo);
    cmd.current_dir(root)
        .args(["metadata", "--format-version", "1"]);
    if root.join("Cargo.lock").is_file() && root.join(".git").exists() {
        cmd.arg("--locked");
    } else {
        cmd.arg("--offline");
    }
    let out = cmd
        .output()
        .map_err(|e| format!("không chạy được cargo metadata: {e}"))?;
    if !out.status.success() {
        return Err(format!(
            "cargo metadata lỗi: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ));
    }
    serde_json::from_slice(&out.stdout).map_err(|e| format!("JSON cargo metadata hỏng: {e}"))
}

fn tier_rank(tier: &str) -> u32 {
    tier.parse().unwrap_or(3)
}

/// Pure check over a parsed `cargo metadata` document (used by self-tests too).
#[must_use]
pub fn check_metadata(m: &Manifest, meta: &Value) -> Vec<Violation> {
    let mut out = Vec::new();
    let empty = Vec::new();
    let packages = meta["packages"].as_array().unwrap_or(&empty);
    let members: BTreeSet<&str> = meta["workspace_members"]
        .as_array()
        .unwrap_or(&empty)
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let mut id_to_name = BTreeMap::new();
    for p in packages {
        id_to_name.insert(
            p["id"].as_str().unwrap_or(""),
            p["name"].as_str().unwrap_or(""),
        );
    }
    for p in packages
        .iter()
        .filter(|p| members.contains(p["id"].as_str().unwrap_or("")))
    {
        let name = p["name"].as_str().unwrap_or("");
        let manifest_path = rel_manifest(meta, p);
        let Some(me) = m.crate_rule(name) else {
            continue;
        };
        for d in p["dependencies"].as_array().unwrap_or(&empty) {
            let dep = d["name"].as_str().unwrap_or("");
            let is_dev = d["kind"].as_str() == Some("dev");
            if let Some(other) = m.crate_rule(dep) {
                let lower = tier_rank(&other.tier) < tier_rank(&me.tier);
                let allowed = if is_dev {
                    other.tier == "dev" || dep == name || lower
                } else {
                    other.tier != "dev" && lower
                };
                if !allowed {
                    let what = if other.tier == "dev" {
                        format!("`{dep}` (tier dev) chỉ được là dev-dependency")
                    } else {
                        format!("tier {} phụ thuộc `{dep}` tier {}", me.tier, other.tier)
                    };
                    let fix =
                        "chỉ phụ thuộc crate tier thấp hơn; crate dev chỉ ở [dev-dependencies]";
                    out.push(Violation::new(RULE, &manifest_path, 1, what, fix).with_item(dep));
                }
            } else if let (Some(allow), false) = (&me.external_deps, is_dev)
                && !allow.iter().any(|a| a == dep)
            {
                let what = format!("`{name}` dùng dependency ngoài allowlist: `{dep}`");
                let fix = format!("engine-core chỉ được dùng {allow:?}");
                out.push(Violation::new(RULE, &manifest_path, 1, what, &fix).with_item(dep));
            }
        }
    }
    out.extend(transitive_bans(m, meta, &id_to_name));
    out
}

fn rel_manifest(meta: &Value, p: &Value) -> String {
    let ws = meta["workspace_root"]
        .as_str()
        .unwrap_or("")
        .replace('\\', "/");
    let mp = p["manifest_path"].as_str().unwrap_or("").replace('\\', "/");
    mp.strip_prefix(&format!("{ws}/")).unwrap_or(&mp).to_owned()
}

fn transitive_bans(m: &Manifest, meta: &Value, names: &BTreeMap<&str, &str>) -> Vec<Violation> {
    let empty = Vec::new();
    let mut edges: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for node in meta["resolve"]["nodes"].as_array().unwrap_or(&empty) {
        let from = names
            .get(node["id"].as_str().unwrap_or(""))
            .copied()
            .unwrap_or("");
        for d in node["deps"].as_array().unwrap_or(&empty) {
            let normal = d["dep_kinds"]
                .as_array()
                .unwrap_or(&empty)
                .iter()
                .any(|k| k["kind"].as_str() != Some("dev"));
            if normal {
                let to = names
                    .get(d["pkg"].as_str().unwrap_or(""))
                    .copied()
                    .unwrap_or("");
                edges.entry(from).or_default().push(to);
            }
        }
    }
    let mut out = Vec::new();
    for ban in &m.transitive_bans {
        for start in &ban.from {
            let mut stack = vec![start.as_str()];
            let mut seen = BTreeSet::new();
            while let Some(cur) = stack.pop() {
                for &next in edges.get(cur).unwrap_or(&Vec::new()) {
                    if !seen.insert(next) {
                        continue;
                    }
                    if ban.to.iter().any(|t| {
                        t.strip_suffix('*')
                            .map_or(t == next, |pre| next.starts_with(pre))
                    }) {
                        let what = format!("`{start}` phụ thuộc bắc cầu `{next}` ({})", ban.reason);
                        let v =
                            Violation::new(RULE, "Cargo.lock", 1, what, "cắt đường phụ thuộc này");
                        out.push(v.with_item(format!("{start}->{next}")));
                    }
                    stack.push(next);
                }
            }
        }
    }
    out
}
