// SPDX-License-Identifier: GPL-3.0-or-later

//! Line/token rules over raw source text: SPDX header, file length, `forbid(unsafe_code)`
//! at crate roots, `#[path]`/`include!`, shared-mode tokens and `catch_unwind` in decode.

use crate::Repo;
use crate::source_files::glob_match;
use crate::text_scan::{attributes, string_literals_on_line, token_lines};
use crate::violation::Violation;
use crate::zones::{ZoneKind, classify, module_file};

pub fn spdx_header(repo: &Repo) -> Vec<Violation> {
    let want = repo.manifest.meta.spdx.as_str();
    repo.rust
        .iter()
        .filter(|f| f.text.lines().next().map(str::trim_end) != Some(want))
        .map(|f| {
            let what = format!("dòng 1 không phải `{want}`");
            Violation::new(
                "spdx_header",
                &f.rel,
                1,
                what,
                "đặt đúng dòng SPDX ở dòng 1",
            )
        })
        .collect()
}

pub fn file_length(repo: &Repo) -> Vec<Violation> {
    let max = repo.manifest.meta.max_lines;
    repo.rust
        .iter()
        .filter(|f| f.line_count() > max)
        .map(|f| {
            let what = format!("{} dòng (giới hạn {max})", f.line_count());
            let fix = format!("tách `{}` thành submodule theo trách nhiệm", f.rel);
            Violation::new("file_length", &f.rel, max + 1, what, &fix)
        })
        .collect()
}

pub fn forbid_unsafe(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for c in repo
        .manifest
        .crates
        .iter()
        .filter(|c| c.unsafe_policy == "forbid")
    {
        let root_file = module_file(&repo.file_set, &c.path, &[]);
        let found = root_file
            .as_deref()
            .and_then(|rel| repo.source(rel))
            .is_some_and(|(_, f)| {
                attributes(&f.bare).iter().any(|a| {
                    let body: String = a.body.chars().filter(|ch| !ch.is_whitespace()).collect();
                    a.inner && body == "forbid(unsafe_code)"
                })
            });
        if !found {
            let path = root_file.unwrap_or_else(|| format!("{}/src/lib.rs", c.path));
            let what = format!(
                "crate `{}` (unsafe = \"forbid\") thiếu `#![forbid(unsafe_code)]`",
                c.name
            );
            let fix = "thêm `#![forbid(unsafe_code)]` ở crate root";
            out.push(Violation::new("forbid_unsafe", &path, 1, what, fix));
        }
    }
    out
}

pub fn no_path_or_include(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for f in &repo.rust {
        let Ok(z) = classify(&repo.manifest, &f.rel) else {
            continue;
        };
        if !z.in_crate.starts_with("src/") || z.kind == ZoneKind::Implicit {
            continue;
        }
        for a in attributes(&f.bare) {
            let head = a.body.trim_start();
            let is_path = head.strip_prefix("path").is_some_and(|rest| {
                rest.trim_start().starts_with('=') || rest.trim_start().starts_with('(')
            });
            if is_path {
                let target = string_literals_on_line(&f.code, a.line).into_iter().next();
                let what = "dùng `#[path]` để nạp module ngoài cây thư mục".to_owned();
                let fix = "khai báo module bình thường trong `mod.rs` của zone";
                let v = Violation::new("no_path_or_include", &f.rel, a.line, what, fix);
                out.push(v.with_item(target.unwrap_or_default()));
            }
        }
        for (mac, rs_only) in [("include!(", false), ("include_str!(", true)] {
            for line in token_lines(&f.bare, mac) {
                let arg = string_literals_on_line(&f.code, line).into_iter().next();
                // Reading a `.rs` file as text in a test zone loads no code; `include!` and
                // `#[path]` stay banned everywhere in `src/`.
                if rs_only && (z.is_test() || !arg.as_deref().is_some_and(|a| a.ends_with(".rs"))) {
                    continue;
                }
                let what = format!("`{mac}` nạp mã nguồn ngoài hệ module");
                let fix = "khai báo module bằng `mod` thay vì include";
                let v = Violation::new("no_path_or_include", &f.rel, line, what, fix);
                out.push(v.with_item(arg.unwrap_or_default()));
            }
        }
    }
    out
}

pub fn shared_mode_confined(repo: &Repo) -> Vec<Violation> {
    let mut out = Vec::new();
    for rule_name in ["shared_mode", "wasapi_raw_silence"] {
        let rule = repo.manifest.token(rule_name);
        for f in &repo.rust {
            let in_scope =
                rule.scope.is_empty() || rule.scope.iter().any(|g| glob_match(g, &f.rel));
            if !in_scope || repo.token_exempt(&f.rel) || rule.allowed_files.contains(&f.rel) {
                continue;
            }
            for token in &rule.forbidden {
                for line in token_lines(&f.code, token) {
                    let what = format!("token cấm `{token}` (shared mode / chuyển đổi mẫu)");
                    let fix = if rule.allowed_files.is_empty() {
                        "không dùng token này trong phạm vi đã khai".to_owned()
                    } else {
                        format!("chỉ được dùng trong {}", rule.allowed_files.join(", "))
                    };
                    let v = Violation::new("shared_mode_confined", &f.rel, line, what, &fix);
                    out.push(v.with_item(token.clone()));
                }
            }
        }
    }
    out
}

pub fn decode_catch_unwind(repo: &Repo) -> Vec<Violation> {
    let rule = repo.manifest.token("decode_catch_unwind");
    let mut out = Vec::new();
    for f in &repo.rust {
        let Ok(z) = classify(&repo.manifest, &f.rel) else {
            continue;
        };
        if !rule.zones.iter().any(|n| n == z.name()) {
            continue;
        }
        let calls: Vec<usize> = rule
            .forbidden
            .iter()
            .flat_map(|t| token_lines(&f.bare, t))
            .collect();
        let guarded = rule
            .required
            .iter()
            .all(|t| !token_lines(&f.bare, t).is_empty());
        if let (Some(&line), false) = (calls.iter().min(), guarded) {
            let what = format!(
                "gọi {} mà file không có {}",
                rule.forbidden.join("/"),
                rule.required.join("/")
            );
            let fix = "bọc mỗi lần đọc packet trong `catch_unwind(AssertUnwindSafe(..))`";
            out.push(Violation::new(
                "decode_catch_unwind",
                &f.rel,
                line,
                what,
                fix,
            ));
        }
    }
    out
}
