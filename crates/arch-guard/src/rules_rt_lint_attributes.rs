// SPDX-License-Identifier: GPL-3.0-or-later

//! Keeps the RT lint fence in place. `zone_lint_attributes`: every zone with `inner_attrs`
//! carries them verbatim (whitespace aside) as inner attributes of its `mod.rs`.
//! `rt_functions_marked`: every `[[rt_function]]` outside `rt/` still exists and is covered by
//! the RT deny block, either on the function or as an inner attribute of its file.

use crate::Repo;
use crate::text_scan::{attributes, token_lines};
use crate::violation::Violation;

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn zone_lint_attributes(repo: &Repo) -> Vec<Violation> {
    const RULE: &str = "zone_lint_attributes";
    let mut out = Vec::new();
    for z in repo
        .manifest
        .zones
        .iter()
        .filter(|z| !z.inner_attrs.is_empty())
    {
        let Some(krate) = repo.manifest.crate_rule(&z.krate) else {
            continue;
        };
        let dir = z.globs.iter().find_map(|g| g.strip_suffix("/**"));
        let Some(dir) = dir else {
            let what = format!(
                "zone `{}` có inner_attrs nhưng không có glob thư mục",
                z.name
            );
            let fix = "khai glob dạng `src/<zone>/**` cho zone có inner_attrs";
            out.push(Violation::new(
                RULE,
                crate::manifest::MANIFEST_REL,
                1,
                what,
                fix,
            ));
            continue;
        };
        let rel = format!("{}/{dir}/mod.rs", krate.path);
        let have: Vec<String> = repo
            .source(&rel)
            .map(|(_, f)| {
                attributes(&f.bare)
                    .into_iter()
                    .filter(|a| a.inner)
                    .map(|a| squash(&a.body))
                    .collect()
            })
            .unwrap_or_default();
        for want in &z.inner_attrs {
            if !have.contains(&squash(want)) {
                let what = format!(
                    "`{rel}` thiếu inner attribute của zone `{}`: #![{want}]",
                    z.name
                );
                let fix = "khôi phục nguyên văn khối lint của zone (architecture.toml inner_attrs)";
                out.push(Violation::new(RULE, &rel, 1, what, fix));
            }
        }
    }
    out
}

pub fn rt_functions_marked(repo: &Repo) -> Vec<Violation> {
    const RULE: &str = "rt_functions_marked";
    let block = squash(&repo.manifest.meta.rt_lint_block);
    let mut out = Vec::new();
    for f in &repo.manifest.rt_functions {
        let Some((idx, src)) = repo.source(&f.path) else {
            let what = format!("file của hàm RT `{}` không tồn tại", f.item);
            out.push(Violation::new(
                RULE,
                &f.path,
                1,
                what,
                "cập nhật [[rt_function]] theo vị trí mới",
            ));
            continue;
        };
        let exists = !token_lines(&src.bare, &format!("fn {}(", f.item)).is_empty()
            || !token_lines(&src.bare, &format!("fn {}<", f.item)).is_empty();
        if !exists {
            let what = format!("không thấy `fn {}` trong file", f.item);
            out.push(Violation::new(
                RULE,
                &f.path,
                1,
                what,
                "cập nhật [[rt_function]] theo tên mới",
            ));
            continue;
        }
        let file_level = attributes(&src.bare)
            .iter()
            .any(|a| a.inner && squash(&a.body) == block);
        let fn_level = repo.syntax(idx).is_some_and(|s| {
            s.attrs.iter().any(|a| {
                a.item.rsplit("::").next() == Some(f.item.as_str())
                    && a.name == "cfg_attr"
                    && format!("cfg_attr({})", squash(&a.tokens)) == block
            })
        });
        if !(file_level || fn_level) {
            let what = format!("hàm RT `{}` không nằm dưới khối deny RT", f.item);
            let fix = "gắn `#[cfg_attr(not(test), deny(...))]` (meta.rt_lint_block) lên hàm hoặc đầu file";
            out.push(Violation::new(RULE, &f.path, 1, what, fix).with_item(f.item.clone()));
        }
    }
    out
}
