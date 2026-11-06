// SPDX-License-Identifier: GPL-3.0-or-later
#![deny(unsafe_op_in_unsafe_fn)]

use bitmusic_engine_core::{DeviceFormat, Encoding, HashTap, OutputShared, RtRingReader};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

struct RtCountingAlloc;

static RT_ALLOC_COUNT: AtomicU64 = AtomicU64::new(0);

thread_local! {
    static IN_RT: Cell<bool> = const { Cell::new(false) };
}

// SAFETY: Delegates all allocation operations directly to `std::alloc::System` without
// modifying layouts, pointers, or alignment invariants.
unsafe impl GlobalAlloc for RtCountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let in_rt = IN_RT.try_with(Cell::get).unwrap_or(false);
        if in_rt {
            RT_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: `layout` is forwarded unchanged from the caller to `System::alloc`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let in_rt = IN_RT.try_with(Cell::get).unwrap_or(false);
        if in_rt {
            RT_ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        }
        // SAFETY: `ptr` and `layout` are forwarded unchanged from the caller to `System::dealloc`.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static GLOBAL: RtCountingAlloc = RtCountingAlloc;

fn with_rt_guard<F: FnOnce()>(f: F) -> u64 {
    RT_ALLOC_COUNT.store(0, Ordering::SeqCst);
    IN_RT.with(|flag| flag.set(true));
    f();
    IN_RT.with(|flag| flag.set(false));
    RT_ALLOC_COUNT.load(Ordering::SeqCst)
}

#[test]
fn rt_ring_reader_and_hash_tap_perform_zero_heap_allocations() {
    let self_check = with_rt_guard(|| {
        let v: Vec<u8> = Vec::with_capacity(64);
        std::hint::black_box(v);
    });
    assert!(
        self_check > 0,
        "Counting allocator must detect heap activity"
    );

    let formats = [
        (
            DeviceFormat {
                rate: 96_000,
                channels: 2,
                container_bytes: 4,
                valid_bits: 32,
                encoding: Encoding::Pcm,
            },
            24u8,
        ),
        (
            DeviceFormat {
                rate: 96_000,
                channels: 2,
                container_bytes: 3,
                valid_bits: 24,
                encoding: Encoding::Pcm,
            },
            24u8,
        ),
        (
            DeviceFormat {
                rate: 176_400,
                channels: 2,
                container_bytes: 4,
                valid_bits: 32,
                encoding: Encoding::Dop,
            },
            1u8,
        ),
        (
            DeviceFormat {
                rate: 2_822_400,
                channels: 2,
                container_bytes: 1,
                valid_bits: 8,
                encoding: Encoding::NativeDsd,
            },
            1u8,
        ),
    ];

    for (fmt, native_bits) in formats {
        let shared = OutputShared::new();
        let (mut prod, mut cons) = rtrb::RingBuffer::<u8>::new(4096);
        let mut tap = HashTap::with_native_bits(fmt, native_bits);
        let mut reader = RtRingReader::new(fmt, 2, 0);
        let mut period_buf = [0u8; 512];

        prod.push_entire_slice(&[0x55u8; 2048])
            .expect("prefill ring");

        let allocs = with_rt_guard(|| {
            for _ in 0..3 {
                let s =
                    reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut period_buf, false);
                reader.commit_period(&period_buf, s, &shared, Some(&mut tap));
            }
            let su = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut period_buf, true);
            reader.commit_period(&period_buf, su, &shared, Some(&mut tap));

            shared.flush_epoch_req.fetch_add(1, Ordering::AcqRel);
            let sf = reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut period_buf, false);
            reader.commit_period(&period_buf, sf, &shared, Some(&mut tap));

            shared.eos.store(true, Ordering::Release);
            for _ in 0..3 {
                let sd =
                    reader.pull_period(&mut cons, &shared, Some(&mut tap), &mut period_buf, false);
                reader.commit_period(&period_buf, sd, &shared, Some(&mut tap));
            }
        });

        assert_eq!(
            allocs, 0,
            "RT path allocated {allocs} times for format {fmt:?}"
        );
    }
}
