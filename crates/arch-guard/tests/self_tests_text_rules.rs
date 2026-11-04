// SPDX-License-Identifier: GPL-3.0-or-later

//! Self-tests (red on a seeded violation, green on the clean variant) for the text and
//! token rules: SPDX, length, allow/expect, `#[path]`/include, shared-mode tokens, DDL and
//! `catch_unwind` in decode.

pub mod support;

use support::{SPDX, TempRepo, assert_clean, assert_red};

const LIB: &str = "crates/demo/src/lib.rs";

#[test]
fn spdx_header_red_without_header_green_with_it() {
    let t = TempRepo::new();
    t.write("crates/demo/src/low/a.rs", "pub fn a() {}\n");
    assert_red(
        &t.raw("spdx_header", ""),
        "spdx_header",
        "crates/demo/src/low/a.rs",
    );
    t.rs("crates/demo/src/low/a.rs", "pub fn a() {}\n");
    assert_clean(&t.raw("spdx_header", ""));
}

#[test]
fn file_length_red_at_201_lines_green_at_200() {
    let t = TempRepo::new();
    t.write(
        "crates/demo/src/low/big.rs",
        &format!("{SPDX}{}", "//\n".repeat(200)),
    );
    assert_red(
        &t.raw("file_length", ""),
        "file_length",
        "crates/demo/src/low/big.rs",
    );
    t.write(
        "crates/demo/src/low/big.rs",
        &format!("{SPDX}{}", "//\n".repeat(199)),
    );
    assert_clean(&t.raw("file_length", ""));
}

#[test]
fn no_allow_attributes_catches_outer_inner_cfg_attr_and_macro_forms() {
    for body in [
        "#[allow(dead_code)]\nfn a() {}\n",
        "#![allow(dead_code)]\n",
        "#![cfg_attr(test, allow(dead_code))]\n",
        "macro_rules! m { () => { #[allow(unused)] fn x() {} }; }\n",
    ] {
        let t = TempRepo::new();
        t.rs("crates/demo/src/low/a.rs", body);
        let path = "crates/demo/src/low/a.rs";
        assert_red(
            &t.raw("no_allow_attributes", ""),
            "no_allow_attributes",
            path,
        );
    }
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/low/a.rs",
        "#[expect(dead_code, reason = \"x, y\")]\nfn a() {}\n",
    );
    assert_clean(&t.raw("no_allow_attributes", ""));
}

#[test]
fn expect_in_rt_zone_needs_exact_item_and_lint_exception() {
    let t = TempRepo::new();
    let body = "pub struct S;\nimpl S {\n    #[expect(clippy::too_many_arguments, reason = \"r\")]\n    pub fn new() {}\n}\n";
    t.rs("crates/demo/src/rt/ctx.rs", body);
    let raw = t.raw("no_allow_attributes", "");
    assert_red(&raw, "no_allow_attributes", "crates/demo/src/rt/ctx.rs");
    assert_eq!(raw[0].item.as_deref(), Some("S::new"));
    assert_eq!(raw[0].lint.as_deref(), Some("clippy::too_many_arguments"));
    let exc = |item: &str| {
        format!(
            "[[exception]]\nrule = \"no_allow_attributes\"\npath = \"crates/demo/src/rt/ctx.rs\"\nitem = \"{item}\"\nlint = \"clippy::too_many_arguments\"\nreason = \"r\"\nremove_in = \"x\"\n"
        )
    };
    assert_clean(&t.after("no_allow_attributes", &exc("S::new")));
    assert_red(
        &t.after("no_allow_attributes", &exc("S::other")),
        "no_allow_attributes",
        "crates/demo/src/rt/ctx.rs",
    );
}

#[test]
fn no_path_or_include_red_for_path_attr_include_and_rs_include_str() {
    for body in [
        "#[path = \"other.rs\"]\nmod other;\n",
        "include!(\"gen.rs\");\n",
        "const S: &str = include_str!(\"code.rs\");\n",
    ] {
        let t = TempRepo::new();
        t.rs(LIB, body);
        assert_red(&t.raw("no_path_or_include", ""), "no_path_or_include", LIB);
    }
    let t = TempRepo::new();
    t.rs(LIB, "const S: &str = include_str!(\"data.json\");\n");
    t.rs(
        "crates/demo/src/tests.rs",
        "const B: &str = include_str!(\"../build.rs\");\n",
    );
    assert_clean(&t.raw("no_path_or_include", ""));
}

#[test]
fn shared_mode_tokens_only_in_allowed_files_and_raw_fill_in_scope() {
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/high/out.rs",
        "let m = ShareMode::EventsShared;\n",
    );
    t.rs(
        "crates/demo/src/high/flags.rs",
        "const F: u32 = AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM;\n",
    );
    t.rs(
        "crates/demo/src/low/silence.rs",
        "fn s(d: &mut [u8]) { d.fill( 0x69 ); }\n",
    );
    let v = t.raw("shared_mode_confined", "");
    for p in [
        "crates/demo/src/high/out.rs",
        "crates/demo/src/high/flags.rs",
        "crates/demo/src/low/silence.rs",
    ] {
        assert_red(&v, "shared_mode_confined", p);
    }
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/shared/allowed.rs",
        "let m = ShareMode::EventsShared;\n// AUTOCONVERTPCM in a comment\n",
    );
    t.rs(
        "crates/demo/src/high/silence.rs",
        "fn s(d: &mut [u8]) { d.fill(0x69); }\n",
    );
    assert_clean(&t.raw("shared_mode_confined", ""));
}

#[test]
fn ddl_confined_to_store_zone_and_ignores_rust_lookalikes() {
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/high/q.rs",
        "const Q: &str = \"create\n  virtual table t using fts5(x)\";\n",
    );
    t.rs(
        "crates/demo/src/low/m.rs",
        "fn m(c: &C) { c.pragma_update(None, \"user_version\", 3); }\n",
    );
    let v = t.raw("ddl_confined", "");
    assert_red(&v, "ddl_confined", "crates/demo/src/high/q.rs");
    assert_red(&v, "ddl_confined", "crates/demo/src/low/m.rs");
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/store/s.rs",
        "const Q: &str = \"CREATE TABLE t(x)\";\n",
    );
    t.rs("crates/demo/src/high/q.rs", "fn f(index: usize) { drop(index); }\n#[cfg(test)]\nmod tests { const Q: &str = \"DROP TABLE t\"; }\n");
    assert_clean(&t.raw("ddl_confined", ""));
}

#[test]
fn decode_zone_packet_reads_need_catch_unwind() {
    let t = TempRepo::new();
    t.rs(
        "crates/demo/src/decode/d.rs",
        "fn f(r: &mut R) { let _ = r.next_packet(); }\n",
    );
    assert_red(
        &t.raw("decode_catch_unwind", ""),
        "decode_catch_unwind",
        "crates/demo/src/decode/d.rs",
    );
    let body = "fn f(r: &mut R) { let _ = catch_unwind(AssertUnwindSafe(|| r.next_packet())); }\n";
    t.rs("crates/demo/src/decode/d.rs", body);
    t.rs(
        "crates/demo/src/high/h.rs",
        "fn f(r: &mut R) { let _ = r.next_packet(); }\n",
    );
    assert_clean(&t.raw("decode_catch_unwind", ""));
}
