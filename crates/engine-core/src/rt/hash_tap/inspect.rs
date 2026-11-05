// SPDX-License-Identifier: GPL-3.0-or-later

//! Per-sample inspection behind `HashTap`: padding/marker checks and the native-resolution
//! MD5 (PCM with padding stripped, DoP payload, Native DSD bytes), panic-free for the RT path.

use crate::codec::dop_packing::{next_dop_marker, unpack_dop_sample};
use crate::contract::format::Encoding;
use crate::rt::hash_tap::HashTap;
use md5::{Digest, Md5};

impl HashTap {
    #[inline]
    pub(super) fn inspect_frames(&mut self, slice: &[u8], is_data: bool) -> (u64, u64) {
        let (mut pad_v, mut mark_v) = (0u64, 0u64);
        let ch = self.format.channels as usize;
        let cb = self.format.container_bytes as usize;
        match self.format.encoding {
            Encoding::Pcm if matches!(cb, 2..=4) => {
                let c_bits = (cb * 8) as u8;
                let max_valid = self.format.valid_bits.clamp(1, c_bits);
                let pad_bits = c_bits - self.native_bits.clamp(1, max_valid);
                if pad_bits == 0 {
                    if is_data {
                        self.md5_native.update(slice);
                    }
                } else {
                    let n_bytes = ((c_bits - pad_bits) as usize).div_ceil(8);
                    let (pad_mask, mut batch, mut bpos) = ((1i32 << pad_bits) - 1, [0u8; 256], 0);
                    for s in slice.chunks_exact(cb) {
                        let c_val = match *s {
                            [a, b] => i32::from(i16::from_le_bytes([a, b])),
                            [a, b, c] => i32::from_le_bytes([0, a, b, c]) >> 8,
                            [a, b, c, d] => i32::from_le_bytes([a, b, c, d]),
                            _ => {
                                pad_v += 1;
                                continue;
                            }
                        };
                        pad_v += u64::from((c_val & pad_mask) != 0);
                        if is_data {
                            if bpos + n_bytes > batch.len() {
                                pad_v += md5_prefix(&mut self.md5_native, &batch, bpos);
                                bpos = 0;
                            }
                            let le = (c_val >> pad_bits).to_le_bytes();
                            match (batch.get_mut(bpos..bpos + n_bytes), le.get(..n_bytes)) {
                                (Some(dst), Some(src)) => dst.copy_from_slice(src),
                                _ => pad_v += 1,
                            }
                            bpos += n_bytes;
                        }
                    }
                    if bpos > 0 {
                        pad_v += md5_prefix(&mut self.md5_native, &batch, bpos);
                    }
                }
            }
            Encoding::Pcm => {}
            Encoding::Dop => {
                let (n_ch, mut older, mut newer) = (ch.min(8), [0u8; 8], [0u8; 8]);
                for frame in slice.chunks_exact(cb * ch) {
                    let expected = self.expected_dop_marker;
                    let slots = older.iter_mut().zip(newer.iter_mut());
                    for ((o_slot, n_slot), s) in slots.zip(frame.chunks_exact(cb).take(n_ch)) {
                        let (o, n, pv, mv) = unpack_dop_sample(s, cb as u8, expected);
                        (pad_v, mark_v, *o_slot, *n_slot) = (pad_v + pv, mark_v + mv, o, n);
                    }
                    if is_data {
                        mark_v += md5_prefix(&mut self.md5_native, &older, n_ch);
                        mark_v += md5_prefix(&mut self.md5_native, &newer, n_ch);
                    }
                    self.expected_dop_marker = next_dop_marker(expected);
                }
            }
            Encoding::NativeDsd if is_data => self.md5_native.update(slice),
            Encoding::NativeDsd => {}
        }
        (pad_v, mark_v)
    }
}

/// Feeds `buf[..len]` to `md5`; returns 1 (a tap violation) instead of panicking when `len`
/// exceeds the buffer, which the callers never produce.
#[inline]
fn md5_prefix(md5: &mut Md5, buf: &[u8], len: usize) -> u64 {
    match buf.get(..len) {
        Some(head) => {
            md5.update(head);
            0
        }
        None => 1,
    }
}
