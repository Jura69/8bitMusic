// SPDX-License-Identifier: GPL-3.0-or-later

use symphonia::core::codecs::audio::{AudioCodecId, well_known::*};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceCodecKind {
    Flac,
    Alac,
    Pcm,
    IeeeFloat,
    Mp3,
    Aac,
    Vorbis,
    Dsd,
    Other,
}

#[must_use]
pub fn classify_source_codec(codec: AudioCodecId) -> SourceCodecKind {
    if codec == CODEC_ID_FLAC {
        SourceCodecKind::Flac
    } else if codec == CODEC_ID_ALAC {
        SourceCodecKind::Alac
    } else if matches!(
        codec,
        CODEC_ID_PCM_U8
            | CODEC_ID_PCM_S8
            | CODEC_ID_PCM_U16LE
            | CODEC_ID_PCM_U16BE
            | CODEC_ID_PCM_S16LE
            | CODEC_ID_PCM_S16BE
            | CODEC_ID_PCM_U24LE
            | CODEC_ID_PCM_U24BE
            | CODEC_ID_PCM_S24LE
            | CODEC_ID_PCM_S24BE
            | CODEC_ID_PCM_U32LE
            | CODEC_ID_PCM_U32BE
            | CODEC_ID_PCM_S32LE
            | CODEC_ID_PCM_S32BE
    ) {
        SourceCodecKind::Pcm
    } else if matches!(
        codec,
        CODEC_ID_PCM_F32LE | CODEC_ID_PCM_F32BE | CODEC_ID_PCM_F64LE | CODEC_ID_PCM_F64BE
    ) {
        SourceCodecKind::IeeeFloat
    } else if matches!(codec, CODEC_ID_MP1 | CODEC_ID_MP2 | CODEC_ID_MP3) {
        SourceCodecKind::Mp3
    } else if codec == CODEC_ID_AAC {
        SourceCodecKind::Aac
    } else if codec == CODEC_ID_VORBIS {
        SourceCodecKind::Vorbis
    } else {
        SourceCodecKind::Other
    }
}
