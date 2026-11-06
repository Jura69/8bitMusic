// SPDX-License-Identifier: GPL-3.0-or-later

mod control;
mod rt;
mod shared;

#[cfg(feature = "mock-endpoint")]
pub use control::mock_exclusive_endpoint;
pub use control::{
    device_enumeration, device_watch, endpoint_hardware_volume, endpoint_transport_kind,
    endpoint_volume_integrity, exclusive_endpoint_seam, exclusive_format, exclusive_open_retry,
    exclusive_output,
};
pub use rt::events_watchdog;
pub use shared::shared_output;

pub mod render_thread {
    pub use crate::rt::render_loop::prepare_next_period;
}

pub use bitmusic_engine_core::is_known_dop_device as is_known_dop_endpoint;
#[cfg(feature = "hw-tests")]
pub use control::hw_endpoint_preflight::{XI1_ENDPOINT_ID, assert_xi1_endpoint_unity_for_hw};
pub use device_enumeration::{
    EXCLUSIVE_MODE_NOT_ALLOWED, WRONG_COM_APARTMENT, WasapiDeviceInfo, ensure_mta,
    list_render_devices, map_wasapi_error, open_render_device, wasapi_error_from_hresult,
};
pub use device_watch::{DeviceWatchHandle, EndpointState, WasapiDeviceEvent};
pub use endpoint_hardware_volume::{
    EndpointVolumeInfo, query_endpoint_volume, query_endpoint_volume_caps,
    set_endpoint_hardware_volume,
};
pub use endpoint_transport_kind::{
    EndpointTransportKind, classify_endpoint_transport, query_device_transport_kind,
    query_endpoint_transport_kind,
};
pub use endpoint_volume_integrity::{
    BITMUSIC_VOLUME_EVENT_CONTEXT, EndpointVolumeState, pin_endpoint_to_unity,
    read_endpoint_volume_state,
};
pub use events_watchdog::{
    EventsWatchdog, FIRST_EVENT_GRACE_MS, STEADY_STATE_MAX_TIMEOUTS, WatchdogDecision,
};
pub use exclusive_endpoint_seam::{ExclusiveEndpoint, WasapiExclusiveEndpoint};
pub use exclusive_format::{
    build_probe_wave_format, channel_mask_for_count, device_format_to_wave_format,
    is_unsupported_format_error, probe_endpoint_exclusive_format,
};
pub use exclusive_open_retry::{
    DEVICE_IN_USE_BACKOFF_MS, InitializedExclusive, frames_to_hns, negotiate_on_endpoint,
    open_exclusive_with_retry,
};
pub use exclusive_output::WasapiExclusiveOutput;
#[cfg(feature = "mock-endpoint")]
pub use mock_exclusive_endpoint::MockExclusiveEndpoint;
pub use render_thread::prepare_next_period;
pub use shared_output::{DisconnectReason, WasapiSharedOutput, map_session_disconnect_reason};
pub use wasapi::{SampleType, WaveFormat};
