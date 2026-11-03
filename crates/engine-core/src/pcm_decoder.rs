// SPDX-License-Identifier: GPL-3.0-or-later

use crate::flac_stream_source::OpenedTrack;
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
use symphonia::core::formats::{SeekMode, SeekTo};
use symphonia::core::units::Duration as SymDuration;

/// Outcome of a single packet or stream decode call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeOutcome {
    PacketWritten { frames: usize },
    Eof,
    Stopped,
}

/// Symphonia-based PCM/Lossless/Lossy decoder with sample-accurate seeking and panic containment.
pub struct PcmDecoder {
    t: OpenedTrack,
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
        let mut t = open_symphonia_track(path, verify)?;
        let spec = SpecAccumulator::open_and_probe(path, &t)?;
        t.source_format = spec.format;
        let frames_to_skip = t.initial_skip_frames;
        Ok(Self {
            t,
            verify_enabled: verify,
            frames_to_skip,
            decoded_frames: 0,
            has_seeked: false,
            scratch: Vec::with_capacity(64 * 1024),
            spec,
        })
    }

    #[must_use]
    pub const fn source_format(&self) -> SourceFormat {
        self.t.source_format
    }
    #[must_use]
    pub const fn streaminfo_md5(&self) -> Option<[u8; 16]> {
        self.t.streaminfo_md5
    }
    #[must_use]
    pub const fn total_frames(&self) -> Option<u64> {
        self.t.total_frames
    }
    #[must_use]
    pub const fn decoded_frames(&self) -> u64 {
        self.decoded_frames
    }
    #[must_use]
    pub fn measured(&self) -> MeasuredSpec {
        self.spec.snapshot()
    }

    pub fn seek_to_frame(&mut self, target_frame: u64) -> Result<(), OutputError> {
        let d = SymDuration::new(target_frame.saturating_add(self.t.initial_skip_frames as u64));
        let target = SeekTo::Timestamp {
            ts: self.t.start_ts.saturating_add(d),
            track_id: self.t.track_id,
        };
        let r = &mut self.t.reader;
        let seeked = catch_unwind(AssertUnwindSafe(|| r.seek(SeekMode::Accurate, target)))
            .map_err(|_| OutputError::DecodePanic("panic during seek".into()))?
            .map_err(|e| OutputError::DecodeError(e.to_string()))?;
        self.t.decoder.reset();
        let skip = seeked
            .required_ts
            .duration_from(seeked.actual_ts)
            .map_or(0, |d| d.get() as usize);
        (self.frames_to_skip, self.decoded_frames, self.has_seeked) = (skip, target_frame, true);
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
            if self
                .t
                .max_output_frames
                .is_some_and(|m| self.decoded_frames >= m)
            {
                self.spec.eof_reached = true;
                return Ok(DecodeOutcome::Eof);
            }
            let packet = match catch_unwind(AssertUnwindSafe(|| self.t.reader.next_packet())) {
                Err(_) => {
                    shared.eos.store(true, Ordering::Release);
                    return Err(OutputError::DecodePanic("panic in next_packet".into()));
                }
                Ok(Ok(Some(pkt))) if !pkt.data.is_empty() => pkt,
                Ok(Ok(_)) => {
                    if self.verify_enabled
                        && !self.has_seeked
                        && self.t.decoder.finalize().verify_ok == Some(false)
                    {
                        return Err(OutputError::DecodeError("MD5 verify failed".into()));
                    }
                    self.spec.eof_reached = true;
                    return Ok(DecodeOutcome::Eof);
                }
                Ok(Err(e)) => return Err(OutputError::DecodeError(e.to_string())),
            };
            if packet.track_id != self.t.track_id {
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
                    .t
                    .decoder
                    .decode(&packet)
                    .map_err(|e| OutputError::DecodeError(e.to_string()))?;
                self.spec.observe_buffer(&buf)?;
                self.t.source_format = self.spec.format;
                let n = buf.frames();
                if self.frames_to_skip >= n {
                    self.frames_to_skip -= n;
                    return Ok(0);
                }
                let (off, mut keep) = (self.frames_to_skip, n - self.frames_to_skip);
                self.frames_to_skip = 0;
                if let Some(m) = self.t.max_output_frames {
                    keep = keep.min(m.saturating_sub(self.decoded_frames) as usize);
                }
                if keep > 0 {
                    let sfmt = self.t.source_format;
                    pack_symphonia_buffer(&buf, sfmt, cb, (off, keep), &mut self.scratch)?;
                    self.decoded_frames = self.decoded_frames.saturating_add(keep as u64);
                }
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
