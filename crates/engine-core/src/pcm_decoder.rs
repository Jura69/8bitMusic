// SPDX-License-Identifier: GPL-3.0-or-later

use crate::format::{DeviceFormat, SourceFormat, ring_frame_bytes};
use crate::output::OutputError;
use crate::output_shared::OutputShared;
use crate::pcm_buffer_pack::{open_symphonia_track, pack_symphonia_buffer};
use crate::source_spec::{MeasuredSpec, SpecAccumulator};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration as StdDuration;
use symphonia::core::codecs::audio::AudioDecoder;
use symphonia::core::formats::{FormatReader, SeekMode, SeekTo};
use symphonia::core::units::{Duration as SymDuration, Timestamp};

/// Outcome of a single packet or stream decode call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeOutcome {
    PacketWritten { frames: usize },
    Eof,
    Stopped,
}

/// Symphonia-based PCM/Lossless/Lossy decoder with sample-accurate seeking and panic containment.
pub struct PcmDecoder {
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn AudioDecoder>,
    track_id: u32,
    start_ts: Timestamp,
    total_frames: Option<u64>,
    source_format: SourceFormat,
    streaminfo_md5: Option<[u8; 16]>,
    verify_enabled: bool,
    frames_to_skip: usize,
    decoded_frames: u64,
    has_seeked: bool,
    scratch: Vec<u8>,
    spec: SpecAccumulator,
}

impl PcmDecoder {
    /// Opens an audio file, probes container/codec parameters, and initializes the decoder.
    pub fn open(path: &Path, verify: bool) -> Result<Self, OutputError> {
        let opened = open_symphonia_track(path, verify)?;
        let spec = SpecAccumulator::open_and_probe(path, &opened)?;
        let source_format = spec.format;
        Ok(Self {
            reader: opened.reader,
            decoder: opened.decoder,
            track_id: opened.track_id,
            start_ts: opened.start_ts,
            total_frames: opened.total_frames,
            source_format,
            streaminfo_md5: opened.streaminfo_md5,
            verify_enabled: verify,
            frames_to_skip: 0,
            decoded_frames: 0,
            has_seeked: false,
            scratch: Vec::with_capacity(64 * 1024),
            spec,
        })
    }

    #[must_use]
    pub const fn source_format(&self) -> SourceFormat {
        self.source_format
    }

    #[must_use]
    pub const fn streaminfo_md5(&self) -> Option<[u8; 16]> {
        self.streaminfo_md5
    }

    #[must_use]
    pub const fn total_frames(&self) -> Option<u64> {
        self.total_frames
    }

    /// Returns the incrementally measured specification of the decoded stream.
    #[must_use]
    pub fn measured(&self) -> MeasuredSpec {
        self.spec.snapshot()
    }

    /// Seeks to the exact sample frame `target_frame` (0-based from track start).
    pub fn seek_to_frame(&mut self, target_frame: u64) -> Result<(), OutputError> {
        let ts = self.start_ts.saturating_add(SymDuration::new(target_frame));
        let target = SeekTo::Timestamp {
            ts,
            track_id: self.track_id,
        };
        let seeked = catch_unwind(AssertUnwindSafe(|| {
            self.reader.seek(SeekMode::Accurate, target)
        }))
        .map_err(|_| OutputError::DecodePanic("panic during seek".into()))?
        .map_err(|e| OutputError::DecodeError(e.to_string()))?;
        self.decoder.reset();
        let skip = seeked
            .required_ts
            .duration_from(seeked.actual_ts)
            .map_or(0, |d| d.get() as usize);
        (self.frames_to_skip, self.has_seeked) = (skip, true);
        Ok(())
    }

    /// Decodes a single packet (wrapping third-party decoding in `catch_unwind`) and pushes
    /// whole frames into `producer`.
    pub fn decode_next_packet_to_ring(
        &mut self,
        dev_fmt: &DeviceFormat,
        producer: &mut rtrb::Producer<u8>,
        shared: &OutputShared,
        stop_flag: &AtomicBool,
    ) -> Result<DecodeOutcome, OutputError> {
        let is_stopped =
            || stop_flag.load(Ordering::Acquire) || shared.error_code.load(Ordering::Acquire) != 0;
        loop {
            if is_stopped() {
                return Ok(DecodeOutcome::Stopped);
            }
            let next_res = catch_unwind(AssertUnwindSafe(|| self.reader.next_packet()));
            let packet = match next_res {
                Err(_) => {
                    shared.eos.store(true, Ordering::Release);
                    return Err(OutputError::DecodePanic("panic in next_packet".into()));
                }
                Ok(Ok(Some(pkt))) if !pkt.data.is_empty() => pkt,
                Ok(Ok(_)) => {
                    let bad_md5 = self.verify_enabled
                        && !self.has_seeked
                        && self.decoder.finalize().verify_ok == Some(false);
                    if bad_md5 {
                        return Err(OutputError::DecodeError("MD5 verify failed".into()));
                    }
                    self.spec.eof_reached = true;
                    return Ok(DecodeOutcome::Eof);
                }
                Ok(Err(e)) => return Err(OutputError::DecodeError(e.to_string())),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            if self
                .spec
                .coded_frame_bytes()
                .is_some_and(|cfb| !packet.data.len().is_multiple_of(cfb))
            {
                return Err(OutputError::DecodeError("partial PCM frame".into()));
            }
            let cb = dev_fmt.container_bytes;
            let pkt_res = catch_unwind(AssertUnwindSafe(|| -> Result<usize, OutputError> {
                let buf = self
                    .decoder
                    .decode(&packet)
                    .map_err(|e| OutputError::DecodeError(e.to_string()))?;
                self.spec.observe_buffer(&buf)?;
                self.source_format = self.spec.format;
                let n = buf.frames();
                if self.frames_to_skip >= n {
                    self.frames_to_skip -= n;
                    return Ok(0);
                }
                let (off, keep) = (self.frames_to_skip, n - self.frames_to_skip);
                self.frames_to_skip = 0;
                let (ll, ch) = (
                    self.source_format.lossless(),
                    self.source_format.channels as usize,
                );
                pack_symphonia_buffer(&buf, ll, ch, cb, off, keep, &mut self.scratch)?;
                self.decoded_frames = self.decoded_frames.saturating_add(keep as u64);
                Ok(keep)
            }));
            let total = match pkt_res {
                Err(_) => {
                    shared.eos.store(true, Ordering::Release);
                    return Err(OutputError::DecodePanic("panic in decoder.decode".into()));
                }
                Ok(Err(e)) => return Err(e),
                Ok(Ok(0)) => continue,
                Ok(Ok(keep)) => keep,
            };
            let (fb, mut written) = (ring_frame_bytes(dev_fmt), 0usize);
            while written < self.scratch.len() {
                if is_stopped() {
                    return Ok(DecodeOutcome::Stopped);
                }
                let avail_frames = producer.slots() / fb;
                if avail_frames == 0 {
                    thread::park_timeout(StdDuration::from_micros(500));
                    continue;
                }
                let chunk_bytes = avail_frames.min((self.scratch.len() - written) / fb) * fb;
                let _ = producer.push_entire_slice(&self.scratch[written..written + chunk_bytes]);
                written += chunk_bytes;
            }
            return Ok(DecodeOutcome::PacketWritten { frames: total });
        }
    }
}
