// SPDX-License-Identifier: GPL-3.0-or-later

mod lossy_and_seek;

use bitmusic_engine_core::{
    AudioOutput, BackendKind, DeviceFormat, Encoding, OpenFailure, OpenOptions, OutputError,
    OutputErrorFlags, OutputShared, PacedOutput, Player, PlayerEvent, PlayerState, SessionReport,
    TrackId, TrackRef,
};
use bitmusic_test_fixtures::{
    committed_fixtures_dir, fixture_cache::fixture_cache_dir, flac_cli::read_flac_streaminfo_md5,
    prng::compute_native_pcm_md5, signal::prng_full_scale_signal, wav_writer::write_wav_pcm,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

pub struct StopSpyOutput {
    inner: PacedOutput,
    stop_calls: Arc<AtomicUsize>,
}

impl StopSpyOutput {
    pub fn new(inner: PacedOutput, stop_calls: Arc<AtomicUsize>) -> Self {
        Self { inner, stop_calls }
    }
}

impl AudioOutput for StopSpyOutput {
    fn backend(&self) -> BackendKind {
        self.inner.backend()
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        self.inner.supports(f)
    }
    fn open(
        &mut self,
        f: &DeviceFormat,
        s: rtrb::Consumer<u8>,
        sh: Arc<OutputShared>,
        o: OpenOptions,
    ) -> Result<(), OpenFailure> {
        self.inner.open(f, s, sh, o)
    }
    fn start(&mut self) -> Result<(), OutputError> {
        self.inner.start()
    }
    fn stop(&mut self) -> Result<(), OutputError> {
        self.stop_calls.fetch_add(1, Ordering::Relaxed);
        self.inner.stop()
    }
    fn close(&mut self) -> Result<SessionReport, OutputError> {
        self.inner.close()
    }
}

#[test]
fn scenario_5_pause_resume_pcm_and_dop_dsd_silence_flag() {
    let f16 = committed_fixtures_dir().join("flac_16_44100.flac");
    let md5_16 = read_flac_streaminfo_md5(&f16).expect("md5");
    let stop_calls = Arc::new(AtomicUsize::new(0));
    let out = StopSpyOutput::new(PacedOutput::new(256), Arc::clone(&stop_calls));
    let player = Player::new(out).expect("player");
    player
        .load(vec![TrackRef::new(1u64, &f16)], 0)
        .expect("load");
    player.play().expect("play");
    thread::sleep(Duration::from_millis(40));

    player.pause().expect("pause pcm");
    assert_eq!(player.snapshot().state, PlayerState::Paused);
    assert_eq!(stop_calls.load(Ordering::Relaxed), 1);
    thread::sleep(Duration::from_millis(500));
    player.resume().expect("resume pcm");

    player.override_active_encoding_for_test(Encoding::Dop);
    player.pause().expect("pause dop");
    assert!(player.shared().dsd_pause_silence.load(Ordering::Acquire));
    assert_eq!(stop_calls.load(Ordering::Relaxed), 1);
    player.resume().expect("resume dop");
    assert!(!player.shared().dsd_pause_silence.load(Ordering::Acquire));
    player.override_active_encoding_for_test(Encoding::Pcm);

    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    let reps = player.session_reports();
    let tap = reps[0].tap.as_ref().expect("tap");
    assert_eq!((tap.data_frames, tap.md5_native), (8_820, md5_16));
}

#[test]
fn scenario_6_driver_reset_reopens_and_3_rt_stalls_enter_error_and_device_invalidated() {
    let dir = fixture_cache_dir();
    let samples = prng_full_scale_signal(0xFA40_0006, 44_100, 2, 16);
    let wav = dir.join("p4_s6_1s.wav");
    write_wav_pcm(&wav, 44_100, 2, 16, &samples).expect("wav");

    let player = Player::new(PacedOutput::new(256)).expect("player");
    player
        .load(vec![TrackRef::new(61u64, &wav)], 0)
        .expect("load");
    player.play().expect("play");
    thread::sleep(Duration::from_millis(80));
    player
        .shared()
        .set_error(OutputErrorFlags::DriverResetRequest);
    assert!(player.wait_until_stopped(Duration::from_secs(10)));
    assert_eq!(player.snapshot().state, PlayerState::Stopped);
    assert_eq!(player.reopen_count(), 1);
    let reps = player.session_reports();
    assert_eq!(reps.len(), 2);
    let tap2 = reps[1].tap.as_ref().expect("tap2");
    assert!(tap2.data_frames > 0 && tap2.data_frames < 44_100);
    let resume_frame = 44_100 - (tap2.data_frames as usize);
    assert_eq!(
        tap2.md5_native,
        compute_native_pcm_md5(&samples[resume_frame * 2..], 16)
    );

    let player2 = Player::new(PacedOutput::new(256)).expect("player2");
    player2
        .load(vec![TrackRef::new(62u64, &wav)], 0)
        .expect("load");
    player2.play().expect("play");
    for _ in 0..3 {
        thread::sleep(Duration::from_millis(50));
        player2.shared().set_error(OutputErrorFlags::RtStalled);
    }
    let deadline = Instant::now() + Duration::from_secs(5);
    while player2.snapshot().state != PlayerState::Error && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(player2.snapshot().state, PlayerState::Error);
    assert!(player2.drain_events().iter().any(|e| matches!(
        e,
        PlayerEvent::OutputError {
            kind: OutputError::RtStalled
        }
    )));

    let player3 = Player::new(PacedOutput::new(256)).expect("player3");
    player3
        .load(vec![TrackRef::new(63u64, &wav)], 0)
        .expect("load");
    player3.play().expect("play");
    thread::sleep(Duration::from_millis(40));
    player3
        .shared()
        .set_error(OutputErrorFlags::DeviceInvalidated);
    assert!(player3.wait_until_stopped(Duration::from_secs(5)));
    assert_eq!(player3.snapshot().state, PlayerState::Error);
    assert_eq!(player3.snapshot().track_id, Some(TrackId(63)));
}
