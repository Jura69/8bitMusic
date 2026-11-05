// SPDX-License-Identifier: GPL-3.0-or-later

//! Stream and buffer lifecycle entries of the fake ASIO driver vtable (`createBuffers`,
//! `start`, `stop`, `disposeBuffers`). Same precondition as `fake_asio_driver_vtable`: the
//! host passes a live `FakeAsioDriver` `this` pointer and valid out-pointers.

use crate::ffi::ffi_iasio_vtable::{
    ASE_OK, ASIO_TRUE, AsioBufferInfo, AsioCallbacks, AsioError, kAsioLatenciesChanged,
    kAsioOverload, kAsioResetRequest,
};
use crate::testing::fake_asio_driver::{P, as_fake};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::thread;

pub(crate) unsafe extern "system" fn f_stop(t: P) -> AsioError {
    // SAFETY: `t` is a live `FakeAsioDriver` (module-level precondition).
    unsafe { as_fake(t) }
        .running
        .store(false, Ordering::Release);
    ASE_OK
}

pub(crate) unsafe extern "system" fn f_dbuf(t: P) -> AsioError {
    // SAFETY: `t` is a live `FakeAsioDriver` (module-level precondition).
    let d = unsafe { as_fake(t) };
    d.stop_worker();
    d.callbacks = None;
    d.cfg.buffers_disposed.store(true, Ordering::Release);
    ASE_OK
}

pub(crate) unsafe extern "system" fn f_start(this: P) -> AsioError {
    // SAFETY: `this` is a live `FakeAsioDriver` (module-level precondition).
    let drv = unsafe { as_fake(this) };
    let Some(cbs) = drv.callbacks else {
        return -997;
    };
    drv.running.store(true, Ordering::Release);
    let (run, cfg) = (Arc::clone(&drv.running), drv.cfg.clone());
    let ch0_ptrs = [
        drv.buffers[0][0].as_ptr() as usize,
        drv.buffers[0][1].as_ptr() as usize,
    ];
    let buf_frames = drv.created_buf_sz;
    drv.worker = Some(thread::spawn(move || {
        let mut idx = 0usize;
        let mut sess_cb = 0u64;
        while run.load(Ordering::Acquire) {
            // SAFETY: Calls the registered ASIO host `bufferSwitch` callback with `idx` in `{0, 1}`.
            unsafe { (cbs.buffer_switch)(idx as i32, ASIO_TRUE) };
            if cfg.capture_ch0_words
                && buf_frames > 0
                && let Ok(mut cap) = cfg.captured_ch0_words.lock()
                && cap.len() < 256
            {
                let p = ch0_ptrs[idx] as *const u8;
                // SAFETY: `p` points to channel 0 buffer `idx` of `buf_frames * 4` bytes alive until `stop_worker`.
                let slice = unsafe { std::slice::from_raw_parts(p, buf_frames * 4) };
                for &chunk in slice.as_chunks::<4>().0 {
                    let w = i32::from_le_bytes(chunk);
                    if w != 0 && cap.len() < 256 {
                        cap.push(w);
                    }
                }
            }
            idx ^= 1;
            sess_cb += 1;
            let n = cfg.total_callbacks.fetch_add(1, Ordering::Relaxed) + 1;
            if cfg.trigger_reset_at_cb.is_some_and(|t| n >= t)
                && !cfg.reset_fired.swap(true, Ordering::AcqRel)
            {
                cfg.total_resets_fired.fetch_add(1, Ordering::AcqRel);
                // SAFETY: Sends `kAsioResetRequest` via `asioMessage` to test `Player` recovery.
                let _ = unsafe {
                    (cbs.asio_message)(kAsioResetRequest, 0, ptr::null_mut(), ptr::null_mut())
                };
            }
            if cfg.reset_storm_every_cb.is_some_and(|k| sess_cb == k)
                && cfg.total_resets_fired.load(Ordering::Acquire) < cfg.reset_storm_max
            {
                cfg.total_resets_fired.fetch_add(1, Ordering::AcqRel);
                // SAFETY: Sends `kAsioResetRequest` via `asioMessage` to test reset storm limiter.
                let _ = unsafe {
                    (cbs.asio_message)(kAsioResetRequest, 0, ptr::null_mut(), ptr::null_mut())
                };
            }
            if cfg.trigger_latencies_changed_at_cb.is_some_and(|t| n >= t)
                && !cfg.latencies_changed_fired.swap(true, Ordering::AcqRel)
            {
                // SAFETY: Sends `kAsioLatenciesChanged` via `asioMessage`.
                let _ = unsafe {
                    (cbs.asio_message)(kAsioLatenciesChanged, 0, ptr::null_mut(), ptr::null_mut())
                };
            }
            if cfg.trigger_overload_at_cb.is_some_and(|t| n >= t)
                && !cfg.overload_fired.swap(true, Ordering::AcqRel)
            {
                // SAFETY: Sends `kAsioOverload` via `asioMessage`.
                let _ = unsafe {
                    (cbs.asio_message)(kAsioOverload, 0, ptr::null_mut(), ptr::null_mut())
                };
            }
            cfg.callback_sleep
                .map_or_else(thread::yield_now, thread::sleep);
        }
    }));
    ASE_OK
}

pub(crate) unsafe extern "system" fn f_cbuf(
    this: P,
    infos: *mut AsioBufferInfo,
    num_ch: i32,
    buf_sz: i32,
    cbs: *const AsioCallbacks,
) -> AsioError {
    if num_ch != 2 || buf_sz <= 0 || infos.is_null() || cbs.is_null() {
        return -998;
    }
    // SAFETY: `this` is live; `infos` holds `num_ch == 2` entries and `cbs` is non-null.
    unsafe {
        let (drv, bytes) = (as_fake(this), (buf_sz as usize) * 4);
        drv.created_buf_sz = buf_sz as usize;
        drv.cfg
            .last_created_buffer_size
            .store(buf_sz, Ordering::Release);
        if let Ok(mut ord) = drv.cfg.call_order.lock() {
            ord.push("createBuffers");
        }
        for ch in 0..2 {
            drv.buffers[ch] = [vec![0u8; bytes], vec![0u8; bytes]];
            let [ref mut b0, ref mut b1] = drv.buffers[ch];
            (*infos.add(ch)).buffers = [b0.as_mut_ptr().cast(), b1.as_mut_ptr().cast()];
        }
        drv.callbacks = Some(*cbs);
    }
    ASE_OK
}
