// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{DeviceFormat, Encoding, SourceFormat, ring_frame_bytes};
use crate::contract::output::OutputError;
use crate::contract::output_shared::OutputShared;
use crate::decode::dsd::dsd_decoder::{DsdDecoder, DsdSourceInfo};
use crate::decode::flac_stream_source::OpenedTrack;
use crate::decode::flac_stream_source::open_symphonia_track;
use crate::decode::source_spec::{MeasuredSpec, SpecAccumulator, is_dsd_file};
use crate::decode::symphonia_buffer_pack::pack_symphonia_buffer;
use crate::rt::rt_silence::push_slice_to_ring;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeOutcome {
    PacketWritten { frames: usize },
    Eof,
    Stopped,
}

pub struct PcmDecoder {
    sym: Option<(OpenedTrack, SpecAccumulator)>,
    dsd: Option<Box<DsdDecoder>>,
    source_format: SourceFormat,
    meta: (Option<[u8; 16]>, Option<u64>),
    flags: (bool, bool),
    counts: (usize, u64),
    scratch: Vec<u8>,
}

impl PcmDecoder {
    pub fn open(path: &Path, verify: bool) -> Result<Self, OutputError> {
        let (mut sym, mut dsd, mut md5, mut skip) = (None, None, None, 0);
        let (source_format, tf) = if is_dsd_file(path) {
            let d = DsdDecoder::open(path)?;
            let (sf, tf) = (d.info().source_format(), Some(d.info().byte_frames));
            dsd = Some(Box::new(d));
            (sf, tf)
        } else {
            let mut tr = open_symphonia_track(path, verify)?;
            let sp = SpecAccumulator::open_and_probe(path, &tr)?;
            tr.source_format = sp.format;
            (md5, skip) = (tr.streaminfo_md5, tr.initial_skip_frames);
            let (sf, tf) = (sp.format, tr.total_frames);
            sym = Some((tr, sp));
            (sf, tf)
        };
        Ok(Self {
            sym,
            dsd,
            source_format,
            meta: (md5, tf),
            flags: (verify, false),
            counts: (skip, 0),
            scratch: Vec::with_capacity(64 * 1024),
        })
    }
    pub fn dsd_info(&self) -> Option<&DsdSourceInfo> {
        self.dsd.as_ref().map(|d| d.info())
    }
    pub const fn source_format(&self) -> SourceFormat {
        self.source_format
    }
    pub const fn streaminfo_md5(&self) -> Option<[u8; 16]> {
        self.meta.0
    }
    pub const fn total_frames(&self) -> Option<u64> {
        self.meta.1
    }
    pub fn total_stream_frames(&self, dev_fmt: &DeviceFormat) -> Option<u64> {
        if self.dsd.is_some() && dev_fmt.encoding == Encoding::Dop {
            self.meta.1.map(|f| f.div_ceil(2))
        } else {
            self.meta.1
        }
    }
    pub fn decoded_frames(&self) -> u64 {
        let df = self.counts.1;
        self.dsd.as_ref().map_or(df, |d| d.cursor_byte_frame())
    }
    pub fn measured(&self) -> MeasuredSpec {
        if let Some((_, sp)) = &self.sym {
            return sp.snapshot();
        }
        let (format, total_frames) = (self.source_format, self.decoded_frames());
        MeasuredSpec {
            format,
            effective_bits: None,
            total_frames,
            mismatches: Vec::new(),
        }
    }
    pub fn seek_to_frame(&mut self, target_frame: u64) -> Result<(), OutputError> {
        if let Some(dsd) = &mut self.dsd {
            dsd.seek_to_byte_frame(target_frame)?;
            (self.counts.1, self.flags.1) = (dsd.cursor_byte_frame(), true);
            return Ok(());
        }
        let skip = self
            .sym
            .as_mut()
            .expect("sym")
            .0
            .seek_to_frame(target_frame)?;
        (self.counts, self.flags.1) = ((skip, target_frame), true);
        Ok(())
    }
    pub fn decode_next_packet_to_ring(
        &mut self,
        dev_fmt: &DeviceFormat,
        producer: &mut rtrb::Producer<u8>,
        shared: &OutputShared,
        stop_flag: &AtomicBool,
    ) -> Result<DecodeOutcome, OutputError> {
        if let Some(dsd) = &mut self.dsd {
            let res = dsd.decode_next_to_ring(dev_fmt, producer, shared, stop_flag);
            self.counts.1 = dsd.cursor_byte_frame();
            return res;
        }
        let (t, spec) = self.sym.as_mut().expect("sym");
        loop {
            if stop_flag.load(Ordering::Acquire) || shared.error_code.load(Ordering::Acquire) != 0 {
                return Ok(DecodeOutcome::Stopped);
            }
            let max_f = t.max_output_frames;
            if max_f.is_some_and(|m| self.counts.1 >= m) {
                spec.eof_reached = true;
                return Ok(DecodeOutcome::Eof);
            }
            let Ok(pkt_r) = catch_unwind(AssertUnwindSafe(|| t.reader.next_packet())) else {
                shared.eos.store(true, Ordering::Release);
                return Err(OutputError::DecodePanic("panic in next_packet".into()));
            };
            let packet = match pkt_r {
                Ok(Some(pkt)) if !pkt.data.is_empty() => pkt,
                Ok(_) => {
                    let bad_md5 = t.decoder.finalize().verify_ok == Some(false);
                    if self.flags.0 && !self.flags.1 && bad_md5 {
                        return Err(OutputError::DecodeError("MD5 verify failed".into()));
                    }
                    spec.eof_reached = true;
                    return Ok(DecodeOutcome::Eof);
                }
                Err(e) => return Err(OutputError::DecodeError(e.to_string())),
            };
            if packet.track_id != t.track_id {
                continue;
            }
            let cfb = spec.coded_frame_bytes();
            if cfb.is_some_and(|c| !packet.data.len().is_multiple_of(c)) {
                return Err(OutputError::DecodeError("partial PCM frame".into()));
            }
            let cb = dev_fmt.container_bytes;
            let pkt_res = catch_unwind(AssertUnwindSafe(|| -> Result<usize, OutputError> {
                let d_res = t.decoder.decode(&packet);
                let buf = d_res.map_err(|e| OutputError::DecodeError(e.to_string()))?;
                spec.observe_buffer(&buf)?;
                (t.source_format, self.source_format) = (spec.format, spec.format);
                let n = buf.frames();
                if self.counts.0 >= n {
                    self.counts.0 -= n;
                    return Ok(0);
                }
                let (off, mut keep) = (self.counts.0, n - self.counts.0);
                self.counts.0 = 0;
                if let Some(m) = max_f {
                    keep = keep.min(m.saturating_sub(self.counts.1) as usize);
                }
                if keep > 0 {
                    let sf = t.source_format;
                    pack_symphonia_buffer(&buf, sf, cb, (off, keep), &mut self.scratch)?;
                    self.counts.1 = self.counts.1.saturating_add(keep as u64);
                }
                Ok(keep)
            }));
            let Ok(res) = pkt_res else {
                shared.eos.store(true, Ordering::Release);
                return Err(OutputError::DecodePanic("panic in decoder.decode".into()));
            };
            let frames = res?;
            if frames > 0 {
                let fb = ring_frame_bytes(dev_fmt);
                if !push_slice_to_ring(&self.scratch, fb, producer, shared, stop_flag) {
                    return Ok(DecodeOutcome::Stopped);
                }
                return Ok(DecodeOutcome::PacketWritten { frames });
            }
        }
    }
}
