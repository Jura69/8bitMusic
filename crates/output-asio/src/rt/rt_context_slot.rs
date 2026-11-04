// SPDX-License-Identifier: GPL-3.0-or-later

//! The single published RT context slot read by the driver callbacks, and the `IN_CALLBACK`
//! teardown barrier. The statics are visible only inside `rt/`; control code goes through
//! `publish_rt_context` / `reclaim_rt_context`, which keep the anti-UAF ordering.

use crate::rt::rt_context::AsioRtContext;
use bitmusic_engine_core::OutputShared;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub(super) static IN_CALLBACK: AtomicUsize = AtomicUsize::new(0);
pub(super) static IN_BUFFER_SWITCH: AtomicBool = AtomicBool::new(false);
pub(super) static ACTIVE_STATE: AtomicPtr<AsioRtContext> = AtomicPtr::new(ptr::null_mut());
pub(super) static ACTIVE_SHARED: AtomicPtr<OutputShared> = AtomicPtr::new(ptr::null_mut());

pub fn publish_rt_context(ctx: Box<AsioRtContext>) {
    let shared_raw = Arc::into_raw(Arc::clone(&ctx.shared)).cast_mut();
    ACTIVE_SHARED.store(shared_raw, Ordering::Release);
    ACTIVE_STATE.store(Box::into_raw(ctx), Ordering::Release);
}

/// Atomically clears the RT slot and waits up to `timeout` for in-flight callbacks to drain.
pub fn reclaim_rt_context(timeout: Duration) -> Result<Option<Box<AsioRtContext>>, &'static str> {
    let state_ptr = ACTIVE_STATE.swap(ptr::null_mut(), Ordering::AcqRel);
    let shared_ptr = ACTIVE_SHARED.swap(ptr::null_mut(), Ordering::AcqRel);
    if state_ptr.is_null() && shared_ptr.is_null() {
        return Ok(None);
    }
    let (deadline, mut spins) = (Instant::now() + timeout, 0u32);
    while IN_CALLBACK.load(Ordering::Acquire) != 0 {
        if Instant::now() >= deadline {
            return Err("ASIO callback did not exit within 1s teardown timeout; leaked RT context");
        }
        if spins < 64 {
            std::hint::spin_loop();
            spins += 1;
        } else {
            std::thread::yield_now();
        }
    }
    if !shared_ptr.is_null() {
        // SAFETY: `shared_ptr` came from `Arc::into_raw` in `publish_rt_context` and `IN_CALLBACK == 0`.
        unsafe { drop(Arc::from_raw(shared_ptr.cast_const())) };
    }
    if state_ptr.is_null() {
        return Ok(None);
    }
    // SAFETY: `state_ptr` came from `Box::into_raw` in `publish_rt_context` and `IN_CALLBACK == 0`.
    Ok(Some(unsafe { Box::from_raw(state_ptr) }))
}
