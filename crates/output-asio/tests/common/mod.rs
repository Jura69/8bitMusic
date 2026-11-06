// SPDX-License-Identifier: GPL-3.0-or-later

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx,
};
use windows::core::w;

const UNITY_SCALAR_FLOOR: f32 = 0.9999;

fn read_xi1_endpoint() -> windows::core::Result<(f32, Vec<f32>, bool)> {
    // SAFETY: initializing COM for this test thread; a repeated call returns S_FALSE which is harmless.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    // SAFETY: COM is initialized on this thread and MMDeviceEnumerator is a registered in-proc class.
    let en: IMMDeviceEnumerator =
        unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let id = w!("{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}");
    // SAFETY: `id` is a static NUL-terminated wide string that outlives the call.
    let dev = unsafe { en.GetDevice(id)? };
    // SAFETY: `dev` is a valid IMMDevice returned by the enumerator above.
    let ep: IAudioEndpointVolume = unsafe { dev.Activate(CLSCTX_ALL, None)? };
    // SAFETY: `ep` is a valid IAudioEndpointVolume activated on this MTA thread.
    let master = unsafe { ep.GetMasterVolumeLevelScalar()? };
    // SAFETY: same valid endpoint pointer.
    let count = unsafe { ep.GetChannelCount()? };
    let mut channels = Vec::with_capacity(count as usize);
    for i in 0..count {
        // SAFETY: `i` is below the channel count reported by the same endpoint.
        channels.push(unsafe { ep.GetChannelVolumeLevelScalar(i)? });
    }
    // SAFETY: same valid endpoint pointer.
    let muted = unsafe { ep.GetMute()? }.as_bool();
    Ok((master, channels, muted))
}

pub fn assert_xi1_endpoint_unity_for_hw() {
    let (master, channels, muted) = read_xi1_endpoint()
        .unwrap_or_else(|e| panic!("hw preflight: cannot read XI1 Windows volume: {e}"));
    let unity =
        !muted && master >= UNITY_SCALAR_FLOOR && channels.iter().all(|c| *c >= UNITY_SCALAR_FLOOR);
    assert!(
        unity,
        "hw preflight: XI1 Windows volume must be 100% and unmuted (hearing calibration: DAC 15 at Windows 100%), got master={master} channels={channels:?} muted={muted}. Lower the DAC, set Windows volume to 100% by hand, then rerun."
    );
}
