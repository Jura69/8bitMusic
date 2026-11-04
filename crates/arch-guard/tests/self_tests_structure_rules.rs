// SPDX-License-Identifier: GPL-3.0-or-later

//! Self-tests for structural rules: zone membership, module layering (use trees, inline
//! paths, macro bodies, flat root re-exports, facades, `super::super`), `forbid(unsafe)`,
//! app output import confinement and stale exceptions.

pub mod support;

use bitmusic_arch_guard::exception_violations;
use support::{TempRepo, assert_clean, assert_red};

const LIB: &str = "crates/demo/src/lib.rs";
const LOW: &str = "crates/demo/src/low/mod.rs";

fn layered() -> TempRepo {
    let t = TempRepo::new();
    t.rs(
        LIB,
        "#![forbid(unsafe_code)]\nmod low;\nmod high;\npub use high::widget::*;\n",
    );
    t.rs(LOW, "pub fn base() {}\n");
    t.rs("crates/demo/src/high/mod.rs", "pub mod widget;\n");
    t.rs(
        "crates/demo/src/high/widget.rs",
        "pub struct Widget;\npub fn top() { crate::low::base(); }\n",
    );
    t
}

#[test]
fn zone_membership_red_for_unzoned_file_and_zone_named_like_child() {
    let t = layered();
    t.rs("crates/demo/src/stray.rs", "");
    t.rs("crates/demo/src/low/low.rs", "");
    t.rs("tools/orphan.rs", "");
    let v = t.raw("zone_membership", "");
    for p in [
        "crates/demo/src/stray.rs",
        "crates/demo/src/low/low.rs",
        "tools/orphan.rs",
    ] {
        assert_red(&v, "zone_membership", p);
    }
    assert_clean(&layered().raw("zone_membership", ""));
}

#[test]
fn module_layering_red_for_upward_use_inline_macro_and_flat_reexport() {
    for body in [
        "use crate::high::widget::top;\n",
        "pub fn f() { crate::high::widget::top(); }\n",
        "macro_rules! m { () => { crate::high::widget::top() }; }\n",
        "pub fn f() -> Vec<crate::Widget> { vec![] }\n",
    ] {
        let t = layered();
        t.rs(LOW, body);
        assert_red(&t.raw("module_layering", ""), "module_layering", LOW);
    }
    let t = layered();
    t.rs(
        LOW,
        "#[cfg(test)]\nmod tests { use crate::high::widget::top; }\n",
    );
    assert_clean(&t.raw("module_layering", ""));
    assert_clean(&layered().raw("module_layering", ""));
}

#[test]
fn module_layering_red_for_super_super_and_facade_paths() {
    let t = layered();
    t.rs(
        "crates/demo/src/high/widget.rs",
        "pub fn top() { super::super::low::base(); }\n",
    );
    assert_red(
        &t.raw("module_layering", ""),
        "module_layering",
        "crates/demo/src/high/widget.rs",
    );

    // Old flat module name kept as a root facade: allowed until the crate is relaid out.
    let t = layered();
    let path = "crates/demo/src/high/widget.rs";
    t.rs(LIB, "mod low;\nmod high;\npub use low::base_mod;\n");
    t.rs(LOW, "pub mod base_mod;\n");
    t.rs("crates/demo/src/low/base_mod.rs", "pub fn b() {}\n");
    t.rs(path, "pub fn top() { crate::base_mod::b(); }\n");
    assert_clean(&t.raw("module_layering", ""));
    assert_red(&facade_strict(&t), "module_layering", path);
}

fn facade_strict(t: &TempRepo) -> Vec<bitmusic_arch_guard::violation::Violation> {
    let mut repo = t.repo("");
    for c in &mut repo.manifest.crates {
        c.facade_paths_forbidden = true;
    }
    bitmusic_arch_guard::check(&repo, "module_layering")
}

#[test]
fn forbid_unsafe_red_when_root_lacks_attribute() {
    let t = layered();
    t.rs(LIB, "mod low;\nmod high;\n");
    assert_red(&t.raw("forbid_unsafe", ""), "forbid_unsafe", LIB);
    let t = layered();
    t.rs(
        "app/src-tauri/src/main.rs",
        "#![cfg_attr(x, y)]\n#![forbid( unsafe_code )]\nfn main() {}\n",
    );
    assert_clean(&t.raw("forbid_unsafe", ""));
}

#[test]
fn app_output_import_confined_to_bridge_zone() {
    let t = TempRepo::new();
    t.rs(
        "app/src-tauri/src/commands/out.rs",
        "use bitmusic_output_wasapi::list;\n",
    );
    let path = "app/src-tauri/src/commands/out.rs";
    assert_red(
        &t.raw("app_output_import_confined", ""),
        "app_output_import_confined",
        path,
    );
    let t = TempRepo::new();
    t.rs(
        "app/src-tauri/src/bridge/out.rs",
        "use bitmusic_output_wasapi::list;\n",
    );
    t.rs(
        path,
        "#[cfg(test)]\nmod t { use bitmusic_output_asio::x; }\n",
    );
    assert_clean(&t.raw("app_output_import_confined", ""));
}

#[test]
fn exception_still_needed_red_for_stale_exception_green_for_exact_match() {
    let t = layered();
    t.rs(LOW, "use crate::high::widget::top;\n");
    let exc = |item: &str| {
        format!(
            "[[exception]]\nrule = \"module_layering\"\npath = \"{LOW}\"\nitem = \"{item}\"\nreason = \"r\"\nremove_in = \"x\"\n"
        )
    };
    assert_clean(&exception_violations(&t.repo(&exc("high::widget"))));
    assert_clean(&t.after("module_layering", &exc("high::widget")));
    let stale = exception_violations(&t.repo(&exc("high::gone")));
    assert_red(&stale, "exception_still_needed", LOW);
}

#[test]
fn unparsable_file_is_a_violation_not_a_silent_skip() {
    let t = layered();
    t.rs(LOW, "use crate::high::widget::top;\n//! late inner doc\n");
    assert_red(&t.raw("module_layering", ""), "module_layering", LOW);
    assert_red(&t.raw("zone_membership", ""), "zone_membership", LOW);
}

#[test]
fn module_lookup_is_case_exact_on_case_insensitive_filesystems() {
    // `crate::High` must resolve through the root re-export, never to `src/high/mod.rs`
    // just because Windows reports `src/High/mod.rs` as existing.
    let t = layered();
    t.rs(
        LIB,
        "mod low;\nmod high;\npub use high::widget::Widget as High;\n",
    );
    t.rs(LOW, "pub fn f(_: crate::High) {}\n");
    assert_red(&t.raw("module_layering", ""), "module_layering", LOW);
}
