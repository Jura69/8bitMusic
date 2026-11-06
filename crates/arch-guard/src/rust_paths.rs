// SPDX-License-Identifier: GPL-3.0-or-later

use crate::syntax_walker::Walker;
use syn::visit::Visit;
use syn::{Attribute, Visibility};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    Use,
    Expr,
    Macro,
}

#[derive(Debug, Clone)]
pub struct PathRef {
    pub segs: Vec<String>,
    pub line: usize,
    pub origin: Origin,
    pub glob: bool,
    pub rename: Option<String>,
    pub is_pub_use: bool,
    pub in_test: bool,
    pub inline_depth: usize,
}

#[derive(Debug, Clone)]
pub struct AttrRef {
    pub name: String,
    pub tokens: String,
    pub line: usize,
    pub inner: bool,
    pub item: String,
}

#[derive(Debug, Default)]
pub struct FileSyntax {
    pub paths: Vec<PathRef>,
    pub attrs: Vec<AttrRef>,
    pub pub_items: Vec<String>,
    pub test_ranges: Vec<(usize, usize)>,
}

impl FileSyntax {
    #[must_use]
    pub fn in_test(&self, line: usize) -> bool {
        self.test_ranges
            .iter()
            .any(|&(a, b)| (a..=b).contains(&line))
    }
}

#[must_use]
pub fn analyze(text: &str) -> Option<FileSyntax> {
    let file = syn::parse_file(text).ok()?;
    let mut v = Walker::default();
    for item in &file.items {
        if let Some((name, vis)) = item_name_vis(item)
            && !matches!(vis, Some(Visibility::Inherited))
        {
            v.out.pub_items.push(name);
        }
    }
    v.visit_file(&file);
    Some(v.into_syntax())
}

fn item_name_vis(item: &syn::Item) -> Option<(String, Option<&Visibility>)> {
    use syn::Item as I;
    let (id, vis) = match item {
        I::Fn(x) => (&x.sig.ident, &x.vis),
        I::Struct(x) => (&x.ident, &x.vis),
        I::Enum(x) => (&x.ident, &x.vis),
        I::Const(x) => (&x.ident, &x.vis),
        I::Static(x) => (&x.ident, &x.vis),
        I::Type(x) => (&x.ident, &x.vis),
        I::Trait(x) => (&x.ident, &x.vis),
        I::Mod(x) => (&x.ident, &x.vis),
        I::Union(x) => (&x.ident, &x.vis),
        I::Macro(x) => return x.ident.as_ref().map(|i| (i.to_string(), None)),
        _ => return None,
    };
    Some((id.to_string(), Some(vis)))
}

#[must_use]
pub fn is_test_attr(a: &Attribute) -> bool {
    if a.path().is_ident("test") {
        return true;
    }
    if !a.path().is_ident("cfg") {
        return false;
    }
    let t = a
        .meta
        .require_list()
        .map(|l| l.tokens.to_string())
        .unwrap_or_default();
    let t: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    t == "test" || t.starts_with("all(test") || t.contains(",test)") || t.contains("(test,")
}

#[must_use]
pub fn is_tracked_root(seg: &str) -> bool {
    seg == "crate" || seg == "super" || seg.starts_with("bitmusic_")
}
