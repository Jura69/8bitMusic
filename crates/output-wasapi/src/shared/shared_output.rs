// SPDX-License-Identifier: GPL-3.0-or-later

//! Explicit WASAPI shared-mode (`WasapiSharedOutput`) adapter (`BackendKind::WasapiShared`).

use crate::control::device_enumeration::{ensure_mta, map_wasapi_error, open_render_device};
use crate::control::exclusive_format::device_format_to_wave_format;
#[cfg(any(test, feature = "mock-endpoint"))]
use crate::shared::shared_render_loop::run_mock_shared_rt_loop;
use crate::shared::shared_render_loop::{SharedLoopArgs, SharedRtSession, run_shared_rt_loop};
use bitmusic_engine_core::*;
use rtrb::Consumer;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::thread::{self, JoinHandle};
pub use wasapi::DisconnectReason;
use wasapi::{Direction, EventCallbacks, StreamMode};

const SHARED_MODE: StreamMode = StreamMode::EventsShared {
    autoconvert: true,
    buffer_duration_hns: 0,
};

#[must_use]
pub const fn map_session_disconnect_reason(r: DisconnectReason) -> u32 {
    match r {
        DisconnectReason::FormatChanged | DisconnectReason::ExclusiveModeOverride => {
            OutputErrorFlags::DriverResetRequest
        }
        _ => OutputErrorFlags::DeviceInvalidated,
    }
}

#[derive(Default)]
pub struct WasapiSharedOutput {
    device_id: Option<String>,
    #[cfg(any(test, feature = "mock-endpoint"))]
    mock: Option<(Vec<DeviceFormat>, Option<Arc<OutputShared>>)>,
    running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<Option<HashTap>>>,
}

impl WasapiSharedOutput {
    #[must_use]
    pub fn new(device_id: Option<String>) -> Self {
        Self {
            device_id,
            ..Self::default()
        }
    }
    #[must_use]
    pub fn device_id(&self) -> Option<&str> {
        self.device_id.as_deref()
    }
    fn set_running(&self, val: bool) -> Result<(), OutputError> {
        let w = self.worker.as_ref();
        w.ok_or(OutputError::InvalidState("not open"))?;
        self.running.store(val, Ordering::Release);
        Ok(())
    }
}

#[cfg(any(test, feature = "mock-endpoint"))]
impl WasapiSharedOutput {
    #[must_use]
    pub fn new_mock(device_id: Option<String>) -> Self {
        let mut s = Self::new(device_id);
        s.mock = Some((Vec::new(), None));
        s
    }
    pub fn reject_format(&mut self, fmt: DeviceFormat) {
        if let Some((rej, _)) = &mut self.mock {
            rej.push(fmt);
        }
    }
    pub fn simulate_session_disconnect(&self, reason: DisconnectReason) {
        if let Some((_, Some(sh))) = &self.mock {
            sh.set_error(map_session_disconnect_reason(reason));
        }
    }
}

fn open_client(id: Option<&str>, a: &SharedLoopArgs) -> Result<SharedRtSession, OutputError> {
    ensure_mta()?;
    let (wf, (dev, _)) = (device_format_to_wave_format(&a.0)?, open_render_device(id)?);
    let map = |e| map_wasapi_error(e, Some(&a.0));
    let mut c = dev.get_iaudioclient().map_err(map)?;
    c.initialize_client(&wf, &Direction::Render, &SHARED_MODE)
        .map_err(map)?;
    let (ev, ren) = (
        c.set_get_eventhandle().map_err(map)?,
        c.get_audiorenderclient().map_err(map)?,
    );
    let bf = (c.get_buffer_size().map_err(map)? as usize).max(64);
    let reg = c.get_audiosessioncontrol().ok().and_then(|ctrl| {
        let (mut cbs, sh) = (EventCallbacks::new(), Arc::clone(&a.2));
        cbs.set_disconnected_callback(move |r| sh.set_error(map_session_disconnect_reason(r)));
        ctrl.register_session_notification(cbs).ok()
    });
    Ok(SharedRtSession(c, ren, ev, reg, bf))
}

impl AudioOutput for WasapiSharedOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::WasapiShared
    }
    fn volume_caps(&self) -> VolumeCaps {
        let reason = VolumeLockReason::NonHardwareBackend;
        VolumeCaps::Locked { reason }
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        if f.encoding != Encoding::Pcm || device_format_to_wave_format(f).is_err() {
            return Ok(false);
        }
        #[cfg(any(test, feature = "mock-endpoint"))]
        if let Some((rej, _)) = &self.mock {
            return Ok(!rej.contains(f));
        }
        ensure_mta()?;
        let wf = device_format_to_wave_format(f)?;
        let (dev, _) = open_render_device(self.device_id.as_deref())?;
        let map = |e| map_wasapi_error(e, Some(f));
        let mut c = dev.get_iaudioclient().map_err(map)?;
        match c
            .initialize_client(&wf, &Direction::Render, &SHARED_MODE)
            .map_err(map)
        {
            Ok(()) => Ok(true),
            Err(OutputError::FormatNotSupported(_)) => Ok(false),
            Err(other) => Err(other),
        }
    }
    fn open(
        &mut self,
        f: &DeviceFormat,
        consumer: Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        let mut ok = f.encoding == Encoding::Pcm && device_format_to_wave_format(f).is_ok();
        #[cfg(any(test, feature = "mock-endpoint"))]
        if let Some((rej, slot)) = &mut self.mock {
            ok = ok && !rej.contains(f);
            *slot = ok.then(|| Arc::clone(&shared));
        }
        let _ = &mut ok;
        if !ok {
            let error = OutputError::FormatNotSupported(*f);
            return Err(OpenFailure { error, consumer });
        }
        let _ = self.close();
        shared.reset_for_open();
        self.running.store(false, Ordering::Release);
        self.shutdown.store(false, Ordering::Release);
        #[cfg(any(test, feature = "mock-endpoint"))]
        let is_mock = self.mock.is_some();
        let (r, s) = (Arc::clone(&self.running), Arc::clone(&self.shutdown));
        let (args, id) = ((*f, consumer, shared, opts, r, s), self.device_id.clone());
        let (tx, rx) = mpsc::sync_channel(1);
        let join = thread::spawn(move || {
            let dfb = device_frame_bytes(&args.0).max(1);
            #[cfg(any(test, feature = "mock-endpoint"))]
            if is_mock {
                let _ = tx.send(Ok(()));
                return run_mock_shared_rt_loop(args, vec![0u8; 480 * dfb], 480);
            }
            let ses = open_client(id.as_deref(), &args);
            match ses {
                Ok(ses) => {
                    let (buf, _) = (vec![0u8; ses.4 * dfb], tx.send(Ok(())));
                    run_shared_rt_loop(ses, args, buf)
                }
                Err(error) => {
                    let _ = tx.send(Err(OpenFailure {
                        error,
                        consumer: args.1,
                    }));
                    None
                }
            }
        });
        rx.recv().expect("shared RT init")?;
        self.worker = Some(join);
        Ok(())
    }
    fn start(&mut self) -> Result<(), OutputError> {
        self.set_running(true)
    }
    fn stop(&mut self) -> Result<(), OutputError> {
        self.set_running(false)
    }
    fn close(&mut self) -> Result<SessionReport, OutputError> {
        self.running.store(false, Ordering::Release);
        self.shutdown.store(true, Ordering::Release);
        let err = || OutputError::InvalidState("closed");
        let h = self.worker.take().ok_or_else(err)?;
        let tap = h.join().map_err(|_| err())?.map(|t| t.report());
        Ok(SessionReport { tap })
    }
}
