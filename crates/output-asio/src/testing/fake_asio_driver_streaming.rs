// SPDX-License-Identifier: GPL-3.0-or-later

//! Stream and buffer lifecycle entries of the fake ASIO driver vtable (`createBuffers`,
//! `start`, `stop`, `disposeBuffers`). Same precondition as `fake_asio_driver_vtable`: the
//! host passes a live `FakeAsioDriver` `this` pointer and valid out-pointers.

use crate::ffi::ffi_iasio_vtable::{
    ASE_OK, ASIO_TRUE, AsioBufferInfo, AsioCallbacks, AsioError, kAsioResetRequest,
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
    let (run, sd) = (Arc::clone(&drv.running), drv.cfg.callback_sleep);
    let (ra, rf) = (
        drv.cfg.trigger_reset_at_cb,
        Arc::clone(&drv.cfg.reset_fired),
    );
    let tc = Arc::clone(&drv.cfg.total_callbacks);
    drv.worker = Some(thread::spawn(move || {
        let mut idx = 0i32;
        while run.load(Ordering::Acquire) {
            // SAFETY: Calls the registered ASIO host `bufferSwitch` callback with `idx` in `{0, 1}`.
            unsafe { (cbs.buffer_switch)(idx, ASIO_TRUE) };
            idx ^= 1;
            let n = tc.fetch_add(1, Ordering::Relaxed) + 1;
            if ra.is_some_and(|t| n >= t) && !rf.swap(true, Ordering::AcqRel) {
                // SAFETY: Sends `kAsioResetRequest` via `asioMessage` to test `Player` recovery.
                let _ = unsafe {
                    (cbs.asio_message)(kAsioResetRequest, 0, ptr::null_mut(), ptr::null_mut())
                };
            }
            sd.map_or_else(thread::yield_now, thread::sleep);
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
        for ch in 0..2 {
            drv.buffers[ch] = [vec![0u8; bytes], vec![0u8; bytes]];
            let [ref mut b0, ref mut b1] = drv.buffers[ch];
            (*infos.add(ch)).buffers = [b0.as_mut_ptr().cast(), b1.as_mut_ptr().cast()];
        }
        drv.callbacks = Some(*cbs);
    }
    ASE_OK
}
