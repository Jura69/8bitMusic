// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

pub mod aac_gapless_trim;
pub mod decoder_prefetch;
pub mod dff_parser;
pub mod dop_packing;
pub mod dsd_decoder;
pub mod dsf_parser;
pub mod file_output;
pub mod flac_stream_source;
pub mod format;
pub mod hash_tap;
pub mod negotiate;
pub mod null_output;
pub mod output;
pub mod output_shared;
pub mod pcm_buffer_pack;
pub mod pcm_decoder;
pub mod pipeline;
pub mod pipeline_session;
pub mod play_queue;
pub mod player;
pub(crate) mod player_actions;
pub(crate) mod player_control;
pub(crate) mod player_session;
pub mod player_snapshot;
pub(crate) mod player_worker;
pub mod rt_ring_reader;
pub mod rt_silence;
pub mod sample_packing;
pub mod source_spec;
pub mod track_boundaries;

pub use aac_gapless_trim::{
    ItunSmpb, inject_itunsmpb_into_m4a, parse_itunsmpb_hex, parse_mp4_itunsmpb, probe_m4a_itunsmpb,
};
pub use decoder_prefetch::{
    DecoderOpenHook, DecoderPrefetch, PREFETCH_THRESHOLD, PacedOutput, open_decoder_with_hook,
};
pub use dff_parser::{parse_dff_bytes, parse_dff_header};
pub use dop_packing::{
    DOP_MARKER_EVEN, DOP_MARKER_ODD, DSD_SILENCE_BYTE, is_known_dop_device, next_dop_marker,
    pack_dop_ring_slices, pack_dop_sample, pack_dop_silence_frames, unpack_dop_sample,
};
pub use dsd_decoder::{
    DSF_BLOCK_SIZE, DsdDataLayout, DsdDecoder, DsdError, DsdSourceInfo, VALID_DSD_RATES,
    is_valid_dsd_rate,
};
pub use dsf_parser::{decode_dsf_block_range, parse_dsf_bytes, parse_dsf_header};
pub use file_output::{DEFAULT_FILE_PERIOD_FRAMES, FileOutput, FileOutputMode};
pub use format::{
    BackendKind, DeviceFormat, DsdMode, Encoding, SourceFormat, SourceKind, device_frame_bytes,
    ring_capacity_one_second, ring_frame_bytes,
};
pub use hash_tap::HashTap;
pub use negotiate::{Candidate, MAX_DOP_PCM_RATE_HZ, NegotiateCtx, NegotiateError, negotiate};
pub use null_output::NullOutput;
pub use output::{
    AudioOutput, OpenFailure, OpenOptions, OutputError, SessionReport, TapReport, VolumeCaps,
    VolumeLockReason,
};
pub use output_shared::{OutputErrorFlags, OutputShared};
pub use pcm_decoder::{DecodeOutcome, PcmDecoder};
pub use pipeline::{
    PipelineRunReport, PipelineSession, create_session_ring, run_file_to_completion,
    run_file_with_candidate,
};
pub use play_queue::{PlayQueue, TrackId, TrackRef};
pub use player::{Player, PlayerOptions};
pub use player_snapshot::{
    BitPerfectStatus, NonBitPerfectReason, PlayerCommand, PlayerEvent, PlayerSnapshot, PlayerState,
};
pub use rt_ring_reader::{PeriodSummary, RtRingReader, RtState};
pub use source_spec::{MeasuredSpec, SpecField, SpecMismatch, analyze_source};
pub use track_boundaries::{TrackBoundaries, TrackBoundary, stream_frames_per_sec};

pub const ENGINE_CORE_CRATE: &str = "bitmusic-engine-core";

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn crate_id_and_rt_state_machine_priming_streaming_draining_dop() {
        assert_eq!(ENGINE_CORE_CRATE, "bitmusic-engine-core");
        let fmt = DeviceFormat {
            rate: 176_400,
            channels: 2,
            container_bytes: 4,
            valid_bits: 32,
            encoding: Encoding::Dop,
        };
        let shared = OutputShared::new();
        let (mut prod, mut cons) = rtrb::RingBuffer::<u8>::new(64);
        let mut tap = HashTap::with_native_bits(fmt, 1);
        let mut reader = RtRingReader::new(fmt, 2, 0);
        let mut dst = [0u8; 32];

        let s1 = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut dst, false);
        reader.commit_period(&dst, s1, &shared, Some(&mut tap));
        assert_eq!(reader.state(), RtState::Priming);
        assert_eq!(shared.priming_frames.load(Ordering::Relaxed), 4);
        assert_eq!(shared.underruns.load(Ordering::Relaxed), 0);

        prod.push_entire_slice(&[0xAAu8; 16]).expect("push 4 dop");
        let s2 = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut dst, false);
        reader.commit_period(&dst, s2, &shared, Some(&mut tap));
        assert_eq!(reader.state(), RtState::Streaming);
        assert_eq!(s2.data_frames, 4);

        shared.eos.store(true, Ordering::Release);
        for _ in 0..3 {
            let sd = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut dst, false);
            reader.commit_period(&dst, sd, &shared, Some(&mut tap));
        }
        assert!(shared.drained.load(Ordering::Acquire));
        let rep = tap.report();
        assert_eq!(rep.data_frames, 4);
        assert_eq!(
            rep.padding_violations + rep.marker_violations + rep.silence_inside_data,
            0
        );
    }

    #[test]
    fn hash_tap_detects_non_zero_padding_in_4b32() {
        let fmt = DeviceFormat {
            rate: 96_000,
            channels: 1,
            container_bytes: 4,
            valid_bits: 32,
            encoding: Encoding::Pcm,
        };
        let mut tap = HashTap::with_native_bits(fmt, 24);
        let (pad_v, _) = tap.record_data_frames(&[0x01u8, 0x56, 0x34, 0x12], 1);
        assert_eq!(pad_v, 1);
        assert_eq!(tap.report().padding_violations, 1);
    }

    struct FailingSecondWrite(usize);
    impl std::io::Write for FailingSecondWrite {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0 += 1;
            if self.0 == 2 {
                Err(std::io::Error::other("simulated disk full"))
            } else {
                Ok(buf.len())
            }
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn file_output_dump_open_error_and_write_failure_skip_tap_commit() {
        let fmt = DeviceFormat {
            rate: 44_100,
            channels: 2,
            container_bytes: 2,
            valid_bits: 16,
            encoding: Encoding::Pcm,
        };
        let shared = std::sync::Arc::new(OutputShared::new());
        let (_prod1, cons1) = rtrb::RingBuffer::<u8>::new(64);
        let mut out_bad =
            FileOutput::lockstep().with_dump_path("non_existent_987/sub/d.raw".into());
        let sh1 = std::sync::Arc::clone(&shared);
        let err = out_bad
            .open(&fmt, cons1, sh1, OpenOptions::default())
            .expect_err("open must fail");
        assert!(matches!(err.error, OutputError::IoError(_)));

        let (mut prod2, cons2) = rtrb::RingBuffer::<u8>::new(64);
        prod2.push_entire_slice(&[0x11u8; 32]).expect("push");
        let mut out_fail = FileOutput::lockstep()
            .with_period_frames(4)
            .with_dump_writer(Box::new(FailingSecondWrite(0)));
        let opts = OpenOptions {
            hash_tap: true,
            native_bits: Some(16),
        };
        out_fail
            .open(&fmt, cons2, std::sync::Arc::clone(&shared), opts)
            .expect("open");
        shared.eos.store(true, Ordering::Release);
        out_fail.start().expect("start");
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
        while !shared.drained.load(Ordering::Acquire) && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        let rep = out_fail.close().expect("close").tap.expect("tap");
        assert_eq!(shared.write_failures.load(Ordering::Relaxed), 1);
        assert_eq!(rep.data_frames, 4);
    }
}
