// SPDX-License-Identifier: GPL-3.0-or-later

//! Dynamic `AudioOutput` wrapper (`AppAudioOutput`) delegating to WASAPI Exclusive, ASIO, or Null
//! so a single `Player` (and single `Arc<OutputShared>`) lives across backend/device switches.

use crate::bridge::output_device_enumeration::is_asio_target_wrapper;
use bitmusic_engine_core::{
    AudioOutput, BackendKind, DeviceFormat, NullOutput, OpenFailure, OpenOptions, OutputError,
    OutputShared, SessionReport, VolumeCaps, VolumeLockReason,
};
use bitmusic_output_asio::AsioOutput;
use bitmusic_output_wasapi::{
    WasapiExclusiveOutput, ensure_mta, query_endpoint_volume_caps, set_endpoint_hardware_volume,
};
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputTargetConfig {
    pub backend: BackendKind,
    pub device_id: Option<String>,
}

impl Default for OutputTargetConfig {
    fn default() -> Self {
        let backend = BackendKind::WasapiExclusive;
        Self {
            backend,
            device_id: None,
        }
    }
}

enum ActiveBackend {
    Wasapi(Option<String>, WasapiExclusiveOutput),
    Asio(Option<String>, Box<AsioOutput>),
    Null(NullOutput),
}

impl ActiveBackend {
    fn new_for(cfg: &OutputTargetConfig) -> Self {
        match cfg.backend {
            BackendKind::WasapiExclusive => {
                let id = cfg.device_id.clone();
                Self::Wasapi(id.clone(), WasapiExclusiveOutput::new(id))
            }
            BackendKind::Asio => {
                let id = cfg.device_id.clone();
                Self::Asio(id.clone(), Box::new(AsioOutput::new(id)))
            }
            BackendKind::Null | BackendKind::File => Self::Null(NullOutput::default()),
        }
    }

    fn matches(&self, cfg: &OutputTargetConfig) -> bool {
        match (self, cfg.backend) {
            (Self::Wasapi(id, _), BackendKind::WasapiExclusive)
            | (Self::Asio(id, _), BackendKind::Asio) => id == &cfg.device_id,
            (Self::Null(_), BackendKind::Null | BackendKind::File) => true,
            _ => false,
        }
    }
}

pub struct AppAudioOutput {
    target: Arc<Mutex<OutputTargetConfig>>,
    active: ActiveBackend,
    is_open: bool,
}

impl AppAudioOutput {
    #[must_use]
    pub fn new(target: Arc<Mutex<OutputTargetConfig>>) -> Self {
        let cfg = target
            .lock()
            .map_or_else(|e| e.into_inner().clone(), |g| g.clone());
        Self {
            active: ActiveBackend::new_for(&cfg),
            target,
            is_open: false,
        }
    }

    fn current_target(&self) -> OutputTargetConfig {
        self.target
            .lock()
            .map_or_else(|e| e.into_inner().clone(), |g| g.clone())
    }

    fn sync_active_if_closed(&mut self) {
        if !self.is_open {
            let cfg = self.current_target();
            if !self.active.matches(&cfg) {
                self.active = ActiveBackend::new_for(&cfg);
            }
        }
    }
}

impl AudioOutput for AppAudioOutput {
    fn backend(&self) -> BackendKind {
        self.current_target().backend
    }

    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        self.sync_active_if_closed();
        match &mut self.active {
            ActiveBackend::Wasapi(_, inner) => inner.supports(f),
            ActiveBackend::Asio(_, inner) => inner.supports(f),
            ActiveBackend::Null(inner) => inner.supports(f),
        }
    }

    fn open(
        &mut self,
        f: &DeviceFormat,
        src: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        self.sync_active_if_closed();
        let res = match &mut self.active {
            ActiveBackend::Wasapi(_, inner) => inner.open(f, src, shared, opts),
            ActiveBackend::Asio(_, inner) => inner.open(f, src, shared, opts),
            ActiveBackend::Null(inner) => inner.open(f, src, shared, opts),
        };
        if res.is_ok() {
            self.is_open = true;
        }
        res
    }

    fn start(&mut self) -> Result<(), OutputError> {
        match &mut self.active {
            ActiveBackend::Wasapi(_, inner) => inner.start(),
            ActiveBackend::Asio(_, inner) => inner.start(),
            ActiveBackend::Null(inner) => inner.start(),
        }
    }

    fn stop(&mut self) -> Result<(), OutputError> {
        match &mut self.active {
            ActiveBackend::Wasapi(_, inner) => inner.stop(),
            ActiveBackend::Asio(_, inner) => inner.stop(),
            ActiveBackend::Null(inner) => inner.stop(),
        }
    }

    fn close(&mut self) -> Result<SessionReport, OutputError> {
        let res = match &mut self.active {
            ActiveBackend::Wasapi(_, inner) => inner.close(),
            ActiveBackend::Asio(_, inner) => inner.close(),
            ActiveBackend::Null(inner) => inner.close(),
        };
        self.is_open = false;
        res
    }

    fn volume_caps(&self) -> VolumeCaps {
        let cfg = self.current_target();
        let locked = |reason| VolumeCaps::Locked { reason };
        match cfg.backend {
            BackendKind::WasapiExclusive => {
                let _ = ensure_mta();
                let def = locked(VolumeLockReason::NoHardwareVolume);
                query_endpoint_volume_caps(cfg.device_id.as_deref()).unwrap_or(def)
            }
            BackendKind::Asio => locked(VolumeLockReason::AsioNoVolume),
            BackendKind::Null | BackendKind::File => locked(VolumeLockReason::NonHardwareBackend),
        }
    }

    fn set_hardware_volume(&mut self, db: f32) -> Result<(), OutputError> {
        self.sync_active_if_closed();
        let mut caps = self.volume_caps();
        match &mut self.active {
            ActiveBackend::Wasapi(device_id, _) if !self.is_open => {
                let _ = ensure_mta();
                set_endpoint_hardware_volume(device_id.as_deref(), &mut caps, db).map(|_| ())
            }
            ActiveBackend::Wasapi(_, inner) => inner.set_hardware_volume(db),
            ActiveBackend::Asio(_, inner) => inner.set_hardware_volume(db),
            ActiveBackend::Null(inner) => inner.set_hardware_volume(db),
        }
    }

    fn lossy_transport(&self) -> bool {
        matches!(&self.active, ActiveBackend::Wasapi(_, inner) if inner.lossy_transport())
    }

    fn device_is_wrapper(&self) -> bool {
        let cfg = self.current_target();
        if self.active.matches(&cfg) {
            return matches!(&self.active, ActiveBackend::Asio(_, inner) if inner.device_is_wrapper());
        }
        cfg.backend == BackendKind::Asio && is_asio_target_wrapper(cfg.device_id.as_deref())
    }
}
