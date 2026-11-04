// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(windows)]

//! Counts heap activity inside the ASIO `bufferSwitch` callback. The context is published as
//! the driver thread would, then the callback is invoked directly on the test thread (the
//! counter is thread-local) for PCM 32-bit and DoP, streaming, underrun and draining.

use bitmusic_engine_core::{
    DeviceFormat, Encoding, HashTap, OutputShared, device_frame_bytes, ring_frame_bytes,
};
use bitmusic_output_asio::rt_callbacks::{
    asio_callbacks_table, publish_rt_context, reclaim_rt_context,
};
use bitmusic_output_asio::rt_context::AsioRtContext;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::AtomicU64;
use std::sync::atomic::Ordering::{Relaxed, Release, SeqCst};
use std::time::Duration;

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

#[test]
fn asio_buffer_switch_performs_zero_heap_allocations() {
    let probe = counted(|| std::hint::black_box(Vec::<u8>::with_capacity(16)).clear());
    assert!(
        probe > 0,
        "the counting allocator must observe a deliberate allocation"
    );

    let pcm = DeviceFormat {
        rate: 96_000,
        channels: 2,
        container_bytes: 4,
        valid_bits: 32,
        encoding: Encoding::Pcm,
    };
    let dop = DeviceFormat {
        rate: 176_400,
        channels: 2,
        container_bytes: 4,
        valid_bits: 32,
        encoding: Encoding::Dop,
    };
    for (fmt, native_bits) in [(pcm, 32u8), (dop, 1u8)] {
        let pf = 64usize;
        let (dev_fb, ring_fb) = (device_frame_bytes(&fmt), ring_frame_bytes(&fmt));
        let mut driver = [
            [vec![0u8; dev_fb / 2 * pf], vec![0u8; dev_fb / 2 * pf]],
            [vec![0u8; dev_fb / 2 * pf], vec![0u8; dev_fb / 2 * pf]],
        ];
        let [[l0, l1], [r0, r1]] = &mut driver;
        let (ch0, ch1) = (
            [l0.as_mut_ptr(), l1.as_mut_ptr()],
            [r0.as_mut_ptr(), r1.as_mut_ptr()],
        );
        let shared = Arc::new(OutputShared::new());
        let (mut prod, cons) = rtrb::RingBuffer::<u8>::new(pf * ring_fb * 4);
        let tap = Some(HashTap::with_native_bits(fmt, native_bits));
        let ctx = AsioRtContext::new(
            fmt,
            pf,
            ch0,
            ch1,
            cons,
            Arc::clone(&shared),
            tap,
            std::ptr::null_mut(),
            false,
        );
        publish_rt_context(Box::new(ctx));
        let buffer_switch = asio_callbacks_table().buffer_switch;
        let payload = vec![0x5Au8; pf * ring_fb];
        let mut total = 0u64;
        for round in 0..1_200i32 {
            if round % 7 != 6 {
                let _ = prod.push_entire_slice(&payload);
            }
            if round == 1_150 {
                shared.eos.store(true, Release);
            }
            // SAFETY: the context is published, its driver buffers outlive the calls, and the
            // index alternates in {0, 1} exactly as the ASIO driver would pass it.
            total += counted(|| unsafe { buffer_switch(round & 1, 1) });
        }
        let ctx = reclaim_rt_context(Duration::from_secs(1))
            .expect("no callback in flight")
            .expect("context");
        assert_eq!(
            total, 0,
            "{fmt:?}: bufferSwitch touched the heap {total} times"
        );
        let report = ctx.tap.as_ref().expect("tap enabled").report();
        assert!(
            report.data_frames > 0,
            "{fmt:?}: streaming path must have run"
        );
        assert_eq!(
            (report.padding_violations, report.marker_violations),
            (0, 0),
            "{fmt:?}"
        );
        assert_eq!(
            shared.error_code.load(SeqCst),
            0,
            "{fmt:?}: RT must not raise an error flag"
        );
    }
}
