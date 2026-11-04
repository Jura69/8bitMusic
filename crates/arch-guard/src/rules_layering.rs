// SPDX-License-Identifier: GPL-3.0-or-later

//! Zone rules: every `.rs` belongs to exactly one zone; `crate::`/`super::` paths only point
//! to lower-ranked zones (or stay in their own); only allowed app zones import
//! `bitmusic_output_*`.

use crate::Repo;
use crate::module_resolver::{leading_supers, resolve, root_names};
use crate::source_files::glob_match;
use crate::violation::Violation;
use crate::zones::{ZoneKind, classify, module_path};
use std::collections::BTreeSet;
use std::path::Path;

pub fn zone_membership(repo: &Repo) -> Vec<Violation> {
    let mut out = unparsable(repo, "zone_membership");
    for f in &repo.rust {
        match classify(&repo.manifest, &f.rel) {
            Err(why) => {
                let what = format!("file {why}");
                let fix = "thêm glob vào đúng một `[[zone]]` hoặc chuyển file vào thư mục zone";
                out.push(Violation::new("zone_membership", &f.rel, 1, what, fix));
            }
            Ok(z) => {
                let ZoneKind::Declared(zone) = z.kind else {
                    continue;
                };
                let p = Path::new(&z.in_crate);
                let stem = p.file_stem().and_then(|s| s.to_str());
                let parent = p
                    .parent()
                    .and_then(Path::file_name)
                    .and_then(|s| s.to_str());
                if stem == Some(zone.name.as_str()) && parent == Some(zone.name.as_str()) {
                    let what = format!("zone `{}` trùng tên module con `{}`", zone.name, f.rel);
                    let fix = "đổi tên zone hoặc module (E0255 / clippy::module_inception)";
                    out.push(Violation::new("zone_membership", &f.rel, 1, what, fix));
                }
            }
        }
    }
    out
}

pub fn module_layering(repo: &Repo) -> Vec<Violation> {
    const RULE: &str = "module_layering";
    let mut out = unparsable(repo, RULE);
    let mut seen = BTreeSet::new();
    for (idx, f) in repo.rust.iter().enumerate() {
        let Ok(src) = classify(&repo.manifest, &f.rel) else {
            continue;
        };
        let ZoneKind::Declared(sz) = src.kind else {
            continue;
        };
        if sz.test {
            continue;
        }
        let (Some(syn), Some(from)) = (repo.syntax(idx), module_path(&src.in_crate)) else {
            continue;
        };
        let names = root_names(repo, src.krate);
        for p in syn.paths.iter().filter(|p| !p.in_test) {
            if leading_supers(&p.segs) > 1 {
                let what = "`super::super` đi ngược hai tầng module".to_owned();
                let v = Violation::new(
                    RULE,
                    &f.rel,
                    p.line,
                    what,
                    "dùng đường `crate::<zone>::<module>`",
                );
                out.push(v.with_item("super::super"));
                continue;
            }
            let Some(r) = resolve(repo, src.krate, &from, p, &names) else {
                continue;
            };
            let item = r.module.join("::");
            if r.via_facade && src.krate.facade_paths_forbidden {
                let what = format!(
                    "đường `{}` đi qua tên facade ở crate root",
                    p.segs.join("::")
                );
                let fix = "dùng đường zone `crate::<zone>::<module>`";
                if seen.insert((f.rel.clone(), format!("facade:{item}"))) {
                    out.push(
                        Violation::new(RULE, &f.rel, p.line, what, fix).with_item(item.clone()),
                    );
                }
                continue;
            }
            let Ok(tz) = classify(&repo.manifest, &r.file) else {
                continue;
            };
            let ZoneKind::Declared(tz) = tz.kind else {
                continue;
            };
            let forbidden = repo
                .manifest
                .forbidden_edges
                .iter()
                .any(|e| e.krate == src.krate.name && e.from == sz.name && e.to == tz.name);
            let ok = tz.name == sz.name || (tz.rank < sz.rank && !forbidden);
            if !ok && seen.insert((f.rel.clone(), item.clone())) {
                let what = format!(
                    "zone `{}` (rank {}) dùng `{}` thuộc zone `{}` (rank {})",
                    sz.name, sz.rank, item, tz.name, tz.rank
                );
                let fix =
                    "chỉ phụ thuộc zone rank thấp hơn; chuyển kiểu dùng chung xuống zone thấp";
                out.push(Violation::new(RULE, &f.rel, p.line, what, fix).with_item(item));
            }
        }
    }
    out
}

pub fn app_output_import_confined(repo: &Repo) -> Vec<Violation> {
    let rule = repo.manifest.token("app_output");
    let mut out = Vec::new();
    for (idx, f) in repo.rust.iter().enumerate() {
        if !rule.scope.iter().any(|g| glob_match(g, &f.rel)) {
            continue;
        }
        let Ok(z) = classify(&repo.manifest, &f.rel) else {
            continue;
        };
        if z.is_test() || rule.allowed_zones.iter().any(|n| n == z.name()) {
            continue;
        }
        let Some(syn) = repo.syntax(idx) else {
            continue;
        };
        let hit = syn.paths.iter().filter(|p| !p.in_test).find(|p| {
            p.segs
                .first()
                .is_some_and(|s| rule.forbidden.iter().any(|pre| s.starts_with(pre)))
        });
        if let Some(p) = hit {
            let what = format!("zone `{}` import `{}`", z.name(), p.segs.join("::"));
            let fix = format!(
                "chỉ zone {:?} được dùng backend output; gọi qua bridge",
                rule.allowed_zones
            );
            let v = Violation::new("app_output_import_confined", &f.rel, p.line, what, &fix);
            out.push(v.with_item("bitmusic_output_*"));
        }
    }
    out
}

/// Files `syn` cannot parse would silently skip every syntax-based rule (fail-open), so each
/// one is itself a violation.
#[must_use]
pub fn unparsable(repo: &Repo, rule: &'static str) -> Vec<Violation> {
    (0..repo.rust.len())
        .filter(|&i| repo.syntax(i).is_none())
        .map(|i| {
            let what =
                "file không parse được bằng syn; rule dựa trên cú pháp không kiểm được".to_owned();
            Violation::new(
                rule,
                &repo.rust[i].rel,
                1,
                what,
                "sửa cú pháp (inner attribute/doc phải ở đầu file)",
            )
        })
        .collect()
}
