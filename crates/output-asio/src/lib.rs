// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg(windows)]
//! Windows ASIO audio output backend via custom COM `IASIO` vtable FFI.

mod control;
mod ffi;
mod rt;
#[cfg(feature = "fake-driver")]
mod testing;

// Facade: the old flat module paths stay public; code inside the crate uses zone paths.
pub use control::{asio_output, asio_probe, driver_registry, driver_thread};
pub use ffi::ffi_iasio_vtable;
#[cfg(feature = "fake-driver")]
pub use testing::fake_asio_driver;

/// Old `sample_type_mapping` path: type mapping plus the interleavers now in `rt`.
pub mod sample_type_mapping {
    pub use crate::ffi::sample_type_mapping::*;
    pub use crate::rt::channel_interleave::{
        deinterleave_stereo_to_asio_buffers, reinterleave_asio_buffers_to_scratch,
    };
}

/// Old `rt_context` path: the RT context and its setup helpers.
pub mod rt_context {
    pub use crate::control::rt_context_alloc::{
        AsioInstanceGuard, PcmBuffersConfig, configure_asio_pcm_buffers,
    };
    pub use crate::rt::rt_context::AsioRtContext;
}

/// Old `rt_callbacks` path: callback table, in-flight counter and the RT slot API.
pub mod rt_callbacks {
    pub use crate::rt::rt_callbacks::{asio_callbacks_table, in_callback_count};
    pub use crate::rt::rt_context_slot::{publish_rt_context, reclaim_rt_context};
}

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
