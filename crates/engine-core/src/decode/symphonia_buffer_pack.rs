// SPDX-License-Identifier: GPL-3.0-or-later

//! Dispatches a decoded Symphonia buffer to the integer packers (`codec`) or, for float and
//! lossy sources only, to the quantizers (`lossy`); lossless float input is rejected.

use crate::codec::pcm_buffer_pack::planes;
use crate::codec::sample_packing::{
    align_i24_to_i32, pack_left_aligned_i32, pack_planar_i8, pack_planar_i16, pack_planar_i32,
    pack_planar_u8,
};
use crate::contract::format::SourceFormat;
use crate::contract::output::OutputError;
use crate::lossy::lossy_quantize::{pack_planar_f32, pack_planar_f64_via_f32};
use symphonia::core::audio::GenericAudioBufferRef;

/// Packs decoded frames `[off .. off + frames]` into `dst`.
pub fn pack_symphonia_buffer(
    buf: &GenericAudioBufferRef<'_>,
    sfmt: SourceFormat,
    cb: u8,
    (off, frames): (usize, usize),
    dst: &mut Vec<u8>,
) -> Result<usize, OutputError> {
    use GenericAudioBufferRef::*;
    let (is_lossless, ch, cbu) = (sfmt.lossless(), sfmt.channels as usize, cb as usize);
    dst.clear();
    dst.resize(frames * ch * cbu, 0u8);
    match buf {
        U8(b) => Ok(pack_planar_u8(&planes(*b, ch)?, off, frames, cb, dst)),
        S8(b) => Ok(pack_planar_i8(&planes(*b, ch)?, off, frames, cb, dst)),
        S16(b) => Ok(pack_planar_i16(&planes(*b, ch)?, off, frames, cb, dst)),
        S32(b) => Ok(pack_planar_i32(&planes(*b, ch)?, off, frames, cb, dst)),
        F32(b) if !is_lossless => Ok(pack_planar_f32(&planes(*b, ch)?, off, frames, cb, dst)),
        S24(b) => {
            let (pl, mut pos) = (planes(*b, ch)?, 0usize);
            for f in off..off + frames {
                for p in &pl {
                    let s = align_i24_to_i32(p[f].inner());
                    pack_left_aligned_i32(s, cb, &mut dst[pos..pos + cbu]);
                    pos += cbu;
                }
            }
            Ok(pos)
        }
        F64(b) if !is_lossless => Ok(pack_planar_f64_via_f32(
            &planes(*b, ch)?,
            off,
            frames,
            cb,
            dst,
        )),
        F32(_) | F64(_) => Err(OutputError::DecodeError("lossless float rejected".into())),
        _ => Err(OutputError::DecodeError("unsupported sample buffer".into())),
    }
}
