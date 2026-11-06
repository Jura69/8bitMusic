// SPDX-License-Identifier: GPL-3.0-or-later

use crate::Repo;
use crate::code_text::line_of;
use crate::violation::Violation;
use crate::zones::{ZoneKind, classify};

const RULE: &str = "lossless_no_float";

pub fn lossless_no_float(repo: &Repo) -> Vec<Violation> {
    let rule = repo.manifest.token("lossless_no_float");
    let mut out = Vec::new();
    for (idx, f) in repo.rust.iter().enumerate() {
        let Ok(z) = classify(&repo.manifest, &f.rel) else {
            continue;
        };
        let guarded = repo
            .manifest
            .zones
            .iter()
            .any(|zz| zz.krate == z.krate.name && zz.no_float);
        if !guarded || z.is_test() {
            continue;
        }
        if let ZoneKind::Declared(zone) = z.kind
            && zone.no_float
        {
            for line in float_literal_lines(&f.bare) {
                let what = format!("literal số thực trong zone lossless `{}`", zone.name);
                let fix = "giữ đường lossless ở số nguyên; xử lý float/lossy trong zone `lossy`";
                out.push(Violation::new(RULE, &f.rel, line, what, fix).with_item("float literal"));
            }
            for tok in &rule.forbidden {
                for line in word_lines(&f.bare, tok) {
                    let what = format!("kiểu số thực `{tok}` trong zone lossless `{}`", zone.name);
                    let fix =
                        "giữ đường lossless ở số nguyên; xử lý float/lossy trong zone `lossy`";
                    out.push(Violation::new(RULE, &f.rel, line, what, fix).with_item(tok.clone()));
                }
            }
        }
        if !rule.allowed_zones.iter().any(|n| n == z.name()) {
            for (line, alias) in float_aliases(&f.bare, &rule.forbidden) {
                let what = format!(
                    "alias số thực `{alias}` ngoài zone {:?}",
                    rule.allowed_zones
                );
                let fix = "khai alias float trong zone được phép hoặc dùng kiểu nguyên";
                out.push(Violation::new(RULE, &f.rel, line, what, fix).with_item(alias));
            }
        }
        let caller_ok =
            z.name() == "lossy" || z.kind == ZoneKind::Root || rule.allowed_files.contains(&f.rel);
        if caller_ok {
            continue;
        }
        let Some(syn) = repo.syntax(idx) else {
            continue;
        };
        let call = syn.paths.iter().find(|p| {
            !p.in_test
                && p.segs.first().is_some_and(|s| s == "crate")
                && p.segs.get(1).is_some_and(|s| s == "lossy")
        });
        if let Some(p) = call {
            let what = format!("gọi `{}` ngoài các file được phép", p.segs.join("::"));
            let fix = format!("chỉ {:?} được dùng zone lossy", rule.allowed_files);
            out.push(Violation::new(RULE, &f.rel, p.line, what, &fix).with_item("crate::lossy"));
        }
    }
    out
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[must_use]
pub fn word_lines(text: &str, word: &str) -> Vec<usize> {
    let b = text.as_bytes();
    let mut lines = Vec::new();
    let mut from = 0usize;
    while let Some(p) = text.get(from..).and_then(|t| t.find(word)) {
        let (start, end) = (from + p, from + p + word.len());
        let before = start == 0
            || !b.get(start - 1).copied().is_some_and(is_ident)
            || literal_suffix(b, start);
        let after = !b.get(end).copied().is_some_and(is_ident);
        if before && after {
            lines.push(line_of(text, start));
        }
        from = end;
    }
    lines.dedup();
    lines
}

fn literal_suffix(b: &[u8], start: usize) -> bool {
    let mut k = start;
    while k > 0 && b.get(k - 1) == Some(&b'_') {
        k -= 1;
    }
    k > 0 && b.get(k - 1).is_some_and(u8::is_ascii_digit)
}

#[must_use]
pub fn float_literal_lines(text: &str) -> Vec<usize> {
    let b = text.as_bytes();
    let mut lines = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let starts_number = b.get(i).is_some_and(u8::is_ascii_digit)
            && (i == 0
                || !b
                    .get(i - 1)
                    .copied()
                    .is_some_and(|c| is_ident(c) || c == b'.'));
        if !starts_number {
            i += 1;
            continue;
        }
        let mut j = i;
        while b.get(j).is_some_and(|c| c.is_ascii_digit() || *c == b'_') {
            j += 1;
        }
        if b.get(j) == Some(&b'.') && b.get(j + 1).is_some_and(u8::is_ascii_digit) {
            lines.push(line_of(text, i));
        }
        i = j.max(i + 1);
    }
    lines.dedup();
    lines
}

#[must_use]
pub fn float_aliases(text: &str, banned: &[String]) -> Vec<(usize, String)> {
    let mut out = Vec::new();
    for line in word_lines(text, "type") {
        let Some(src) = text.lines().nth(line - 1) else {
            continue;
        };
        let Some(pos) = src.find("type") else {
            continue;
        };
        let decl: String = src
            .get(pos + 4..)
            .unwrap_or("")
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        let Some((name, rhs)) = decl.split_once('=') else {
            continue;
        };
        let rhs = rhs.trim_end_matches(';');
        if banned.iter().any(|t| t == rhs) {
            out.push((line, name.to_owned()));
        }
    }
    out
}
