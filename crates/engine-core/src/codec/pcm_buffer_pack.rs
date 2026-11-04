// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::sample_packing::{
    align_i8_to_i32, align_i16_to_i32, align_i24_to_i32, align_u8_to_i32,
};
use crate::contract::format::{SourceFormat, SourceKind};
use crate::contract::output::OutputError;
use symphonia::core::audio::{Audio, GenericAudioBufferRef};
use symphonia::core::codecs::audio::{AudioCodecId, AudioCodecParameters, well_known::*};

fn alac_cookie_bits(extra: Option<&[u8]>) -> Option<u8> {
    let mut b = extra?;
    if b.len() >= 12 && &b[4..8] == b"frma" {
        b = &b[12..];
    }
    if b.len() >= 12 && &b[4..8] == b"alac" {
        b = &b[12..];
    }
    if b.len() >= 24 { Some(b[5]) } else { None }
}

/// Returns the intrinsic container word width (in bits) for fixed-width raw PCM codecs.
#[must_use]
pub fn codec_word_bits(c: AudioCodecId) -> Option<u8> {
    if matches!(c, CODEC_ID_PCM_U8 | CODEC_ID_PCM_S8) {
        Some(8)
    } else if matches!(c, CODEC_ID_PCM_S16LE | CODEC_ID_PCM_S16BE) {
        Some(16)
    } else if matches!(c, CODEC_ID_PCM_S24LE | CODEC_ID_PCM_S24BE) {
        Some(24)
    } else if matches!(
        c,
        CODEC_ID_PCM_S32LE | CODEC_ID_PCM_S32BE | CODEC_ID_PCM_F32LE | CODEC_ID_PCM_F32BE
    ) {
        Some(32)
    } else if matches!(c, CODEC_ID_PCM_F64LE | CODEC_ID_PCM_F64BE) {
        Some(64)
    } else {
        None
    }
}

fn buffer_sample_bits(buf: &GenericAudioBufferRef<'_>) -> Option<u8> {
    use GenericAudioBufferRef::*;
    match buf {
        U8(_) | S8(_) => Some(8),
        U16(_) | S16(_) => Some(16),
        U24(_) | S24(_) => Some(24),
        U32(_) | S32(_) | F32(_) => Some(32),
        F64(_) => Some(64),
    }
}

/// Classifies `AudioCodecParameters` into `SourceFormat`, falling back to `first_buf` if needed.
pub fn classify_codec_with_buf(
    params: &AudioCodecParameters,
    first_buf: Option<&GenericAudioBufferRef<'_>>,
) -> Result<SourceFormat, OutputError> {
    let rate = params
        .sample_rate
        .or_else(|| first_buf.map(|b| b.spec().rate()))
        .ok_or_else(|| OutputError::DecodeError("missing sample_rate".into()))?;
    let channels = params
        .channels
        .as_ref()
        .map(|c| c.count() as u16)
        .or_else(|| first_buf.map(|b| b.spec().channels().count() as u16))
        .ok_or_else(|| OutputError::DecodeError("missing channels".into()))?;
    let c = params.codec;
    let is_f = matches!(
        c,
        CODEC_ID_PCM_F32LE | CODEC_ID_PCM_F32BE | CODEC_ID_PCM_F64LE | CODEC_ID_PCM_F64BE
    );
    let stream_bits = |err: &'static str| {
        params
            .bits_per_sample
            .map(|v| v as u8)
            .or_else(|| first_buf.and_then(buffer_sample_bits))
            .ok_or_else(|| OutputError::DecodeError(err.into()))
    };
    let alac_b = (c == CODEC_ID_ALAC)
        .then(|| alac_cookie_bits(params.extra_data.as_deref()))
        .flatten();
    let kind = if is_f {
        let bits = codec_word_bits(c).map_or_else(|| stream_bits("missing float bits"), Ok)?;
        SourceKind::Float { bits }
    } else if let Some(bits) = codec_word_bits(c).or(alac_b) {
        SourceKind::Pcm { bits }
    } else if matches!(c, CODEC_ID_FLAC | CODEC_ID_ALAC) {
        SourceKind::Pcm {
            bits: stream_bits("missing lossless bits_per_sample")?,
        }
    } else {
        SourceKind::Lossy
    };
    Ok(SourceFormat {
        rate,
        channels,
        kind,
    })
}

/// Classifies Symphonia `AudioCodecParameters` into an `engine-core` `SourceFormat`.
pub fn classify_codec(params: &AudioCodecParameters) -> Result<SourceFormat, OutputError> {
    classify_codec_with_buf(params, None)
}

pub(crate) fn planes<S: symphonia::core::audio::sample::Sample, A: Audio<S>>(
    buf: &A,
    ch: usize,
) -> Result<Vec<&[S]>, OutputError> {
    (0..ch)
        .map(|i| {
            buf.plane(i)
                .ok_or_else(|| OutputError::DecodeError("missing channel plane".into()))
        })
        .collect()
}

macro_rules! or_planes {
    ($b:expr, $ch:expr, $align:expr) => {{
        let mut m = 0u32;
        for p in planes($b, $ch)? {
            for &s in p {
                m |= ($align(s)) as u32;
            }
        }
        m
    }};
}

/// Accumulates the bitwise OR of all left-aligned `i32` samples across all frames in `buf`.
pub fn accumulate_pcm_or_mask(
    buf: &GenericAudioBufferRef<'_>,
    ch: usize,
) -> Result<u32, OutputError> {
    use GenericAudioBufferRef::*;
    Ok(match buf {
        U8(b) => or_planes!(*b, ch, align_u8_to_i32),
        S8(b) => or_planes!(*b, ch, align_i8_to_i32),
        S16(b) => or_planes!(*b, ch, align_i16_to_i32),
        S24(b) => or_planes!(*b, ch, |s: symphonia::core::audio::sample::i24| {
            align_i24_to_i32(s.inner())
        }),
        S32(b) => or_planes!(*b, ch, |s: i32| s),
        _ => 0,
    })
}
