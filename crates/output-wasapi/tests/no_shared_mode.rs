// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{
    AudioOutput, DeviceFormat, Encoding, HashTap, OpenOptions, OutputError, OutputShared,
    RtRingReader, device_frame_bytes, ring_frame_bytes,
};
use bitmusic_output_wasapi::{WRONG_COM_APARTMENT, WasapiExclusiveOutput, prepare_next_period};
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering::{Acquire, Release};

#[test]
fn output_wasapi_src_contains_no_shared_mode_or_autoconvert_or_raw_silence_fill() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let forbidden = [
        concat!("AUDCLNT_SHAREMODE_", "SHARED"),
        concat!("ShareMode::", "Shared"),
        concat!("Polling", "Shared"),
        concat!("Events", "Shared"),
        concat!("InitializeShared", "AudioStream"),
        concat!("AUTOCONVERT", "PCM"),
        concat!("SRC_DEFAULT_", "QUALITY"),
        concat!("fill(", "0x69)"),
    ];

    let mut checked_files = 0usize;
    for entry in fs::read_dir(&src_dir).expect("read crates/output-wasapi/src") {
        let entry = entry.expect("dir entry");
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("rs") {
            continue;
        }
        checked_files += 1;
        let content = fs::read_to_string(&path).expect("read source file");
        for token in &forbidden {
            assert!(
                !content.contains(token),
                "forbidden token `{token}` found in {}",
                path.display()
            );
        }
    }
    assert!(checked_files >= 5, "expected at least 5 .rs files in src/");
}

#[test]
fn open_from_sta_thread_returns_wrong_com_apartment_and_preserves_consumer() {
    let handle = std::thread::spawn(|| {
        wasapi::initialize_sta()
            .ok()
            .expect("initialize STA on dedicated test thread");
        let mut out = WasapiExclusiveOutput::default_device();
        let fmt = DeviceFormat {
            rate: 44_100,
            channels: 2,
            container_bytes: 2,
            valid_bits: 16,
            encoding: Encoding::Pcm,
        };
        let (mut prod, cons) = rtrb::RingBuffer::<u8>::new(256);
        prod.push(0x5A).expect("push test byte");
        let shared = Arc::new(OutputShared::new());
        let err = out
            .open(&fmt, cons, shared, OpenOptions::default())
            .expect_err("open from STA thread must fail with WrongComApartment");
        assert_eq!(err.error, OutputError::InvalidState(WRONG_COM_APARTMENT));
        assert_eq!(
            err.consumer.slots(),
            1,
            "consumer must be preserved and returned inside OpenFailure"
        );
        wasapi::deinitialize();
    });
    handle.join().expect("STA test thread must not panic");
}

#[test]
fn dop_3b24_and_4b32_post_drain_periods_preserve_continuous_marker_alternation() {
    for (cb, vb) in [(3u8, 24u8), (4u8, 32u8)] {
        let fmt = DeviceFormat {
            rate: 176_400,
            channels: 2,
            container_bytes: cb,
            valid_bits: vb,
            encoding: Encoding::Dop,
        };
        let pf = 7usize; // Odd period frame count to test marker handoff across period boundaries
        let dev_fb = device_frame_bytes(&fmt);
        let ring_fb = ring_frame_bytes(&fmt);
        let min_prime = pf * ring_fb;

        let shared = OutputShared::new();
        let (mut prod, mut cons) = rtrb::RingBuffer::<u8>::new(pf * ring_fb * 4);
        let mut tap = HashTap::with_native_bits(fmt, 1);
        let mut reader = RtRingReader::new(fmt, 2, 0);
        let mut scratch = vec![0u8; pf * dev_fb];

        // Push 2 full periods (14 frames) of DoP payload bytes (0xA5).
        prod.push_entire_slice(&vec![0xA5u8; 2 * pf * ring_fb])
            .expect("push 2 periods of DoP data");

        let mut expected_marker = 0x05u8;
        let assert_period_markers = |buf: &[u8], is_silence: bool, exp_marker: &mut u8| {
            for frame in buf.chunks_exact(dev_fb) {
                for ch_sample in frame.chunks_exact(cb as usize) {
                    if cb == 4 {
                        assert_eq!(ch_sample[0], 0x00, "4B/32 DoP LSB padding must be 0x00");
                    }
                    let payload = &ch_sample[(cb as usize - 3)..(cb as usize - 1)];
                    if is_silence {
                        assert_eq!(payload, &[0x69, 0x69], "DoP silence payload must be 0x69");
                    } else {
                        assert_eq!(payload, &[0xA5, 0xA5], "DoP data payload must match input");
                    }
                    let marker = ch_sample[cb as usize - 1];
                    assert_eq!(
                        marker, *exp_marker,
                        "DoP marker must strictly alternate 0x05/0xFA across all frames"
                    );
                }
                *exp_marker = if *exp_marker == 0x05 { 0xFA } else { 0x05 };
            }
        };

        // 1. Pull & commit 2 streaming data periods.
        for _ in 0..2 {
            let s = prepare_next_period(
                &mut reader,
                &mut cons,
                &shared,
                Some(&mut tap),
                &mut scratch,
                min_prime,
            );
            assert_eq!(s.data_frames, pf);
            assert_period_markers(&scratch, false, &mut expected_marker);
            reader.commit_period(&scratch, s, &shared, Some(&mut tap));
        }

        // 2. Signal EOS and pull & commit 3 draining periods (transition + 2 drain periods) until `drained == true`.
        shared.eos.store(true, Release);
        for _ in 0..3 {
            assert!(!shared.drained.load(Acquire));
            let s = prepare_next_period(
                &mut reader,
                &mut cons,
                &shared,
                Some(&mut tap),
                &mut scratch,
                min_prime,
            );
            assert_eq!((s.data_frames, s.silence_frames), (0, pf));
            assert_period_markers(&scratch, true, &mut expected_marker);
            reader.commit_period(&scratch, s, &shared, Some(&mut tap));
        }
        assert!(
            shared.drained.load(Acquire),
            "must be drained after transition + 2 drain periods"
        );

        // 3. Pull & commit 6 more periods AFTER `drained == true` (>= 5 required by audit A3).
        for _ in 0..6 {
            let s = prepare_next_period(
                &mut reader,
                &mut cons,
                &shared,
                Some(&mut tap),
                &mut scratch,
                min_prime,
            );
            assert_eq!(
                (s.data_frames, s.silence_frames, s.was_streaming_underrun),
                (0, pf, false)
            );
            assert_period_markers(&scratch, true, &mut expected_marker);
            reader.commit_period(&scratch, s, &shared, Some(&mut tap));
        }

        let rep = tap.report();
        assert_eq!(rep.data_frames, (2 * pf) as u64);
        assert_eq!(rep.marker_violations, 0);
        assert_eq!(rep.padding_violations, 0);
        assert_eq!(rep.silence_inside_data, 0);
    }
}
