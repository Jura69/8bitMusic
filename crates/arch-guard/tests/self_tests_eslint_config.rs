// SPDX-License-Identifier: GPL-3.0-or-later

//! Self-tests for the ESLint part of `lint_config_intact`, fed with `--print-config`-shaped
//! JSON: a missing fragment, a downgraded severity or loosened linter options turn red.

use bitmusic_arch_guard::manifest::EslintExpect;
use bitmusic_arch_guard::rules_eslint::eslint_problems;
use serde_json::{Value, json};

fn expect() -> EslintExpect {
    EslintExpect {
        sample: "src/lib/stores/s.ts".into(),
        rule: "no-restricted-imports".into(),
        contains: vec!["@tauri-apps/api".into(), "**/components/**".into()],
    }
}

fn printed(level: Value, groups: Value, inline: bool) -> Value {
    json!({
        "linterOptions": { "noInlineConfig": inline, "reportUnusedDisableDirectives": 2 },
        "rules": {
            "no-restricted-imports": [level, {
                "paths": [{ "name": "@tauri-apps/api" }],
                "patterns": [{ "group": groups }]
            }]
        }
    })
}

#[test]
fn eslint_config_green_when_rule_is_error_with_every_fragment() {
    let cfg = printed(json!(2), json!(["**/components/**"]), true);
    assert!(eslint_problems("s", &cfg, &[&expect()]).is_empty());
    let cfg = printed(json!("error"), json!(["**/components/**"]), true);
    assert!(eslint_problems("s", &cfg, &[&expect()]).is_empty());
}

#[test]
fn eslint_config_red_for_missing_fragment_warn_level_or_inline_config() {
    let missing = printed(json!(2), json!(["**/other/**"]), true);
    let v = eslint_problems("s", &missing, &[&expect()]);
    assert!(
        v.len() == 1 && v[0].what.contains("**/components/**"),
        "{v:?}"
    );
    assert!(
        v[0].to_string()
            .starts_with("[arch-guard:lint_config_intact] app/eslint.config.js:")
    );

    let warn = printed(json!(1), json!(["**/components/**"]), true);
    assert!(
        eslint_problems("s", &warn, &[&expect()])[0]
            .what
            .contains("mức error")
    );

    let inline = printed(json!(2), json!(["**/components/**"]), false);
    assert!(
        eslint_problems("s", &inline, &[&expect()])[0]
            .what
            .contains("noInlineConfig")
    );
}
