// SPDX-License-Identifier: GPL-3.0-or-later

//! Self-tests for `lossless_no_float`: float words in a `no_float` zone, float aliases outside
//! the allowed zones and calls into `crate::lossy` from unlisted files are red.

pub mod support;

use bitmusic_arch_guard::violation::Violation;
use bitmusic_arch_guard::{Repo, check};
use support::{TempRepo, assert_clean, assert_red};

fn guarded(t: &TempRepo) -> Vec<Violation> {
    let mut repo: Repo = t.repo("");
    for z in repo
        .manifest
        .zones
        .iter_mut()
        .filter(|z| z.name == "low" || z.name == "decode")
    {
        z.no_float = true;
    }
    check(&repo, "lossless_no_float")
}

#[test]
fn float_words_red_in_no_float_zone_but_not_in_comments_strings_or_idents() {
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/low/pack.rs",
        "pub fn f(x: i32) -> i32 { let _y = x as f64; x }\n",
    );
    assert_red(
        &guarded(&t),
        "lossless_no_float",
        "crates/demo/src/low/pack.rs",
    );
    t.rs(
        "crates/demo/src/low/pack.rs",
        "// f32 in a comment\nconst S: &str = \"f64\";\nfn f32_free(f32x: u8) {}\n",
    );
    t.rs(
        "crates/demo/src/high/vol.rs",
        "pub fn db(x: f32) -> f32 { x * 2.0 }\n",
    );
    assert_clean(&guarded(&t));
}

#[test]
fn float_alias_red_outside_allowed_zones() {
    let t = TempRepo::new();
    t.rs("crates/demo/src/store/s.rs", "pub type Sample = f32;\n");
    assert_red(
        &guarded(&t),
        "lossless_no_float",
        "crates/demo/src/store/s.rs",
    );
    t.rs("crates/demo/src/store/s.rs", "pub type Sample = i32;\n");
    t.rs("crates/demo/src/high/h.rs", "pub type Gain = f64;\n");
    assert_clean(&guarded(&t));
}

#[test]
fn lossy_calls_only_from_listed_files() {
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/decode/other.rs",
        "pub fn f() { crate::lossy::q::go(); }\n",
    );
    assert_red(
        &guarded(&t),
        "lossless_no_float",
        "crates/demo/src/decode/other.rs",
    );
    t.rs(
        "crates/demo/src/decode/other.rs",
        "#[cfg(test)]\nmod t { fn f() { crate::lossy::q::go(); } }\n",
    );
    t.rs(
        "crates/demo/src/decode/dispatch.rs",
        "use crate::lossy::q::go;\n",
    );
    assert_clean(&guarded(&t));
}
