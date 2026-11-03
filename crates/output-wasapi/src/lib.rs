// SPDX-License-Identifier: GPL-3.0-or-later

//! WASAPI Exclusive Mode output backend for 8bitMusic.
//!
//! Only WASAPI Exclusive event-driven mode (`StreamMode::EventsExclusive`) is permitted.

pub mod device_enumeration;
pub mod exclusive_format;
pub mod exclusive_output;
pub mod render_thread;

pub use bitmusic_engine_core::is_known_dop_device as is_known_dop_endpoint;
pub use device_enumeration::{
    EXCLUSIVE_MODE_NOT_ALLOWED, EndpointVolumeInfo, WRONG_COM_APARTMENT, WasapiDeviceInfo,
    ensure_mta, list_render_devices, open_render_device, query_endpoint_volume,
};
pub use exclusive_format::{
    build_probe_wave_format, channel_mask_for_count, device_format_to_wave_format,
};
pub use exclusive_output::WasapiExclusiveOutput;
pub use render_thread::prepare_next_period;
pub use wasapi::{SampleType, WaveFormat};
