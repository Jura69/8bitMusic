// SPDX-License-Identifier: GPL-3.0-or-later

//! `no_allow_attributes`: no `allow(` in any attribute form (outer, inner, `cfg_attr`, inside
//! macro bodies), which clippy's `allow_attributes` cannot see. In expect-controlled zones
//! (`rt`, `codec`) every `#[expect(lint)]` is itself a violation unless an `[[exception]]`
//! names its item and lint.

use crate::Repo;
use crate::text_scan::{attributes, calls_word};
use crate::violation::Violation;
use crate::zones::classify;

const RULE: &str = "no_allow_attributes";

pub fn no_allow_attributes(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for (idx, f) in repo.rust.iter().enumerate() {
        let controlled = classify(&repo.manifest, &f.rel).is_ok_and(|z| {
            repo.manifest
                .meta
                .expect_controlled_zones
                .iter()
                .any(|n| n == z.name())
        });
        for a in attributes(&f.bare) {
            if calls_word(&a.body, "allow") {
                let what = format!("attribute `{}` chứa `allow(`", a.body.trim());
                let fix =
                    "dùng `#[expect(<lint>, reason = \"...\")]` ngoài zone RT/codec, hoặc sửa code";
                out.push(Violation::new(RULE, &f.rel, a.line, what, fix));
            }
            if !(controlled && calls_word(&a.body, "expect")) {
                continue;
            }
            let syn_attr = repo.syntax(idx).and_then(|s| {
                s.attrs
                    .iter()
                    .find(|x| x.line == a.line && x.name == "expect")
            });
            let Some(sa) = syn_attr else {
                let what = "`expect(` trong macro/`cfg_attr` ở zone kiểm soát expect".to_owned();
                out.push(Violation::new(
                    RULE,
                    &f.rel,
                    a.line,
                    what,
                    "viết `#[expect]` trực tiếp trên item",
                ));
                continue;
            };
            for lint in expect_lints(&sa.tokens) {
                let what = format!("`#[expect({lint})]` trên `{}` trong zone RT/codec", sa.item);
                let fix = "sửa code để không cần lint, hoặc PM khai `[[exception]]` có lý do";
                let v = Violation::new(RULE, &f.rel, a.line, what, fix);
                out.push(v.with_item(sa.item.clone()).with_lint(lint));
            }
        }
    }
    out
}

/// Lint paths listed in an `expect(...)` token string, excluding `reason = "..."`.
#[must_use]
pub fn expect_lints(tokens: &str) -> Vec<String> {
    let lints = tokens.find("reason").map_or(tokens, |p| &tokens[..p]);
    lints
        .split(',')
        .map(|t| t.chars().filter(|c| !c.is_whitespace()).collect::<String>())
        .filter(|t| !t.is_empty() && !t.starts_with("reason"))
        .collect()
}
