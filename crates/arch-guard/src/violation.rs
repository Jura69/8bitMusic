// SPDX-License-Identifier: GPL-3.0-or-later

use crate::manifest::{Exception, MANIFEST_REL};
use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    pub rule: &'static str,
    pub path: String,
    pub line: usize,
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

#[must_use]
pub fn render(violations: &[Violation]) -> String {
    violations
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}
