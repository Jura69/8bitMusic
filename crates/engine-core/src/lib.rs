// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

mod codec;
mod contract;
mod decode;
mod lossy;
mod playback;
mod rt;
mod session;

// Facade: every module that used to sit flat at the crate root keeps its public path
// (`bitmusic_engine_core::<module>`). Code inside the crate uses the zone paths.
pub use codec::{aac_gapless_trim, dop_packing};
pub use contract::{format, negotiate, output, output_shared, volume_caps_rules};
pub use decode::dsd::{dff_parser, dsd_decoder, dsf_parser};
pub use decode::{
    bit_perfect_status, flac_stream_source, pcm_decoder, source_codec_kind, source_spec,
};
pub use playback::{
    decoder_prefetch, driver_reset_limiter, play_queue, player, player_cue, player_snapshot,
    track_boundaries,
};
pub use rt::{hash_tap, rt_ring_reader, rt_silence};
pub use session::{file_output, null_output, pipeline, pipeline_session};

/// Old `pcm_buffer_pack` path: the packer plus the Symphonia track opener and buffer dispatcher
/// it used to hold.
pub mod pcm_buffer_pack {
    pub use crate::codec::pcm_buffer_pack::*;
    pub use crate::decode::flac_stream_source::{OpenedTrack, open_symphonia_track};
    pub use crate::decode::symphonia_buffer_pack::pack_symphonia_buffer;
}

/// Old `sample_packing` path: integer packers plus the float quantizers now in `lossy`.
pub mod sample_packing {
    pub use crate::codec::sample_packing::*;
    pub use crate::lossy::lossy_quantize::{pack_planar_f32, quantize_f32_to_left_aligned_i32};
}

pub use aac_gapless_trim::*;
pub use bit_perfect_status::*;
pub use decoder_prefetch::*;
pub use dff_parser::{parse_dff_bytes, parse_dff_header};
pub use dop_packing::*;
pub use driver_reset_limiter::{
    DRIVER_RESET_WINDOW, DriverResetLimiter, MAX_DRIVER_RESETS_IN_WINDOW,
};
pub use dsd_decoder::*;
pub use dsf_parser::{decode_dsf_block_range, parse_dsf_bytes, parse_dsf_header};
pub use file_output::{DEFAULT_FILE_PERIOD_FRAMES, FileOutput, FileOutputMode};
pub use format::*;
pub use hash_tap::HashTap;
pub use negotiate::{Candidate, MAX_DOP_PCM_RATE_HZ, NegotiateCtx, NegotiateError, negotiate};
pub use null_output::NullOutput;
pub use output::*;
pub use output_shared::{OutputErrorFlags, OutputShared};
pub use pcm_decoder::{DecodeOutcome, PcmDecoder};
pub use pipeline::*;
pub use play_queue::{PlayQueue, TrackId, TrackRef};
pub use player::{Player, PlayerOptions};
pub use player_snapshot::{PlayerCommand, PlayerEvent, PlayerSnapshot, PlayerState};
pub use rt_ring_reader::{PeriodSummary, RtRingReader, RtState};
pub use source_codec_kind::{SourceCodecKind, classify_source_codec};
pub use source_spec::{MeasuredSpec, SpecField, SpecMismatch, analyze_source};
pub use track_boundaries::{TrackBoundaries, TrackBoundary, stream_frames_per_sec};
pub use volume_caps_rules::*;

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
        assert_eq!((reader.state(), s2.data_frames), (RtState::Streaming, 4));

        shared.eos.store(true, Ordering::Release);
        for _ in 0..3 {
            let sd = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut dst, false);
            reader.commit_period(&dst, sd, &shared, Some(&mut tap));
        }
        assert!(shared.drained.load(Ordering::Acquire));
        let rep = tap.report();
        assert_eq!(rep.data_frames, 4);
        assert_eq!(rep.padding_violations + rep.marker_violations, 0);
        assert_eq!(rep.silence_inside_data, 0);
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
        assert_eq!((pad_v, tap.report().padding_violations), (1, 1));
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
        let err = out_bad.open(&fmt, cons1, sh1, OpenOptions::default());
        assert!(matches!(err.unwrap_err().error, OutputError::IoError(_)));

        let (mut prod2, cons2) = rtrb::RingBuffer::<u8>::new(64);
        prod2.push_entire_slice(&[0x11u8; 32]).expect("push");
        let mut out_fail = FileOutput::lockstep()
            .with_period_frames(4)
            .with_dump_writer(Box::new(FailingSecondWrite(0)));
        let opts = OpenOptions {
            hash_tap: true,
            native_bits: Some(16),
        };
        let sh2 = std::sync::Arc::clone(&shared);
        out_fail.open(&fmt, cons2, sh2, opts).expect("open");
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
