// SPDX-License-Identifier: GPL-3.0-or-later

//! Violation record and the canonical message format every rule prints:
//! `[arch-guard:<rule>] <file>:<line>: <what>. Sửa: <how>. Luật: crates/arch-guard/architecture.toml [<rule>]`

use crate::manifest::{Exception, MANIFEST_REL};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub rule: &'static str,
    pub path: String,
    pub line: usize,
    /// Item the violation is scoped to; `None` means it can never be excepted.
    pub item: Option<String>,
    pub lint: Option<String>,
    pub what: String,
    pub fix: String,
}

impl Violation {
    #[must_use]
    pub fn new(rule: &'static str, path: &str, line: usize, what: String, fix: &str) -> Self {
        Self {
            rule,
            path: path.to_owned(),
            line,
            item: None,
            lint: None,
            what,
            fix: fix.to_owned(),
        }
    }

    #[must_use]
    pub fn with_item(mut self, item: impl Into<String>) -> Self {
        self.item = Some(item.into());
        self
    }

    #[must_use]
    pub fn with_lint(mut self, lint: impl Into<String>) -> Self {
        self.lint = Some(lint.into());
        self
    }

    /// True when `e` names exactly this violation (rule, path, item and lint).
    #[must_use]
    pub fn matches(&self, e: &Exception) -> bool {
        e.rule == self.rule
            && e.path == self.path
            && self.item.as_deref() == Some(e.item.as_str())
            && e.lint.as_deref() == self.lint.as_deref()
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "[arch-guard:{rule}] {path}:{line}: {what}. Sửa: {fix}. Luật: {MANIFEST_REL} [{rule}]",
            rule = self.rule,
            path = self.path,
            line = self.line,
            what = self.what,
            fix = self.fix,
        )
    }
}

/// Removes violations covered by an exception and returns `(remaining, matches_per_exception)`.
#[must_use]
pub fn apply_exceptions(
    violations: Vec<Violation>,
    exceptions: &[Exception],
) -> (Vec<Violation>, Vec<usize>) {
    let mut hits = vec![0usize; exceptions.len()];
    let remaining = violations
        .into_iter()
        .filter(|v| {
            let mut covered = false;
            for (i, e) in exceptions.iter().enumerate() {
                if v.matches(e) {
                    hits[i] += 1;
                    covered = true;
                }
            }
            !covered
        })
        .collect();
    (remaining, hits)
}

/// Joins violations into one assertion message (one per line) for test output.
#[must_use]
pub fn render(violations: &[Violation]) -> String {
    violations
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}
