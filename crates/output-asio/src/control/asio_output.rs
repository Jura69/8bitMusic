// SPDX-License-Identifier: GPL-3.0-or-later

//! `AsioOutput`: `AudioOutput` implementation for Windows ASIO via STA driver thread & custom vtable.

use crate::control::asio_probe::{AsioDriverDetails, probe_asio_driver_with_factory};
use crate::control::driver_thread::{
    AsioDriverFactory, AsioStaHandle, StaCmd, StaOpenRequest, spawn_asio_sta_thread,
};
use crate::control::rt_context_alloc::AsioInstanceGuard;
use crate::ffi::sample_type_mapping::device_format_matches_asio_sample_type;
use bitmusic_engine_core::{
    AudioOutput, BackendKind, DeviceFormat, Encoding, OpenFailure, OpenOptions, OutputError,
    OutputShared, SessionReport, VolumeCaps, VolumeLockReason,
};
use std::sync::Arc;
use std::sync::mpsc;

/// Windows ASIO output backend (`BackendKind::Asio`).
#[derive(Default)]
pub struct AsioOutput {
    driver_id: Option<String>,
    custom_factory: Option<AsioDriverFactory>,
    cached_details: Option<AsioDriverDetails>,
    sta_handle: Option<AsioStaHandle>,
}

impl AsioOutput {
    #[must_use]
    pub fn new(driver_id: Option<String>) -> Self {
        Self {
            driver_id,
            custom_factory: None,
            cached_details: None,
            sta_handle: None,
        }
    }

    #[must_use]
    pub fn default_driver() -> Self {
        Self::new(None)
    }

    #[must_use]
    pub fn for_driver(driver_id: impl Into<String>) -> Self {
        Self::new(Some(driver_id.into()))
    }

    #[must_use]
    pub fn with_driver_factory(factory: AsioDriverFactory) -> Self {
        Self {
            driver_id: None,
            custom_factory: Some(factory),
            cached_details: None,
            sta_handle: None,
        }
    }
}

impl AudioOutput for AsioOutput {
    fn backend(&self) -> BackendKind {
        BackendKind::Asio
    }

    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        if f.channels != 2 {
            return Ok(false);
        }
        if self.cached_details.is_none() {
            let details = probe_asio_driver_with_factory(
                self.driver_id.as_deref(),
                self.custom_factory.as_ref(),
            )?;
            self.cached_details = Some(details);
        }
        let details = self
            .cached_details
            .as_ref()
            .expect("cached_details populated");
        if details.output_channels < 2 {
            return Ok(false);
        }
        match f.encoding {
            Encoding::Pcm | Encoding::Dop => {
                let type_matches =
                    device_format_matches_asio_sample_type(f, details.output_sample_type)?;
                Ok(type_matches && details.supported_pcm_rates.contains(&f.rate))
            }
            Encoding::NativeDsd => {
                let Some(dsd_st) = details.dsd_output_sample_type else {
                    return Ok(false);
                };
                let type_matches = device_format_matches_asio_sample_type(f, dsd_st)?;
                Ok(details.dsd_supported
                    && type_matches
                    && details.supported_dsd_rates.contains(&f.rate))
            }
        }
    }

    fn open(
        &mut self,
        f: &DeviceFormat,
        consumer: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure> {
        if self.sta_handle.is_some() {
            return Err(OpenFailure {
                error: OutputError::InvalidState("ASIO session already open"),
                consumer,
            });
        }
        let guard = match AsioInstanceGuard::try_acquire() {
            Ok(g) => g,
            Err(e) => {
                return Err(OpenFailure {
                    error: e.into(),
                    consumer,
                });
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
        let handle = spawn_asio_sta_thread(req)?;
        self.sta_handle = Some(handle);
        Ok(())
    }

    fn start(&mut self) -> Result<(), OutputError> {
        let Some(ref h) = self.sta_handle else {
            return Err(OutputError::InvalidState("ASIO session not open"));
        };
        let (tx, rx) = mpsc::sync_channel(1);
        h.cmd_tx
            .send(StaCmd::Start(tx))
            .map_err(|_| OutputError::BackendError("ASIO STA thread exited".into()))?;
        h.signal_wake();
        rx.recv()
            .map_err(|_| OutputError::BackendError("ASIO STA start reply dropped".into()))?
    }

    fn stop(&mut self) -> Result<(), OutputError> {
        let Some(ref h) = self.sta_handle else {
            return Err(OutputError::InvalidState("ASIO session not open"));
        };
        let (tx, rx) = mpsc::sync_channel(1);
        h.cmd_tx
            .send(StaCmd::Stop(tx))
            .map_err(|_| OutputError::BackendError("ASIO STA thread exited".into()))?;
        h.signal_wake();
        rx.recv()
            .map_err(|_| OutputError::BackendError("ASIO STA stop reply dropped".into()))?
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
