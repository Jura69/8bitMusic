// SPDX-License-Identifier: GPL-3.0-or-later

//! `ddl_confined`: schema DDL and migration statements (`CREATE/ALTER/DROP … TABLE|INDEX|
//! TRIGGER|VIEW`, `PRAGMA user_version`, `pragma_update`, `include_str!` of `.sql`) live only
//! in the library `store` zone. Matching is case-insensitive and spans line breaks; test
//! zones and `#[cfg(test)]` items are exempt.

use crate::Repo;
use crate::text_scan::{string_literals_on_line, token_lines};
use crate::violation::Violation;
use crate::zones::classify;

const RULE: &str = "ddl_confined";
const VERBS: [&str; 3] = ["CREATE", "ALTER", "DROP"];
const MODIFIERS: [&str; 4] = ["VIRTUAL", "UNIQUE", "TEMP", "TEMPORARY"];
const OBJECTS: [&str; 4] = ["TABLE", "INDEX", "TRIGGER", "VIEW"];

pub fn ddl_confined(repo: &Repo) -> Vec<Violation> {
    let rule = repo.manifest.token("ddl");
    let mut out = Vec::new();
    for (idx, f) in repo.rust.iter().enumerate() {
        if repo.token_exempt(&f.rel) {
            continue;
        }
        let Ok(z) = classify(&repo.manifest, &f.rel) else {
            continue;
        };
        let allowed = rule
            .allowed_zones
            .iter()
            .any(|a| a == &format!("{}:{}", z.krate.name, z.name()));
        if z.is_test() || allowed {
            continue;
        }
        let in_test = |line: usize| repo.syntax(idx).is_some_and(|s| s.in_test(line));
        for (phrase, line) in find_ddl(&f.code) {
            if !in_test(line) {
                let what = format!("câu lệnh schema `{phrase}` ngoài zone store");
                let fix = format!("chuyển DDL/migration vào zone {:?}", rule.allowed_zones);
                out.push(Violation::new(RULE, &f.rel, line, what, &fix).with_item(phrase));
            }
        }
    }
    out
}

/// `(normalized phrase, line)` for every DDL/migration construct in `code`.
#[must_use]
pub fn find_ddl(code: &str) -> Vec<(String, usize)> {
    let words = words(code);
    // A following word only continues the phrase when separated by whitespace alone, so
    // Rust such as `drop(index)` never reads as `DROP INDEX`.
    let next_is = |j: usize, set: &[&str]| {
        words
            .get(j)
            .is_some_and(|(n, _, ws)| *ws && set.contains(&n.as_str()))
    };
    let mut out = Vec::new();
    for (i, (w, line, _)) in words.iter().enumerate() {
        if VERBS.contains(&w.as_str()) {
            let mut j = i + 1;
            while next_is(j, &MODIFIERS) {
                j += 1;
            }
            if next_is(j, &OBJECTS) {
                out.push((format!("{w} {}", words[j].0), *line));
            }
        } else if w == "PRAGMA" && next_is(i + 1, &["USER_VERSION"]) {
            out.push(("PRAGMA user_version".to_owned(), *line));
        } else if w == "PRAGMA_UPDATE" {
            out.push(("pragma_update".to_owned(), *line));
        }
    }
    for line in token_lines(code, "include_str!(") {
        let sql = string_literals_on_line(code, line)
            .into_iter()
            .any(|a| a.to_ascii_lowercase().ends_with(".sql"));
        if sql {
            out.push(("include_str!(.sql)".to_owned(), line));
        }
    }
    out
}

/// Upper-cased identifier-like words with their 1-based line and whether only whitespace
/// separates them from the previous word.
fn words(code: &str) -> Vec<(String, usize, bool)> {
    let mut out = Vec::new();
    let (mut line, mut cur_line) = (1usize, 1usize);
    let (mut cur, mut gap_ws) = (String::new(), true);
    for c in code.chars() {
        if c.is_ascii_alphanumeric() || c == '_' {
            if cur.is_empty() {
                cur_line = line;
            }
            cur.push(c.to_ascii_uppercase());
            continue;
        }
        if !cur.is_empty() {
            out.push((std::mem::take(&mut cur), cur_line, gap_ws));
            gap_ws = true;
        }
        gap_ws &= c.is_whitespace();
        if c == '\n' {
            line += 1;
        }
    }
    if !cur.is_empty() {
        out.push((cur, cur_line, gap_ws));
    }
    out
}
