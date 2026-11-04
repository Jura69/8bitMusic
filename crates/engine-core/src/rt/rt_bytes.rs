// SPDX-License-Identifier: GPL-3.0-or-later

//! Panic-free byte-range helpers for the RT path. Every caller derives its ranges from the
//! buffer length (whole periods of whole frames), so the out-of-range fallbacks never run on
//! the normal path; if they ever did, the hash tap's MD5/frame accounting exposes it.

/// `buf[from..to]`, or an empty slice when the range is out of bounds.
#[inline]
pub fn sub(buf: &[u8], from: usize, to: usize) -> &[u8] {
    buf.get(from..to).unwrap_or_default()
}

/// `buf[from..to]` (mutable), or an empty slice when the range is out of bounds.
#[inline]
pub fn sub_mut(buf: &mut [u8], from: usize, to: usize) -> &mut [u8] {
    buf.get_mut(from..to).unwrap_or_default()
}

/// Copies `src` into `dst` at offset `at`; returns `false` (copying nothing) if it does not fit.
#[inline]
pub fn copy_into(dst: &mut [u8], at: usize, src: &[u8]) -> bool {
    match dst.get_mut(at..at.saturating_add(src.len())) {
        Some(d) => {
            d.copy_from_slice(src);
            true
        }
        None => false,
    }
}
