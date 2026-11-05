// SPDX-License-Identifier: GPL-3.0-or-later

//! State the render loop owns for one exclusive session: the open request it was spawned
//! with, the initialized WASAPI clients (including `AudioClock` acquired once at init),
//! and the device-invalidated classifier it checks after every failed write.

use bitmusic_engine_core::{DeviceFormat, OpenOptions, OutputShared, VolumeCaps};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use wasapi::{AudioClient, AudioClock, AudioRenderClient, Device, Handle, WasapiError, WaveFormat};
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
    pub clock: Option<AudioClock>,
    pub event: Handle,
    pub pf: usize,
    pub vol_caps: VolumeCaps,
}

impl RtSession {
    /// Reads the current hardware stream position from the pre-acquired `IAudioClock`
    /// without calling `GetService` on the RT thread.
    #[inline]
    #[must_use]
    pub fn clock_position(&self) -> Option<u64> {
        self.clock
            .as_ref()
            .and_then(|c| c.get_position().ok())
            .map(|(pos, _qpc)| pos)
    }
}

/// Returns `true` if `err` is `AUDCLNT_E_DEVICE_INVALIDATED`.
#[must_use]
pub fn is_device_invalidated_error(err: &WasapiError) -> bool {
    matches!(err, WasapiError::Windows(werr) if werr.code() == AUDCLNT_E_DEVICE_INVALIDATED)
}
