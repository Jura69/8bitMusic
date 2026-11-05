// SPDX-License-Identifier: GPL-3.0-or-later

//! Exclusive-mode render loop: pulls one period from the ring (data or encoding-correct
//! silence), writes it to the device and commits it to the hash tap.

use crate::rt::events_watchdog::{EventsWatchdog, WatchdogDecision};
use crate::rt::render_session::{RtOpenRequest, RtSession, is_device_invalidated_error};
use bitmusic_engine_core::{
    HashTap, OutputErrorFlags, OutputShared, PeriodSummary, RtRingReader, RtState, ring_frame_bytes,
};
use std::sync::atomic::Ordering::{Acquire, Relaxed};
use wasapi::{AudioClient, WasapiError};

/// Pulls the next period (data or encoding-appropriate silence) into `scratch` without COM.
pub fn prepare_next_period(
    reader: &mut RtRingReader,
    consumer: &mut rtrb::Consumer<u8>,
    shared: &OutputShared,
    tap: Option<&mut HashTap>,
    scratch: &mut [u8],
    min_prime: usize,
) -> PeriodSummary {
    let hold = reader.state() == RtState::Priming
        && consumer.slots() < min_prime
        && !shared.eos.load(Acquire);
    reader.pull_period(consumer, shared, tap, scratch, hold)
}

struct RtCtx {
    r: RtRingReader,
    t: Option<HashTap>,
    buf: Vec<u8>,
    mp: usize,
}

impl RtCtx {
    fn check_flush(&mut self, req: &mut RtOpenRequest) -> bool {
        self.r
            .check_flush(&mut req.consumer, &req.shared, self.t.as_mut())
    }

    fn write_one(&mut self, ses: &RtSession, req: &mut RtOpenRequest) -> bool {
        let (c, sh) = (&mut req.consumer, &req.shared);
        let s = prepare_next_period(&mut self.r, c, sh, self.t.as_mut(), &mut self.buf, self.mp);
        if let Err(e) = ses.render.write_to_device(ses.pf, &self.buf, None) {
            req.shared.write_failures.fetch_add(1, Relaxed);
            if is_device_invalidated_error(&e) {
                req.shared.set_error(OutputErrorFlags::DeviceInvalidated);
                return false;
            }
            return true;
        }
        self.r.commit_period(&self.buf, s, sh, self.t.as_mut());
        true
    }
}

fn stop_and_reset(c: &AudioClient, st: &mut bool, wd: &mut EventsWatchdog) {
    if *st {
        let _ = c.stop_stream();
        let _ = c.reset_stream();
        *st = false;
        wd.reset(0);
    }
}

/// Runs the exclusive-mode period loop until shutdown. `buf` is the pre-allocated period
/// scratch (`pf * device_frame_bytes`); the caller owns thread setup such as MMCSS.
pub(crate) fn run_rt_loop(
    ses: RtSession,
    req: &mut RtOpenRequest,
    buf: Vec<u8>,
) -> Option<HashTap> {
    let nb = req.opts.native_bits.unwrap_or(req.format.valid_bits);
    let ht = req.opts.hash_tap;
    let ring_fb = ring_frame_bytes(&req.format).max(1);
    let cap = req.consumer.buffer().capacity() / 2;
    let mut ctx = RtCtx {
        r: RtRingReader::new(req.format, 2, req.shared.flush_epoch_req.load(Acquire)),
        t: ht.then(|| HashTap::with_native_bits(req.format, nb)),
        buf,
        mp: (ses.pf * ring_fb).min(cap).max(ring_fb),
    };
    let period_ms = ((ses.pf as u64 * 1000) / u64::from(req.format.rate.max(1))).max(1) as u32;
    let wait_ms = (2 * period_ms).clamp(4, 100);
    let mut started = false;
    let mut watchdog = EventsWatchdog::new(0);

    while !req.shutdown.load(Acquire) {
        if ctx.check_flush(req) {
            stop_and_reset(&ses.client, &mut started, &mut watchdog);
        }
        if !req.running.load(Acquire) {
            stop_and_reset(&ses.client, &mut started, &mut watchdog);
            let _ = ses.event.wait_for_event(wait_ms);
            continue;
        }
        if !started {
            if !ctx.write_one(&ses, req) {
                break;
            }
            if let Err(e) = ses.client.start_stream() {
                req.shared.set_error(if is_device_invalidated_error(&e) {
                    OutputErrorFlags::DeviceInvalidated
                } else {
                    OutputErrorFlags::RtStalled
                });
                break;
            }
            started = true;
            watchdog.reset(ses.clock_position().unwrap_or(0));
            continue;
        }
        match ses.event.wait_for_event(wait_ms) {
            Err(WasapiError::EventTimeout) => {
                if ctx.check_flush(req) {
                    stop_and_reset(&ses.client, &mut started, &mut watchdog);
                } else if req.running.load(Acquire) && !req.shutdown.load(Acquire) {
                    match watchdog.on_timeout(wait_ms) {
                        WatchdogDecision::ContinueWaiting => {}
                        WatchdogDecision::QueryClockAfterGrace => {
                            let flag = watchdog.classify_after_grace(ses.clock_position());
                            req.shared.set_error(flag);
                            break;
                        }
                        WatchdogDecision::SteadyStateStalled => {
                            req.shared.set_error(OutputErrorFlags::RtStalled);
                            break;
                        }
                    }
                }
            }
            Err(_) => {
                req.shared.set_error(OutputErrorFlags::DeviceInvalidated);
                break;
            }
            Ok(()) => {
                watchdog.on_event_fired();
                if ctx.check_flush(req) {
                    stop_and_reset(&ses.client, &mut started, &mut watchdog);
                } else if !ctx.write_one(&ses, req) {
                    break;
                }
            }
        }
    }
    stop_and_reset(&ses.client, &mut started, &mut watchdog);
    ctx.t
}
