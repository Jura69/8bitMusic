// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::device_enumeration::{ensure_mta, open_render_device};
use bitmusic_engine_core::{OutputError, VolumeCaps, clamp_hardware_volume, decide_volume_caps};
use wasapi::Device;
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::System::Com::CLSCTX_ALL;

/// Hardware volume telemetry queried from `IAudioEndpointVolume`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndpointVolumeInfo {
    pub support_mask: u32,
    pub min_db: f32,
    pub max_db: f32,
    pub step_db: f32,
    pub caps: VolumeCaps,
}

fn activate_endpoint_volume(device: &Device) -> Result<IAudioEndpointVolume, OutputError> {
    let imm = device.as_immdevice();
    // SAFETY: `imm` is an active `IMMDevice` on the current MTA thread; `Activate` returns a valid COM pointer.
    unsafe { imm.Activate(CLSCTX_ALL, None) }
        .map_err(|e| OutputError::BackendError(format!("Activate IAudioEndpointVolume: {e}")))
}

/// Queries `IAudioEndpointVolume` hardware support and dB range on `device`.
/// Never calls `SetMasterVolumeLevel` when reading or when locked.
pub fn query_endpoint_volume(device: &Device) -> Result<EndpointVolumeInfo, OutputError> {
    let ep_vol = activate_endpoint_volume(device)?;
    // SAFETY: `ep_vol` is a valid `IAudioEndpointVolume` pointer on the current MTA thread.
    let support_mask = unsafe { ep_vol.QueryHardwareSupport() }
        .map_err(|e| OutputError::BackendError(format!("QueryHardwareSupport: {e}")))?;
    let (mut min_db, mut max_db, mut step_db) = (0.0f32, 0.0f32, 0.0f32);
    // SAFETY: All three out-pointers are valid mutable `f32` references.
    unsafe { ep_vol.GetVolumeRange(&mut min_db, &mut max_db, &mut step_db) }
        .map_err(|e| OutputError::BackendError(format!("GetVolumeRange: {e}")))?;

    let caps = decide_volume_caps(support_mask, min_db, max_db, step_db);
    Ok(EndpointVolumeInfo {
        support_mask,
        min_db,
        max_db,
        step_db,
        caps,
    })
}

/// Opens `device_id` (or the default render endpoint if `None`) and queries its `VolumeCaps`.
pub fn query_endpoint_volume_caps(device_id: Option<&str>) -> Result<VolumeCaps, OutputError> {
    let (dev, _) = open_render_device(device_id)?;
    query_endpoint_volume(&dev).map(|info| info.caps)
}

/// Sets the hardware master volume level in dB on `device_id` if and only if its `VolumeCaps`
/// is `VolumeCaps::Hardware`. When `Locked`, returns `Err(OutputError::VolumeLocked)` without
/// calling `SetMasterVolumeLevel`.
pub fn set_endpoint_hardware_volume(
    device_id: Option<&str>,
    cached_caps: &mut VolumeCaps,
    db: f32,
) -> Result<f32, OutputError> {
    ensure_mta()?;
    let (dev, _) = open_render_device(device_id)?;
    let info = query_endpoint_volume(&dev)?;
    *cached_caps = info.caps;
    let clamped_db = clamp_hardware_volume(&info.caps, db)?;
    let ep_vol = activate_endpoint_volume(&dev)?;
    // SAFETY: `ep_vol` is a valid `IAudioEndpointVolume` pointer on the current MTA thread,
    // and `std::ptr::null()` is a valid optional event-context GUID pointer.
    unsafe { ep_vol.SetMasterVolumeLevel(clamped_db, std::ptr::null()) }
        .map_err(|e| OutputError::BackendError(format!("SetMasterVolumeLevel: {e}")))?;
    Ok(clamped_db)
}
