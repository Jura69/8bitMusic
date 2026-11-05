// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::SourceFormat;
use crate::contract::output::OutputError;
use crate::decode::flac_stream_source::open_symphonia_track;
pub use crate::decode::source_codec_kind::SourceCodecKind;
pub(crate) use crate::decode::source_spec_accumulator::SpecAccumulator;
use std::io::ErrorKind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use symphonia::core::errors::Error as SymphoniaError;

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

pub(crate) const fn mm(field: SpecField, declared: u64, measured: u64) -> SpecMismatch {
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
    pub codec: SourceCodecKind,
    pub effective_bits: Option<u8>,
    pub total_frames: u64,
    pub mismatches: Vec<SpecMismatch>,
}

impl MeasuredSpec {
    pub(crate) const fn for_dsd(format: SourceFormat, total_frames: u64) -> Self {
        Self {
            format,
            codec: SourceCodecKind::Dsd,
            effective_bits: None,
            total_frames,
            mismatches: Vec::new(),
        }
    }
}

pub fn analyze_source(path: &Path) -> Result<MeasuredSpec, OutputError> {
    if is_dsd_file(path) {
        let dec = crate::decode::dsd::dsd_decoder::DsdDecoder::open(path)?;
        return Ok(MeasuredSpec::for_dsd(
            dec.info().source_format(),
            dec.info().byte_frames,
        ));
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
