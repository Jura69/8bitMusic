// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    AudioOutput, BackendKind, BitPerfectInput, DeviceFormat, DsdMode, Encoding,
    EndpointVolumeIntegrity, FileOutput, HashTap, NegotiateCtx, NotBitPerfectReason, NullOutput,
    OpenFailure, OpenOptions, OutputError, OutputErrorFlags as Flag, OutputShared, Player,
    PlayerEvent, PlayerOptions, PlayerState, SessionReport, SourceFormat, SourceKind, TrackRef,
    evaluate_bit_perfect_status, is_format_bit_perfect_match, negotiate, run_file_with_candidate,
};
use bitmusic_test_fixtures::{
    COMMITTED_FLAC_16_44100_FRAMES as F16, COMMITTED_FLAC_16_44100_SEED as S16,
    COMMITTED_FLAC_24_96000_FRAMES as F24, COMMITTED_FLAC_24_96000_SEED as S24,
    committed_fixtures_dir, flac_cli::read_flac_streaminfo_md5, prng::compute_native_pcm_md5,
    signal::prng_full_scale_signal,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const fn pcm_src(rate: u32, bits: u8) -> SourceFormat {
    SourceFormat {
        rate,
        channels: 2,
        kind: SourceKind::Pcm { bits },
    }
}
const fn dev_fmt(rate: u32, cb: u8, vb: u8, encoding: Encoding) -> DeviceFormat {
    DeviceFormat {
        rate,
        channels: 2,
        container_bytes: cb,
        valid_bits: vb,
        encoding,
    }
}

struct FakeLossyOutput(NullOutput, bool, Arc<AtomicU64>);
impl AudioOutput for FakeLossyOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::WasapiExclusive
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        self.0.supports(f)
    }
    fn open(
        &mut self,
        f: &DeviceFormat,
        src: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        self.0.open(f, src, shared, opts)
    }
    fn start(&mut self) -> Result<(), OutputError> {
        Ok(())
    }
    fn stop(&mut self) -> Result<(), OutputError> {
        self.0.stop()
    }
    fn close(&mut self) -> Result<SessionReport, OutputError> {
        self.0.close()
    }
    fn lossy_transport(&self) -> bool {
        self.2.fetch_add(1, Ordering::Relaxed);
        self.1
    }
}

#[test]
fn row_a_24_in_32_candidate_packs_and_hashes_16bit_and_24bit_with_zero_low_byte_padding() {
    let dir = committed_fixtures_dir();
    let ctx = NegotiateCtx {
        backend: BackendKind::WasapiExclusive,
        dsd_mode: DsdMode::Dop,
        dop_enabled_for_device: true,
        device_is_wrapper: false,
    };
    for (file_name, rate, bits, seed, frames) in [
        ("flac_16_44100.flac", 44_100u32, 16u8, S16, F16),
        ("flac_24_96000.flac", 96_000u32, 24u8, S24, F24),
    ] {
        let path = dir.join(file_name);
        let cands = negotiate(&pcm_src(rate, bits), &ctx).unwrap();
        let last = *cands.last().unwrap();
        assert_eq!(last.format, dev_fmt(rate, 4, 24, Encoding::Pcm));
        assert!(last.bit_perfect_possible);

        let sig = prng_full_scale_signal(seed, frames, 2, bits);
        let expected_md5 = compute_native_pcm_md5(&sig, bits);
        assert_eq!(expected_md5, read_flac_streaminfo_md5(&path).unwrap());

        let dump = bitmusic_test_fixtures::fixture_cache::fixture_cache_dir()
            .join(format!("row_a_4b24_{bits}_{rate}.raw"));
        let mut out = FileOutput::lockstep().with_dump_path(dump.clone());
        let rep = run_file_with_candidate(&path, last, &mut out, true, None).unwrap();

        let tap = rep.session.tap.unwrap();
        assert_eq!(tap.md5_native, expected_md5);
        assert_eq!(tap.data_frames, frames as u64);
        let viols = tap.padding_violations + tap.marker_violations + tap.silence_inside_data;
        assert_eq!(viols, 0);
        assert_eq!(rep.shared.padding_violations.load(Ordering::Relaxed), 0);
        let raw = std::fs::read(&dump).unwrap();
        assert_eq!(raw.len(), frames * 2 * 4);
        assert!(raw.as_chunks::<4>().0.iter().all(|s| s[0] == 0x00));
    }
}

#[test]
fn row_a_bit_perfect_status_and_hash_tap_enforces_24_in_32_rules() {
    let d16 = dev_fmt(44_100, 4, 24, Encoding::Pcm);
    let d24 = dev_fmt(96_000, 4, 24, Encoding::Pcm);
    let d_dop = dev_fmt(176_400, 4, 24, Encoding::Dop);
    let dsd_rate_hz = 2_822_400;
    let s_dsd = SourceFormat {
        rate: dsd_rate_hz,
        channels: 2,
        kind: SourceKind::Dsd { dsd_rate_hz },
    };
    assert!(is_format_bit_perfect_match(&pcm_src(44_100, 16), &d16));
    assert!(is_format_bit_perfect_match(&pcm_src(96_000, 24), &d24));
    assert!(!is_format_bit_perfect_match(&pcm_src(96_000, 32), &d24));
    assert!(is_format_bit_perfect_match(&s_dsd, &d_dop));

    let st = evaluate_bit_perfect_status(&BitPerfectInput {
        backend: BackendKind::WasapiExclusive,
        source_format: Some(pcm_src(96_000, 32)),
        device_format: Some(d24),
        track_underruns: 0,
        silence_inside_data: 0,
        write_failures: 0,
        padding_violations: 0,
        marker_violations: 0,
        lossy_transport: false,
        unverified_asio_wrapper: false,
        endpoint_volume: EndpointVolumeIntegrity::Untouched,
    });
    assert!((!st.ok, &st.reasons[..]) == (true, &[NotBitPerfectReason::FormatMismatch][..]));
    let r_lossy = NotBitPerfectReason::LossyTransport;
    assert_eq!(r_lossy.code(), "LOSSY_TRANSPORT");

    let mut tap = HashTap::with_native_bits(d24, 24);
    let (pad_v, _) = tap.record_data_frames(&[0x00, 0x11, 0x22, 0x33, 0x04, 0x44, 0x55, 0x66], 1);
    assert_eq!((pad_v, tap.report().padding_violations), (1, 1));
}

#[test]
fn row_b_and_r6_events_not_firing_and_lossy_transport_propagate_through_player() {
    let flac_path = committed_fixtures_dir().join("flac_16_44100.flac");
    for (flag, kind) in [
        (Flag::EventsNotFiring, OutputError::EventsNotFiring),
        (Flag::DeviceInvalidated, OutputError::DeviceInvalidated),
    ] {
        let player = Player::with_options(NullOutput::new(), PlayerOptions::default()).unwrap();
        player.load(vec![TrackRef::new(1, &flac_path)], 0).unwrap();
        player.play().unwrap();
        let _ = player.drain_events();
        player.shared().set_error(flag);
        let deadline = Instant::now() + Duration::from_secs(2);
        while player.snapshot().state != PlayerState::Error {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(player.snapshot().state, PlayerState::Error);
        assert_eq!(player.reopen_count(), 0);
        let evs = player.drain_events();
        assert!(evs.contains(&PlayerEvent::OutputError { kind }));
    }

    let lt = [NotBitPerfectReason::LossyTransport];
    for lossy in [true, false] {
        let calls = Arc::new(AtomicU64::new(0));
        let out = FakeLossyOutput(NullOutput::new(), lossy, Arc::clone(&calls));
        let player = Player::with_options(out, PlayerOptions::default()).unwrap();
        player.load(vec![TrackRef::new(1, &flac_path)], 0).unwrap();
        player.play().unwrap();
        std::thread::sleep(Duration::from_millis(70));
        let ps = player.snapshot();
        assert_eq!(ps.state, PlayerState::Playing);
        let exp = if lossy { &lt[..] } else { &[] };
        assert_eq!(
            (ps.bit_perfect.ok, &ps.bit_perfect.reasons[..]),
            (!lossy, exp)
        );
        assert_eq!(calls.load(Ordering::Relaxed), 1);
        player.stop().unwrap();
        for ev in player.drain_events() {
            if let PlayerEvent::BitPerfectChanged(st) = ev {
                assert_eq!((st.ok, &st.reasons[..]), (!lossy, exp));
            }
        }
    }
}
