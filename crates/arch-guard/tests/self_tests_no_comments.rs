// SPDX-License-Identifier: GPL-3.0-or-later

pub mod support;

use bitmusic_arch_guard::code_text::strip_comments_and_strings;
use bitmusic_arch_guard::rules_no_comments::rust_comment_violations;
use bitmusic_arch_guard::violation::render;
use support::{SPDX, TempRepo, assert_clean, assert_red};

const SPDX_LINE: &str = "// SPDX-License-Identifier: GPL-3.0-or-later";

fn violations(src: &str) -> Vec<bitmusic_arch_guard::violation::Violation> {
    let bare = strip_comments_and_strings(src);
    rust_comment_violations("crates/demo/src/low/a.rs", src, &bare, SPDX_LINE)
}

fn assert_rust_red(body: &str) {
    let src = format!("{SPDX}{body}");
    let v = violations(&src);
    assert!(
        !v.is_empty(),
        "expected a no_comments violation for:\n{src}"
    );
    assert!(
        v.iter().all(|x| x
            .to_string()
            .starts_with("[arch-guard:no_comments] crates/demo/src/low/a.rs:")),
        "{}",
        render(&v)
    );
}

fn assert_rust_green(src: &str) {
    let v = violations(src);
    assert!(
        v.is_empty(),
        "expected no violations for:\n{src}\n{}",
        render(&v)
    );
}

#[test]
fn every_comment_form_outside_the_exceptions_is_red() {
    for body in [
        "// own line\nfn a() {}\n",
        "fn a() {} // trailing\n",
        "/// outer doc\nfn a() {}\n",
        "//! inner doc\n",
        "/* block */\nfn a() {}\n",
        "/* outer /* nested */ still */\nfn a() {}\n",
        "/** block doc */\nfn a() {}\n",
        "/*! inner block doc */\n",
        "#[doc = \"x\"]\nfn a() {}\n",
        "#![doc = \"x\"]\n",
        "#[cfg_attr(test, doc = \"x\")]\nfn a() {}\n",
        "fn a() {}\n// SPDX-License-Identifier: GPL-3.0-or-later\n",
        "// SAFETY: nothing unsafe follows\nlet x = 1;\nunsafe { f() }\n",
        "/// # Safety\n/// caller upholds x\nfn plain() {}\n",
        "/// # Safety\n/// caller upholds x\npub(crate) unsafe fn narrow() {}\n",
        "/// Does a thing.\n///\n/// # Safety\n/// caller upholds x\npub unsafe fn f() {}\n",
        "const Q: [char; 2] = ['\\'','\"'];\n// hidden after an escaped quote\n",
    ] {
        assert_rust_red(body);
    }
}

#[test]
fn spdx_must_be_exactly_the_first_line() {
    let wrong = "// SPDX-License-Identifier: MIT\nfn a() {}\n";
    assert!(!violations(wrong).is_empty());
    let late = "\n// SPDX-License-Identifier: GPL-3.0-or-later\nfn a() {}\n";
    assert!(!violations(late).is_empty());
    assert_rust_green(&format!("{SPDX}fn a() {{}}\n"));
}

#[test]
fn safety_comments_directly_above_unsafe_code_are_green() {
    for body in [
        "// SAFETY: one line\nunsafe { f() }\n",
        "fn a() {\n    // SAFETY: first line\n    // continues here\n    unsafe { f() }\n}\n",
        "// SAFETY: binding\nlet x = unsafe { f() };\n",
        "// SAFETY: rustfmt split\nlet st =\n    unsafe { f() };\n",
        "// SAFETY: marker\nunsafe impl Send for S {}\n",
        "/// # Safety\n/// `p` must be valid.\n/// Second line.\n#[must_use]\npub unsafe fn f(p: *const u8) -> u8 { 0 }\n",
        "/// # Safety\n/// caller upholds x\npub const unsafe fn c() -> u8 { 0 }\n",
        "/// # Safety\n/// caller upholds x\npub unsafe extern \"C\" fn e() {}\n",
        "/// # Safety\n/// implementors uphold x\npub unsafe trait T {}\n",
    ] {
        assert_rust_green(&format!("{SPDX}{body}"));
    }
}

#[test]
fn comment_markers_inside_literals_and_lifetimes_are_green() {
    for body in [
        "const A: &str = \"http://x\";\n",
        "const B: &str = \"/* x */\";\n",
        "const C: &str = r#\"// x\"#;\n",
        "const D: &[u8] = b\"//\";\n",
        "const E: char = '/';\n",
        "fn f<'a>(x: &'a str) -> &'a str { x }\n",
        "const F: &str = \"#[doc = \\\"x\\\"]\";\n",
        "const Q: [char; 2] = ['\\'','\"'];\n",
    ] {
        assert_rust_green(&format!("{SPDX}{body}"));
    }
}

#[test]
fn css_and_svelte_style_comments_are_red_and_literals_green() {
    let t = TempRepo::new();
    t.write("app/src/app.css", "a { color: red; }\n/* note */\n");
    assert_red(&t.raw("no_comments", ""), "no_comments", "app/src/app.css");

    let t = TempRepo::new();
    let svelte = "<script lang=\"ts\">\n  let a = 1\n</script>\n\n<p>{a}</p>\n\n<style>\n  /* note */\n  p { color: red; }\n</style>\n";
    t.write("app/src/A.svelte", svelte);
    let v = t.raw("no_comments", "");
    assert_red(&v, "no_comments", "app/src/A.svelte");
    assert!(v[0].line == 8, "{}", render(&v));

    let t = TempRepo::new();
    t.write(
        "app/src/app.css",
        "a { background: url(http://x/y.png); }\nb::after { content: \"/*\"; }\n",
    );
    t.write(
        "app/src/B.svelte",
        "<p>x</p>\n<style>\n  p { content: '/* no */'; }\n</style>\n",
    );
    t.write(
        "app/src/C.svelte",
        "<script lang=\"ts\">\n  const css = `<style> /* inside a template literal */ </style>`\n</script>\n<p>{css}</p>\n",
    );
    assert_clean(&t.raw("no_comments", ""));
}

#[test]
fn rust_files_in_the_tree_are_checked_by_the_rule() {
    let t = TempRepo::new();
    t.rs("crates/demo/src/low/a.rs", "/// doc\npub fn a() {}\n");
    assert_red(
        &t.raw("no_comments", ""),
        "no_comments",
        "crates/demo/src/low/a.rs",
    );
    t.rs("crates/demo/src/low/a.rs", "pub fn a() {}\n");
    assert_clean(&t.raw("no_comments", ""));
}
