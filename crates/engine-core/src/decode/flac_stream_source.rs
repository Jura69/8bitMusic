// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::pcm_buffer_pack::classify_codec;
use crate::contract::format::SourceFormat;
use crate::contract::output::OutputError;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use symphonia::core::codecs::CodecParameters;
use symphonia::core::codecs::audio::{AudioDecoder, AudioDecoderOptions, VerificationCheck};
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream, MediaSourceStreamOptions};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::units::{Duration as SymDuration, Timestamp};

/// `MediaSource` wrapper that virtualizes FLAC `STREAMINFO` `sample_rate > 655_350` Hz
/// (such as 768 kHz RFC 9639 `--lax` streams) to `384_000` Hz on bytes `18..21` so Symphonia
/// 0.6.1's `StreamInfo::read` accepts the header while preserving the original file on disk.
pub struct FlacStreamSource {
    file: File,
    pos: u64,
    len: Option<u64>,
    patched_18_20: Option<[u8; 3]>,
}

impl FlacStreamSource {
    pub fn open(path: &Path) -> Result<(Self, Option<u32>), OutputError> {
        let mut file = File::open(path).map_err(|e| OutputError::IoError(e.to_string()))?;
        let len = file.metadata().ok().map(|m| m.len());
        let mut hdr = [0u8; 22];
        let mut override_rate = None;
        let mut patched_18_20 = None;
        if file.read_exact(&mut hdr).is_ok()
            && &hdr[0..4] == b"fLaC"
            && (hdr[4] & 0x7F) == 0
            && hdr[5..8] == [0, 0, 34]
        {
            let raw24 = (u32::from(hdr[18]) << 16) | (u32::from(hdr[19]) << 8) | u32::from(hdr[20]);
            let rate = raw24 >> 4;
            if rate > 655_350 {
                override_rate = Some(rate);
                let patched = (384_000u32 << 4) | (raw24 & 0x0F);
                patched_18_20 = Some([(patched >> 16) as u8, (patched >> 8) as u8, patched as u8]);
            }
        }
        file.seek(SeekFrom::Start(0))
            .map_err(|e| OutputError::IoError(e.to_string()))?;
        Ok((
            Self {
                file,
                pos: 0,
                len,
                patched_18_20,
            },
            override_rate,
        ))
    }
}

impl Read for FlacStreamSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let start = self.pos;
        let n = self.file.read(buf)?;
        if let Some(patch) = self.patched_18_20 {
            for (i, &b) in patch.iter().enumerate() {
                let target = 18 + i as u64;
                if target >= start && target < start + n as u64 {
                    buf[(target - start) as usize] = b;
                }
            }
        }
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for FlacStreamSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        let new_pos = self.file.seek(pos)?;
        self.pos = new_pos;
        Ok(new_pos)
    }
}

impl MediaSource for FlacStreamSource {
    fn is_seekable(&self) -> bool {
        true
    }

    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

pub struct OpenedTrack {
    pub reader: Box<dyn FormatReader>,
    pub decoder: Box<dyn AudioDecoder>,
    pub track_id: u32,
    pub start_ts: Timestamp,
    pub total_frames: Option<u64>,
    pub source_format: SourceFormat,
    pub streaminfo_md5: Option<[u8; 16]>,
    pub initial_skip_frames: usize,
    pub max_output_frames: Option<u64>,
}

impl OpenedTrack {
    pub fn seek_to_frame(&mut self, target_frame: u64) -> Result<usize, OutputError> {
        let d = SymDuration::new(target_frame.saturating_add(self.initial_skip_frames as u64));
        let target = SeekTo::Timestamp {
            ts: self.start_ts.saturating_add(d),
            track_id: self.track_id,
        };
        let r = &mut self.reader;
        let seeked = catch_unwind(AssertUnwindSafe(|| r.seek(SeekMode::Accurate, target)))
            .map_err(|_| OutputError::DecodePanic("panic during seek".into()))?
            .map_err(|e| OutputError::DecodeError(e.to_string()))?;
        self.decoder.reset();
        Ok(seeked
            .required_ts
            .duration_from(seeked.actual_ts)
            .map_or(0, |d| d.get() as usize))
    }
}

/// Probes `path` and constructs the Symphonia `FormatReader` and `AudioDecoder`.
pub fn open_symphonia_track(path: &Path, verify: bool) -> Result<OpenedTrack, OutputError> {
    let (src, override_rate) = FlacStreamSource::open(path)?;
    let mss = MediaSourceStream::new(Box::new(src), MediaSourceStreamOptions::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
        hint.with_extension(ext);
    }
    let reader = catch_unwind(AssertUnwindSafe(|| {
        symphonia::default::get_probe().probe(
            &hint,
            mss,
            FormatOptions::default(),
            MetadataOptions::default(),
        )
    }))
    .map_err(|_| OutputError::DecodePanic("panic during container probe".into()))?
    .map_err(|e| OutputError::DecodeError(e.to_string()))?;

    let track = reader
        .default_track(TrackType::Audio)
        .ok_or_else(|| OutputError::DecodeError("no audio track".into()))?;
    let (track_id, start_ts, mut total_frames) = (track.id, track.start_ts, track.num_frames);
    let params = match track.codec_params {
        Some(CodecParameters::Audio(ref p)) => p.clone(),
        _ => {
            return Err(OutputError::DecodeError(
                "missing audio codec parameters".into(),
            ));
        }
    };
    let mut source_format = classify_codec(&params)?;
    if let Some(real_rate) = override_rate {
        source_format.rate = real_rate;
    }
    let aac_id = symphonia::core::codecs::audio::well_known::CODEC_ID_AAC;
    let (initial_skip_frames, max_output_frames) = if params.codec == aac_id {
        if let Some(smpb) = crate::codec::aac_gapless_trim::probe_m4a_itunsmpb(path) {
            total_frames = Some(smpb.original_sample_count);
            (
                smpb.encoder_delay as usize,
                Some(smpb.original_sample_count),
            )
        } else {
            (0, None)
        }
    } else {
        (0, None)
    };
    let streaminfo_md5 = match params.verification_check {
        Some(VerificationCheck::Md5(md5)) if md5 != [0u8; 16] => Some(md5),
        _ => None,
    };
    let opts = AudioDecoderOptions::default().verify(verify);
    let decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &opts)
        .map_err(|e| OutputError::DecodeError(e.to_string()))?;

    Ok(OpenedTrack {
        reader,
        decoder,
        track_id,
        start_ts,
        total_frames,
        source_format,
        streaminfo_md5,
        initial_skip_frames,
        max_output_frames,
    })
}
