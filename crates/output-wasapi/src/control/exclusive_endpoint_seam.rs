// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::device_enumeration::{ensure_mta, map_wasapi_error, open_render_device};
use crate::control::endpoint_hardware_volume::{
    query_endpoint_volume, set_endpoint_hardware_volume,
};
use crate::control::endpoint_transport_kind::{EndpointTransportKind, query_device_transport_kind};
use bitmusic_engine_core::{OutputError, VolumeCaps};
use std::time::Duration;
use wasapi::{AudioClient, Device, Direction, ShareMode, StreamMode, WasapiError, WaveFormat};

pub trait ExclusiveEndpoint {
    fn is_format_supported(&self, wf: &WaveFormat) -> Result<(), WasapiError>;

    fn get_device_period(&self) -> Result<(i64, i64), WasapiError>;

    fn get_buffer_size(&self) -> Result<u32, WasapiError>;

    fn initialize_exclusive(&mut self, wf: &WaveFormat, period_hns: i64)
    -> Result<(), WasapiError>;

    fn recreate_client(&mut self) -> Result<(), WasapiError>;

    fn sleep_backoff(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }

    fn transport_kind(&self) -> EndpointTransportKind {
        EndpointTransportKind::WiredOrUsb
    }

    fn volume_caps(&self) -> VolumeCaps {
        VolumeCaps::default()
    }

    fn set_hardware_volume(&mut self, db: f32) -> Result<f32, OutputError> {
        let _ = db;
        Err(OutputError::VolumeLocked)
    }
}

pub struct WasapiExclusiveEndpoint {
    device_id: Option<String>,
    device: Device,
    client: AudioClient,
    transport_kind: EndpointTransportKind,
    volume_caps: VolumeCaps,
}

impl WasapiExclusiveEndpoint {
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

    #[must_use]
    pub fn into_device_and_client(self) -> (Device, AudioClient) {
        (self.device, self.client)
    }

    #[must_use]
    pub fn into_audio_client(self) -> AudioClient {
        self.client
    }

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
