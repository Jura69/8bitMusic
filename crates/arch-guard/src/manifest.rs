// SPDX-License-Identifier: GPL-3.0-or-later

use serde::Deserialize;
use std::collections::BTreeMap;

pub const MANIFEST_REL: &str = "crates/arch-guard/architecture.toml";

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub meta: Meta,
    #[serde(rename = "crate")]
    pub crates: Vec<CrateRule>,
    #[serde(rename = "zone", default)]
    pub zones: Vec<ZoneRule>,
    #[serde(rename = "forbidden_edge", default)]
    pub forbidden_edges: Vec<ForbiddenEdge>,
    #[serde(rename = "transitive_ban", default)]
    pub transitive_bans: Vec<TransitiveBan>,
    pub lint_config: LintConfig,
    #[serde(default)]
    pub tokens: BTreeMap<String, TokenRule>,
    #[serde(rename = "rt_function", default)]
    pub rt_functions: Vec<RtFunction>,
    #[serde(rename = "exception", default)]
    pub exceptions: Vec<Exception>,
    #[serde(rename = "eslint_expect", default)]
    pub eslint_expects: Vec<EslintExpect>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EslintExpect {
    pub sample: String,
    pub rule: String,
    pub contains: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub spdx: String,
    pub max_lines: usize,
    pub expect_controlled_zones: Vec<String>,
    pub token_scan_exclude: Vec<String>,
    pub rt_lint_block: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrateRule {
    pub name: String,
    pub path: String,
    pub tier: String,
    #[serde(rename = "unsafe")]
    pub unsafe_policy: String,
    #[serde(default)]
    pub external_deps: Option<Vec<String>>,
    #[serde(default)]
    pub facade_paths_forbidden: bool,
}

#[derive(Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ZoneRule {
    #[serde(rename = "crate")]
    pub krate: String,
    pub name: String,
    pub rank: u32,
    pub globs: Vec<String>,
    #[serde(default)]
    pub inner_attrs: Vec<String>,
    #[serde(default)]
    pub no_float: bool,
    #[serde(default)]
    pub test: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ForbiddenEdge {
    #[serde(rename = "crate")]
    pub krate: String,
    pub from: String,
    pub to: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransitiveBan {
    pub from: Vec<String>,
    pub to: Vec<String>,
    pub reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LintConfig {
    pub rust: BTreeMap<String, String>,
    pub clippy: BTreeMap<String, String>,
    pub protected_paths_file: String,
    pub protected_minimum: Vec<String>,
    #[serde(default)]
    pub clippy_toml_required: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TokenRule {
    #[serde(default)]
    pub forbidden: Vec<String>,
    #[serde(default)]
    pub scope: Vec<String>,
    #[serde(default)]
    pub allowed_files: Vec<String>,
    #[serde(default)]
    pub allowed_zones: Vec<String>,
    #[serde(default)]
    pub zones: Vec<String>,
    #[serde(default)]
    pub modules: Vec<String>,
    #[serde(default)]
    pub items: Vec<String>,
    #[serde(default)]
    pub required: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RtFunction {
    pub path: String,
    pub item: String,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Exception {
    pub rule: String,
    pub path: String,
    pub item: String,
    #[serde(default)]
    pub lint: Option<String>,
    pub reason: String,
    pub remove_in: String,
}
