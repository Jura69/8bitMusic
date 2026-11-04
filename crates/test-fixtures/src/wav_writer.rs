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

/// Writes right-aligned signed PCM samples (`1..=32` bit) to a WAV file.
/// - `1..=8` bit is stored as standard WAV unsigned 8-bit (`sample + 128`).
/// - Odd bit depths (`bits != container_bits`) are MSB-aligned inside `ceil(bits/8)` bytes
///   using `WAVE_FORMAT_EXTENSIBLE` with `wValidBitsPerSample = bits`.
pub fn write_wav_pcm(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u8,
    samples: &[i32],
) -> io::Result<()> {
    if !(1..=32).contains(&bits) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsupported WAV PCM bit depth",
        ));
    }
    let container_bits = bits.div_ceil(8) * 8;
    let shift = container_bits - bits;
    write_wav_pcm_inner(
        path,
        sample_rate,
        channels,
        container_bits,
        bits,
        shift,
        None,
        samples,
    )
}

/// Writes a custom `WAVE_FORMAT_EXTENSIBLE` (or PCM) WAV file where `container_bits`,
/// `declared_valid_bits`, and `declared_frames` can be controlled independently for tests.
pub fn write_wav_extensible_custom(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    container_bits: u8,
    declared_valid_bits: u8,
    declared_frames: Option<u32>,
    samples: &[i32],
) -> io::Result<()> {
    write_wav_pcm_inner(
        path,
        sample_rate,
        channels,
        container_bits,
        declared_valid_bits,
        0,
        declared_frames,
        samples,
    )
}

#[expect(
    clippy::too_many_arguments,
    reason = "shared body of the custom WAV writers takes the same independent header fields"
)]
fn write_wav_pcm_inner(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    container_bits: u8,
    declared_valid_bits: u8,
    shift: u8,
    declared_frames: Option<u32>,
    samples: &[i32],
) -> io::Result<()> {
    let bytes_per_sample = match container_bits {
        8 => 1u16,
        16 => 2u16,
        24 => 3u16,
        32 => 4u16,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "unsupported WAV container_bits",
            ));
        }
    };
    let block_align = channels * bytes_per_sample;
    let byte_rate = sample_rate * u32::from(block_align);
    let actual_data_bytes = u32::try_from(samples.len() * usize::from(bytes_per_sample))
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "WAV payload exceeds 4 GiB"))?;
    let header_data_bytes = declared_frames
        .map(|f| f.saturating_mul(u32::from(block_align)))
        .unwrap_or(actual_data_bytes);

    let extensible = container_bits > 16 || channels > 2 || declared_valid_bits != container_bits;
    let fmt_size: u32 = if extensible { 40 } else { 16 };
    let riff_size: u32 = 4 + (8 + fmt_size) + (8 + header_data_bytes) + (header_data_bytes & 1);
    let format_tag = if extensible {
        WAVE_FORMAT_EXTENSIBLE
    } else {
        WAVE_FORMAT_PCM
    };

    let mut w = BufWriter::with_capacity(64 * 1024, File::create(path)?);
    w.write_all(b"RIFF")?;
    w.write_all(&riff_size.to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
    w.write_all(&fmt_size.to_le_bytes())?;
    w.write_all(&format_tag.to_le_bytes())?;
    w.write_all(&channels.to_le_bytes())?;
    w.write_all(&sample_rate.to_le_bytes())?;
    w.write_all(&byte_rate.to_le_bytes())?;
    w.write_all(&block_align.to_le_bytes())?;
    w.write_all(&u16::from(container_bits).to_le_bytes())?;

    if extensible {
        w.write_all(&22u16.to_le_bytes())?;
        w.write_all(&u16::from(declared_valid_bits).to_le_bytes())?;
        w.write_all(&channel_mask(channels).to_le_bytes())?;
        w.write_all(&KSDATAFORMAT_SUBTYPE_PCM)?;
    }

    w.write_all(b"data")?;
    w.write_all(&header_data_bytes.to_le_bytes())?;

    for &s in samples {
        let shifted = s << shift;
        match bytes_per_sample {
            1 => w.write_all(&[(shifted + 128).clamp(0, 255) as u8])?,
            2 => w.write_all(&(shifted as i16).to_le_bytes())?,
            3 => w.write_all(&shifted.to_le_bytes()[..3])?,
            _ => w.write_all(&shifted.to_le_bytes())?,
        }
    }

    if actual_data_bytes & 1 == 1 && declared_frames.is_none() {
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

    let mut w = BufWriter::with_capacity(64 * 1024, File::create(path)?);
    w.write_all(b"RIFF")?;
    w.write_all(&riff_size.to_le_bytes())?;
    w.write_all(b"WAVEfmt ")?;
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
