// SPDX-License-Identifier: GPL-3.0-or-later

//! Spawns the dedicated WASAPI RT thread: initializes the exclusive session on that thread,
//! reports the open result back, allocates the period scratch, joins the MMCSS "Pro Audio"
//! class, then hands control to the RT render loop.

use crate::control::exclusive_output::init_exclusive_session;
use crate::rt::render_loop::run_rt_loop;
use crate::rt::render_session::RtOpenRequest;
use bitmusic_engine_core::{HashTap, OpenFailure, VolumeCaps, device_frame_bytes};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use windows::Win32::System::Threading::{
    AvRevertMmThreadCharacteristics, AvSetMmThreadCharacteristicsW,
};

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
    let buf = vec![0u8; ses.pf * device_frame_bytes(&req.format)];
    let mut task_idx: u32 = 0;
    let pro = windows::core::w!("Pro Audio");
    // SAFETY: `pro` is a static null-terminated UTF-16 literal; `task_idx` is a valid mutable `u32`.
    let mmcss = unsafe { AvSetMmThreadCharacteristicsW(pro, &mut task_idx) }.ok();
    let tap = run_rt_loop(ses, &mut req, buf);
    if let Some(h) = mmcss {
        // SAFETY: `h` is a valid MMCSS handle returned by `AvSetMmThreadCharacteristicsW` on this thread.
        let _ = unsafe { AvRevertMmThreadCharacteristics(h) };
    }
    tap
}
