// SPDX-License-Identifier: GPL-3.0-or-later

//! WASAPI Exclusive Mode output backend for 8bitMusic.
//!
//! Only WASAPI Exclusive event-driven mode (`StreamMode::EventsExclusive`) is permitted.

mod control;
mod rt;
mod shared;

// Facade: the old flat module paths stay public; code inside the crate uses zone paths.
pub use control::{
    device_enumeration, endpoint_hardware_volume, exclusive_format, exclusive_output,
};

/// Old `render_thread` path: the period pump shared with tests and the probe.
pub mod render_thread {
    pub use crate::rt::render_loop::prepare_next_period;
}

pub use bitmusic_engine_core::is_known_dop_device as is_known_dop_endpoint;
pub use device_enumeration::{
    EXCLUSIVE_MODE_NOT_ALLOWED, WRONG_COM_APARTMENT, WasapiDeviceInfo, ensure_mta,
    list_render_devices, open_render_device,
};
pub use endpoint_hardware_volume::{
    EndpointVolumeInfo, query_endpoint_volume, query_endpoint_volume_caps,
    set_endpoint_hardware_volume,
};
pub use exclusive_format::{
    build_probe_wave_format, channel_mask_for_count, device_format_to_wave_format,
};
pub use exclusive_output::WasapiExclusiveOutput;
pub use render_thread::prepare_next_period;
pub use wasapi::{SampleType, WaveFormat};
