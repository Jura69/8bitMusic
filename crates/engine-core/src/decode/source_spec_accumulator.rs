// SPDX-License-Identifier: GPL-3.0-or-later

//! Incremental stream specification accumulator shared by `analyze_source` and `PcmDecoder`.

use crate::codec::pcm_buffer_pack::{
    accumulate_pcm_or_mask, classify_codec_with_buf, codec_word_bits,
};
use crate::contract::format::{SourceFormat, SourceKind};
use crate::contract::output::OutputError;
use crate::decode::flac_stream_source::OpenedTrack;
use crate::decode::source_codec_kind::{SourceCodecKind, classify_source_codec};
use crate::decode::source_spec::{MeasuredSpec, SpecField, SpecMismatch, mm};
use std::path::Path;
use symphonia::core::audio::GenericAudioBufferRef;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::formats::TrackType;

/// Incremental specification accumulator shared by `analyze_source` and `PcmDecoder`.
#[derive(Debug, Clone)]
pub(crate) struct SpecAccumulator {
    pub(crate) format: SourceFormat,
    pub(crate) codec: SourceCodecKind,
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
        let codec = classify_source_codec(p.codec);
        let rate_overridden = p.sample_rate != Some(opened.source_format.rate);
        if rate_overridden {
            format.rate = opened.source_format.rate;
        }
        let d_ch = p.channels.as_ref().map(|c| c.count() as u16);
        let d_b = p.bits_per_sample.map(|v| v as u8).filter(|&b| b > 0);
        let d_spec = (Some(format.rate), d_ch, d_b, codec_word_bits(p.codec));
        Ok(Self {
            format,
            codec,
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
        MeasuredSpec {
            format: self.format,
            codec: self.codec,
            effective_bits,
            total_frames: self.total_frames,
            mismatches,
        }
    }
}
