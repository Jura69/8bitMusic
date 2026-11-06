// SPDX-License-Identifier: GPL-3.0-or-later

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommentKind {
    Line,
    OuterDoc,
    InnerDoc,
    Block,
    OuterBlockDoc,
    InnerBlockDoc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommentSpan {
    pub start: usize,
    pub end: usize,
    pub kind: CommentKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexicalSpan {
    Comment(CommentSpan),
    Literal { blank_from: usize, blank_to: usize },
}

#[must_use]
pub fn lexical_spans(src: &str) -> Vec<LexicalSpan> {
    let b = src.as_bytes();
    let mut spans = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == b'/' && next == Some(b'/') {
            let end = b[i..]
                .iter()
                .position(|&x| x == b'\n')
                .map_or(b.len(), |p| i + p);
            let kind = line_comment_kind(&b[i..end]);
            spans.push(LexicalSpan::Comment(CommentSpan {
                start: i,
                end,
                kind,
            }));
            i = end;
        } else if c == b'/' && next == Some(b'*') {
            let end = block_comment_end(b, i);
            let kind = block_comment_kind(&b[i..end]);
            spans.push(LexicalSpan::Comment(CommentSpan {
                start: i,
                end,
                kind,
            }));
            i = end;
        } else if let Some((open, end)) = string_literal(b, i) {
            spans.push(LexicalSpan::Literal {
                blank_from: open,
                blank_to: end.saturating_sub(1),
            });
            i = end;
        } else if c == b'\'' {
            let end = char_literal_end(b, i);
            if end > i + 1 {
                spans.push(LexicalSpan::Literal {
                    blank_from: i + 1,
                    blank_to: end - 1,
                });
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    spans
}

#[must_use]
pub fn comment_spans(src: &str) -> Vec<CommentSpan> {
    lexical_spans(src)
        .into_iter()
        .filter_map(|s| match s {
            LexicalSpan::Comment(c) => Some(c),
            LexicalSpan::Literal { .. } => None,
        })
        .collect()
}

fn line_comment_kind(text: &[u8]) -> CommentKind {
    match (text.get(2), text.get(3)) {
        (Some(b'/'), Some(b'/')) => CommentKind::Line,
        (Some(b'/'), _) => CommentKind::OuterDoc,
        (Some(b'!'), _) => CommentKind::InnerDoc,
        _ => CommentKind::Line,
    }
}

fn block_comment_kind(text: &[u8]) -> CommentKind {
    match (text.get(2), text.get(3)) {
        (Some(b'*'), Some(b'*' | b'/')) => CommentKind::Block,
        (Some(b'*'), _) => CommentKind::OuterBlockDoc,
        (Some(b'!'), _) => CommentKind::InnerBlockDoc,
        _ => CommentKind::Block,
    }
}

fn block_comment_end(b: &[u8], start: usize) -> usize {
    let (mut depth, mut i) = (0usize, start);
    while i + 1 < b.len() {
        if b[i] == b'/' && b[i + 1] == b'*' {
            depth += 1;
            i += 2;
        } else if b[i] == b'*' && b[i + 1] == b'/' {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    b.len()
}

fn string_literal(b: &[u8], i: usize) -> Option<(usize, usize)> {
    if i > 0 && is_ident_byte(b[i - 1]) {
        return None;
    }
    let mut j = i;
    if matches!(b.get(j), Some(b'b' | b'c')) {
        j += 1;
    }
    let raw = b.get(j) == Some(&b'r');
    if raw {
        j += 1;
    }
    let mut hashes = 0usize;
    while raw && b.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if b.get(j) != Some(&b'"') {
        return None;
    }
    let open = j + 1;
    let mut k = open;
    while k < b.len() {
        if !raw && b[k] == b'\\' {
            k += 2;
            continue;
        }
        if b[k] == b'"'
            && b[k + 1..]
                .iter()
                .take(hashes)
                .filter(|&&x| x == b'#')
                .count()
                == hashes
        {
            return Some((open, k + 1 + hashes));
        }
        k += 1;
    }
    Some((open, b.len()))
}

fn char_literal_end(b: &[u8], i: usize) -> usize {
    match (b.get(i + 1), b.get(i + 2)) {
        (Some(b'\\'), _) => b
            .get(i + 3..)
            .and_then(|rest| rest.iter().position(|&x| x == b'\''))
            .map_or(b.len(), |p| i + 4 + p),
        (Some(_), Some(b'\'')) => i + 3,
        _ => {
            let tail = &b[i + 1..b.len().min(i + 6)];
            match tail.iter().position(|&x| x == b'\'') {
                Some(p) if p > 1 && b[i + 1] >= 0x80 => i + 2 + p,
                _ => i + 1,
            }
        }
    }
}

fn is_ident_byte(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}
