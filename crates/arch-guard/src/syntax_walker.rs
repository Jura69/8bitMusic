// SPDX-License-Identifier: GPL-3.0-or-later

//! `syn` visitor behind [`crate::rust_paths::analyze`]: tracks the enclosing item path,
//! inline `mod` depth and test-only scopes while collecting paths and attributes.

use crate::macro_paths::scan_macro_tokens;
use crate::rust_paths::{AttrRef, FileSyntax, Origin, PathRef, is_test_attr, is_tracked_root};
use proc_macro2::Span;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, UseTree, Visibility};

fn line(span: Span) -> usize {
    span.start().line
}

#[derive(Default)]
pub struct Walker {
    pub out: FileSyntax,
    items: Vec<String>,
    tests: usize,
    inline: usize,
}

impl Walker {
    #[must_use]
    pub fn into_syntax(self) -> FileSyntax {
        self.out
    }

    fn scoped(
        &mut self,
        name: String,
        item: &impl Spanned,
        attrs: &[Attribute],
        f: impl FnOnce(&mut Self),
    ) {
        let test = attrs.iter().any(is_test_attr);
        if test {
            let span = item.span();
            self.out.test_ranges.push((line(span), span.end().line));
        }
        self.items.push(name);
        self.tests += usize::from(test);
        f(self);
        self.tests -= usize::from(test);
        self.items.pop();
    }

    fn push_path(&mut self, segs: Vec<String>, line: usize, origin: Origin) {
        self.record(segs, line, origin, (false, None, false));
    }

    /// Records one path; `useinfo` = `(glob, rename, is_pub_use)`.
    fn record(&mut self, segs: Vec<String>, line: usize, origin: Origin, useinfo: UseInfo) {
        let (glob, rename, is_pub_use) = useinfo;
        let (in_test, inline_depth) = (self.tests > 0, self.inline);
        #[rustfmt::skip]
        let p = PathRef { segs, line, origin, glob, rename, is_pub_use, in_test, inline_depth };
        self.out.paths.push(p);
    }

    fn use_tree(&mut self, prefix: &mut Vec<String>, tree: &UseTree, is_pub: bool, ln: usize) {
        let (segs, glob, rename) = match tree {
            UseTree::Path(p) => {
                prefix.push(p.ident.to_string());
                self.use_tree(prefix, &p.tree, is_pub, ln);
                prefix.pop();
                return;
            }
            UseTree::Group(g) => {
                for t in &g.items {
                    self.use_tree(prefix, t, is_pub, ln);
                }
                return;
            }
            UseTree::Name(n) => (with(prefix, n.ident.to_string()), false, None),
            UseTree::Rename(r) => {
                let rename = Some(r.rename.to_string());
                (with(prefix, r.ident.to_string()), false, rename)
            }
            UseTree::Glob(_) => (prefix.clone(), true, None),
        };
        self.record(segs, ln, Origin::Use, (glob, rename, is_pub));
    }
}

type UseInfo = (bool, Option<String>, bool);

fn with(prefix: &[String], last: String) -> Vec<String> {
    let mut v = prefix.to_vec();
    v.push(last);
    v
}

impl<'ast> Visit<'ast> for Walker {
    fn visit_item_mod(&mut self, i: &'ast syn::ItemMod) {
        let inline = usize::from(i.content.is_some());
        self.inline += inline;
        self.scoped(i.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_item_mod(s, i)
        });
        self.inline -= inline;
    }
    fn visit_item_fn(&mut self, i: &'ast syn::ItemFn) {
        self.scoped(i.sig.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_item_fn(s, i)
        });
    }
    fn visit_item_impl(&mut self, i: &'ast syn::ItemImpl) {
        let name = match &*i.self_ty {
            syn::Type::Path(tp) => tp.path.segments.last().map(|s| s.ident.to_string()),
            _ => None,
        };
        let name = name.unwrap_or_else(|| "impl".to_owned());
        self.scoped(name, i, &i.attrs, |s| visit::visit_item_impl(s, i));
    }
    fn visit_impl_item_fn(&mut self, i: &'ast syn::ImplItemFn) {
        self.scoped(i.sig.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_impl_item_fn(s, i)
        });
    }
    fn visit_item_struct(&mut self, i: &'ast syn::ItemStruct) {
        self.scoped(i.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_item_struct(s, i)
        });
    }
    fn visit_item_enum(&mut self, i: &'ast syn::ItemEnum) {
        self.scoped(i.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_item_enum(s, i)
        });
    }
    fn visit_item_const(&mut self, i: &'ast syn::ItemConst) {
        self.scoped(i.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_item_const(s, i)
        });
    }
    fn visit_item_static(&mut self, i: &'ast syn::ItemStatic) {
        self.scoped(i.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_item_static(s, i)
        });
    }
    fn visit_item_trait(&mut self, i: &'ast syn::ItemTrait) {
        self.scoped(i.ident.to_string(), i, &i.attrs, |s| {
            visit::visit_item_trait(s, i)
        });
    }
    fn visit_attribute(&mut self, a: &'ast Attribute) {
        let name = a
            .path()
            .segments
            .iter()
            .map(|s| s.ident.to_string())
            .collect::<Vec<_>>();
        let tokens = a
            .meta
            .require_list()
            .map(|l| l.tokens.to_string())
            .unwrap_or_default();
        self.out.attrs.push(AttrRef {
            name: name.join("::"),
            tokens,
            line: line(a.pound_token.span),
            inner: matches!(a.style, syn::AttrStyle::Inner(_)),
            item: self.items.join("::"),
        });
        visit::visit_attribute(self, a);
    }
    fn visit_item_use(&mut self, i: &'ast syn::ItemUse) {
        let is_pub = !matches!(i.vis, Visibility::Inherited);
        let test = i.attrs.iter().any(is_test_attr);
        if test {
            self.out
                .test_ranges
                .push((line(i.span()), i.span().end().line));
        }
        self.tests += usize::from(test);
        self.use_tree(&mut Vec::new(), &i.tree, is_pub, line(i.use_token.span));
        self.tests -= usize::from(test);
        i.attrs.iter().for_each(|a| self.visit_attribute(a));
    }
    fn visit_path(&mut self, p: &'ast syn::Path) {
        let segs: Vec<String> = p.segments.iter().map(|s| s.ident.to_string()).collect();
        if segs.len() > 1 && p.leading_colon.is_none() && is_tracked_root(&segs[0]) {
            self.push_path(segs, line(p.span()), Origin::Expr);
        }
        visit::visit_path(self, p);
    }
    fn visit_macro(&mut self, m: &'ast syn::Macro) {
        for (segs, ln) in scan_macro_tokens(m.tokens.clone()) {
            self.push_path(segs, ln, Origin::Macro);
        }
        visit::visit_macro(self, m);
    }
}
