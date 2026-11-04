// SPDX-License-Identifier: GPL-3.0-or-later

//! State the render loop owns for one exclusive session: the open request it was spawned
//! with, the initialized WASAPI clients, and the device-invalidated classifier it checks
//! after every failed write.

use bitmusic_engine_core::{DeviceFormat, OpenOptions, OutputShared, VolumeCaps};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use wasapi::{AudioClient, AudioRenderClient, Device, Handle, WasapiError, WaveFormat};
use windows::Win32::Media::Audio::AUDCLNT_E_DEVICE_INVALIDATED;

pub(crate) struct RtOpenRequest {
    pub device_id: Option<String>,
    pub desired_period_hns: Option<i64>,
    pub format: DeviceFormat,
    pub wave_fmt: WaveFormat,
    pub consumer: rtrb::Consumer<u8>,
    pub shared: Arc<OutputShared>,
    pub opts: OpenOptions,
    pub running: Arc<AtomicBool>,
    pub shutdown: Arc<AtomicBool>,
}

pub(crate) struct RtSession {
    pub _device: Device,
    pub client: AudioClient,
    pub render: AudioRenderClient,
    pub event: Handle,
    pub pf: usize,
    pub vol_caps: VolumeCaps,
}

/// Returns `true` if `err` is `AUDCLNT_E_DEVICE_INVALIDATED`.
#[must_use]
pub fn is_device_invalidated_error(err: &WasapiError) -> bool {
    matches!(err, WasapiError::Windows(werr) if werr.code() == AUDCLNT_E_DEVICE_INVALIDATED)
}
