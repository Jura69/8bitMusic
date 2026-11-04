// SPDX-License-Identifier: GPL-3.0-or-later

//! `syn` does not parse macro bodies, so paths written inside `macro_rules!` arms or macro
//! calls (`vec![crate::x::Y]`, `assert!(super::f())`) are recovered from raw tokens.

use crate::rust_paths::is_tracked_root;
use proc_macro2::{Spacing, TokenStream, TokenTree};

enum Tok {
    Ident(String, usize),
    /// `::` (two joint colons).
    PathSep,
    Dollar,
    Other,
}

/// Every `root::a::b…` sequence in `tokens` whose root is tracked (`crate`, `super`,
/// `bitmusic_*`), skipping `$crate`. Returns `(segments, line)`.
#[must_use]
pub fn scan_macro_tokens(tokens: TokenStream) -> Vec<(Vec<String>, usize)> {
    let mut flat = Vec::new();
    flatten(tokens, &mut flat);
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < flat.len() {
        let Tok::Ident(root, line) = &flat[i] else {
            i += 1;
            continue;
        };
        let after_dollar = i > 0 && matches!(flat[i - 1], Tok::Dollar);
        let after_sep = i > 0 && matches!(flat[i - 1], Tok::PathSep);
        if after_dollar || after_sep || !is_tracked_root(root) {
            i += 1;
            continue;
        }
        let mut segs = vec![root.clone()];
        let mut j = i + 1;
        while let (Some(Tok::PathSep), Some(Tok::Ident(seg, _))) = (flat.get(j), flat.get(j + 1)) {
            segs.push(seg.clone());
            j += 2;
        }
        if segs.len() > 1 {
            out.push((segs, *line));
        }
        i = j.max(i + 1);
    }
    out
}

fn flatten(tokens: TokenStream, out: &mut Vec<Tok>) {
    let mut iter = tokens.into_iter().peekable();
    while let Some(tt) = iter.next() {
        match tt {
            TokenTree::Group(g) => {
                out.push(Tok::Other);
                flatten(g.stream(), out);
                out.push(Tok::Other);
            }
            TokenTree::Ident(id) => out.push(Tok::Ident(id.to_string(), id.span().start().line)),
            TokenTree::Punct(p) if p.as_char() == '$' => out.push(Tok::Dollar),
            TokenTree::Punct(p) if p.as_char() == ':' && p.spacing() == Spacing::Joint => {
                let second = matches!(iter.peek(), Some(TokenTree::Punct(q)) if q.as_char() == ':');
                if second {
                    iter.next();
                    out.push(Tok::PathSep);
                } else {
                    out.push(Tok::Other);
                }
            }
            _ => out.push(Tok::Other),
        }
    }
}
