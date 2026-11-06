// SPDX-License-Identifier: GPL-3.0-or-later

use crate::rust_lexical_spans::{LexicalSpan, lexical_spans};

#[must_use]
pub fn strip_comments(src: &str) -> String {
    blank(src, false)
}

#[must_use]
pub fn strip_comments_and_strings(src: &str) -> String {
    blank(src, true)
}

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
    let mut out = src.as_bytes().to_vec();
    for span in lexical_spans(src) {
        match span {
            LexicalSpan::Comment(c) => fill(&mut out, c.start, c.end),
            LexicalSpan::Literal {
                blank_from,
                blank_to,
            } if blank_strings => fill(&mut out, blank_from, blank_to),
            LexicalSpan::Literal { .. } => {}
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn fill(out: &mut [u8], from: usize, to: usize) {
    for byte in out.iter_mut().take(to).skip(from) {
        if *byte != b'\n' {
            *byte = b' ';
        }
    }
}
