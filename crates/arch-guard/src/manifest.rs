// SPDX-License-Identifier: GPL-3.0-or-later

//! Typed view of `crates/arch-guard/architecture.toml`, the single source of zone, rank,
//! token, RT-function and exception rules. Loading validates the manifest itself so a
//! malformed rule file fails loudly instead of silently checking nothing.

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

/// One rule that `eslint --print-config <sample>` must report as an error, with fragments its
/// options must contain (the frontend import boundary is enforced by ESLint, checked here).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EslintExpect {
    /// Sample file relative to `app/`, e.g. `src/lib/stores/library.svelte.ts`.
    pub sample: String,
    pub rule: String,
    pub contains: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meta {
    pub spdx: String,
    pub max_lines: usize,
    /// Zone names whose `#[expect]` attributes must each be listed as an exception.
    pub expect_controlled_zones: Vec<String>,
    /// Paths (globs) excluded from token scans because they define the tokens.
    pub token_scan_exclude: Vec<String>,
    /// Body of the RT deny attribute (`cfg_attr(not(test), deny(...))`) required on every
    /// `[[rt_function]]`, either on the function or as an inner attribute of its file.
    pub rt_lint_block: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CrateRule {
    pub name: String,
    pub path: String,
    /// `"0"`, `"1"`, `"2"` or `"dev"`.
    pub tier: String,
    #[serde(rename = "unsafe")]
    pub unsafe_policy: String,
    #[serde(default)]
    pub external_deps: Option<Vec<String>>,
    /// After a relayout, internal paths through old flat facade names are violations.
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
    /// Globs relative to the crate directory.
    pub globs: Vec<String>,
    #[serde(default)]
    pub inner_attrs: Vec<String>,
    #[serde(default)]
    pub no_float: bool,
    /// Test-only zone: exempt from layering, DDL and import-confinement rules.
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
    /// Package names; a trailing `*` matches a prefix.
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
    /// Paths that must stay listed in the root `clippy.toml` disallowed-* tables.
    #[serde(default)]
    pub clippy_toml_required: Vec<String>,
}

/// Generic token rule; each rule reads only the fields it documents in `architecture.toml`.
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
    /// Zone names the rule applies to.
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
