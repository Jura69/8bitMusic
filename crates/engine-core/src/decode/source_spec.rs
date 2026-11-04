// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::pcm_buffer_pack::{
    accumulate_pcm_or_mask, classify_codec_with_buf, codec_word_bits,
};
use crate::contract::format::{SourceFormat, SourceKind};
use crate::contract::output::OutputError;
use crate::decode::flac_stream_source::{OpenedTrack, open_symphonia_track};
use std::io::ErrorKind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::errors::Error as SymphoniaError;
use symphonia::core::formats::TrackType;

/// Header/container field compared against actual decoded audio measurements.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpecField {
    SampleRate,
    Channels,
    BitsPerSample,
    TotalFrames,
}

/// Discrepancy between a container/header declaration and the measured audio stream.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpecMismatch {
    pub field: SpecField,
    pub declared: u64,
    pub measured: u64,
}

const fn mm(field: SpecField, declared: u64, measured: u64) -> SpecMismatch {
    SpecMismatch {
        field,
        declared,
        measured,
    }
}

/// Returns `true` if `path` has a `.dsf`/`.dff` extension or starts with `'DSD '`/`'FRM8'` magic.
#[must_use]
pub fn is_dsd_file(path: &Path) -> bool {
    let ext_dsd = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("dsf") || e.eq_ignore_ascii_case("dff"));
    if ext_dsd {
        return true;
    }
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut m = [0u8; 4];
    std::io::Read::read_exact(&mut f, &mut m).is_ok() && matches!(&m, b"DSD " | b"FRM8")
}

/// True technical specification measured by decoding the audio stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeasuredSpec {
    pub format: SourceFormat,
    pub effective_bits: Option<u8>,
    pub total_frames: u64,
    pub mismatches: Vec<SpecMismatch>,
}

/// Incremental specification accumulator shared by `analyze_source` and `PcmDecoder`.
#[derive(Debug, Clone)]
pub(crate) struct SpecAccumulator {
    pub(crate) format: SourceFormat,
    d_spec: (Option<u32>, Option<u16>, Option<u8>, Option<u8>),
    d_frames: Option<u64>,
    flags: (bool, bool),
    or_all: u32,
    total_frames: u64,
    mismatches: Vec<SpecMismatch>,
    pub(crate) eof_reached: bool,
}

impl SpecAccumulator {
    pub(crate) fn open_and_probe(_path: &Path, opened: &OpenedTrack) -> Result<Self, OutputError> {
        let track = opened
            .reader
            .default_track(TrackType::Audio)
            .ok_or_else(|| OutputError::DecodeError("no audio track".into()))?;
        let Some(CodecParameters::Audio(ref p)) = track.codec_params else {
            return Err(OutputError::DecodeError("missing codec params".into()));
        };
        let mut format = classify_codec_with_buf(p, None)?;
        let rate_overridden = p.sample_rate != Some(opened.source_format.rate);
        if rate_overridden {
            format.rate = opened.source_format.rate;
        }
        let d_ch = p.channels.as_ref().map(|c| c.count() as u16);
        let d_b = p.bits_per_sample.map(|v| v as u8);
        let d_spec = (Some(format.rate), d_ch, d_b, codec_word_bits(p.codec));
        Ok(Self {
            format,
            d_spec,
            d_frames: opened.total_frames,
            flags: (rate_overridden, false),
            or_all: 0,
            total_frames: 0,
            mismatches: Vec::new(),
            eof_reached: false,
        })
    }
    pub(crate) fn coded_frame_bytes(&self) -> Option<usize> {
        Some((self.d_spec.3? as usize / 8) * (self.format.channels as usize))
    }
    pub(crate) fn observe_buffer(
        &mut self,
        buf: &GenericAudioBufferRef<'_>,
    ) -> Result<(), OutputError> {
        let frames = buf.frames();
        if frames == 0 {
            return Ok(());
        }
        if !self.flags.1 {
            self.flags.1 = true;
            let (br, bc) = (buf.spec().rate(), buf.spec().channels().count() as u16);
            let mms = &mut self.mismatches;
            if !self.flags.0 && self.d_spec.0.is_some_and(|dr| dr != br) {
                let dr = self.d_spec.0.unwrap_or(br);
                mms.push(mm(SpecField::SampleRate, dr.into(), br.into()));
                self.format.rate = br;
            }
            if let Some(dc) = self.d_spec.1.filter(|&dc| dc != bc) {
                mms.push(mm(SpecField::Channels, dc.into(), bc.into()));
            }
            self.format.channels = bc;
        }
        self.total_frames = self.total_frames.saturating_add(frames as u64);
        if matches!(self.format.kind, SourceKind::Pcm { .. }) {
            self.or_all |= accumulate_pcm_or_mask(buf, self.format.channels as usize)?;
        }
        Ok(())
    }
    pub(crate) fn snapshot(&self) -> MeasuredSpec {
        let is_pcm = matches!(self.format.kind, SourceKind::Pcm { .. });
        let effective_bits =
            (is_pcm && self.or_all != 0).then_some(32 - self.or_all.trailing_zeros() as u8);
        let mut mismatches = self.mismatches.clone();
        if let (Some(db), Some(eff)) = (self.d_spec.2, effective_bits)
            && eff > db
        {
            mismatches.push(mm(SpecField::BitsPerSample, db.into(), eff.into()));
        }
        if self.eof_reached
            && let Some(df) = self.d_frames.filter(|&df| df != self.total_frames)
        {
            mismatches.push(mm(SpecField::TotalFrames, df, self.total_frames));
        }
        let (format, total_frames) = (self.format, self.total_frames);
        MeasuredSpec {
            format,
            effective_bits,
            total_frames,
            mismatches,
        }
    }
}
pub fn analyze_source(path: &Path) -> Result<MeasuredSpec, OutputError> {
    if is_dsd_file(path) {
        let dec = crate::decode::dsd::dsd_decoder::DsdDecoder::open(path)?;
        let (format, total_frames) = (dec.info().source_format(), dec.info().byte_frames);
        return Ok(MeasuredSpec {
            format,
            effective_bits: None,
            total_frames,
            mismatches: Vec::new(),
        });
    }
    let mut o = open_symphonia_track(path, true)?;
    let mut acc = SpecAccumulator::open_and_probe(path, &o)?;
    loop {
        let pkt_res = catch_unwind(AssertUnwindSafe(|| o.reader.next_packet()))
            .map_err(|_| OutputError::DecodePanic("panic in next_packet".into()))?;
        let pkt = match pkt_res {
            Ok(Some(p)) if !p.data.is_empty() => p,
            Ok(_) => break,
            Err(SymphoniaError::IoError(e)) if e.kind() == ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(OutputError::DecodeError(e.to_string())),
        };
        if pkt.track_id == o.track_id {
            let dec = || {
                let err = |e: SymphoniaError| OutputError::DecodeError(e.to_string());
                acc.observe_buffer(&o.decoder.decode(&pkt).map_err(err)?)
            };
            catch_unwind(AssertUnwindSafe(dec))
                .map_err(|_| OutputError::DecodePanic("panic in decode".into()))??;
        }
    }
    if o.decoder.finalize().verify_ok == Some(false) {
        return Err(OutputError::DecodeError("MD5 verify failed".into()));
    }
    acc.eof_reached = true;
    Ok(acc.snapshot())
}
