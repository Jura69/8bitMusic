// SPDX-License-Identifier: GPL-3.0-or-later

//! Minimal Rust lexer that blanks comments (and optionally string/char literal contents)
//! while keeping every newline, so byte offsets and line numbers stay identical to the
//! original file. Token rules scan the blanked text and never match prose in comments.

/// Returns `src` with comments replaced by spaces; string literals are kept verbatim.
#[must_use]
pub fn strip_comments(src: &str) -> String {
    blank(src, false)
}

/// Returns `src` with comments and the contents of string/char literals replaced by spaces.
#[must_use]
pub fn strip_comments_and_strings(src: &str) -> String {
    blank(src, true)
}

/// 1-based line number of byte offset `pos` in `text`.
#[must_use]
pub fn line_of(text: &str, pos: usize) -> usize {
    text.as_bytes()
        .iter()
        .take(pos)
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

fn blank(src: &str, blank_strings: bool) -> String {
    let b = src.as_bytes();
    let mut out = b.to_vec();
    let mut i = 0usize;
    while i < b.len() {
        let c = b[i];
        let next = b.get(i + 1).copied();
        if c == b'/' && next == Some(b'/') {
            let end = b[i..]
                .iter()
                .position(|&x| x == b'\n')
                .map_or(b.len(), |p| i + p);
            fill(&mut out, i, end);
            i = end;
        } else if c == b'/' && next == Some(b'*') {
            let end = block_comment_end(b, i);
            fill(&mut out, i, end);
            i = end;
        } else if let Some((open, end)) = string_literal(b, i) {
            if blank_strings {
                fill(&mut out, open, end.saturating_sub(1));
            }
            i = end;
        } else if c == b'\'' {
            let end = char_literal_end(b, i);
            if blank_strings && end > i + 1 {
                fill(&mut out, i + 1, end - 1);
            }
            i = end.max(i + 1);
        } else {
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Overwrites `out[from..to]` with spaces, keeping newlines and UTF-8 boundaries harmless.
fn fill(out: &mut [u8], from: usize, to: usize) {
    for byte in out.iter_mut().take(to).skip(from) {
        if *byte != b'\n' {
            *byte = b' ';
        }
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

/// Detects `"…"`, `b"…"`, `c"…"`, `r#"…"#`, `br"…"` starting at `i` (the prefix must not be
/// the tail of an identifier). Returns `(content_start, end_after_literal)`.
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

/// Distinguishes `'x'` / `'\n'` char literals from lifetimes (`'a`). Returns the end offset.
fn char_literal_end(b: &[u8], i: usize) -> usize {
    match (b.get(i + 1), b.get(i + 2)) {
        (Some(b'\\'), _) => b[i + 2..]
            .iter()
            .position(|&x| x == b'\'')
            .map_or(b.len(), |p| i + 3 + p),
        (Some(_), Some(b'\'')) => i + 3,
        _ => {
            // Multi-byte UTF-8 char literal such as '–'.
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
