// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented,
        clippy::indexing_slicing,
        clippy::disallowed_methods,
        clippy::disallowed_types,
        clippy::disallowed_macros,
        clippy::float_arithmetic
    )
)]

//! Explicit WASAPI shared-mode (`EventsShared`) event-driven render loop.

use crate::rt::render_loop::prepare_next_period;
use crate::rt::render_session::is_device_invalidated_error;
use bitmusic_engine_core::{
    DeviceFormat, HashTap, OpenOptions, OutputErrorFlags, OutputShared, RtRingReader,
    device_frame_bytes, ring_frame_bytes,
};
use rtrb::Consumer;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{Acquire, Relaxed};
#[cfg(any(test, feature = "mock-endpoint"))]
use std::time::Duration;
use wasapi::{AudioClient, AudioRenderClient, EventRegistration, Handle, WasapiError};

pub(crate) type SharedLoopArgs = (
    DeviceFormat,
    Consumer<u8>,
    Arc<OutputShared>,
    OpenOptions,
    Arc<AtomicBool>,
    Arc<AtomicBool>,
);

pub(crate) struct SharedRtSession(
    pub AudioClient,
    pub AudioRenderClient,
    pub Handle,
    pub Option<EventRegistration>,
    pub usize,
);

struct SharedRtCtx {
    r: RtRingReader,
    t: Option<HashTap>,
    buf: Vec<u8>,
    frame_bytes: usize,
    mp: usize,
}

impl SharedRtCtx {
    fn write_available(
        &mut self,
        ses: &SharedRtSession,
        cons: &mut Consumer<u8>,
        sh: &OutputShared,
    ) -> bool {
        let avail = match ses.0.get_available_space_in_frames() {
            Ok(frames) => frames as usize,
            Err(e) => {
                sh.write_failures.fetch_add(1, Relaxed);
                if is_device_invalidated_error(&e) {
                    sh.set_error(OutputErrorFlags::DeviceInvalidated);
                    return false;
                }
                return true;
            }
        };
        let frames = avail.min(ses.4);
        let Some(slice) = (frames > 0)
            .then(|| self.buf.get_mut(..frames.saturating_mul(self.frame_bytes)))
            .flatten()
        else {
            return true;
        };
        let s = prepare_next_period(&mut self.r, cons, sh, self.t.as_mut(), slice, self.mp);
        if let Err(e) = ses.1.write_to_device(frames, slice, None) {
            sh.write_failures.fetch_add(1, Relaxed);
            if is_device_invalidated_error(&e) {
                sh.set_error(OutputErrorFlags::DeviceInvalidated);
                return false;
            }
            return true;
        }
        self.r.commit_period(slice, s, sh, self.t.as_mut());
        true
    }
}

fn stop_and_reset_shared(c: &AudioClient, started: &mut bool) {
    if *started {
        let _ = c.stop_stream();
        let _ = c.reset_stream();
        *started = false;
    }
}

pub(crate) fn run_shared_rt_loop(
    ses: SharedRtSession,
    args: SharedLoopArgs,
    buf: Vec<u8>,
) -> Option<HashTap> {
    let (fmt, mut cons, sh, opts, running, shutdown) = args;
    let nb = opts.native_bits.unwrap_or(fmt.valid_bits);
    let (ring_fb, dev_fb) = (
        ring_frame_bytes(&fmt).max(1),
        device_frame_bytes(&fmt).max(1),
    );
    let (cap, prime_f) = (cons.buffer().capacity() / 2, (ses.4 / 2).max(64));
    let mut ctx = SharedRtCtx {
        r: RtRingReader::new(fmt, 2, sh.flush_epoch_req.load(Acquire)),
        t: opts.hash_tap.then(|| HashTap::with_native_bits(fmt, nb)),
        buf,
        frame_bytes: dev_fb,
        mp: (prime_f * ring_fb).min(cap).max(ring_fb),
    };
    let (wait_ms, mut started) = (25u32, false);
    while !shutdown.load(Acquire) {
        if ctx.r.check_flush(&mut cons, &sh, ctx.t.as_mut()) || !running.load(Acquire) {
            stop_and_reset_shared(&ses.0, &mut started);
            if !running.load(Acquire) {
                let _ = ses.2.wait_for_event(wait_ms);
                continue;
            }
        }
        if !started {
            if !ctx.write_available(&ses, &mut cons, &sh) {
                break;
            }
            if let Err(e) = ses.0.start_stream() {
                let inv = is_device_invalidated_error(&e);
                sh.set_error(if inv {
                    OutputErrorFlags::DeviceInvalidated
                } else {
                    OutputErrorFlags::RtStalled
                });
                break;
            }
            started = true;
            continue;
        }
        match ses.2.wait_for_event(wait_ms) {
            Ok(()) | Err(WasapiError::EventTimeout) => {
                if ctx.r.check_flush(&mut cons, &sh, ctx.t.as_mut()) {
                    stop_and_reset_shared(&ses.0, &mut started);
                } else if !ctx.write_available(&ses, &mut cons, &sh) {
                    break;
                }
            }
            Err(_) => {
                sh.set_error(OutputErrorFlags::DeviceInvalidated);
                break;
            }
        }
    }
    stop_and_reset_shared(&ses.0, &mut started);
    let _ = &ses.3;
    ctx.t
}

#[cfg(any(test, feature = "mock-endpoint"))]
pub(crate) fn run_mock_shared_rt_loop(
    args: SharedLoopArgs,
    mut buf: Vec<u8>,
    pf: usize,
) -> Option<HashTap> {
    let (fmt, mut cons, sh, opts, running, shutdown) = args;
    let nb = opts.native_bits.unwrap_or(fmt.valid_bits);
    let ring_fb = ring_frame_bytes(&fmt).max(1);
    let mp = (pf * ring_fb)
        .min(cons.buffer().capacity() / 2)
        .max(ring_fb);
    let mut r = RtRingReader::new(fmt, 2, sh.flush_epoch_req.load(Acquire));
    let mut t = opts.hash_tap.then(|| HashTap::with_native_bits(fmt, nb));
    while !shutdown.load(Acquire) {
        let _ = r.check_flush(&mut cons, &sh, t.as_mut());
        if running.load(Acquire) {
            let s = prepare_next_period(&mut r, &mut cons, &sh, t.as_mut(), &mut buf, mp);
            r.commit_period(&buf, s, &sh, t.as_mut());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    t
}
