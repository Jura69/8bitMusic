// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(windows)]

//! Counts heap activity on the WASAPI RT period path (`prepare_next_period` + commit to the
//! hash tap) without opening a device: PCM and DoP, priming, streaming, underrun and draining.

use bitmusic_engine_core::{
    DeviceFormat, Encoding, HashTap, OutputShared, RtRingReader, device_frame_bytes,
    ring_frame_bytes,
};
use bitmusic_output_wasapi::prepare_next_period;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::{Relaxed, Release, SeqCst};

struct RtCountingAlloc;
static RT_ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);
thread_local! {
    static IN_RT: Cell<bool> = const { Cell::new(false) };
}

fn note_rt_heap_activity() {
    if IN_RT.try_with(Cell::get).unwrap_or(false) {
        RT_ALLOC_COUNT.fetch_add(1, Relaxed);
    }
}

// SAFETY: Forwards every call unchanged to `System`; only adds a counter increment.
unsafe impl GlobalAlloc for RtCountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note_rt_heap_activity();
        // SAFETY: `layout` is forwarded unchanged to `System::alloc`.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note_rt_heap_activity();
        // SAFETY: `ptr`/`layout` are forwarded unchanged to `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: RtCountingAlloc = RtCountingAlloc;

fn counted(f: impl FnOnce()) -> u64 {
    RT_ALLOC_COUNT.store(0, SeqCst);
    IN_RT.with(|flag| flag.set(true));
    f();
    IN_RT.with(|flag| flag.set(false));
    RT_ALLOC_COUNT.load(SeqCst)
}

fn format(container_bytes: u8, valid_bits: u8, encoding: Encoding) -> DeviceFormat {
    DeviceFormat {
        rate: 176_400,
        channels: 2,
        container_bytes,
        valid_bits,
        encoding,
    }
}

#[test]
fn prepare_next_period_and_commit_perform_zero_heap_allocations() {
    let probe = counted(|| std::hint::black_box(Vec::<u8>::with_capacity(16)).clear());
    assert!(
        probe > 0,
        "the counting allocator must observe a deliberate allocation"
    );

    for fmt in [
        format(4, 32, Encoding::Pcm),
        format(3, 24, Encoding::Dop),
        format(4, 32, Encoding::Dop),
    ] {
        let pf = 64usize;
        let (dev_fb, ring_fb) = (device_frame_bytes(&fmt), ring_frame_bytes(&fmt));
        let shared = OutputShared::new();
        let (mut prod, mut cons) = rtrb::RingBuffer::<u8>::new(pf * ring_fb * 4);
        let mut tap =
            HashTap::with_native_bits(fmt, if fmt.encoding == Encoding::Pcm { 32 } else { 1 });
        let mut reader = RtRingReader::new(fmt, 2, 0);
        let mut scratch = vec![0u8; pf * dev_fb];
        let payload = vec![0x5Au8; pf * ring_fb];
        let mut total = 0u64;
        for round in 0..1_200usize {
            // Producer side (non-RT): keep the ring fed except for periodic underruns.
            if round % 7 != 6 {
                let _ = prod.push_entire_slice(&payload);
            }
            if round == 1_150 {
                shared.eos.store(true, Release);
            }
            total += counted(|| {
                let s = prepare_next_period(
                    &mut reader,
                    &mut cons,
                    &shared,
                    Some(&mut tap),
                    &mut scratch,
                    pf * ring_fb,
                );
                reader.commit_period(&scratch, s, &shared, Some(&mut tap));
            });
        }
        assert_eq!(
            total, 0,
            "{fmt:?}: RT period path touched the heap {total} times"
        );
        let report = tap.report();
        assert!(
            report.data_frames > 0,
            "{fmt:?}: streaming path must have run"
        );
        assert_eq!(
            (report.padding_violations, report.marker_violations),
            (0, 0),
            "{fmt:?}"
        );
    }
}
