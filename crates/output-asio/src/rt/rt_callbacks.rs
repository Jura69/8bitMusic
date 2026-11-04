// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time ASIO callbacks (`bufferSwitch`, `bufferSwitchTimeInfo`, `asioMessage`)
//! and `IN_CALLBACK` teardown barrier.

use crate::ffi::ffi_iasio_vtable::{
    AsioBool, AsioCallbacks, AsioSampleRate, AsioTime, kAsioBufferSizeChange, kAsioEngineVersion,
    kAsioLatenciesChanged, kAsioOverload, kAsioResetRequest, kAsioResyncRequest,
    kAsioSelectorSupported, kAsioSupportsTimeInfo,
};
use crate::rt::channel_interleave::{
    deinterleave_stereo_to_asio_buffers, reinterleave_asio_buffers_to_scratch,
};
use crate::rt::rt_context_slot::{ACTIVE_SHARED, ACTIVE_STATE, IN_BUFFER_SWITCH, IN_CALLBACK};
use bitmusic_engine_core::{OutputErrorFlags, RtState};
use core::ffi::c_void;
use std::sync::atomic::Ordering;

struct CallbackEntryGuard;
impl CallbackEntryGuard {
    fn enter() -> Self {
        IN_CALLBACK.fetch_add(1, Ordering::Acquire);
        Self
    }
}
impl Drop for CallbackEntryGuard {
    fn drop(&mut self) {
        IN_CALLBACK.fetch_sub(1, Ordering::Release);
    }
}

#[must_use]
pub fn in_callback_count() -> usize {
    IN_CALLBACK.load(Ordering::Acquire)
}

#[must_use]
pub fn asio_callbacks_table() -> AsioCallbacks {
    AsioCallbacks {
        buffer_switch: rt_buffer_switch,
        sample_rate_did_change: rt_sample_rate_did_change,
        asio_message: rt_asio_message,
        buffer_switch_time_info: rt_buffer_switch_time_info,
    }
}

pub(crate) unsafe extern "C" fn rt_buffer_switch(index: i32, _direct_process: AsioBool) {
    let _entry = CallbackEntryGuard::enter();
    let ptr = ACTIVE_STATE.load(Ordering::Acquire);
    if ptr.is_null() || !(index == 0 || index == 1) {
        return;
    }
    if IN_BUFFER_SWITCH
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .is_err()
    {
        return;
    }
    // SAFETY: `ptr` is non-null, protected by `IN_CALLBACK > 0`, and exclusively held via `IN_BUFFER_SWITCH`.
    unsafe {
        let ctx = &mut *ptr;
        let idx = index as usize;
        let (ch0, ch1) = (ctx.ch0_buffers[idx], ctx.ch1_buffers[idx]);
        if !ch0.is_null() && !ch1.is_null() {
            let (pf, cb) = (ctx.buffer_size, ctx.format.container_bytes);
            let n = pf * (cb as usize) * 2;
            let hold = ctx.reader.state() == RtState::Priming
                && ctx.consumer.slots() < ctx.min_prime_bytes
                && !ctx.shared.eos.load(Ordering::Acquire);
            let sum = ctx.reader.pull_period(
                &mut ctx.consumer,
                &ctx.shared,
                ctx.tap.as_mut(),
                &mut ctx.interleaved_scratch[..n],
                hold,
            );
            deinterleave_stereo_to_asio_buffers(&ctx.interleaved_scratch[..n], ch0, ch1, pf, cb);
            reinterleave_asio_buffers_to_scratch(ch0, ch1, &mut ctx.verify_scratch[..n], pf, cb);
            ctx.reader
                .commit_period(&ctx.verify_scratch[..n], sum, &ctx.shared, ctx.tap.as_mut());
            if ctx.supports_output_ready && !ctx.asio_ptr.is_null() {
                let _ = ((*(*ctx.asio_ptr).lp_vtbl).output_ready)(ctx.asio_ptr);
            }
        }
    }
    IN_BUFFER_SWITCH.store(false, Ordering::Release);
}

pub(crate) unsafe extern "C" fn rt_buffer_switch_time_info(
    params: *mut AsioTime,
    index: i32,
    direct: AsioBool,
) -> *mut AsioTime {
    // SAFETY: Identical callback invariants as `rt_buffer_switch`.
    unsafe { rt_buffer_switch(index, direct) };
    params
}

fn flag_active_shared(flag: u32, add_underrun: bool) {
    let sh = ACTIVE_SHARED.load(Ordering::Acquire);
    if !sh.is_null() {
        // SAFETY: `sh` is valid while `IN_CALLBACK > 0` is held by the caller.
        unsafe {
            (&*sh).set_error(flag);
            if add_underrun {
                (&*sh).underruns.fetch_add(1, Ordering::Relaxed);
            }
        }
    }
}

pub(crate) unsafe extern "C" fn rt_sample_rate_did_change(_s_rate: AsioSampleRate) {
    let _entry = CallbackEntryGuard::enter();
    flag_active_shared(OutputErrorFlags::DriverResetRequest, false);
}

#[expect(
    non_upper_case_globals,
    reason = "match arms use ASIO SDK selector constant names verbatim"
)]
pub(crate) unsafe extern "C" fn rt_asio_message(
    selector: i32,
    value: i32,
    _msg: *mut c_void,
    _opt: *mut f64,
) -> i32 {
    let _entry = CallbackEntryGuard::enter();
    match selector {
        kAsioSelectorSupported => i32::from(matches!(
            value,
            kAsioSelectorSupported
                | kAsioEngineVersion
                | kAsioResetRequest
                | kAsioBufferSizeChange
                | kAsioResyncRequest
                | kAsioLatenciesChanged
                | kAsioSupportsTimeInfo
                | kAsioOverload
        )),
        kAsioEngineVersion => 2,
        kAsioSupportsTimeInfo => 1,
        kAsioResetRequest | kAsioBufferSizeChange | kAsioResyncRequest | kAsioLatenciesChanged => {
            flag_active_shared(OutputErrorFlags::DriverResetRequest, false);
            1
        }
        kAsioOverload => {
            flag_active_shared(OutputErrorFlags::DriverOverload, true);
            1
        }
        _ => 0,
    }
}
