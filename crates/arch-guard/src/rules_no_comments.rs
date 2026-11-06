// SPDX-License-Identifier: GPL-3.0-or-later

use crate::Repo;
use crate::code_text::line_of;
use crate::rust_lexical_spans::{CommentKind, CommentSpan, comment_spans};
use crate::style_comment_scan::{in_frontend_style_scope, style_comment_starts};
use crate::text_scan::attributes;
use crate::violation::Violation;
use std::collections::BTreeSet;
use std::fs;

const RULE: &str = "no_comments";
const FIX: &str = "xóa comment, đặt tên tự mô tả và ghi lý do vào plans/journals hoặc phase của plan (ngoại lệ duy nhất: SPDX ở dòng 1, khối `// SAFETY:` ngay trên câu lệnh chứa `unsafe`, khối `/// # Safety` ngay trên `pub unsafe fn`)";

pub fn no_comments(repo: &Repo) -> Vec<Violation> {
    let spdx = repo.manifest.meta.spdx.as_str();
    let mut out: Vec<Violation> = repo
        .rust
        .iter()
        .flat_map(|f| rust_comment_violations(&f.rel, &f.text, &f.bare, spdx))
        .collect();
    for rel in repo.files.iter().filter(|r| in_frontend_style_scope(r)) {
        let Ok(raw) = fs::read_to_string(repo.root.join(rel)) else {
            continue;
        };
        let text = raw.replace("\r\n", "\n");
        for start in style_comment_starts(rel, &text) {
            let what = "comment `/* */` trong CSS".to_owned();
            out.push(Violation::new(RULE, rel, line_of(&text, start), what, FIX));
        }
    }
    out
}

#[must_use]
pub fn rust_comment_violations(rel: &str, text: &str, bare: &str, spdx: &str) -> Vec<Violation> {
    let spans = comment_spans(text);
    let allowed = allowed_spans(text, bare, &spans, spdx);
    let mut out: Vec<Violation> = spans
        .iter()
        .enumerate()
        .filter(|(idx, _)| !allowed.contains(idx))
        .map(|(_, s)| {
            let what = format!("comment {} trong mã nguồn", kind_label(s.kind));
            Violation::new(RULE, rel, line_of(text, s.start), what, FIX)
        })
        .collect();
    for attr in attributes(bare) {
        if is_doc_attribute(&attr.body) {
            let what = "attribute `doc` (doc comment dạng attribute) trong mã nguồn".to_owned();
            out.push(Violation::new(RULE, rel, attr.line, what, FIX));
        }
    }
    out
}

fn kind_label(kind: CommentKind) -> &'static str {
    match kind {
        CommentKind::Line => "`//`",
        CommentKind::OuterDoc => "doc `///`",
        CommentKind::InnerDoc => "doc `//!`",
        CommentKind::Block => "`/* */`",
        CommentKind::OuterBlockDoc => "doc `/** */`",
        CommentKind::InnerBlockDoc => "doc `/*! */`",
    }
}

fn is_doc_attribute(body: &str) -> bool {
    let compact: String = body.chars().filter(|c| !c.is_whitespace()).collect();
    let doc_arg = |s: &str| s.starts_with("doc=") || s.starts_with("doc(");
    if doc_arg(&compact) {
        return true;
    }
    compact
        .strip_prefix("cfg_attr(")
        .is_some_and(|args| args.split(',').skip(1).any(doc_arg))
}

fn allowed_spans(text: &str, bare: &str, spans: &[CommentSpan], spdx: &str) -> BTreeSet<usize> {
    let mut allowed = BTreeSet::new();
    if let Some(first) = spans.first()
        && first.start == 0
        && text[first.start..first.end].trim_end() == spdx
    {
        allowed.insert(0);
    }
    let mut idx = allowed.len();
    while idx < spans.len() {
        let block = contiguous_block(text, spans, idx);
        let head = &text[spans[idx].start..spans[idx].end];
        let after = spans[block.end - 1].end;
        let keep = match spans[idx].kind {
            CommentKind::Line if head.starts_with("// SAFETY:") => {
                next_statement_has_unsafe(&bare[after..])
            }
            CommentKind::OuterDoc if head.trim_end() == "/// # Safety" => {
                next_item_is_pub_unsafe_fn(&bare[after..])
            }
            _ => false,
        };
        if keep && is_own_line(text, spans[idx].start) {
            allowed.extend(block.clone());
        }
        idx = block.end;
    }
    allowed
}

fn contiguous_block(text: &str, spans: &[CommentSpan], first: usize) -> std::ops::Range<usize> {
    let kind = spans[first].kind;
    let mut end = first + 1;
    while end < spans.len()
        && spans[end].kind == kind
        && matches!(kind, CommentKind::Line | CommentKind::OuterDoc)
        && is_own_line(text, spans[end].start)
        && !text[spans[end].start..].starts_with("// SAFETY:")
        && line_of(text, spans[end].start) == line_of(text, spans[end - 1].start) + 1
    {
        end += 1;
    }
    first..end
}

fn is_own_line(text: &str, pos: usize) -> bool {
    let line_start = text[..pos].rfind('\n').map_or(0, |p| p + 1);
    text[line_start..pos].trim().is_empty()
}

fn next_statement_has_unsafe(rest: &str) -> bool {
    let stop = rest.find([';', '{', '}']).map_or(rest.len(), |p| p + 1);
    has_token(&rest[..stop], "unsafe")
}

fn next_item_is_pub_unsafe_fn(rest: &str) -> bool {
    let mut item = rest.trim_start();
    while let Some(attr) = item.strip_prefix("#[") {
        let Some(close) = attr.find(']') else {
            return false;
        };
        item = attr[close + 1..].trim_start();
    }
    let header = item.split(['{', ';']).next().unwrap_or("");
    let words: Vec<&str> = header.split_whitespace().collect();
    let Some(kind_at) = words.iter().position(|w| *w == "fn" || *w == "trait") else {
        return false;
    };
    words.first() == Some(&"pub") && words[..kind_at].contains(&"unsafe")
}

fn has_token(hay: &str, token: &str) -> bool {
    hay.match_indices(token).any(|(p, _)| {
        let before = hay[..p].chars().next_back();
        let after = hay[p + token.len()..].chars().next();
        let ident = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
        !ident(before) && !ident(after)
    })
}
