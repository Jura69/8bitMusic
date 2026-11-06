// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::device_enumeration::open_render_device;
use crate::control::endpoint_hardware_volume::activate_endpoint_volume;
use bitmusic_engine_core::OutputError;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::core::GUID;

pub const BITMUSIC_VOLUME_EVENT_CONTEXT: GUID =
    GUID::from_u128(0x8b17_6d5a_3c2e_4f10_9a7b_5e4d_c0ff_ee01);
const UNITY_SCALAR_FLOOR: f32 = 0.9999;

#[derive(Debug, Clone, PartialEq)]
pub struct EndpointVolumeState {
    pub master_scalar: f32,
    pub channel_scalars: Vec<f32>,
    pub muted: bool,
}

impl EndpointVolumeState {
    #[must_use]
    pub fn is_unity(&self) -> bool {
        !self.muted
            && self.master_scalar >= UNITY_SCALAR_FLOOR
            && self
                .channel_scalars
                .iter()
                .all(|c| *c >= UNITY_SCALAR_FLOOR)
    }

    #[must_use]
    pub fn master_percent(&self) -> u8 {
        (self.master_scalar.clamp(0.0, 1.0) * 100.0).round() as u8
    }
}

fn backend_err(op: &str, e: &windows::core::Error) -> OutputError {
    OutputError::BackendError(format!("{op}: {e}"))
}

fn read_state(ep: &IAudioEndpointVolume) -> Result<EndpointVolumeState, OutputError> {
    // SAFETY: `ep` is a valid `IAudioEndpointVolume` pointer activated on the current MTA thread.
    let master_scalar = unsafe { ep.GetMasterVolumeLevelScalar() }
        .map_err(|e| backend_err("GetMasterVolumeLevelScalar", &e))?;
    // SAFETY: same valid `IAudioEndpointVolume` pointer as above.
    let count = unsafe { ep.GetChannelCount() }.map_err(|e| backend_err("GetChannelCount", &e))?;
    let mut channel_scalars = Vec::with_capacity(count as usize);
    for i in 0..count {
        // SAFETY: `i < count` as reported by the same endpoint, so the channel index is valid.
        let c = unsafe { ep.GetChannelVolumeLevelScalar(i) }
            .map_err(|e| backend_err("GetChannelVolumeLevelScalar", &e))?;
        channel_scalars.push(c);
    }
    // SAFETY: same valid `IAudioEndpointVolume` pointer as above.
    let muted = unsafe { ep.GetMute() }.map_err(|e| backend_err("GetMute", &e))?;
    Ok(EndpointVolumeState {
        master_scalar,
        channel_scalars,
        muted: muted.as_bool(),
    })
}

pub fn read_endpoint_volume_state(device_id: &str) -> Result<EndpointVolumeState, OutputError> {
    let (dev, _) = open_render_device(Some(device_id))?;
    read_state(&activate_endpoint_volume(&dev)?)
}

pub fn pin_endpoint_to_unity(device_id: &str) -> Result<EndpointVolumeState, OutputError> {
    let (dev, _) = open_render_device(Some(device_id))?;
    let ep = activate_endpoint_volume(&dev)?;
    let ctx: *const GUID = &BITMUSIC_VOLUME_EVENT_CONTEXT;
    let before = read_state(&ep)?;
    for (i, c) in before.channel_scalars.iter().enumerate() {
        if *c < UNITY_SCALAR_FLOOR {
            // SAFETY: `i` comes from the endpoint's own channel count; `ctx` points to a static GUID.
            unsafe { ep.SetChannelVolumeLevelScalar(i as u32, 1.0, ctx) }
                .map_err(|e| backend_err("SetChannelVolumeLevelScalar", &e))?;
        }
    }
    if before.master_scalar < UNITY_SCALAR_FLOOR {
        // SAFETY: valid endpoint pointer; `ctx` points to a static GUID that outlives the call.
        unsafe { ep.SetMasterVolumeLevelScalar(1.0, ctx) }
            .map_err(|e| backend_err("SetMasterVolumeLevelScalar", &e))?;
    }
    if before.muted {
        // SAFETY: valid endpoint pointer; `ctx` points to a static GUID that outlives the call.
        unsafe { ep.SetMute(false, ctx) }.map_err(|e| backend_err("SetMute", &e))?;
    }
    read_state(&ep)
}
