// SPDX-License-Identifier: GPL-3.0-or-later

//! Every arch-guard rule against the real repository (tracked + untracked files). One test
//! per rule so a red run names the broken rule; each message says the file, line, fix and
//! the `architecture.toml` section that owns the rule.

use bitmusic_arch_guard::rules_hearing::{dsd_peak_dbfs, pcm_peak_dbfs, threshold_violation};
use bitmusic_arch_guard::violation::render;
use bitmusic_arch_guard::{Repo, check_with_exceptions, exception_violations};
use bitmusic_test_fixtures::sigma_delta_modulator::hw_safe_dsd_stream;
use bitmusic_test_fixtures::signal::hw_safe_signal;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn workspace_root() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent()
        .and_then(Path::parent)
        .map(Path::to_path_buf)
        .expect("crates/arch-guard has a workspace root")
}

fn repo() -> &'static Repo {
    static REPO: OnceLock<Repo> = OnceLock::new();
    REPO.get_or_init(|| Repo::open(&workspace_root()))
}

fn assert_rule(rule: &str) {
    let v = check_with_exceptions(repo(), rule);
    assert!(v.is_empty(), "{} vi phạm:\n{}", v.len(), render(&v));
}

macro_rules! rule_tests {
    ($($name:ident),* $(,)?) => {
        $(#[test]
        fn $name() {
            assert_rule(stringify!($name));
        })*
    };
}

rule_tests!(
    spdx_header,
    file_length,
    no_allow_attributes,
    product_name,
    crate_layering,
    forbid_unsafe,
    lint_config_intact,
    zone_membership,
    module_layering,
    no_path_or_include,
    shared_mode_confined,
    ddl_confined,
    decode_catch_unwind,
    hearing_safety,
    tauri_command_registration,
    app_output_import_confined,
    zone_lint_attributes,
    rt_functions_marked,
    lossless_no_float,
);

#[test]
fn exception_still_needed() {
    let v = exception_violations(repo());
    assert!(v.is_empty(), "{}", render(&v));
}

#[test]
fn hearing_threshold_pinned() {
    let mut found = Vec::new();
    for bits in [16u8, 20, 24, 32] {
        for rate in [44_100u32, 768_000] {
            let s = hw_safe_signal(0xA11C_E5AF, rate, rate as usize / 4, 8, bits);
            let label = format!("hw_safe_signal({bits}-bit, {rate} Hz, 8 kênh)");
            found.extend(threshold_violation(&label, pcm_peak_dbfs(&s, bits), -40.0));
        }
    }
    for rate in [2_822_400u32, 22_579_200] {
        let bytes = hw_safe_dsd_stream(0xD5D_5AFE, rate, rate as usize / 8 / 10, 2);
        let label = format!("hw_safe_dsd_stream({rate} Hz, 2 kênh)");
        found.extend(threshold_violation(
            &label,
            dsd_peak_dbfs(&bytes, 2, rate),
            -40.0,
        ));
    }
    assert!(found.is_empty(), "{}", render(&found));
}
