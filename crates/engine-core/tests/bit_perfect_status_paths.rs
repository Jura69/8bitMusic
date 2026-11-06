// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::*;
use bitmusic_test_fixtures::{
    committed_fixtures_dir, dsd_reference::prng_dsd_stream, dsf_writer::write_dsf_file,
    fixture_cache::fixture_cache_dir, wav_writer::write_wav_f32,
};
use std::path::Path;
use std::sync::{Arc, Mutex, atomic::Ordering};
use std::time::Duration;

struct ExclusiveSimOutput {
    inner: FileOutput,
    caps: VolumeCaps,
    last_set_db: Arc<Mutex<Option<f32>>>,
    corrupt_dop_marker: bool,
}

impl ExclusiveSimOutput {
    fn new(inner: FileOutput, caps: VolumeCaps) -> Self {
        Self {
            inner,
            caps,
            last_set_db: Arc::new(Mutex::new(None)),
            corrupt_dop_marker: false,
        }
    }
}
impl AudioOutput for ExclusiveSimOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::WasapiExclusive
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        self.inner.supports(f)
    }
    fn open(
        &mut self,
        f: &DeviceFormat,
        src: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        self.inner.open(f, src, Arc::clone(&shared), opts)?;
        if self.corrupt_dop_marker {
            shared.marker_violations.store(2, Ordering::Relaxed);
        }
        Ok(())
    }
    fn start(&mut self) -> Result<(), OutputError> {
        self.inner.start()
    }
    fn stop(&mut self) -> Result<(), OutputError> {
        self.inner.stop()
    }
    fn close(&mut self) -> Result<SessionReport, OutputError> {
        self.inner.close()
    }
    fn volume_caps(&self) -> VolumeCaps {
        self.caps
    }
    fn set_hardware_volume(&mut self, db: f32) -> Result<(), OutputError> {
        let clamped = clamp_hardware_volume(&self.caps, db)?;
        *self.last_set_db.lock().unwrap() = Some(clamped);
        Ok(())
    }
}

fn play_single<O: AudioOutput + 'static>(out: O, id: u64, path: &Path) -> (Player, PlayerSnapshot) {
    let player = Player::new(out).unwrap();
    player.load(vec![TrackRef::new(id, path)], 0).unwrap();
    player.play().unwrap();
    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    let snap = player.snapshot();
    (player, snap)
}

#[test]
fn critical_flac_24_96_exclusive_zero_underrun_is_bit_perfect() {
    let f24 = committed_fixtures_dir().join("flac_24_96000.flac");
    let caps = decide_volume_caps(ENDPOINT_HARDWARE_SUPPORT_VOLUME, -0.248, 0.0, 0.00195);
    let out = ExclusiveSimOutput::new(FileOutput::lockstep(), caps);
    let (player, snap) = play_single(out, 1, &f24);
    assert!(snap.bit_perfect.ok && snap.bit_perfect.reasons.is_empty());
    assert!(snap.bit_perfect.software_volume_untouched && snap.bit_perfect.dsp_bypassed);
    let evs = player.drain_events();
    let bp_ev = evs
        .iter()
        .filter(|e| matches!(e, PlayerEvent::BitPerfectChanged(_)))
        .count();
    assert_eq!(bp_ev, 1, "BitPerfectChanged must not repeat");
}

#[test]
fn critical_mp3_lossy_and_wav_float32_report_exact_source_reasons() {
    let mp3 = committed_fixtures_dir().join("mp3_lame_44100.mp3");
    let out1 = ExclusiveSimOutput::new(FileOutput::lockstep(), VolumeCaps::default());
    let (_, s_mp3) = play_single(out1, 1, &mp3);
    assert_eq!(s_mp3.bit_perfect.reasons[0].code(), "LOSSY_SOURCE");
    let wav_f32 = fixture_cache_dir().join("p7_float32_48k.wav");
    write_wav_f32(&wav_f32, 48_000, 2, &[0.1f32; 4_800]).unwrap();
    let out2 = ExclusiveSimOutput::new(FileOutput::lockstep(), VolumeCaps::default());
    let (_, s_flt) = play_single(out2, 2, &wav_f32);
    assert_eq!(s_flt.bit_perfect.reasons[0].code(), "FLOAT_SOURCE");
}

#[test]
fn critical_file_output_and_exclusive_simulated_underrun_report_underrun() {
    let f16 = committed_fixtures_dir().join("flac_16_44100.flac");
    let (_, s_file) = play_single(FileOutput::free_run(vec![1, 2]), 1, &f16);
    let rf = &s_file.bit_perfect.reasons;
    assert!(rf.contains(&NotBitPerfectReason::NonExclusiveBackend));
    assert!(rf.iter().any(|r| r.code() == "UNDERRUN"));

    let out_excl = ExclusiveSimOutput::new(FileOutput::free_run(vec![1]), VolumeCaps::default());
    let (_, s_excl) = play_single(out_excl, 2, &f16);
    let re = &s_excl.bit_perfect.reasons;
    assert!(!re.contains(&NotBitPerfectReason::NonExclusiveBackend));
    assert!(re.contains(&NotBitPerfectReason::Underrun { count: 1 }));
}

#[test]
fn high_volume_caps_rules_xi1_hardware_and_asio_locked() {
    let xi1 = decide_volume_caps(ENDPOINT_HARDWARE_SUPPORT_VOLUME, -0.248, 0.0, 0.00195);
    assert!(matches!(
        xi1,
        VolumeCaps::Locked {
            reason: VolumeLockReason::RangeTooSmall { span_db, .. }
        } if (span_db - 0.248).abs() < 1e-4
    ));
    let hw = decide_volume_caps(ENDPOINT_HARDWARE_SUPPORT_VOLUME, -60.0, 0.0, 0.5);
    let expected_hw = VolumeCaps::Hardware {
        min_db: -60.0,
        max_db: 0.0,
        step_db: 0.5,
    };
    assert_eq!(hw, expected_hw);
    let asio_caps = VolumeCaps::Locked {
        reason: VolumeLockReason::AsioNoVolume,
    };
    let out_hw = ExclusiveSimOutput::new(FileOutput::lockstep(), hw);
    let set_spy = Arc::clone(&out_hw.last_set_db);
    let player = Player::new(out_hw).unwrap();
    player.set_hardware_volume(-15.5).unwrap();
    assert_eq!(*set_spy.lock().unwrap(), Some(-15.5));
    assert_eq!(player.snapshot().volume_db, -15.5);
    player.set_hardware_volume(-90.0).unwrap();
    assert_eq!(player.snapshot().volume_db, -60.0);
    let p_locked = Player::new(ExclusiveSimOutput::new(FileOutput::lockstep(), asio_caps)).unwrap();
    assert_eq!(p_locked.snapshot().volume_caps, asio_caps);
    let err = p_locked.set_hardware_volume(-6.0);
    assert_eq!(err, Err(OutputError::VolumeLocked));
}
#[test]
fn medium_dop_corrupted_marker_and_table_reasons() {
    let fmt = DeviceFormat {
        rate: 176_400,
        channels: 2,
        container_bytes: 3,
        valid_bits: 24,
        encoding: Encoding::Dop,
    };
    let mut tap = HashTap::with_native_bits(fmt, 1);
    let (_, mark_v) = tap.record_data_frames(&[0xAA, 0xBB, 0x00, 0xCC, 0xDD, 0x00], 1);
    assert_eq!(mark_v, 2);
    let dsf = fixture_cache_dir().join("p7_dop_bad_marker.dsf");
    write_dsf_file(&dsf, 2_822_400, 2, true, &prng_dsd_stream(0x77, 1_024, 2)).unwrap();
    let mut out = ExclusiveSimOutput::new(FileOutput::lockstep(), VolumeCaps::default());
    out.corrupt_dop_marker = true;
    let opts = PlayerOptions {
        dop_enabled_for_device: true,
        ..Default::default()
    };
    let player = Player::with_options(out, opts).unwrap();
    player.load(vec![TrackRef::new(7, &dsf)], 0).unwrap();
    player.play().unwrap();
    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    let r = player.snapshot().bit_perfect.reasons;
    assert!(r.contains(&NotBitPerfectReason::DopMarkerViolation { count: 2 }));
    let src = SourceFormat {
        rate: 96_000,
        channels: 2,
        kind: SourceKind::Pcm { bits: 24 },
    };
    let eval = evaluate_bit_perfect_status(&BitPerfectInput {
        backend: BackendKind::WasapiExclusive,
        source_format: Some(src),
        device_format: Some(fmt),
        track_underruns: 2,
        silence_inside_data: 16,
        write_failures: 1,
        padding_violations: 3,
        marker_violations: 4,
        lossy_transport: false,
        unverified_asio_wrapper: false,
        endpoint_volume: EndpointVolumeIntegrity::Untouched,
    });
    assert_eq!(eval.reasons.len(), 6);
    let r = NotBitPerfectReason::FormatMismatch;
    assert_eq!(r.code(), "FORMAT_MISMATCH");
}
