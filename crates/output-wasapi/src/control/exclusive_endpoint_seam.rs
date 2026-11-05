// SPDX-License-Identifier: GPL-3.0-or-later

//! Trait seam (`ExclusiveEndpoint`) abstracting WASAPI exclusive format probing, period/buffer
//! negotiation, client re-creation on retry, transport classification, and hardware volume.

use crate::control::device_enumeration::{ensure_mta, map_wasapi_error, open_render_device};
use crate::control::endpoint_hardware_volume::{
    query_endpoint_volume, set_endpoint_hardware_volume,
};
use crate::control::endpoint_transport_kind::{EndpointTransportKind, query_device_transport_kind};
use bitmusic_engine_core::{OutputError, VolumeCaps};
use std::time::Duration;
use wasapi::{AudioClient, Device, Direction, ShareMode, StreamMode, WasapiError, WaveFormat};

/// Seam abstracting an exclusive-mode WASAPI endpoint for format probing, initialization retry,
/// transport classification, and hardware volume inspection without requiring physical hardware.
pub trait ExclusiveEndpoint {
    /// Probes `IAudioClient::IsFormatSupported` in Exclusive mode for `wf`, preserving the exact
    /// `WasapiError` / `HRESULT` on rejection or failure.
    fn is_format_supported(&self, wf: &WaveFormat) -> Result<(), WasapiError>;

    /// Returns `(default_period_hns, minimum_period_hns)` from `IAudioClient::GetDevicePeriod`.
    fn get_device_period(&self) -> Result<(i64, i64), WasapiError>;

    /// Returns the buffer frame count from `IAudioClient::GetBufferSize` (used for HD Audio
    /// 128-byte DMA alignment recovery after `AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED`).
    fn get_buffer_size(&self) -> Result<u32, WasapiError>;

    /// Calls `IAudioClient::Initialize` in event-driven Exclusive mode with `period_hns`
    /// (`hnsBufferDuration == hnsPeriodicity == period_hns`), never setting `AUTOCONVERTPCM`.
    fn initialize_exclusive(&mut self, wf: &WaveFormat, period_hns: i64)
    -> Result<(), WasapiError>;

    /// Releases the failed `IAudioClient` instance and activates a fresh `IAudioClient` from
    /// the underlying `IMMDevice` before a retry attempt.
    fn recreate_client(&mut self) -> Result<(), WasapiError>;

    /// Waits `duration` between `AUDCLNT_E_DEVICE_IN_USE` retry attempts.
    fn sleep_backoff(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }

    /// Returns the physical/logical transport kind (`WiredOrUsb` vs `BluetoothLossy`).
    fn transport_kind(&self) -> EndpointTransportKind {
        EndpointTransportKind::WiredOrUsb
    }

    /// Returns the endpoint's hardware volume capabilities (`VolumeCaps`).
    fn volume_caps(&self) -> VolumeCaps {
        VolumeCaps::default()
    }

    /// Sets hardware master volume in dB if and only if `VolumeCaps::Hardware`.
    fn set_hardware_volume(&mut self, db: f32) -> Result<f32, OutputError> {
        let _ = db;
        Err(OutputError::VolumeLocked)
    }
}

/// Real Windows WASAPI implementation of `ExclusiveEndpoint` backed by `wasapi::Device` and `AudioClient`.
pub struct WasapiExclusiveEndpoint {
    device_id: Option<String>,
    device: Device,
    client: AudioClient,
    transport_kind: EndpointTransportKind,
    volume_caps: VolumeCaps,
}

impl WasapiExclusiveEndpoint {
    /// Opens `device_id` (or the default console render endpoint if `None`) on an MTA thread
    /// and activates its initial `IAudioClient`. Never modifies hardware volume on open.
    pub fn open(device_id: Option<&str>) -> Result<Self, OutputError> {
        ensure_mta()?;
        let (device, info) = open_render_device(device_id)?;
        let client = device
            .get_iaudioclient()
            .map_err(|e| map_wasapi_error(e, None))?;
        let transport_kind = query_device_transport_kind(&device);
        let volume_caps = query_endpoint_volume(&device)
            .map(|v| v.caps)
            .unwrap_or_default();
        Ok(Self {
            device_id: Some(info.id),
            device,
            client,
            transport_kind,
            volume_caps,
        })
    }

    /// Consumes the endpoint wrapper and returns `(Device, AudioClient)`.
    #[must_use]
    pub fn into_device_and_client(self) -> (Device, AudioClient) {
        (self.device, self.client)
    }

    /// Consumes the endpoint wrapper and returns the initialized `AudioClient`.
    #[must_use]
    pub fn into_audio_client(self) -> AudioClient {
        self.client
    }

    /// Borrows the underlying `AudioClient`.
    #[must_use]
    pub const fn audio_client(&self) -> &AudioClient {
        &self.client
    }
}

impl ExclusiveEndpoint for WasapiExclusiveEndpoint {
    fn is_format_supported(&self, wf: &WaveFormat) -> Result<(), WasapiError> {
        self.client
            .is_supported(wf, &ShareMode::Exclusive)
            .map(|_| ())
    }

    fn get_device_period(&self) -> Result<(i64, i64), WasapiError> {
        self.client.get_device_period()
    }

    fn get_buffer_size(&self) -> Result<u32, WasapiError> {
        self.client.get_buffer_size()
    }

    fn initialize_exclusive(
        &mut self,
        wf: &WaveFormat,
        period_hns: i64,
    ) -> Result<(), WasapiError> {
        let mode = StreamMode::EventsExclusive { period_hns };
        self.client.initialize_client(wf, &Direction::Render, &mode)
    }

    fn recreate_client(&mut self) -> Result<(), WasapiError> {
        self.client = self.device.get_iaudioclient()?;
        Ok(())
    }

    fn transport_kind(&self) -> EndpointTransportKind {
        self.transport_kind
    }

    fn volume_caps(&self) -> VolumeCaps {
        self.volume_caps
    }

    fn set_hardware_volume(&mut self, db: f32) -> Result<f32, OutputError> {
        set_endpoint_hardware_volume(self.device_id.as_deref(), &mut self.volume_caps, db)
    }
}
