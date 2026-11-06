// SPDX-License-Identifier: GPL-3.0-or-later

#[inline]
pub fn sub(buf: &[u8], from: usize, to: usize) -> &[u8] {
    buf.get(from..to).unwrap_or_default()
}

#[inline]
pub fn sub_mut(buf: &mut [u8], from: usize, to: usize) -> &mut [u8] {
    buf.get_mut(from..to).unwrap_or_default()
}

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
