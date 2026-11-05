// SPDX-License-Identifier: GPL-3.0-or-later

//! `AsioOutput`: `AudioOutput` implementation for Windows ASIO via STA driver thread & custom vtable.

use crate::control::asio_probe::{AsioDriverDetails, probe_asio_driver_with_factory};
use crate::control::asio_wrapper_detection::{
    check_asio_supports_format, check_device_is_wrapper, validate_asio_open_format,
};
use crate::control::driver_thread::{
    AsioDriverFactory, AsioStaHandle, StaCmd, StaOpenRequest, spawn_asio_sta_thread,
};
use crate::control::rt_context_alloc::AsioInstanceGuard;
use bitmusic_engine_core::{
    AudioOutput, BackendKind, DeviceFormat, Encoding, OpenFailure, OpenOptions, OutputError,
    OutputShared, SessionReport, VolumeCaps, VolumeLockReason,
};
use std::sync::mpsc;
use std::sync::{Arc, OnceLock};

/// Windows ASIO output backend (`BackendKind::Asio`).
#[derive(Default)]
pub struct AsioOutput {
    driver_id: Option<String>,
    custom_factory: Option<AsioDriverFactory>,
    cached_details: Option<AsioDriverDetails>,
    cached_is_wrapper: OnceLock<bool>,
    sta_handle: Option<AsioStaHandle>,
}

impl AsioOutput {
    fn from_parts(driver_id: Option<String>, custom_factory: Option<AsioDriverFactory>) -> Self {
        Self {
            driver_id,
            custom_factory,
            cached_details: None,
            cached_is_wrapper: OnceLock::new(),
            sta_handle: None,
        }
    }

    #[must_use]
    pub fn new(driver_id: Option<String>) -> Self {
        Self::from_parts(driver_id, None)
    }

    #[must_use]
    pub fn default_driver() -> Self {
        Self::from_parts(None, None)
    }

    #[must_use]
    pub fn for_driver(driver_id: impl Into<String>) -> Self {
        Self::from_parts(Some(driver_id.into()), None)
    }

    #[must_use]
    pub fn with_driver_factory(factory: AsioDriverFactory) -> Self {
        Self::from_parts(None, Some(factory))
    }

    #[must_use]
    pub fn with_named_driver_factory(
        driver_id: impl Into<String>,
        factory: AsioDriverFactory,
    ) -> Self {
        Self::from_parts(Some(driver_id.into()), Some(factory))
    }

    fn send_sta_cmd(
        &self,
        mk: fn(mpsc::SyncSender<Result<(), OutputError>>) -> StaCmd,
    ) -> Result<(), OutputError> {
        let Some(ref h) = self.sta_handle else {
            return Err(OutputError::InvalidState("ASIO session not open"));
        };
        let (tx, rx) = mpsc::sync_channel(1);
        h.cmd_tx
            .send(mk(tx))
            .map_err(|_| OutputError::BackendError("ASIO STA thread exited".into()))?;
        h.signal_wake();
        rx.recv()
            .map_err(|_| OutputError::BackendError("ASIO STA reply dropped".into()))?
    }
}

impl AudioOutput for AsioOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::Asio
    }

    fn device_is_wrapper(&self) -> bool {
        *self.cached_is_wrapper.get_or_init(|| {
            check_device_is_wrapper(
                self.driver_id.as_deref(),
                self.cached_details.as_ref(),
                self.custom_factory.is_some(),
            )
        })
    }

    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        if f.channels != 2 {
            return Ok(false);
        }
        let is_dsd = matches!(f.encoding, Encoding::Dop | Encoding::NativeDsd);
        if is_dsd && self.device_is_wrapper() {
            return Err(OutputError::FormatNotSupported(*f));
        }
        if self.cached_details.is_none() {
            let (id, fac) = (self.driver_id.as_deref(), self.custom_factory.as_ref());
            let details = probe_asio_driver_with_factory(id, fac)?;
            let is_w = check_device_is_wrapper(id, Some(&details), fac.is_some());
            self.cached_details = Some(details);
            self.cached_is_wrapper = OnceLock::from(is_w);
        }
        if is_dsd && self.device_is_wrapper() {
            return Err(OutputError::FormatNotSupported(*f));
        }
        check_asio_supports_format(f, self.cached_details.as_ref().expect("cached"))
    }

    fn open(
        &mut self,
        f: &DeviceFormat,
        consumer: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        if let Err(error) = validate_asio_open_format(f, opts, self.device_is_wrapper()) {
            return Err(OpenFailure { error, consumer });
        }
        if self.sta_handle.is_some() {
            return Err(OpenFailure {
                error: OutputError::InvalidState("ASIO session already open"),
                consumer,
            });
        }
        let guard = match AsioInstanceGuard::try_acquire() {
            Ok(g) => g,
            Err(e) => {
                let error = e.into();
                return Err(OpenFailure { error, consumer });
            }
        };
        shared.reset_for_open();
        let req = StaOpenRequest {
            driver_id: self.driver_id.clone(),
            custom_factory: self.custom_factory.clone(),
            format: *f,
            consumer,
            shared,
            opts,
            guard,
        };
        self.sta_handle = Some(spawn_asio_sta_thread(req)?);
        Ok(())
    }

    fn start(&mut self) -> Result<(), OutputError> {
        self.send_sta_cmd(StaCmd::Start)
    }

    fn stop(&mut self) -> Result<(), OutputError> {
        self.send_sta_cmd(StaCmd::Stop)
    }

    fn close(&mut self) -> Result<SessionReport, OutputError> {
        let Some(h) = self.sta_handle.take() else {
            return Err(OutputError::InvalidState("ASIO session not open"));
        };
        let (tx, rx) = mpsc::sync_channel(1);
        let _ = h.cmd_tx.send(StaCmd::Close(tx));
        h.signal_wake();
        let tap_res = rx
            .recv()
            .map_err(|_| OutputError::BackendError("ASIO STA close reply dropped".into()))?;
        let _ = h.join_handle.join();
        Ok(SessionReport { tap: tap_res? })
    }

    fn volume_caps(&self) -> VolumeCaps {
        VolumeCaps::Locked {
            reason: VolumeLockReason::AsioNoVolume,
        }
    }

    fn set_hardware_volume(&mut self, _db: f32) -> Result<(), OutputError> {
        Err(OutputError::VolumeLocked)
    }
}

impl Drop for AsioOutput {
    fn drop(&mut self) {
        if self.sta_handle.is_some() {
            let _ = self.close();
        }
    }
}
