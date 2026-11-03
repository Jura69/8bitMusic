// SPDX-License-Identifier: GPL-3.0-or-later

use crate::device_enumeration::{ensure_mta, map_wasapi_error, query_endpoint_volume};
use crate::exclusive_format::{device_format_to_wave_format, open_client, probe_exclusive_format};
use crate::render_thread::{RtOpenRequest, spawn_wasapi_rt_thread};
use bitmusic_engine_core::{
    AudioOutput, BackendKind, DeviceFormat, HashTap, OpenFailure, OpenOptions, OutputError,
    OutputShared, SessionReport, VolumeCaps, is_known_dop_device,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use wasapi::{
    AudioClient, AudioRenderClient, Device, Direction, Handle, StreamMode, WasapiError, WaveFormat,
    calculate_period_100ns,
};
use windows::Win32::Media::Audio::AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED;

pub(crate) struct RtSession {
    pub _device: Device,
    pub client: AudioClient,
    pub render: AudioRenderClient,
    pub event: Handle,
    pub pf: usize,
    pub vol_caps: VolumeCaps,
}

pub(crate) fn init_exclusive_session(
    id: Option<&str>,
    period_override: Option<i64>,
    fmt: &DeviceFormat,
    wf: &WaveFormat,
) -> Result<RtSession, OutputError> {
    let (_device, mut client) = open_client(id, Some(fmt))?;
    let vol_caps = query_endpoint_volume(&_device)
        .map(|v| v.caps)
        .unwrap_or_default();
    let map_e = |e| map_wasapi_error(e, Some(fmt));
    let wf = client
        .is_supported_exclusive_with_quirks(wf)
        .map_err(map_e)?;
    let (def_p, min_p) = client.get_device_period().map_err(map_e)?;
    let period_hns = period_override.unwrap_or(def_p).max(min_p);
    let mode = StreamMode::EventsExclusive { period_hns };
    if let Err(e) = client.initialize_client(&wf, &Direction::Render, &mode) {
        if matches!(&e, WasapiError::Windows(w) if w.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED) {
            let af = client.get_buffer_size().map_err(map_e)?;
            let ahns = calculate_period_100ns(i64::from(af), i64::from(fmt.rate));
            client = _device.get_iaudioclient().map_err(map_e)?;
            let amode = StreamMode::EventsExclusive { period_hns: ahns };
            client
                .initialize_client(&wf, &Direction::Render, &amode)
                .map_err(map_e)?;
        } else {
            return Err(map_e(e));
        }
    }
    let pf = (client.get_buffer_size().map_err(map_e)? as usize).max(1);
    let event = client.set_get_eventhandle().map_err(map_e)?;
    let render = client.get_audiorenderclient().map_err(map_e)?;
    Ok(RtSession {
        _device,
        client,
        render,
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
}

impl WasapiExclusiveOutput {
    #[must_use]
    pub fn new(device_id: Option<String>) -> Self {
        let mut out = Self::default();
        out.device_id = device_id;
        out
    }
    #[must_use]
    pub fn default_device() -> Self {
        Self::default()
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
    pub fn is_known_dop_endpoint(&self) -> bool {
        self.device_id.as_deref().is_some_and(is_known_dop_device)
    }
    pub fn supports_raw_wave_format(&self, wf: &WaveFormat) -> Result<bool, OutputError> {
        probe_exclusive_format(self.device_id.as_deref(), None, wf, false)
    }
    fn set_running(&self, val: bool) -> Result<(), OutputError> {
        self.worker
            .is_some()
            .then(|| self.running.store(val, Ordering::Release))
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
            self.worker
                .is_none()
                .then_some(())
                .ok_or(OutputError::InvalidState("already open"))?;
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
        let err = |_| OutputError::BackendError("WASAPI RT panic".into());
        Ok(SessionReport {
            tap: h.join().map_err(err)?.map(|t| t.report()),
        })
    }

    fn volume_caps(&self) -> VolumeCaps {
        self.volume_caps
    }
}

impl Drop for WasapiExclusiveOutput {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.close();
        }
    }
}
