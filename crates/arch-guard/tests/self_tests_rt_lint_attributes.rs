// SPDX-License-Identifier: GPL-3.0-or-later

//! Self-tests for the RT lint fence: the zone `mod.rs` keeps its inner deny block, every
//! `[[rt_function]]` stays under the deny block, and `clippy.toml` keeps its RT entries.

pub mod support;

use bitmusic_arch_guard::rules_config_files::clippy_toml_entries;
use bitmusic_arch_guard::violation::Violation;
use bitmusic_arch_guard::{Repo, check};
use support::{TempRepo, assert_clean, assert_red};

const BLOCK: &str =
    "cfg_attr(not(test), deny(clippy::indexing_slicing, clippy::disallowed_methods))";
const RT_MOD: &str = "crates/demo/src/rt/mod.rs";
const CODEC: &str = "crates/demo/src/low/pack.rs";

fn with_rt_attrs(t: &TempRepo, extra: &str) -> Repo {
    let mut repo = t.repo(extra);
    for z in repo.manifest.zones.iter_mut().filter(|z| z.name == "rt") {
        z.inner_attrs = vec![BLOCK.to_owned()];
    }
    repo
}

fn zone_attrs(t: &TempRepo) -> Vec<Violation> {
    check(&with_rt_attrs(t, ""), "zone_lint_attributes")
}

#[test]
fn zone_lint_attributes_red_when_block_loses_a_lint() {
    let t = TempRepo::new();
    t.rs(RT_MOD, "#![cfg_attr(\n    not(test),\n    deny(clippy::indexing_slicing, clippy::disallowed_methods)\n)]\npub mod ring;\n");
    assert_clean(&zone_attrs(&t));
    t.rs(
        RT_MOD,
        "#![cfg_attr(not(test), deny(clippy::indexing_slicing))]\npub mod ring;\n",
    );
    assert_red(&zone_attrs(&t), "zone_lint_attributes", RT_MOD);
}

const RT_FN: &str = "[[rt_function]]\npath = \"crates/demo/src/low/pack.rs\"\nitem = \"pack\"\n";

fn rt_fns(t: &TempRepo) -> Vec<Violation> {
    check(&t.repo(RT_FN), "rt_functions_marked")
}

#[test]
fn rt_functions_marked_accepts_file_or_function_level_block() {
    let t = TempRepo::new();
    t.rs(
        CODEC,
        &format!("#![{BLOCK}]\npub fn pack(b: &mut [u8]) {{}}\n"),
    );
    assert_clean(&rt_fns(&t));
    t.rs(
        CODEC,
        &format!("#[{BLOCK}]\npub fn pack(b: &mut [u8]) {{}}\npub fn other() {{}}\n"),
    );
    assert_clean(&rt_fns(&t));
}

#[test]
fn rt_functions_marked_red_for_missing_block_function_or_file() {
    let t = TempRepo::new();
    t.rs(CODEC, "pub fn pack(b: &mut [u8]) {}\n");
    assert_red(&rt_fns(&t), "rt_functions_marked", CODEC);
    t.rs(CODEC, &format!("#![{BLOCK}]\npub fn renamed() {{}}\n"));
    assert_red(&rt_fns(&t), "rt_functions_marked", CODEC);
    std::fs::remove_file(t.root.join(CODEC)).expect("rm");
    assert_red(&rt_fns(&t), "rt_functions_marked", CODEC);
}

#[test]
fn clippy_toml_must_keep_required_rt_entries() {
    let t = TempRepo::new();
    t.write(
        "clippy.toml",
        "disallowed-methods = [\n  { path = \"std::vec::Vec::new\", reason = \"r\" },\n]\n",
    );
    let mut repo = t.repo("");
    repo.manifest.lint_config.clippy_toml_required = vec!["std::vec::Vec::new".into()];
    assert_clean(&clippy_toml_entries(&repo));
    repo.manifest
        .lint_config
        .clippy_toml_required
        .push("std::boxed::Box::new".into());
    assert_red(
        &clippy_toml_entries(&repo),
        "lint_config_intact",
        "clippy.toml",
    );
}
