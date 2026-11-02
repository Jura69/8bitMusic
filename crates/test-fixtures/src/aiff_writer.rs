// SPDX-License-Identifier: GPL-3.0-or-later

use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::Path;

/// Encodes a positive integer sample rate into an 80-bit IEEE 754 extended big-endian float.
fn encode_ieee80_u32(value: u32) -> [u8; 10] {
    if value == 0 {
        return [0u8; 10];
    }
    let lz = value.leading_zeros();
    let msb = 31 - lz;
    let exp = (16383 + msb) as u16;
    let mantissa = u64::from(value) << (32 + lz);
    let mut out = [0u8; 10];
    out[0..2].copy_from_slice(&exp.to_be_bytes());
    out[2..10].copy_from_slice(&mantissa.to_be_bytes());
    out
}

/// Writes right-aligned signed PCM samples (`1..=32` bit) to a big-endian AIFF file.
/// Odd bit depths are MSB-aligned inside `ceil(bits/8)` bytes per the Apple AIFF specification.
pub fn write_aiff_pcm(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    bits: u8,
    samples: &[i32],
) -> io::Result<()> {
    if !(1..=32).contains(&bits) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsupported AIFF PCM bit depth",
        ));
    }
    let bytes_per_sample = (bits as usize).div_ceil(8);
    let container_bits = (bytes_per_sample * 8) as u8;
    let shift = container_bits - bits;

    if channels == 0 || !samples.len().is_multiple_of(usize::from(channels)) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "sample count is not a multiple of channel count",
        ));
    }

    let num_frames = u32::try_from(samples.len() / usize::from(channels))
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many AIFF frames"))?;
    let pcm_bytes = u32::try_from(samples.len() * bytes_per_sample)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "AIFF payload exceeds 4 GiB"))?;

    let ssnd_size: u32 = 8 + pcm_bytes;
    let pad_byte: u32 = ssnd_size & 1;
    let form_size: u32 = 4 + 26 + 8 + ssnd_size + pad_byte;

    let file = File::create(path)?;
    let mut w = BufWriter::with_capacity(64 * 1024, file);

    w.write_all(b"FORM")?;
    w.write_all(&form_size.to_be_bytes())?;
    w.write_all(b"AIFF")?;

    w.write_all(b"COMM")?;
    w.write_all(&18u32.to_be_bytes())?;
    w.write_all(&(channels as i16).to_be_bytes())?;
    w.write_all(&num_frames.to_be_bytes())?;
    w.write_all(&i16::from(bits).to_be_bytes())?;
    w.write_all(&encode_ieee80_u32(sample_rate))?;

    w.write_all(b"SSND")?;
    w.write_all(&ssnd_size.to_be_bytes())?;
    w.write_all(&0u32.to_be_bytes())?;
    w.write_all(&0u32.to_be_bytes())?;

    match bytes_per_sample {
        1 => {
            for &s in samples {
                w.write_all(&[((s << shift) as i8) as u8])?;
            }
        }
        2 => {
            for &s in samples {
                w.write_all(&((s << shift) as i16).to_be_bytes())?;
            }
        }
        3 => {
            for &s in samples {
                let be = (s << shift).to_be_bytes();
                w.write_all(&be[1..4])?;
            }
        }
        4 => {
            for &s in samples {
                w.write_all(&(s << shift).to_be_bytes())?;
            }
        }
        _ => unreachable!(),
    }

    if pad_byte == 1 {
        w.write_all(&[0u8])?;
    }
    w.flush()
}
