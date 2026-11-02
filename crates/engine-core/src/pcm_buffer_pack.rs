// SPDX-License-Identifier: GPL-3.0-or-later

pub use crate::flac_stream_source::{OpenedTrack, open_symphonia_track};
use crate::format::{SourceFormat, SourceKind};
use crate::output::OutputError;
use crate::sample_packing::{
    align_i24_to_i32, pack_left_aligned_i32, pack_planar_f32, pack_planar_i16, pack_planar_i32,
    quantize_f32_to_left_aligned_i32,
};
use symphonia::core::audio::{Audio, GenericAudioBufferRef};
use symphonia::core::codecs::audio::{
    AudioCodecParameters,
    well_known::{
        CODEC_ID_ALAC, CODEC_ID_FLAC, CODEC_ID_PCM_F32BE, CODEC_ID_PCM_F32LE, CODEC_ID_PCM_F64BE,
        CODEC_ID_PCM_F64LE, CODEC_ID_PCM_S16BE, CODEC_ID_PCM_S16LE, CODEC_ID_PCM_S24BE,
        CODEC_ID_PCM_S24LE, CODEC_ID_PCM_S32BE, CODEC_ID_PCM_S32LE,
    },
};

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

/// Classifies Symphonia `AudioCodecParameters` into an `engine-core` `SourceFormat`.
pub fn classify_codec(params: &AudioCodecParameters) -> Result<SourceFormat, OutputError> {
    let rate = params
        .sample_rate
        .ok_or_else(|| OutputError::DecodeError("missing sample_rate".into()))?;
    let channels = params
        .channels
        .as_ref()
        .map(|c| c.count() as u16)
        .ok_or_else(|| OutputError::DecodeError("missing channels".into()))?;
    let c = params.codec;
    let kind = if c == CODEC_ID_ALAC {
        let bits = alac_cookie_bits(params.extra_data.as_deref())
            .or(params.bits_per_sample.map(|v| v as u8))
            .unwrap_or(16);
        SourceKind::Pcm { bits }
    } else if c == CODEC_ID_FLAC
        || c == CODEC_ID_PCM_S16LE
        || c == CODEC_ID_PCM_S16BE
        || c == CODEC_ID_PCM_S24LE
        || c == CODEC_ID_PCM_S24BE
        || c == CODEC_ID_PCM_S32LE
        || c == CODEC_ID_PCM_S32BE
    {
        SourceKind::Pcm {
            bits: params.bits_per_sample.unwrap_or(16) as u8,
        }
    } else if c == CODEC_ID_PCM_F32LE
        || c == CODEC_ID_PCM_F32BE
        || c == CODEC_ID_PCM_F64LE
        || c == CODEC_ID_PCM_F64BE
    {
        SourceKind::Float {
            bits: params.bits_per_sample.unwrap_or(32) as u8,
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

fn collect_planes<S: symphonia::core::audio::sample::Sample, A: Audio<S>>(
    buf: &A,
    channels: usize,
) -> Result<Vec<&[S]>, OutputError> {
    let mut out = Vec::with_capacity(channels);
    for ch in 0..channels {
        out.push(
            buf.plane(ch)
                .ok_or_else(|| OutputError::DecodeError("missing channel plane".into()))?,
        );
    }
    Ok(out)
}

/// Packs decoded frames `[frame_offset .. frame_offset + frames]` into `dst`.
pub fn pack_symphonia_buffer(
    buf: &GenericAudioBufferRef<'_>,
    is_lossless: bool,
    channels: usize,
    container_bytes: u8,
    frame_offset: usize,
    frames: usize,
    dst: &mut Vec<u8>,
) -> Result<usize, OutputError> {
    let cb = container_bytes as usize;
    dst.clear();
    dst.resize(frames * channels * cb, 0u8);
    match buf {
        GenericAudioBufferRef::S16(b) => Ok(pack_planar_i16(
            &collect_planes(*b, channels)?,
            frame_offset,
            frames,
            container_bytes,
            dst,
        )),
        GenericAudioBufferRef::S24(b) => {
            let planes = collect_planes(*b, channels)?;
            let mut pos = 0usize;
            for f in frame_offset..frame_offset + frames {
                for ch_plane in &planes {
                    pack_left_aligned_i32(
                        align_i24_to_i32(ch_plane[f].inner()),
                        container_bytes,
                        &mut dst[pos..pos + cb],
                    );
                    pos += cb;
                }
            }
            Ok(pos)
        }
        GenericAudioBufferRef::S32(b) => Ok(pack_planar_i32(
            &collect_planes(*b, channels)?,
            frame_offset,
            frames,
            container_bytes,
            dst,
        )),
        GenericAudioBufferRef::F32(b) => {
            if is_lossless {
                return Err(OutputError::DecodeError("lossless F32".into()));
            }
            Ok(pack_planar_f32(
                &collect_planes(*b, channels)?,
                frame_offset,
                frames,
                container_bytes,
                dst,
            ))
        }
        GenericAudioBufferRef::F64(b) => {
            if is_lossless {
                return Err(OutputError::DecodeError("lossless F64".into()));
            }
            let planes = collect_planes(*b, channels)?;
            let mut pos = 0usize;
            for f in frame_offset..frame_offset + frames {
                for ch_plane in &planes {
                    let q = quantize_f32_to_left_aligned_i32(ch_plane[f] as f32, container_bytes);
                    pack_left_aligned_i32(q, container_bytes, &mut dst[pos..pos + cb]);
                    pos += cb;
                }
            }
            Ok(pos)
        }
        _ => Err(OutputError::DecodeError(
            "unsupported sample buffer format".into(),
        )),
    }
}
