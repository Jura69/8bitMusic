// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

const WAVE_FORMAT_PCM: u16 = 0x0001;
const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

const KSDATAFORMAT_SUBTYPE_PCM: [u8; 16] = [
    0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10, 0x00, 0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71,
];

fn channel_mask(channels: u16) -> u32 {
    match channels {
        1 => 0x4,
        2 => 0x3,
        _ => (1u32 << channels) - 1,
    }
}

/// Writes right-aligned signed PCM samples (`16`, `24`, or `32` bit) to a WAV file.
/// Uses `WAVE_FORMAT_EXTENSIBLE` when `bits > 16` or `channels > 2`.
pub fn write_wav_pcm(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u8,
    samples: &[i32],
) -> io::Result<()> {
    let bytes_per_sample = match bits {
        16 => 2u16,
        24 => 3u16,
        32 => 4u16,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported WAV PCM bit depth",
            ));
        }
    };
    let block_align = channels * bytes_per_sample;
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = u32::try_from(samples.len() * usize::from(bytes_per_sample))
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "WAV payload exceeds 4 GiB"))?;

    let extensible = bits > 16 || channels > 2;
    let fmt_size: u32 = if extensible { 40 } else { 16 };
    let riff_size: u32 = 4 + (8 + fmt_size) + (8 + data_bytes) + (data_bytes & 1);

    let file = File::create(path)?;
    let mut w = BufWriter::with_capacity(64 * 1024, file);

    w.write_all(b"RIFF")?;
    w.write_all(&riff_size.to_le_bytes())?;
    w.write_all(b"WAVE")?;

    w.write_all(b"fmt ")?;
    w.write_all(&fmt_size.to_le_bytes())?;
    let format_tag = if extensible {
        WAVE_FORMAT_EXTENSIBLE
    } else {
        WAVE_FORMAT_PCM
    };
    w.write_all(&format_tag.to_le_bytes())?;
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&sample_rate.to_le_bytes())?;
    w.write_all(&byte_rate.to_le_bytes())?;
    w.write_all(&block_align.to_le_bytes())?;
    w.write_all(&u16::from(bits).to_le_bytes())?;

    if extensible {
        w.write_all(&22u16.to_le_bytes())?;
        w.write_all(&u16::from(bits).to_le_bytes())?;
        w.write_all(&channel_mask(channels).to_le_bytes())?;
        w.write_all(&KSDATAFORMAT_SUBTYPE_PCM)?;
    }

    w.write_all(b"data")?;
    w.write_all(&data_bytes.to_le_bytes())?;

    match bits {
        16 => {
            for &s in samples {
                w.write_all(&(s as i16).to_le_bytes())?;
            }
        }
        24 => {
            for &s in samples {
                let le = s.to_le_bytes();
                w.write_all(&le[..3])?;
            }
        }
        32 => {
            for &s in samples {
                w.write_all(&s.to_le_bytes())?;
            }
        }
        _ => unreachable!(),
    }

    if data_bytes & 1 == 1 {
        w.write_all(&[0u8])?;
    }
    w.flush()
}

/// Writes 32-bit IEEE float samples (`[-1.0, 1.0]`) to a WAV file (`WAVE_FORMAT_IEEE_FLOAT`).
pub fn write_wav_f32(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    samples: &[f32],
) -> io::Result<()> {
    let block_align = channels * 4;
    let byte_rate = sample_rate * u32::from(block_align);
    let data_bytes = u32::try_from(samples.len() * 4)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "WAV payload exceeds 4 GiB"))?;
    let riff_size: u32 = 4 + (8 + 16) + (8 + data_bytes);

    let file = File::create(path)?;
    let mut w = BufWriter::with_capacity(64 * 1024, file);

    w.write_all(b"RIFF")?;
    w.write_all(&riff_size.to_le_bytes())?;
    w.write_all(b"WAVE")?;
    w.write_all(b"fmt ")?;
    w.write_all(&16u32.to_le_bytes())?;
    w.write_all(&WAVE_FORMAT_IEEE_FLOAT.to_le_bytes())?;
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&sample_rate.to_le_bytes())?;
    w.write_all(&byte_rate.to_le_bytes())?;
    w.write_all(&block_align.to_le_bytes())?;
    w.write_all(&32u16.to_le_bytes())?;
    w.write_all(b"data")?;
    w.write_all(&data_bytes.to_le_bytes())?;

    for &s in samples {
        w.write_all(&s.to_le_bytes())?;
    }
    w.flush()
}
