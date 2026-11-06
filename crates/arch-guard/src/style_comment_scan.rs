// SPDX-License-Identifier: GPL-3.0-or-later

#[must_use]
pub fn css_comment_starts(css: &str) -> Vec<usize> {
    let b = css.as_bytes();
    let mut starts = Vec::new();
    let mut i = 0usize;
    while i < b.len() {
        match b[i] {
            b'"' | b'\'' => i = css_string_end(b, i),
            b'/' if b.get(i + 1) == Some(&b'*') => {
                starts.push(i);
                i = b[i + 2..]
                    .windows(2)
                    .position(|w| w == b"*/")
                    .map_or(b.len(), |p| i + 2 + p + 2);
            }
            _ => i += 1,
        }
    }
    starts
}

fn css_string_end(b: &[u8], open: usize) -> usize {
    let quote = b[open];
    let mut k = open + 1;
    while k < b.len() {
        match b[k] {
            b'\\' => k += 2,
            c if c == quote || c == b'\n' => return k + 1,
            _ => k += 1,
        }
    }
    b.len()
}

#[must_use]
pub fn svelte_style_comment_starts(src: &str) -> Vec<usize> {
    let mut starts = Vec::new();
    let mut from = 0usize;
    while let Some(tag) = src[from..].find("<style").map(|p| from + p) {
        if let Some(script) = src[from..tag].find("<script").map(|p| from + p) {
            from = src[script..]
                .find("</script>")
                .map_or(src.len(), |p| script + p + "</script>".len());
            continue;
        }
        let Some(body) = src[tag..].find('>').map(|p| tag + p + 1) else {
            break;
        };
        let end = src[body..].find("</style>").map_or(src.len(), |p| body + p);
        starts.extend(
            css_comment_starts(&src[body..end])
                .into_iter()
                .map(|p| body + p),
        );
        from = end;
    }
    starts
}

#[must_use]
pub fn in_frontend_style_scope(rel: &str) -> bool {
    rel.starts_with("app/src/") && (rel.ends_with(".css") || rel.ends_with(".svelte"))
}

#[must_use]
pub fn style_comment_starts(rel: &str, text: &str) -> Vec<usize> {
    if rel.ends_with(".svelte") {
        svelte_style_comment_starts(text)
    } else {
        css_comment_starts(text)
    }
}
