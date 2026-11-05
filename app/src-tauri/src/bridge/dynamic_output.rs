// SPDX-License-Identifier: GPL-3.0-or-later

//! Dynamic `AudioOutput` wrapper (`AppAudioOutput`) delegating to WASAPI Exclusive,
//! WASAPI Shared (`WasapiSharedOutput`), ASIO, or Null so a single `Player` lives across switches.

use crate::bridge::output_device_enumeration::is_asio_target_wrapper;
use bitmusic_engine_core::*;
#[cfg(test)]
use bitmusic_output_asio::AsioDriverFactory;
use bitmusic_output_asio::AsioOutput;
use bitmusic_output_wasapi::{
    WasapiExclusiveOutput as WEx, WasapiSharedOutput as WSh, ensure_mta,
    query_endpoint_volume_caps as q_vcaps, set_endpoint_hardware_volume as set_hw_vol,
};
#[cfg(test)]
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

#[cfg(test)]
#[derive(Clone, Default)]
pub struct TestTargetCfg {
    pub mock_mode: bool,
    pub mock_open_error: Option<OutputError>,
    pub open_attempts: Arc<AtomicUsize>,
    pub asio_factory: Option<AsioDriverFactory>,
}

#[derive(Clone)]
pub struct OutputTargetConfig {
    pub backend: BackendKind,
    pub device_id: Option<String>,
    #[cfg(test)]
    pub test: TestTargetCfg,
}

impl OutputTargetConfig {
    #[must_use]
    pub fn new(backend: BackendKind, device_id: Option<String>) -> Self {
        #[cfg(test)]
        let test = TestTargetCfg::default();
        Self {
            backend,
            device_id,
            #[cfg(test)]
            test,
        }
    }
}

fn make_output(cfg: &OutputTargetConfig) -> Box<dyn AudioOutput> {
    let id = cfg.device_id.clone();
    #[cfg(test)]
    if cfg.backend == BackendKind::Asio
        && let Some(ref f) = cfg.test.asio_factory
    {
        return Box::new(id.map_or_else(
            || AsioOutput::with_driver_factory(f.clone()),
            |n| AsioOutput::with_named_driver_factory(n, f.clone()),
        ));
    }
    #[cfg(test)]
    if cfg.test.mock_mode {
        if cfg.backend == BackendKind::WasapiShared {
            return Box::new(WSh::new_mock(id));
        }
        return Box::new(NullOutput::default());
    }
    match cfg.backend {
        BackendKind::WasapiExclusive => Box::new(WEx::new(id)),
        BackendKind::WasapiShared => Box::new(WSh::new(id)),
        BackendKind::Asio => Box::new(AsioOutput::new(id)),
        BackendKind::Null | BackendKind::File => Box::new(NullOutput::default()),
    }
}

pub struct AppAudioOutput {
    target: Arc<Mutex<OutputTargetConfig>>,
    active_key: (BackendKind, Option<String>),
    active: Box<dyn AudioOutput>,
    is_open: bool,
}

impl AppAudioOutput {
    #[must_use]
    pub fn new(target: Arc<Mutex<OutputTargetConfig>>) -> Self {
        let g = target.lock();
        let cfg = g.map_or_else(|e| e.into_inner().clone(), |g| g.clone());
        let active_key = (cfg.backend, cfg.device_id.clone());
        let active = make_output(&cfg);
        Self {
            target,
            active_key,
            active,
            is_open: false,
        }
    }
    fn current_target(&self) -> OutputTargetConfig {
        let g = self.target.lock();
        g.map_or_else(|e| e.into_inner().clone(), |g| g.clone())
    }
    fn sync_active_if_closed(&mut self) {
        if self.is_open {
            return;
        }
        let cfg = self.current_target();
        let key = (cfg.backend, cfg.device_id.clone());
        #[cfg(test)]
        let rebuild = self.active_key != key || cfg.test.asio_factory.is_some();
        #[cfg(not(test))]
        let rebuild = self.active_key != key;
        if rebuild {
            self.active = make_output(&cfg);
            self.active_key = key;
        }
    }
}

impl AudioOutput for AppAudioOutput {
    fn backend(&self) -> BackendKind {
        self.current_target().backend
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        self.sync_active_if_closed();
        self.active.supports(f)
    }
    fn open(
        &mut self,
        f: &DeviceFormat,
        consumer: rtrb::Consumer<u8>,
        s: Arc<OutputShared>,
        o: OpenOptions,
    ) -> Result<(), OpenFailure> {
        self.sync_active_if_closed();
        #[cfg(test)]
        {
            let t = self.current_target().test;
            t.open_attempts.fetch_add(1, Ordering::Relaxed);
            if let Some(error) = t.mock_open_error {
                return Err(OpenFailure { error, consumer });
            }
        }
        let res = self.active.open(f, consumer, s, o);
        self.is_open |= res.is_ok();
        res
    }
    fn start(&mut self) -> Result<(), OutputError> {
        self.active.start()
    }
    fn stop(&mut self) -> Result<(), OutputError> {
        self.active.stop()
    }
    fn close(&mut self) -> Result<SessionReport, OutputError> {
        self.is_open = false;
        self.active.close()
    }
    fn volume_caps(&self) -> VolumeCaps {
        let cfg = self.current_target();
        let locked = |reason| VolumeCaps::Locked { reason };
        let asio_lk = VolumeLockReason::AsioNoVolume;
        let non_hw = VolumeLockReason::NonHardwareBackend;
        #[cfg(test)]
        if cfg.test.mock_mode {
            let r = if cfg.backend == BackendKind::Asio {
                asio_lk
            } else {
                non_hw
            };
            return locked(r);
        }
        match cfg.backend {
            BackendKind::WasapiExclusive => {
                let _ = ensure_mta();
                let no_hw = VolumeLockReason::NoHardwareVolume;
                q_vcaps(cfg.device_id.as_deref()).unwrap_or_else(|_| locked(no_hw))
            }
            BackendKind::Asio => locked(asio_lk),
            _ => locked(non_hw),
        }
    }
    fn set_hardware_volume(&mut self, db: f32) -> Result<(), OutputError> {
        self.sync_active_if_closed();
        let mut caps = self.volume_caps();
        if self.active_key.0 == BackendKind::WasapiExclusive && !self.is_open {
            let _ = ensure_mta();
            return set_hw_vol(self.active_key.1.as_deref(), &mut caps, db).map(|_| ());
        }
        self.active.set_hardware_volume(db)
    }
    fn lossy_transport(&self) -> bool {
        self.active.lossy_transport()
    }
    fn device_is_wrapper(&self) -> bool {
        let cfg = self.current_target();
        cfg.backend == BackendKind::Asio && is_asio_target_wrapper(cfg.device_id.as_deref())
    }
}
