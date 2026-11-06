// SPDX-License-Identifier: GPL-3.0-or-later

use crate::Repo;
use crate::manifest::CrateRule;
use crate::rust_paths::{Origin, PathRef};
use crate::zones::{deepest_module, module_file};
use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub struct Resolved {
    pub file: String,
    pub module: Vec<String>,
    pub via_facade: bool,
}

#[must_use]
pub fn root_names(repo: &Repo, krate: &CrateRule) -> BTreeMap<String, Vec<String>> {
    let mut names = BTreeMap::new();
    let Some((idx, _)) =
        module_file(&repo.file_set, &krate.path, &[]).and_then(|r| repo.source(&r))
    else {
        return names;
    };
    let Some(syn) = repo.syntax(idx) else {
        return names;
    };
    for item in &syn.pub_items {
        names.insert(item.clone(), Vec::new());
    }
    for p in syn
        .paths
        .iter()
        .filter(|p| p.origin == Origin::Use && p.is_pub_use && !p.in_test)
    {
        let segs = strip_crate_prefix(&p.segs);
        if p.glob {
            let module_rel = module_file(&repo.file_set, &krate.path, &segs);
            let exported = module_rel
                .and_then(|r| repo.source(&r))
                .and_then(|(i, _)| repo.syntax(i));
            for name in exported.map(|s| s.pub_items.clone()).unwrap_or_default() {
                let mut full = segs.clone();
                full.push(name.clone());
                names.insert(name, full);
            }
        } else if let Some(last) = segs.last() {
            names.insert(
                p.rename.clone().unwrap_or_else(|| last.clone()),
                segs.clone(),
            );
        }
    }
    names
}

fn strip_crate_prefix(segs: &[String]) -> Vec<String> {
    match segs.first().map(String::as_str) {
        Some("crate" | "self") => segs[1..].to_vec(),
        _ => segs.to_vec(),
    }
}

#[must_use]
pub fn leading_supers(segs: &[String]) -> usize {
    segs.iter().take_while(|s| *s == "super").count()
}

#[must_use]
pub fn resolve(
    repo: &Repo,
    krate: &CrateRule,
    from: &[String],
    p: &PathRef,
    names: &BTreeMap<String, Vec<String>>,
) -> Option<Resolved> {
    let absolute: Vec<String> = match p.segs.first().map(String::as_str) {
        Some("crate") => p.segs[1..].to_vec(),
        Some("super") => {
            if p.inline_depth > 0 {
                return None;
            }
            let ups = leading_supers(&p.segs);
            let keep = from.len().checked_sub(ups)?;
            from[..keep].iter().chain(&p.segs[ups..]).cloned().collect()
        }
        _ => return None,
    };
    let (n, file) = deepest_module(&repo.file_set, &krate.path, &absolute);
    if n > 0 {
        return Some(Resolved {
            file: file?,
            module: absolute[..n].to_vec(),
            via_facade: false,
        });
    }
    let first = absolute.first()?;
    let Some(full) = names.get(first) else {
        return Some(Resolved {
            file: file?,
            module: Vec::new(),
            via_facade: false,
        });
    };
    let mut expanded = full.clone();
    expanded.extend(absolute[1..].iter().cloned());
    let (m, target) = deepest_module(&repo.file_set, &krate.path, &expanded);
    let via_facade = m >= full.len();
    Some(Resolved {
        file: target?,
        module: expanded[..m].to_vec(),
        via_facade,
    })
}
