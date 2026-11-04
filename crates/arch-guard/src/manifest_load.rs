// SPDX-License-Identifier: GPL-3.0-or-later

//! Loading and self-validation of [`Manifest`]: a malformed rule file (unknown crate in a
//! zone, file-wide or reason-less exception, unknown rule name) fails loudly.

use crate::manifest::{CrateRule, MANIFEST_REL, Manifest, TokenRule};
use std::path::Path;

impl Manifest {
    /// Parses and validates a manifest; panics with the offending entry on any defect.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let m: Self = toml::from_str(text).unwrap_or_else(|e| panic!("architecture.toml: {e}"));
        m.validate();
        m
    }

    /// Loads `crates/arch-guard/architecture.toml` under `root`; a missing file is fatal.
    #[must_use]
    pub fn load(root: &Path) -> Self {
        let path = root.join(MANIFEST_REL);
        let text = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
        Self::parse(&text)
    }

    #[must_use]
    pub fn token(&self, name: &str) -> &TokenRule {
        self.tokens
            .get(name)
            .unwrap_or_else(|| panic!("architecture.toml: missing [tokens.{name}]"))
    }

    #[must_use]
    pub fn crate_rule(&self, name: &str) -> Option<&CrateRule> {
        self.crates.iter().find(|c| c.name == name)
    }

    fn validate(&self) {
        for z in &self.zones {
            assert!(
                self.crate_rule(&z.krate).is_some(),
                "zone {} names unknown crate",
                z.name
            );
        }
        for c in &self.crates {
            assert!(
                matches!(c.tier.as_str(), "0" | "1" | "2" | "dev"),
                "bad tier {}",
                c.name
            );
            assert!(
                matches!(c.unsafe_policy.as_str(), "forbid" | "allowed"),
                "bad unsafe"
            );
        }
        for e in &self.exceptions {
            assert!(
                crate::RULES.contains(&e.rule.as_str()),
                "exception rule {}",
                e.rule
            );
            assert!(
                !e.item.trim().is_empty(),
                "file-wide exception for {}",
                e.path
            );
            assert!(
                !e.reason.trim().is_empty(),
                "exception without reason: {}",
                e.path
            );
        }
    }
}
