// SPDX-License-Identifier: GPL-3.0-or-later

use crate::format::{DeviceFormat, SourceFormat, ring_frame_bytes};
use crate::output::OutputError;
use crate::output_shared::OutputShared;
use crate::pcm_buffer_pack::{open_symphonia_track, pack_symphonia_buffer};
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
}

impl PcmDecoder {
    /// Opens an audio file, probes container/codec parameters, and initializes the decoder.
    pub fn open(path: &Path, verify: bool) -> Result<Self, OutputError> {
        let opened = open_symphonia_track(path, verify)?;
        Ok(Self {
            reader: opened.reader,
            decoder: opened.decoder,
            track_id: opened.track_id,
            start_ts: opened.start_ts,
            total_frames: opened.total_frames,
            source_format: opened.source_format,
            streaminfo_md5: opened.streaminfo_md5,
            verify_enabled: verify,
            frames_to_skip: 0,
            decoded_frames: 0,
            has_seeked: false,
            scratch: Vec::with_capacity(64 * 1024),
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

    /// Seeks to the exact sample frame `target_frame` (0-based from track start).
    pub fn seek_to_frame(&mut self, target_frame: u64) -> Result<(), OutputError> {
        let ts = self.start_ts.saturating_add(SymDuration::new(target_frame));
        let seeked = catch_unwind(AssertUnwindSafe(|| {
            self.reader.seek(
                SeekMode::Accurate,
                SeekTo::Timestamp {
                    ts,
                    track_id: self.track_id,
                },
            )
        }))
        .map_err(|_| OutputError::DecodePanic("panic during seek".into()))?
        .map_err(|e| OutputError::DecodeError(e.to_string()))?;
        self.decoder.reset();
        self.frames_to_skip = seeked
            .required_ts
            .duration_from(seeked.actual_ts)
            .map(|d| d.get() as usize)
            .unwrap_or(0);
        self.has_seeked = true;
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
        loop {
            if stop_flag.load(Ordering::Acquire) || shared.error_code.load(Ordering::Acquire) != 0 {
                return Ok(DecodeOutcome::Stopped);
            }
            let next_res = catch_unwind(AssertUnwindSafe(|| self.reader.next_packet()));
            let packet = match next_res {
                Err(_) => {
                    shared.eos.store(true, Ordering::Release);
                    return Err(OutputError::DecodePanic("panic in next_packet".into()));
                }
                Ok(Ok(Some(pkt))) => pkt,
                Ok(Ok(None)) => {
                    if self.verify_enabled
                        && !self.has_seeked
                        && self.decoder.finalize().verify_ok == Some(false)
                    {
                        return Err(OutputError::DecodeError(
                            "Symphonia MD5 verify failed".into(),
                        ));
                    }
                    if !self.has_seeked
                        && self.source_format.lossless()
                        && let Some(expected) = self.total_frames
                        && expected > 0
                        && self.decoded_frames < expected
                    {
                        return Err(OutputError::DecodeError("truncated lossless stream".into()));
                    }
                    return Ok(DecodeOutcome::Eof);
                }
                Ok(Err(e)) => return Err(OutputError::DecodeError(e.to_string())),
            };
            if packet.track_id != self.track_id {
                continue;
            }
            let pkt_res = catch_unwind(AssertUnwindSafe(|| -> Result<usize, OutputError> {
                let buf = self
                    .decoder
                    .decode(&packet)
                    .map_err(|e| OutputError::DecodeError(e.to_string()))?;
                let pkt_frames = buf.frames();
                if self.frames_to_skip >= pkt_frames {
                    self.frames_to_skip -= pkt_frames;
                    return Ok(0);
                }
                let (offset, keep) = (self.frames_to_skip, pkt_frames - self.frames_to_skip);
                self.frames_to_skip = 0;
                pack_symphonia_buffer(
                    &buf,
                    self.source_format.lossless(),
                    self.source_format.channels as usize,
                    dev_fmt.container_bytes,
                    offset,
                    keep,
                    &mut self.scratch,
                )?;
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
            let fb = ring_frame_bytes(dev_fmt);
            let mut written = 0usize;
            while written < self.scratch.len() {
                if stop_flag.load(Ordering::Acquire)
                    || shared.error_code.load(Ordering::Acquire) != 0
                {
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
