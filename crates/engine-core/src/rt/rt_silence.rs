// SPDX-License-Identifier: GPL-3.0-or-later

use crate::codec::dop_packing::{pack_dop_ring_slices, pack_dop_silence_frames};
use crate::contract::format::{DeviceFormat, Encoding, device_frame_bytes, ring_frame_bytes};
use crate::contract::output_shared::OutputShared;
use crate::rt::hash_tap::HashTap;
use crate::rt::rt_bytes::{copy_into, sub};
use std::sync::atomic::Ordering::Relaxed;

/// Summary of a single rendered period returned by `RtRingReader::pull_period`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PeriodSummary {
    pub data_frames: usize,
    pub silence_frames: usize,
    pub was_streaming_underrun: bool,
}

impl PeriodSummary {
    #[inline]
    #[must_use]
    pub const fn new(data_frames: usize, silence_frames: usize, underrun: bool) -> Self {
        Self {
            data_frames,
            silence_frames,
            was_streaming_underrun: underrun,
        }
    }
}

/// Commits a rendered period to `HashTap` and updates violation counters in `OutputShared`.
#[inline]
pub fn commit_period_to_tap(
    format: &DeviceFormat,
    dst: &[u8],
    s: PeriodSummary,
    shared: &OutputShared,
    tap: Option<&mut HashTap>,
) {
    let Some(t) = tap else { return };
    let dev_fb = device_frame_bytes(format);
    let db = s.data_frames * dev_fb;
    let (p1, m1) = if s.data_frames > 0 {
        t.record_data_frames(sub(dst, 0, db), s.data_frames)
    } else {
        (0, 0)
    };
    let (p2, m2) = if s.silence_frames > 0 {
        let end = db + s.silence_frames * dev_fb;
        t.record_silence_frames(
            sub(dst, db, end),
            s.silence_frames,
            s.was_streaming_underrun,
        )
    } else {
        (0, 0)
    };
    if p1 + p2 > 0 {
        shared.padding_violations.fetch_add(p1 + p2, Relaxed);
    }
    if m1 + m2 > 0 {
        shared.marker_violations.fetch_add(m1 + m2, Relaxed);
    }
}

/// Reads `frames` from `consumer` into `dst` (wrapping with DoP markers when `Encoding::Dop`).
/// Returns the updated `dop_marker`.
#[inline]
pub fn read_ring_frames(
    format: &DeviceFormat,
    consumer: &mut rtrb::Consumer<u8>,
    dst: &mut [u8],
    frames: usize,
    mut dop_marker: u8,
) -> u8 {
    let bytes_needed = frames * ring_frame_bytes(format);
    let Ok(chunk) = consumer.read_chunk(bytes_needed) else {
        return dop_marker;
    };
    let (s1, s2) = chunk.as_slices();
    if format.encoding != Encoding::Dop {
        copy_into(dst, 0, s1);
        copy_into(dst, s1.len(), s2);
    } else {
        dop_marker = pack_dop_ring_slices(
            s1,
            s2,
            format.channels as usize,
            format.container_bytes,
            frames,
            dop_marker,
            dst,
        );
    }
    chunk.commit_all();
    dop_marker
}

/// Fills `dst` with `frames` of encoding-appropriate silence (`0x00` for PCM, `0x69` for DSD,
/// and `0x69` payload with alternating `0x05`/`0xFA` markers for DoP).
#[inline]
pub fn fill_encoding_silence(
    format: &DeviceFormat,
    dst: &mut [u8],
    frames: usize,
    mut dop_marker: u8,
) -> u8 {
    match format.encoding {
        Encoding::Pcm => dst.fill(0x00),
        Encoding::NativeDsd => dst.fill(0x69),
        Encoding::Dop => {
            dop_marker = pack_dop_silence_frames(
                format.channels as usize,
                format.container_bytes,
                frames,
                dop_marker,
                dst,
            );
        }
    }
    dop_marker
}

/// Pushes whole frames (`fb` bytes/frame) from `src` into `producer` on the non-RT decode thread.
/// Returns `false` if stopped before completion.
pub fn push_slice_to_ring(
    src: &[u8],
    fb: usize,
    producer: &mut rtrb::Producer<u8>,
    shared: &OutputShared,
    stop_flag: &std::sync::atomic::AtomicBool,
) -> bool {
    use std::sync::atomic::Ordering::Acquire;
    let is_stopped = || stop_flag.load(Acquire) || shared.error_code.load(Acquire) != 0;
    let mut written = 0usize;
    while written < src.len() {
        if is_stopped() {
            return false;
        }
        let avail = (producer.slots() / fb).min((src.len() - written) / fb);
        if avail == 0 {
            std::thread::park_timeout(std::time::Duration::from_micros(500));
        } else {
            let _ = producer.push_entire_slice(sub(src, written, written + avail * fb));
            written += avail * fb;
        }
    }
    true
}
