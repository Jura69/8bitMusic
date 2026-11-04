// SPDX-License-Identifier: GPL-3.0-or-later

//! Self-tests for hearing-safety rules: default-deny fixture imports on hardware paths and
//! the independent peak measurement behind `hearing_threshold_pinned`.

pub mod support;

use bitmusic_arch_guard::rules_hearing::{dsd_peak_dbfs, pcm_peak_dbfs, threshold_violation};
use support::{TempRepo, assert_clean, assert_red};

#[test]
fn hearing_safety_default_denies_fixture_imports_on_hardware_paths() {
    let hw = "crates/output-x/tests/hw.rs";
    for body in [
        "use bitmusic_test_fixtures::matrix::lossless_matrix;\n",
        "use bitmusic_test_fixtures::signal::*;\n",
        "use bitmusic_test_fixtures as f;\n",
        "fn t() { let _ = bitmusic_test_fixtures::signal::prng_full_scale_signal(1, 2, 2, 16); }\n",
    ] {
        let t = TempRepo::new();
        t.rs(hw, &format!("#![cfg(feature = \"hw-tests\")]\n{body}"));
        assert_red(&t.raw("hearing_safety", ""), "hearing_safety", hw);
    }
    let t = TempRepo::new();
    t.rs(
        "crates/output-x/tests/other.rs",
        "const P: &str = \"spectral_fixtures/full.wav\";\n",
    );
    t.rs(
        "crates/hw-probe/src/play.rs",
        "use bitmusic_test_fixtures::matrix::lossless_matrix;\n",
    );
    let v = t.raw("hearing_safety", "");
    assert_red(&v, "hearing_safety", "crates/output-x/tests/other.rs");
    assert_red(&v, "hearing_safety", "crates/hw-probe/src/play.rs");
    let t = TempRepo::new();
    let ok = "#![cfg(feature = \"hw-tests\")]\nuse bitmusic_test_fixtures::{signal::hw_safe_signal, wav_writer::{self, write_wav_pcm}};\n";
    t.rs(hw, ok);
    t.rs(
        "crates/demo/tests/plain.rs",
        "use bitmusic_test_fixtures::matrix::lossless_matrix;\n",
    );
    assert_clean(&t.raw("hearing_safety", ""));
}

#[test]
fn hearing_threshold_pinned_flags_loud_pcm_and_dsd() {
    let loud = vec![0i32, 30_000, -12_000];
    assert!(threshold_violation("pcm", pcm_peak_dbfs(&loud, 16), -40.0).is_some());
    let quiet = vec![0i32, 300, -327];
    assert!(threshold_violation("pcm", pcm_peak_dbfs(&quiet, 16), -40.0).is_none());
    let full_scale_dsd = vec![0xFFu8; 4096];
    assert!(
        threshold_violation("dsd", dsd_peak_dbfs(&full_scale_dsd, 2, 2_822_400), -40.0).is_some()
    );
    let idle_dsd = vec![0x69u8; 4096];
    assert!(threshold_violation("dsd", dsd_peak_dbfs(&idle_dsd, 2, 2_822_400), -40.0).is_none());
}

#[test]
fn hearing_safety_scans_modules_gated_by_hw_tests_cfg_in_parent() {
    let t = TempRepo::new();
    let child = "app/src-tauri/src/hw_tests.rs";
    t.rs(
        "app/src-tauri/src/main.rs",
        "#[cfg(all(test, feature = \"hw-tests\"))]\nmod hw_tests;\n",
    );
    t.rs(
        child,
        "use bitmusic_test_fixtures::committed_fixtures_dir;\n",
    );
    assert_red(&t.raw("hearing_safety", ""), "hearing_safety", child);
    t.rs(
        child,
        "use bitmusic_test_fixtures::signal::hw_safe_signal;\n",
    );
    assert_clean(&t.raw("hearing_safety", ""));
}
