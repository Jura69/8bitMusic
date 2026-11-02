// SPDX-License-Identifier: GPL-3.0-or-later

use crate::aiff_writer::write_aiff_pcm;
use crate::fixture_cache::{ensure_cached_file, fixture_cache_dir};
use crate::flac_cli::{encode_wav_to_flac, read_flac_streaminfo_md5};
use crate::signal::{compute_pcm_md5, prng_full_scale_signal};
use crate::wav_writer::write_wav_pcm;
use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

pub const MATRIX_DURATION_SECS: usize = 3;
pub const MATRIX_CHANNELS: u16 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FixtureContainer {
    Flac,
    Wav,
    Aiff,
}

impl FixtureContainer {
    #[must_use]
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Flac => "flac",
            Self::Wav => "wav",
            Self::Aiff => "aiff",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MatrixSpec {
    pub name: &'static str,
    pub container: FixtureContainer,
    pub sample_rate: u32,
    pub channels: u16,
    pub bits: u8,
    pub seed: u64,
}

impl MatrixSpec {
    #[must_use]
    pub const fn new(
        name: &'static str,
        container: FixtureContainer,
        sample_rate: u32,
        bits: u8,
        seed: u64,
    ) -> Self {
        Self {
            name,
            container,
            sample_rate,
            channels: MATRIX_CHANNELS,
            bits,
            seed,
        }
    }

    #[must_use]
    pub const fn frames(&self) -> usize {
        (self.sample_rate as usize) * MATRIX_DURATION_SECS
    }

    /// Returns the stream sample bit width used by the decoder and `HashTap`
    /// (encoded bps for FLAC; container word width `ceil(bits/8)*8` for WAV/AIFF).
    #[must_use]
    pub const fn stream_bits(&self) -> u8 {
        match self.container {
            FixtureContainer::Flac => self.bits,
            FixtureContainer::Wav | FixtureContainer::Aiff => self.bits.div_ceil(8) * 8,
        }
    }
}

const fn flac_spec(name: &'static str, sample_rate: u32, bits: u8, seed: u64) -> MatrixSpec {
    MatrixSpec::new(name, FixtureContainer::Flac, sample_rate, bits, seed)
}
const fn wav_spec(name: &'static str, sample_rate: u32, bits: u8, seed: u64) -> MatrixSpec {
    MatrixSpec::new(name, FixtureContainer::Wav, sample_rate, bits, seed)
}
const fn aiff_spec(name: &'static str, sample_rate: u32, bits: u8, seed: u64) -> MatrixSpec {
    MatrixSpec::new(name, FixtureContainer::Aiff, sample_rate, bits, seed)
}

pub const MATRIX_SPECS: [MatrixSpec; 11] = [
    flac_spec("flac_16_44100", 44_100, 16, 0x0101_4410_0016),
    flac_spec("flac_16_48000", 48_000, 16, 0x0102_4800_0016),
    flac_spec("flac_24_96000", 96_000, 24, 0x0103_9600_0024),
    flac_spec("flac_24_192000", 192_000, 24, 0x0104_1920_0024),
    flac_spec("flac_32_384000", 384_000, 32, 0x0105_3840_0032),
    flac_spec("flac_32_768000", 768_000, 32, 0x0106_7680_0032),
    wav_spec("wav_16_44100", 44_100, 16, 0x0201_4410_0016),
    wav_spec("wav_24_96000", 96_000, 24, 0x0202_9600_0024),
    wav_spec("wav_32_384000", 384_000, 32, 0x0203_3840_0032),
    aiff_spec("aiff_16_44100", 44_100, 16, 0x0301_4410_0016),
    aiff_spec("aiff_24_96000", 96_000, 24, 0x0302_9600_0024),
];

/// Odd and 8-bit lossless fixtures added in Phase 2b:
/// FLAC 8/44.1, 12/48, 20/96, 20/192; WAV 8/44.1 (unsigned), WAV 20-valid-in-24 extensible;
/// AIFF 8/44.1, 20/96.
pub const ODD_BIT_MATRIX_SPECS: [MatrixSpec; 8] = [
    flac_spec("flac_8_44100", 44_100, 8, 0x0107_4410_0008),
    flac_spec("flac_12_48000", 48_000, 12, 0x0108_4800_0012),
    flac_spec("flac_20_96000", 96_000, 20, 0x0109_9600_0020),
    flac_spec("flac_20_192000", 192_000, 20, 0x010A_1920_0020),
    wav_spec("wav_8_44100", 44_100, 8, 0x0204_4410_0008),
    wav_spec("wav_20_96000", 96_000, 20, 0x0205_9600_0020),
    aiff_spec("aiff_8_44100", 44_100, 8, 0x0303_4410_0008),
    aiff_spec("aiff_20_96000", 96_000, 20, 0x0304_9600_0020),
];

#[derive(Debug, Clone)]
pub struct GeneratedFixture {
    pub spec: MatrixSpec,
    pub path: PathBuf,
    pub frames: usize,
    pub expected_prng_md5: [u8; 16],
    pub streaminfo_md5: Option<[u8; 16]>,
}

/// Generates the deterministic PRNG sample buffer for `spec`.
#[must_use]
pub fn spec_samples(spec: &MatrixSpec) -> Vec<i32> {
    prng_full_scale_signal(spec.seed, spec.frames(), spec.channels, spec.bits)
}

/// Materializes a single `MatrixSpec` in the fixture cache directory.
#[must_use]
pub fn generate_fixture(spec: &MatrixSpec) -> GeneratedFixture {
    let dir = fixture_cache_dir();
    let target = dir.join(format!("{}.{}", spec.name, spec.container.extension()));
    let samples = spec_samples(spec);
    let word_shift = spec.stream_bits() - spec.bits;
    let word_samples: Vec<i32> = samples.iter().map(|&s| s << word_shift).collect();
    let expected_prng_md5 = compute_pcm_md5(&word_samples, spec.stream_bits());
    let (sr, ch, bits) = (spec.sample_rate, spec.channels, spec.bits);

    let path = ensure_cached_file(&target, |tmp| match spec.container {
        FixtureContainer::Wav => {
            write_wav_pcm(tmp, sr, ch, bits, &samples).map_err(|e| format!("wav err: {e}"))
        }
        FixtureContainer::Aiff => {
            write_aiff_pcm(tmp, sr, ch, bits, &samples).map_err(|e| format!("aiff err: {e}"))
        }
        FixtureContainer::Flac => {
            let tmp_wav = tmp.with_extension("tmp.wav");
            write_wav_pcm(&tmp_wav, sr, ch, bits, &samples).map_err(|e| format!("wav err: {e}"))?;
            let res = encode_wav_to_flac(&tmp_wav, tmp);
            let _ = fs::remove_file(&tmp_wav);
            res
        }
    })
    .expect("failed to materialize matrix fixture");

    let streaminfo_md5 = (spec.container == FixtureContainer::Flac)
        .then(|| read_flac_streaminfo_md5(&path).expect("failed to read STREAMINFO MD5"));

    GeneratedFixture {
        spec: *spec,
        path,
        frames: spec.frames(),
        expected_prng_md5,
        streaminfo_md5,
    }
}

static MATRIX_ONCE: OnceLock<Vec<GeneratedFixture>> = OnceLock::new();
static ODD_MATRIX_ONCE: OnceLock<Vec<GeneratedFixture>> = OnceLock::new();

/// Returns all 11 standard lossless matrix fixtures, initialized once per process.
#[must_use]
pub fn lossless_matrix() -> &'static [GeneratedFixture] {
    MATRIX_ONCE.get_or_init(|| MATRIX_SPECS.iter().map(generate_fixture).collect())
}

/// Returns all 8 odd/8-bit lossless matrix fixtures, initialized once per process.
#[must_use]
pub fn odd_bit_lossless_matrix() -> &'static [GeneratedFixture] {
    ODD_MATRIX_ONCE.get_or_init(|| ODD_BIT_MATRIX_SPECS.iter().map(generate_fixture).collect())
}
