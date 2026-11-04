// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

pub mod aiff_writer;
pub mod cover_fixtures;
pub mod dff_writer;
pub mod dsd_reference;
pub mod dsf_writer;
pub mod fixture_cache;
pub mod flac_cli;
pub mod matrix;
pub mod prng;
pub mod sigma_delta_modulator;
pub mod signal;
pub mod tagged_fixtures;
pub mod wav_writer;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

pub const COMMITTED_FLAC_16_44100_SEED: u64 = 0xC011_0016_4410;
pub const COMMITTED_FLAC_16_44100_FRAMES: usize = 8_820;

pub const COMMITTED_FLAC_24_96000_SEED: u64 = 0xC011_0024_9600;
pub const COMMITTED_FLAC_24_96000_FRAMES: usize = 9_600;

pub const COMMITTED_ALAC_16_44100_SEED: u64 = 0xC022_0016_4410;
pub const COMMITTED_ALAC_16_44100_FRAMES: usize = 8_820;

pub const COMMITTED_ALAC_24_96000_SEED: u64 = 0xC022_0024_9600;
pub const COMMITTED_ALAC_24_96000_FRAMES: usize = 9_600;

pub const COMMITTED_MP3_44100_SEED: u64 = 0xC033_0016_4410;
pub const COMMITTED_MP3_44100_FRAMES: usize = 22_050;

pub const COMMITTED_AAC_44100_SEED: u64 = 0xC044_0016_4410;
pub const COMMITTED_AAC_44100_FRAMES: usize = 22_050;

/// Returns the path to `fixtures/committed/` in the workspace.
#[must_use]
pub fn committed_fixtures_dir() -> PathBuf {
    flac_cli::workspace_root()
        .join("fixtures")
        .join("committed")
}

/// Committed fixtures encoded from `hw_safe_signal` (≤ -40 dBFS): the only committed files a
/// hardware test may play. The FLAC/ALAC ones are full-scale PRNG and must never reach a DAC.
pub const COMMITTED_HW_SAFE_FIXTURES: &[&str] = &["mp3_lame_44100.mp3", "aac_lc_44100.m4a"];

/// Path of a committed fixture that is safe to send to real hardware; panics for any other.
#[must_use]
pub fn committed_hw_safe_fixture(name: &str) -> PathBuf {
    assert!(
        COMMITTED_HW_SAFE_FIXTURES.contains(&name),
        "hearing safety violation: committed fixture `{name}` is not generated from hw_safe_signal"
    );
    committed_fixtures_dir().join(name)
}

/// Writes deterministic source WAV files into `out_dir` for `tools/regenerate-committed-fixtures.ps1`.
pub fn write_committed_wav_sources(out_dir: &Path) -> io::Result<()> {
    fs::create_dir_all(out_dir)?;

    let flac16 = signal::prng_full_scale_signal(
        COMMITTED_FLAC_16_44100_SEED,
        COMMITTED_FLAC_16_44100_FRAMES,
        2,
        16,
    );
    wav_writer::write_wav_pcm(&out_dir.join("flac_16_44100.wav"), 44_100, 2, 16, &flac16)?;

    let flac24 = signal::prng_full_scale_signal(
        COMMITTED_FLAC_24_96000_SEED,
        COMMITTED_FLAC_24_96000_FRAMES,
        2,
        24,
    );
    wav_writer::write_wav_pcm(&out_dir.join("flac_24_96000.wav"), 96_000, 2, 24, &flac24)?;

    let alac16 = signal::prng_full_scale_signal(
        COMMITTED_ALAC_16_44100_SEED,
        COMMITTED_ALAC_16_44100_FRAMES,
        2,
        16,
    );
    wav_writer::write_wav_pcm(&out_dir.join("alac_16_44100.wav"), 44_100, 2, 16, &alac16)?;

    let alac24 = signal::prng_full_scale_signal(
        COMMITTED_ALAC_24_96000_SEED,
        COMMITTED_ALAC_24_96000_FRAMES,
        2,
        24,
    );
    wav_writer::write_wav_pcm(&out_dir.join("alac_24_96000.wav"), 96_000, 2, 24, &alac24)?;

    let mp3_src = signal::hw_safe_signal(
        COMMITTED_MP3_44100_SEED,
        44_100,
        COMMITTED_MP3_44100_FRAMES,
        2,
        16,
    );
    wav_writer::write_wav_pcm(&out_dir.join("mp3_lame_44100.wav"), 44_100, 2, 16, &mp3_src)?;

    let aac_src = signal::hw_safe_signal(
        COMMITTED_AAC_44100_SEED,
        44_100,
        COMMITTED_AAC_44100_FRAMES,
        2,
        16,
    );
    wav_writer::write_wav_pcm(&out_dir.join("aac_lc_44100.wav"), 44_100, 2, 16, &aac_src)?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::write_committed_wav_sources;
    use crate::fixture_cache::fixture_cache_dir;
    use crate::flac_cli::{
        encode_wav_to_flac, read_flac_streaminfo_md5, require_flac_cli, workspace_root,
    };
    use crate::prng::{SplitMix64, compute_native_pcm_md5};
    use crate::signal::{assert_hw_safe_peak, hw_safe_signal, prng_full_scale_signal};
    use crate::wav_writer::write_wav_pcm;

    #[test]
    fn splitmix64_is_deterministic() {
        let mut a = SplitMix64::new(42);
        let mut b = SplitMix64::new(42);
        for _ in 0..32 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
    }

    #[test]
    fn hw_safe_signal_enforces_peak_ceiling() {
        for bits in [16u8, 24, 32] {
            let sig = hw_safe_signal(12345, 48_000, 4_800, 2, bits);
            assert_hw_safe_peak(&sig, bits);
        }
    }

    #[test]
    #[should_panic(expected = "hearing safety violation")]
    fn committed_hw_safe_fixture_rejects_full_scale_files() {
        let _ = super::committed_hw_safe_fixture("flac_16_44100.flac");
    }

    #[test]
    #[should_panic(expected = "hearing safety violation")]
    fn hw_safe_peak_rejects_loud_samples() {
        let loud = vec![10_000i32; 16];
        assert_hw_safe_peak(&loud, 16);
    }

    #[test]
    fn flac_cli_streaminfo_matches_prng_md5() {
        let (_bin, ver) = require_flac_cli();
        assert!(!ver.is_empty());

        let dir = fixture_cache_dir();
        let wav_path = dir.join("unit_test_24_96k.wav");
        let flac_path = dir.join("unit_test_24_96k.flac");
        let samples = prng_full_scale_signal(0xABCD_1234, 960, 2, 24);
        let expected_md5 = compute_native_pcm_md5(&samples, 24);

        write_wav_pcm(&wav_path, 96_000, 2, 24, &samples).expect("write wav");
        encode_wav_to_flac(&wav_path, &flac_path).expect("encode flac");
        let stream_md5 = read_flac_streaminfo_md5(&flac_path).expect("read streaminfo md5");
        assert_eq!(stream_md5, expected_md5);
    }

    #[test]
    #[ignore]
    fn regenerate_committed_wav_sources() {
        let out_dir = workspace_root()
            .join("target")
            .join("fixtures")
            .join("committed-src");
        write_committed_wav_sources(&out_dir).expect("write committed wav sources");
    }
}
