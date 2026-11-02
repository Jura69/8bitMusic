// SPDX-License-Identifier: GPL-3.0-or-later

use crate::device_enumeration::is_device_invalidated_error;
use crate::exclusive_output::{RtSession, init_exclusive_session};
use bitmusic_engine_core::{
    DeviceFormat, HashTap, OpenFailure, OpenOptions, OutputErrorFlags, OutputShared, PeriodSummary,
    RtRingReader, RtState, VolumeCaps, device_frame_bytes, ring_frame_bytes,
};
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering::{Acquire, Relaxed};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
use wasapi::{AudioClient, WasapiError, WaveFormat};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
};

pub(crate) struct RtOpenRequest {
    pub device_id: Option<String>,
    pub desired_period_hns: Option<i64>,
    pub format: DeviceFormat,
    pub wave_fmt: WaveFormat,
    pub consumer: rtrb::Consumer<u8>,
    pub shared: Arc<OutputShared>,
    pub opts: OpenOptions,
    pub running: Arc<AtomicBool>,
    pub shutdown: Arc<AtomicBool>,
}

pub(crate) fn spawn_wasapi_rt_thread(
    req: RtOpenRequest,
) -> Result<(JoinHandle<Option<HashTap>>, VolumeCaps), OpenFailure> {
    let (open_tx, open_rx) = mpsc::sync_channel::<Result<VolumeCaps, OpenFailure>>(1);
    let handle = thread::Builder::new()
        .name("bitmusic-wasapi-rt".into())
        .spawn(move || run_rt_thread(req, open_tx))
        .expect("failed to spawn bitmusic-wasapi-rt thread");

    match open_rx.recv().expect("WASAPI RT thread died before open") {
        Ok(vol_caps) => Ok((handle, vol_caps)),
        Err(fail) => {
            let _ = handle.join();
            Err(fail)
        }
    }
}

fn run_rt_thread(
    mut req: RtOpenRequest,
    open_tx: mpsc::SyncSender<Result<VolumeCaps, OpenFailure>>,
) -> Option<HashTap> {
    let id = req.device_id.as_deref();
    let ses = match init_exclusive_session(id, req.desired_period_hns, &req.format, &req.wave_fmt) {
        Ok(s) => s,
        Err(error) => {
            let f = OpenFailure {
                error,
                consumer: req.consumer,
            };
            let _ = open_tx.send(Err(f));
            return None;
        }
    };
    if open_tx.send(Ok(ses.vol_caps)).is_err() {
        return None;
    }
    drop(open_tx);
    run_rt_loop(ses, &mut req)
}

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

fn stop_and_reset(c: &AudioClient, st: &mut bool, to: &mut u32) {
    if *st {
        let _ = c.stop_stream();
        let _ = c.reset_stream();
        (*st, *to) = (false, 0);
    }
}

fn run_rt_loop(ses: RtSession, req: &mut RtOpenRequest) -> Option<HashTap> {
    let nb = req.opts.native_bits.unwrap_or(req.format.valid_bits);
    let ht = req.opts.hash_tap;
    let ring_fb = ring_frame_bytes(&req.format).max(1);
    let cap = req.consumer.buffer().capacity() / 2;
    let mut ctx = RtCtx {
        r: RtRingReader::new(req.format, 2, req.shared.flush_epoch_req.load(Acquire)),
        t: ht.then(|| HashTap::with_native_bits(req.format, nb)),
        buf: vec![0u8; ses.pf * device_frame_bytes(&req.format)],
        mp: (ses.pf * ring_fb).min(cap).max(ring_fb),
    };
    let mut task_idx: u32 = 0;
    let pro = windows::core::w!("Pro Audio");
    // SAFETY: `pro` is a static null-terminated UTF-16 literal; `task_idx` is a valid mutable `u32`.
    let mmcss = unsafe { AvSetMmThreadCharacteristicsW(pro, &mut task_idx) }.ok();
    let period_ms = ((ses.pf as u64 * 1000) / u64::from(req.format.rate.max(1))).max(1) as u32;
    let wait_ms = (2 * period_ms).clamp(4, 100);
    let (mut started, mut timeouts) = (false, 0u32);

    while !req.shutdown.load(Acquire) {
        if ctx.check_flush(req) {
            stop_and_reset(&ses.client, &mut started, &mut timeouts);
        }
        if !req.running.load(Acquire) {
            stop_and_reset(&ses.client, &mut started, &mut timeouts);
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
            (started, timeouts) = (true, 0);
            continue;
        }
        match ses.event.wait_for_event(wait_ms) {
            Err(WasapiError::EventTimeout) => {
                if ctx.check_flush(req) {
                    stop_and_reset(&ses.client, &mut started, &mut timeouts);
                } else if req.running.load(Acquire) && !req.shutdown.load(Acquire) {
                    timeouts += 1;
                    if timeouts >= 3 {
                        req.shared.set_error(OutputErrorFlags::RtStalled);
                        break;
                    }
                }
            }
            Err(_) => {
                req.shared.set_error(OutputErrorFlags::DeviceInvalidated);
                break;
            }
            Ok(()) => {
                timeouts = 0;
                if ctx.check_flush(req) {
                    stop_and_reset(&ses.client, &mut started, &mut timeouts);
                } else if !ctx.write_one(&ses, req) {
                    break;
                }
            }
        }
    }
    stop_and_reset(&ses.client, &mut started, &mut timeouts);
    if let Some(h) = mmcss {
        // SAFETY: `h` is a valid MMCSS handle returned by `AvSetMmThreadCharacteristicsW` on this thread.
        let _ = unsafe { AvRevertMmThreadCharacteristics(h) };
    }
    ctx.t
}
