// SPDX-License-Identifier: GPL-3.0-or-later

//! `tauri_command_registration`: every Tauri command appears in all five places the IPC
//! boundary needs — `#[tauri::command]` fn, `generate_handler!`, `build.rs`
//! `ALLOWED_COMMANDS`, capability `allow-<name>` and `invoke('<name>')` in `commands.ts`.

use crate::Repo;
use crate::rules_app::{APP_DIR, read_json};
use crate::text_scan::token_lines;
use crate::violation::Violation;
use std::collections::BTreeSet;

pub fn tauri_command_registration(repo: &Repo) -> Vec<Violation> {
    let mut sources: Vec<(String, BTreeSet<String>)> = Vec::new();
    let mut fns = BTreeSet::new();
    let mut handler = BTreeSet::new();
    for (idx, f) in repo.rust.iter().enumerate() {
        if !f.rel.starts_with(&format!("{APP_DIR}/src/")) {
            continue;
        }
        if let Some(s) = repo.syntax(idx) {
            let tagged = s.attrs.iter().filter(|a| a.name == "tauri::command");
            fns.extend(tagged.map(|a| a.item.rsplit("::").next().unwrap_or(&a.item).to_owned()));
        }
        if let Some(p) = f.bare.find("generate_handler!") {
            let body = &f.bare[p..];
            let (open, close) = (body.find('[').unwrap_or(0), body.find(']').unwrap_or(0));
            let names = body.get(open + 1..close).unwrap_or("").split(',');
            handler.extend(
                names
                    .filter_map(|n| n.trim().rsplit("::").next().map(str::to_owned))
                    .filter(|n| !n.is_empty()),
            );
        }
    }
    sources.push(("#[tauri::command]".into(), fns));
    sources.push(("generate_handler!".into(), handler));
    sources.push(("build.rs ALLOWED_COMMANDS".into(), allowed_commands(repo)));
    sources.push(("capabilities allow-*".into(), capability_commands(repo)));
    sources.push((
        "app/src/lib/api/commands.ts invoke".into(),
        ts_invokes(repo),
    ));
    let all: BTreeSet<String> = sources
        .iter()
        .flat_map(|(_, s)| s.iter().cloned())
        .collect();
    let mut out = Vec::new();
    for name in all {
        let missing: Vec<&str> = sources
            .iter()
            .filter(|(_, s)| !s.contains(&name))
            .map(|(l, _)| l.as_str())
            .collect();
        if !missing.is_empty() {
            let what = format!("command `{name}` thiếu ở: {}", missing.join(", "));
            let fix = "khai báo đủ 5 nơi: hàm #[tauri::command], generate_handler!, ALLOWED_COMMANDS, capability allow-<tên>, invoke trong commands.ts";
            out.push(Violation::new(
                "tauri_command_registration",
                &format!("{APP_DIR}/src/main.rs"),
                1,
                what,
                fix,
            ));
        }
    }
    out
}

fn allowed_commands(repo: &Repo) -> BTreeSet<String> {
    let Some((_, f)) = repo.source(&format!("{APP_DIR}/build.rs")) else {
        return BTreeSet::new();
    };
    let Some(start) = f.code.find("ALLOWED_COMMANDS") else {
        return BTreeSet::new();
    };
    let rest = &f.code[start..];
    let body = rest
        .find("&[")
        .and_then(|o| rest[o..].find("];").map(|c| &rest[o..o + c]))
        .unwrap_or("");
    body.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

fn capability_commands(repo: &Repo) -> BTreeSet<String> {
    let dir = format!("{APP_DIR}/capabilities/");
    let mut out = BTreeSet::new();
    for rel in repo
        .files
        .iter()
        .filter(|r| r.starts_with(&dir) && r.ends_with(".json"))
    {
        let Some(json) = read_json(repo, rel) else {
            continue;
        };
        for p in json["permissions"].as_array().into_iter().flatten() {
            let id = p
                .as_str()
                .or_else(|| p["identifier"].as_str())
                .unwrap_or("");
            if let Some(cmd) = id.strip_prefix("allow-") {
                out.insert(cmd.replace('-', "_"));
            }
        }
    }
    out
}

fn ts_invokes(repo: &Repo) -> BTreeSet<String> {
    let rel = "app/src/lib/api/commands.ts";
    let text = std::fs::read_to_string(repo.root.join(rel)).unwrap_or_default();
    let mut out = BTreeSet::new();
    for line in token_lines(&text, "invoke") {
        let Some(src) = text.lines().nth(line - 1) else {
            continue;
        };
        let mut rest = src;
        while let Some(p) = rest.find("invoke") {
            rest = &rest[p + "invoke".len()..];
            let mut tail = rest.trim_start();
            if tail.starts_with('<') {
                let mut depth = 0i32;
                let end = tail.char_indices().find(|&(_, c)| {
                    depth += i32::from(c == '<') - i32::from(c == '>');
                    depth == 0
                });
                tail = end.map_or("", |(i, _)| &tail[i + 1..]).trim_start();
            }
            let Some(args) = tail.strip_prefix('(') else {
                continue;
            };
            let args = args.trim_start();
            let Some(q) = args
                .chars()
                .next()
                .filter(|c| matches!(c, '\'' | '"' | '`'))
            else {
                continue;
            };
            if let Some(end) = args[1..].find(q) {
                out.insert(args[1..=end].to_owned());
            }
        }
    }
    out
}
