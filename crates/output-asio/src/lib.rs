// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(windows)]
//! Windows ASIO audio output backend via custom COM `IASIO` vtable FFI.

pub mod asio_output;
pub mod asio_probe;
pub mod driver_registry;
pub mod driver_thread;
pub mod fake_asio_driver;
mod fake_asio_driver_streaming;
mod fake_asio_driver_vtable;
pub mod ffi_iasio_vtable;
pub mod rt_callbacks;
pub mod rt_context;
pub mod sample_type_mapping;

pub use asio_output::AsioOutput;
pub use asio_probe::{
    AsioDriverDetails, STANDARD_DSD_RATES, STANDARD_PCM_RATES, co_create_asio_instance,
    probe_asio_driver_with_factory, query_asio_driver_details,
};
pub use driver_registry::{
    AsioDriverInfo, AsioSpecificError, list_asio_drivers, parse_braced_guid,
    resolve_registered_driver, verify_clsid_not_overridden,
};
pub use driver_thread::AsioDriverFactory;
pub use rt_context::{AsioInstanceGuard, AsioRtContext};
pub use sample_type_mapping::{
    asio_sample_type_to_device_format, asio_sample_type_to_pcm_container,
    deinterleave_stereo_to_asio_buffers, device_format_matches_asio_sample_type,
    reinterleave_asio_buffers_to_scratch,
};
