// SPDX-License-Identifier: GPL-3.0-or-later

//! Resolves `crate::…` / `super::…` paths of one crate to the file that defines the target
//! module. Items re-exported flat at the crate root (`pub use m::{X}`, `pub use m::*`) are
//! mapped back to their defining module so `crate::X` lands in the right zone.

use crate::Repo;
use crate::manifest::CrateRule;
use crate::rust_paths::{Origin, PathRef};
use crate::zones::{deepest_module, module_file};
use std::collections::BTreeMap;

/// Result of resolving one path.
#[derive(Debug, Clone)]
pub struct Resolved {
    /// Repo-relative file of the deepest module the path names.
    pub file: String,
    /// Module segments of that file (empty = crate root).
    pub module: Vec<String>,
    /// The path's first segment is a crate-root name standing for a whole module (an old
    /// flat module name kept as a facade), not a flat re-exported item.
    pub via_facade: bool,
}

/// Name → full module path for everything the crate root re-exports or defines.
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

/// Number of leading `super` segments.
#[must_use]
pub fn leading_supers(segs: &[String]) -> usize {
    segs.iter().take_while(|s| *s == "super").count()
}

/// Resolves `p`, written in module `from`, to its target module file. Returns `None` for
/// paths that stay inside the current file (inline `mod` + `super`) or leave the crate.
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
