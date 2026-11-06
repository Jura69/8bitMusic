// SPDX-License-Identifier: GPL-3.0-or-later

use crate::code_text::line_of;

#[must_use]
pub fn token_lines(text: &str, token: &str) -> Vec<usize> {
    let needle: Vec<u8> = normalize(token.as_bytes())
        .into_iter()
        .map(|(b, _)| b)
        .collect();
    if needle.is_empty() {
        return Vec::new();
    }
    let hay = normalize(text.as_bytes());
    let mut lines = Vec::new();
    let mut i = 0usize;
    while i + needle.len() <= hay.len() {
        if hay[i..i + needle.len()]
            .iter()
            .map(|(b, _)| *b)
            .eq(needle.iter().copied())
        {
            lines.push(line_of(text, hay[i].1));
            i += needle.len();
        } else {
            i += 1;
        }
    }
    lines.dedup();
    lines
}

fn normalize(bytes: &[u8]) -> Vec<(u8, usize)> {
    bytes
        .iter()
        .enumerate()
        .filter(|(_, b)| !b.is_ascii_whitespace())
        .map(|(i, b)| (b.to_ascii_lowercase(), i))
        .collect()
}

#[derive(Debug, Clone)]
pub struct TextAttr {
    pub line: usize,
    pub inner: bool,
    pub body: String,
}

#[must_use]
pub fn attributes(bare: &str) -> Vec<TextAttr> {
    let b = bare.as_bytes();
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        if b[i] != b'#' {
            i += 1;
            continue;
        }
        let mut j = skip_ws(b, i + 1);
        let inner = b.get(j) == Some(&b'!');
        if inner {
            j = skip_ws(b, j + 1);
        }
        if b.get(j) != Some(&b'[') {
            i += 1;
            continue;
        }
        let end = matching_bracket(b, j);
        out.push(TextAttr {
            line: line_of(bare, i),
            inner,
            body: String::from_utf8_lossy(&b[j + 1..end.saturating_sub(1).max(j + 1)]).into(),
        });
        i = end.max(i + 1);
    }
    out
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while b.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

fn matching_bracket(b: &[u8], open: usize) -> usize {
    let mut depth = 0i32;
    for (k, &c) in b.iter().enumerate().skip(open) {
        match c {
            b'[' | b'(' | b'{' => depth += 1,
            b']' | b')' | b'}' => {
                depth -= 1;
                if depth == 0 {
                    return k + 1;
                }
            }
            _ => {}
        }
    }
    b.len()
}

#[must_use]
pub fn calls_word(body: &str, name: &str) -> bool {
    let b = body.as_bytes();
    let mut from = 0usize;
    while let Some(p) = body[from..].find(name) {
        let start = from + p;
        let end = start + name.len();
        let before_ok = start == 0 || !is_ident(b[start - 1]);
        let after = skip_ws(b, end);
        if before_ok && b.get(after) == Some(&b'(') && !b.get(end).copied().is_some_and(is_ident) {
            return true;
        }
        from = end;
    }
    false
}

fn is_ident(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_'
}

#[must_use]
pub fn string_literals_on_line(code: &str, line: usize) -> Vec<String> {
    let Some(text) = code.lines().nth(line.saturating_sub(1)) else {
        return Vec::new();
    };
    text.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}
