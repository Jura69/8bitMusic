// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    FileOutput, OutputError, PcmDecoder, SourceKind, SpecField, SpecMismatch, analyze_source,
    pcm_buffer_pack::classify_codec, run_file_to_completion,
};
use bitmusic_test_fixtures::{
    committed_fixtures_dir,
    fixture_cache::fixture_cache_dir,
    matrix::{lossless_matrix, odd_bit_lossless_matrix},
    signal::{compute_pcm_md5, prng_full_scale_signal, prng_signal_with_effective_bits},
    wav_writer::{write_wav_extensible_custom, write_wav_f32, write_wav_pcm},
};
use symphonia::core::codecs::audio::{AudioCodecParameters, well_known::CODEC_ID_FLAC};

#[test]
fn analyze_source_matches_all_19_matrix_fixtures() {
    for fix in lossless_matrix().iter().chain(odd_bit_lossless_matrix()) {
        let m = analyze_source(&fix.path)
            .unwrap_or_else(|e| panic!("analyze_source failed on {}: {e}", fix.spec.name));
        assert_eq!(m.format.rate, fix.spec.sample_rate);
        assert_eq!(m.format.channels, fix.spec.channels);
        assert_eq!(
            m.format.kind,
            SourceKind::Pcm {
                bits: fix.spec.stream_bits()
            }
        );
        assert_eq!(m.effective_bits, Some(fix.spec.bits));
        assert_eq!(m.total_frames, fix.frames as u64);
        assert!(
            m.mismatches.is_empty(),
            "unexpected mismatches on {}: {:?}",
            fix.spec.name,
            m.mismatches
        );
    }
}

#[test]
fn file_24bit_containing_16bit_data_reports_effective_16_and_plays_24bit() {
    let dir = fixture_cache_dir();
    let path = dir.join("wav_24bit_with_16bit_effective_data.wav");
    let frames = 4_096usize;
    let samples = prng_signal_with_effective_bits(0x2416_CAFE, frames, 2, 24, 16);
    let expected_md5 = compute_pcm_md5(&samples, 24);
    write_wav_pcm(&path, 96_000, 2, 24, &samples).expect("write 24-bit wav with 16-bit data");

    let spec = analyze_source(&path).expect("analyze 24-in-16 effective");
    assert_eq!(spec.format.kind, SourceKind::Pcm { bits: 24 });
    assert_eq!(spec.effective_bits, Some(16));
    assert_eq!(spec.total_frames, frames as u64);
    assert!(spec.mismatches.is_empty());

    let mut out = FileOutput::lockstep();
    let rep = run_file_to_completion(&path, &mut out, true).expect("play 24-bit file");
    assert_eq!(rep.source_format.kind, SourceKind::Pcm { bits: 24 });
    let tap = rep.session.tap.expect("tap");
    assert_eq!(tap.data_frames, frames as u64);
    assert_eq!(tap.md5_native, expected_md5);
    assert_eq!(tap.padding_violations, 0);
}

#[test]
fn wav_declaring_20_valid_bits_with_leading_silence_and_24bit_data_plays_untruncated() {
    let dir = fixture_cache_dir();
    let path = dir.join("wav_declared20_leading_silence_actual24.wav");
    let silent_frames = 96_000usize * 3; // 3 full seconds of absolute silence at 96 kHz (>250 packets)
    let active_frames = 4_096usize;
    let total_frames = silent_frames + active_frames;
    let mut samples = vec![0i32; silent_frames * 2];
    samples.extend(prng_full_scale_signal(0x2024_BEEF, active_frames, 2, 24));
    let expected_md5_24 = compute_pcm_md5(&samples, 24);
    write_wav_extensible_custom(&path, 96_000, 2, 24, 20, None, &samples)
        .expect("write custom extensible wav with leading silence");

    let dec = PcmDecoder::open(&path, true).expect("open PcmDecoder");
    assert_eq!(dec.source_format().kind, SourceKind::Pcm { bits: 24 });

    let spec = analyze_source(&path).expect("analyze mismatched valid bits");
    assert_eq!(spec.format.kind, SourceKind::Pcm { bits: 24 });
    assert_eq!(spec.effective_bits, Some(24));
    assert_eq!(spec.total_frames, total_frames as u64);
    assert_eq!(
        spec.mismatches,
        vec![SpecMismatch {
            field: SpecField::BitsPerSample,
            declared: 20,
            measured: 24,
        }]
    );

    let mut out = FileOutput::lockstep();
    let rep = run_file_to_completion(&path, &mut out, true).expect("play full 24-bit");
    assert_eq!(rep.source_format.kind, SourceKind::Pcm { bits: 24 });
    let tap = rep.session.tap.expect("tap");
    assert_eq!(tap.data_frames, total_frames as u64);
    assert_eq!(tap.md5_native, expected_md5_24);
    assert_eq!(tap.padding_violations, 0);

    // Also verify measured == effective_bits (e.g. 22 effective bits in 24-bit word when 20 declared)
    let path22 = dir.join("wav_declared20_effective22.wav");
    let samples22 = prng_signal_with_effective_bits(0x2022_CAFE, 2_048, 2, 24, 22);
    write_wav_extensible_custom(&path22, 96_000, 2, 24, 20, None, &samples22).expect("write 22eff");
    let spec22 = analyze_source(&path22).expect("analyze 22eff");
    assert_eq!(spec22.format.kind, SourceKind::Pcm { bits: 24 });
    assert_eq!(spec22.effective_bits, Some(22));
    assert_eq!(
        spec22.mismatches,
        vec![SpecMismatch {
            field: SpecField::BitsPerSample,
            declared: 20,
            measured: 22,
        }]
    );
}

#[test]
fn wav_header_declaring_more_frames_than_actual_data_records_total_frames_mismatch() {
    let dir = fixture_cache_dir();
    let path = dir.join("wav_declared_10000_actual_4000.wav");
    let actual_frames = 4_000usize;
    let declared_frames = 10_000u32;
    let samples = prng_full_scale_signal(0x4000_1000, actual_frames, 2, 16);
    write_wav_extensible_custom(&path, 48_000, 2, 16, 16, Some(declared_frames), &samples)
        .expect("write wav with larger declared frame count");

    let spec = analyze_source(&path).expect("analyze frame-mismatched wav");
    assert_eq!(spec.total_frames, actual_frames as u64);
    assert_eq!(
        spec.mismatches,
        vec![SpecMismatch {
            field: SpecField::TotalFrames,
            declared: u64::from(declared_frames),
            measured: actual_frames as u64,
        }]
    );
}

#[test]
fn silence_and_lossy_and_float_and_missing_codec_params_follow_contract() {
    let dir = fixture_cache_dir();

    // 1. All-silence PCM -> effective_bits = None
    let silent_path = dir.join("wav_16_silent.wav");
    write_wav_pcm(&silent_path, 44_100, 2, 16, &[0i32; 2_000]).expect("write silent wav");
    let silent_spec = analyze_source(&silent_path).expect("analyze silent wav");
    assert_eq!(silent_spec.format.kind, SourceKind::Pcm { bits: 16 });
    assert_eq!(silent_spec.effective_bits, None);
    assert_eq!(silent_spec.total_frames, 1_000);

    // 2. Float32 WAV -> effective_bits = None, SourceKind::Float { bits: 32 }
    let flt_path = dir.join("wav_f32_spec.wav");
    write_wav_f32(&flt_path, 48_000, 2, &[0.25f32; 2_000]).expect("write f32 wav");
    let flt_spec = analyze_source(&flt_path).expect("analyze f32 wav");
    assert_eq!(flt_spec.format.kind, SourceKind::Float { bits: 32 });
    assert_eq!(flt_spec.effective_bits, None);
    assert_eq!(flt_spec.total_frames, 1_000);

    // 3. Committed MP3 and AAC -> effective_bits = None, SourceKind::Lossy
    for name in ["mp3_lame_44100.mp3", "aac_lc_44100.m4a"] {
        let p = committed_fixtures_dir().join(name);
        let s = analyze_source(&p).expect("analyze lossy fixture");
        assert_eq!(s.format.kind, SourceKind::Lossy);
        assert_eq!(s.effective_bits, None);
        assert!(s.total_frames > 0);
    }

    // 4. Codec classification without bits_per_sample on variable-bit codec rejects guessing
    let mut params = AudioCodecParameters::new();
    params
        .for_codec(CODEC_ID_FLAC)
        .with_sample_rate(44_100)
        .with_channels(symphonia::core::audio::Channels::Discrete(2));
    assert!(matches!(
        classify_codec(&params),
        Err(OutputError::DecodeError(_))
    ));
}
