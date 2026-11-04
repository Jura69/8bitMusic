// SPDX-License-Identifier: GPL-3.0-or-later

//! Hearing safety (AGENTS.md §4). `hearing_safety`: code that can reach real hardware
//! (files gated by `feature = "hw-tests"`, non-test `hw-probe` code) may only import fixture
//! items on an explicit allowlist — default deny. `hearing_threshold_pinned` helpers measure
//! the generators' peak independently of the fixture crate's own asserts.

use crate::Repo;
use crate::source_files::glob_match;
use crate::text_scan::token_lines;
use crate::violation::Violation;
use std::collections::BTreeSet;

const RULE: &str = "hearing_safety";
const FIXTURES: &str = "bitmusic_test_fixtures";
const HW_FEATURE: &str = "feature = \"hw-tests\"";

pub fn hearing_safety(repo: &Repo) -> Vec<Violation> {
    let allow = repo.manifest.token("hearing_allowlist");
    let banned = repo.manifest.token("hearing_forbidden");
    let hw_gated = hw_gated_files(repo);
    let mut out = crate::rules_layering::unparsable(repo, RULE);
    for (idx, f) in repo.rust.iter().enumerate() {
        if repo.token_exempt(&f.rel) {
            continue;
        }
        let hw_file = hw_gated.contains(&f.rel);
        let probe_file = glob_match("crates/hw-probe/src/**", &f.rel);
        if (hw_file || probe_file)
            && let Some(syn) = repo.syntax(idx)
        {
            for p in syn
                .paths
                .iter()
                .filter(|p| p.segs.first().is_some_and(|s| s == FIXTURES))
            {
                if probe_file && !hw_file && p.in_test {
                    continue;
                }
                let rest = &p.segs[1..];
                let item = rest.join("::");
                let module_ok = rest.first().is_some_and(|m| allow.modules.contains(m));
                let item_ok = !p.glob && allow.items.contains(&item);
                if !(module_ok || item_ok) {
                    let shown = if p.glob {
                        format!("{item}::*")
                    } else {
                        item.clone()
                    };
                    let what =
                        format!("import `{FIXTURES}::{shown}` ngoài allowlist an toàn thính giác");
                    let fix = "chỉ dùng hw_safe_*/hàm băm/ghi file trong [tokens.hearing_allowlist]; thêm mục cần user duyệt";
                    out.push(Violation::new(RULE, &f.rel, p.line, what, fix).with_item(item));
                }
            }
        }
        if banned.scope.iter().any(|g| glob_match(g, &f.rel)) {
            for token in &banned.forbidden {
                for line in token_lines(&f.code, token) {
                    let what = format!(
                        "token `{token}` (fixture spectral full-scale) trong đường phát phần cứng"
                    );
                    let fix = "fixture spectral chỉ dùng cho test không phát ra thiết bị";
                    out.push(
                        Violation::new(RULE, &f.rel, line, what, fix).with_item(token.clone()),
                    );
                }
            }
        }
    }
    out
}

/// Files mentioning `feature = "hw-tests"` plus module files declared under such a cfg
/// (`#[cfg(feature = "hw-tests")] mod hw_tests;` gates a file that never names the feature).
fn hw_gated_files(repo: &Repo) -> BTreeSet<String> {
    let mut set = BTreeSet::new();
    for (idx, f) in repo.rust.iter().enumerate() {
        if token_lines(&f.code, HW_FEATURE).is_empty() {
            continue;
        }
        set.insert(f.rel.clone());
        let Some(syn) = repo.syntax(idx) else {
            continue;
        };
        let (dir, stem) = f.rel.rsplit_once('/').unwrap_or(("", f.rel.as_str()));
        let base = match stem {
            "lib.rs" | "main.rs" | "mod.rs" => dir.to_owned(),
            other => format!("{dir}/{}", other.trim_end_matches(".rs")),
        };
        let gated = syn
            .attrs
            .iter()
            .filter(|a| a.name == "cfg" && !token_lines(&a.tokens, HW_FEATURE).is_empty());
        for a in gated {
            let name = a.item.rsplit("::").next().unwrap_or(&a.item);
            for cand in [format!("{base}/{name}.rs"), format!("{base}/{name}/mod.rs")] {
                if repo.source(&cand).is_some() {
                    set.insert(cand);
                }
            }
        }
    }
    set
}

/// Peak of `samples` in dBFS for right-aligned signed `bits`-bit PCM (`-inf` for silence).
#[must_use]
pub fn pcm_peak_dbfs(samples: &[i32], bits: u8) -> f64 {
    let full_scale = ((1i64 << (bits - 1)) - 1) as f64;
    let peak = samples
        .iter()
        .map(|&s| i64::from(s).unsigned_abs())
        .max()
        .unwrap_or(0) as f64;
    20.0 * (peak / full_scale).log10()
}

/// Baseband peak (dBFS) of a canonical MSB-first interleaved DSD stream, measured with a
/// two-stage moving average whose length tracks the DSD rate (≈ 90 µs per stage), an
/// estimator independent of `sigma_delta_modulator::measure_dsd_baseband_peak`.
#[must_use]
pub fn dsd_peak_dbfs(bytes: &[u8], channels: u16, dsd_rate_hz: u32) -> f64 {
    let ch = usize::from(channels.max(1));
    let win = (dsd_rate_hz / 11_025).max(8) as usize;
    let mut peak = 0f64;
    for c in 0..ch {
        let bits = bytes
            .iter()
            .skip(c)
            .step_by(ch)
            .flat_map(|&b| (0..8).rev().map(move |k| (b >> k) & 1));
        let (mut ring1, mut ring2) = (vec![0i64; win], vec![0i64; win]);
        let (mut s1, mut s2, mut n) = (0i64, 0i64, 0usize);
        for bit in bits {
            let x = if bit == 1 { 1 } else { -1 };
            s1 += x - ring1[n % win];
            ring1[n % win] = x;
            s2 += s1 - ring2[n % win];
            ring2[n % win] = s1;
            n += 1;
            if n >= 2 * win {
                peak = peak.max((s2 as f64 / (win * win) as f64).abs());
            }
        }
    }
    20.0 * peak.log10()
}

/// Violation when a measured peak exceeds `limit_dbfs`.
#[must_use]
pub fn threshold_violation(label: &str, peak_dbfs: f64, limit_dbfs: f64) -> Option<Violation> {
    (peak_dbfs > limit_dbfs).then(|| {
        let what = format!("{label}: đỉnh {peak_dbfs:.2} dBFS vượt {limit_dbfs} dBFS");
        let fix = "khôi phục biên độ hw_safe_* ≤ -40 dBFS (AGENTS.md §4)";
        Violation::new(
            "hearing_threshold_pinned",
            "crates/test-fixtures/src/signal.rs",
            1,
            what,
            fix,
        )
    })
}
