// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::device_enumeration::{ensure_mta, map_wasapi_error};
use crate::control::endpoint_hardware_volume::{
    query_endpoint_volume_caps, set_endpoint_hardware_volume,
};
use crate::control::endpoint_transport_kind::{
    EndpointTransportKind, query_endpoint_transport_kind,
};
use crate::control::exclusive_endpoint_seam::{ExclusiveEndpoint, WasapiExclusiveEndpoint};
use crate::control::exclusive_format::{device_format_to_wave_format, probe_exclusive_format};
use crate::control::exclusive_open_retry::open_exclusive_with_retry;
use crate::control::render_thread_spawn::spawn_wasapi_rt_thread;
use crate::rt::render_session::{RtOpenRequest, RtSession};
use bitmusic_engine_core::{
    AudioOutput, BackendKind, DeviceFormat, HashTap, OpenFailure, OpenOptions, OutputError,
    OutputShared, SessionReport, VolumeCaps, VolumeLockReason, is_known_dop_device,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use wasapi::WaveFormat;

pub(crate) fn init_exclusive_session(
    id: Option<&str>,
    period_override: Option<i64>,
    fmt: &DeviceFormat,
    _wf: &WaveFormat,
) -> Result<RtSession, OutputError> {
    let mut ep = WasapiExclusiveEndpoint::open(id)?;
    let vol_caps = ep.volume_caps();
    let init = open_exclusive_with_retry(&mut ep, fmt, period_override)?;
    let (_device, client) = ep.into_device_and_client();
    let map_e = |e| map_wasapi_error(e, Some(fmt));
    let pf = (init.buffer_frames as usize).max(1);
    let event = client.set_get_eventhandle().map_err(map_e)?;
    let render = client.get_audiorenderclient().map_err(map_e)?;
    let clock = client.get_audioclock().ok();
    Ok(RtSession {
        _device,
        client,
        render,
        clock,
        event,
        pf,
        vol_caps,
    })
}

/// Windows WASAPI Exclusive event-driven `AudioOutput` backend.
#[derive(Default)]
pub struct WasapiExclusiveOutput {
    device_id: Option<String>,
    desired_period_hns: Option<i64>,
    running: Arc<AtomicBool>,
    shutdown: Arc<AtomicBool>,
    worker: Option<JoinHandle<Option<HashTap>>>,
    volume_caps: VolumeCaps,
    transport_kind: EndpointTransportKind,
}

impl WasapiExclusiveOutput {
    #[must_use]
    pub fn new(device_id: Option<String>) -> Self {
        let reason = VolumeLockReason::NoHardwareVolume;
        let def_caps = VolumeCaps::Locked { reason };
        let volume_caps = query_endpoint_volume_caps(device_id.as_deref()).unwrap_or(def_caps);
        let transport_kind =
            query_endpoint_transport_kind(device_id.as_deref()).unwrap_or_default();
        Self {
            device_id,
            desired_period_hns: None,
            running: Arc::new(AtomicBool::new(false)),
            shutdown: Arc::new(AtomicBool::new(false)),
            worker: None,
            volume_caps,
            transport_kind,
        }
    }
    #[must_use]
    pub fn default_device() -> Self {
        Self::new(None)
    }
    #[must_use]
    pub fn for_device(device_id: impl Into<String>) -> Self {
        Self::new(Some(device_id.into()))
    }
    #[must_use]
    pub fn with_period_hns(mut self, period_hns: i64) -> Self {
        self.desired_period_hns = Some(period_hns);
        self
    }
    #[must_use]
    pub const fn transport_kind(&self) -> EndpointTransportKind {
        self.transport_kind
    }
    #[must_use]
    pub fn is_known_dop_endpoint(&self) -> bool {
        self.device_id.as_deref().is_some_and(is_known_dop_device)
    }
    pub fn supports_raw_wave_format(&self, wf: &WaveFormat) -> Result<bool, OutputError> {
        probe_exclusive_format(self.device_id.as_deref(), None, wf, false)
    }
    fn set_running(&self, val: bool) -> Result<(), OutputError> {
        let ok = self.worker.is_some();
        ok.then(|| self.running.store(val, Ordering::Release))
            .ok_or(OutputError::InvalidState("not open"))
    }
}

impl AudioOutput for WasapiExclusiveOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::WasapiExclusive
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        ensure_mta()?;
        let Ok(wf) = device_format_to_wave_format(f) else {
            return Ok(false);
        };
        probe_exclusive_format(self.device_id.as_deref(), Some(f), &wf, true)
    }
    fn open(
        &mut self,
        f: &DeviceFormat,
        consumer: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        let chk = ensure_mta().and_then(|()| {
            if self.worker.is_some() {
                return Err(OutputError::InvalidState("already open"));
            }
            device_format_to_wave_format(f)
        });
        let wave_fmt = match chk {
            Ok(wf) => wf,
            Err(error) => return Err(OpenFailure { error, consumer }),
        };
        shared.reset_for_open();
        self.running.store(false, Ordering::Release);
        self.shutdown.store(false, Ordering::Release);
        let (handle, vol_caps) = spawn_wasapi_rt_thread(RtOpenRequest {
            device_id: self.device_id.clone(),
            desired_period_hns: self.desired_period_hns,
            format: *f,
            wave_fmt,
            consumer,
            shared,
            opts,
            running: Arc::clone(&self.running),
            shutdown: Arc::clone(&self.shutdown),
        })?;
        (self.volume_caps, self.worker) = (vol_caps, Some(handle));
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
        let Some(h) = self.worker.take() else {
            return Err(OutputError::InvalidState("not open"));
        };
        let panic_e = |_| OutputError::BackendError("WASAPI RT panic".into());
        let tap = h.join().map_err(panic_e)?.map(|t| t.report());
        Ok(SessionReport { tap })
    }
    fn volume_caps(&self) -> VolumeCaps {
        self.volume_caps
    }
    fn set_hardware_volume(&mut self, db: f32) -> Result<(), OutputError> {
        let id = self.device_id.as_deref();
        set_endpoint_hardware_volume(id, &mut self.volume_caps, db).map(|_| ())
    }
    fn lossy_transport(&self) -> bool {
        self.transport_kind.is_lossy_transport()
    }
}

impl Drop for WasapiExclusiveOutput {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.close();
        }
    }
}
