// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    BackendKind, BitPerfectInput, DsdMode, Encoding, EndpointVolumeIntegrity, FileOutput,
    NegotiateCtx, NotBitPerfectReason, OutputError, PcmDecoder, SourceCodecKind, SourceFormat,
    SourceKind, analyze_source, evaluate_bit_perfect_status, negotiate, run_file_to_completion,
    run_file_with_candidate,
};
use bitmusic_test_fixtures::{
    committed_fixtures_dir, flac_cli::workspace_root, prng::compute_native_pcm_md5,
    signal::hw_safe_signal, wav_writer::write_wav_pcm,
};
use std::fs;
use std::sync::atomic::Ordering;

pub const COMMITTED_VORBIS_44100_SEED: u64 = 0xC055_0016_4410;
pub const COMMITTED_VORBIS_44100_FRAMES: usize = 8_820;
pub const COMMITTED_CAF_ALAC_16_44100_SEED: u64 = 0xC066_0016_4410;
pub const COMMITTED_CAF_ALAC_16_44100_FRAMES: usize = 8_820;
pub const COMMITTED_CAF_PCM_24_48000_SEED: u64 = 0xC077_0024_4800;
pub const COMMITTED_CAF_PCM_24_48000_FRAMES: usize = 4_800;
const MAX_FIXTURE_BYTES: u64 = 64 * 1024;

fn assert_committed_fixture_within_64k(file_name: &str) -> std::path::PathBuf {
    let dir = committed_fixtures_dir();
    let path = dir.join(file_name);
    let sha_path = dir.join(format!("{file_name}.sha256"));
    assert!(path.is_file(), "missing fixture {}", path.display());
    assert!(sha_path.is_file(), "missing sha256 {}", sha_path.display());
    let len = fs::metadata(&path).expect("metadata").len();
    assert!(
        len > 0 && len <= MAX_FIXTURE_BYTES,
        "fixture {file_name} size {len} exceeds {MAX_FIXTURE_BYTES} bytes"
    );
    let sha_text = fs::read_to_string(&sha_path).expect("read sha256");
    assert!(sha_text.trim_end().ends_with(file_name));
    path
}

fn verify_caf_lossless_bit_perfect(
    file_name: &str,
    seed: u64,
    rate: u32,
    frames: usize,
    bits: u8,
    expected_codec: SourceCodecKind,
) {
    let path = assert_committed_fixture_within_64k(file_name);
    let oracle_pcm = hw_safe_signal(seed, rate, frames, 2, bits);
    let expected_md5 = compute_native_pcm_md5(&oracle_pcm, bits);

    let spec = analyze_source(&path).expect("analyze caf fixture");
    assert_eq!(spec.codec, expected_codec);
    assert_eq!(
        spec.format,
        SourceFormat {
            rate,
            channels: 2,
            kind: SourceKind::Pcm { bits },
        }
    );
    assert_eq!(spec.total_frames, frames as u64);
    assert!(spec.mismatches.is_empty(), "{:?}", spec.mismatches);

    let ctx = NegotiateCtx {
        backend: BackendKind::File,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: false,
        device_is_wrapper: false,
    };
    let cands = negotiate(&spec.format, &ctx).expect("negotiate caf lossless");
    assert_eq!(cands.len(), 3, "(2|3,x) then (4,32) then (4,24)");
    for cand in cands {
        assert!(cand.bit_perfect_possible);
        let mut out = FileOutput::lockstep();
        let rep = run_file_with_candidate(&path, cand, &mut out, true, None).expect("run caf");
        let tap = rep.session.tap.expect("tap");
        assert_eq!(tap.md5_native, expected_md5);
        assert_eq!(tap.data_frames, frames as u64);
        assert_eq!(tap.padding_violations + tap.silence_inside_data, 0);
        assert_eq!(rep.shared.underruns.load(Ordering::Relaxed), 0);
    }
}

#[test]
fn s01_caf_alac_16_44100_decodes_bit_perfect_and_matches_prng_md5() {
    verify_caf_lossless_bit_perfect(
        "alac_16_44100.caf",
        COMMITTED_CAF_ALAC_16_44100_SEED,
        44_100,
        COMMITTED_CAF_ALAC_16_44100_FRAMES,
        16,
        SourceCodecKind::Alac,
    );
}

#[test]
fn s02_caf_pcm_24_48000_decodes_bit_perfect_and_matches_prng_md5() {
    verify_caf_lossless_bit_perfect(
        "pcm24_48000.caf",
        COMMITTED_CAF_PCM_24_48000_SEED,
        48_000,
        COMMITTED_CAF_PCM_24_48000_FRAMES,
        24,
        SourceCodecKind::Pcm,
    );
}

#[test]
fn s03_ogg_vorbis_quantizes_to_integer_and_reports_lossy_source() {
    let path = assert_committed_fixture_within_64k("vorbis_44100.ogg");
    let spec = analyze_source(&path).expect("analyze vorbis_44100.ogg");
    assert_eq!(spec.codec, SourceCodecKind::Vorbis);
    assert_eq!((spec.format.rate, spec.format.channels), (44_100, 2));
    assert_eq!(spec.format.kind, SourceKind::Lossy);
    assert!(!spec.format.lossless() && spec.effective_bits.is_none());

    let mut out_a = FileOutput::lockstep();
    let rep_a = run_file_to_completion(&path, &mut out_a, false).expect("decode vorbis a");
    assert_eq!(rep_a.source_format.kind, SourceKind::Lossy);
    assert!(!rep_a.candidate.bit_perfect_possible);
    assert_eq!(rep_a.candidate.format.encoding, Encoding::Pcm);
    let fmt = rep_a.candidate.format;
    assert_eq!((fmt.container_bytes, fmt.valid_bits), (4, 32));
    let tap_a = rep_a.session.tap.expect("tap vorbis a");
    assert_eq!(tap_a.data_frames, COMMITTED_VORBIS_44100_FRAMES as u64);

    let mut out_b = FileOutput::lockstep();
    let rep_b = run_file_to_completion(&path, &mut out_b, false).expect("decode vorbis b");
    assert_eq!(
        tap_a.md5_native,
        rep_b.session.tap.expect("tap b").md5_native
    );

    for backend in [BackendKind::WasapiExclusive, BackendKind::Asio] {
        let status = evaluate_bit_perfect_status(&BitPerfectInput {
            backend,
            source_format: Some(rep_a.source_format),
            device_format: Some(rep_a.candidate.format),
            track_underruns: 0,
            silence_inside_data: 0,
            write_failures: 0,
            padding_violations: 0,
            marker_violations: 0,
            lossy_transport: false,
            unverified_asio_wrapper: false,
            endpoint_volume: EndpointVolumeIntegrity::Untouched,
        });
        assert!(!status.ok);
        assert_eq!(status.reasons, vec![NotBitPerfectReason::LossySource]);
    }
}

#[test]
fn s04_ogg_opus_unsupported_codec_returns_clear_decode_error_without_panic() {
    let path = assert_committed_fixture_within_64k("opus_48000.ogg");
    let err = analyze_source(&path).expect_err("opus in ogg must fail");
    assert!(
        matches!(err, OutputError::DecodeError(ref m) if !m.is_empty()),
        "expected DecodeError, got {err:?}"
    );
    assert!(matches!(
        PcmDecoder::open(&path, false),
        Err(OutputError::DecodeError(_))
    ));
}

#[test]
#[ignore]
fn regenerate_ogg_caf_wav_sources() {
    let out_dir = workspace_root().join("target/fixtures/committed-src");
    fs::create_dir_all(&out_dir).expect("create committed-src");
    let v = hw_safe_signal(
        COMMITTED_VORBIS_44100_SEED,
        44_100,
        COMMITTED_VORBIS_44100_FRAMES,
        2,
        16,
    );
    write_wav_pcm(&out_dir.join("vorbis_44100.wav"), 44_100, 2, 16, &v).expect("vorbis wav");
    let a = hw_safe_signal(
        COMMITTED_CAF_ALAC_16_44100_SEED,
        44_100,
        COMMITTED_CAF_ALAC_16_44100_FRAMES,
        2,
        16,
    );
    write_wav_pcm(&out_dir.join("alac_16_44100_caf.wav"), 44_100, 2, 16, &a).expect("alac wav");
    let p = hw_safe_signal(
        COMMITTED_CAF_PCM_24_48000_SEED,
        48_000,
        COMMITTED_CAF_PCM_24_48000_FRAMES,
        2,
        24,
    );
    write_wav_pcm(&out_dir.join("pcm24_48000.wav"), 48_000, 2, 24, &p).expect("pcm24 wav");
}
