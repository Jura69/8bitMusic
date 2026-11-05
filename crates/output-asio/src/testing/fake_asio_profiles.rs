// SPDX-License-Identifier: GPL-3.0-or-later

//! Configurable profiles and telemetry state (`FakeDriverConfig`) for the pure-Rust fake
//! `IASIO` COM driver used in deterministic compatibility tests.

use crate::ffi::ffi_iasio_vtable::{
    ASIOSTDSDInt8MSB1, ASIOSTInt32LSB, AsioSampleType, kASIOPCMFormat,
};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
pub struct FakeDriverConfig {
    pub driver_name: String,
    pub sample_type: AsioSampleType,
    pub dsd_sample_type_after_set: AsioSampleType,
    pub min_buffer_size: i32,
    pub max_buffer_size: i32,
    pub preferred_buffer_size: i32,
    pub granularity: i32,
    pub sample_rate_mismatch_offset: f64,
    pub callback_sleep: Option<Duration>,
    pub trigger_reset_at_cb: Option<u64>,
    pub reset_fired: Arc<AtomicBool>,
    pub reset_storm_every_cb: Option<u64>,
    pub reset_storm_max: u64,
    pub total_resets_fired: Arc<AtomicU64>,
    pub trigger_latencies_changed_at_cb: Option<u64>,
    pub latencies_changed_fired: Arc<AtomicBool>,
    pub trigger_overload_at_cb: Option<u64>,
    pub overload_fired: Arc<AtomicBool>,
    pub total_callbacks: Arc<AtomicU64>,
    pub current_io_format: Arc<AtomicI32>,
    pub buffers_disposed: Arc<AtomicBool>,
    pub last_created_buffer_size: Arc<AtomicI32>,
    pub open_count: Arc<AtomicU64>,
    pub call_order: Arc<Mutex<Vec<&'static str>>>,
    pub capture_ch0_words: bool,
    pub captured_ch0_words: Arc<Mutex<Vec<i32>>>,
}

impl Default for FakeDriverConfig {
    fn default() -> Self {
        Self {
            driver_name: "FakeAsioDriver".into(),
            sample_type: ASIOSTInt32LSB,
            dsd_sample_type_after_set: ASIOSTDSDInt8MSB1,
            min_buffer_size: 16,
            max_buffer_size: 65_536,
            preferred_buffer_size: 64,
            granularity: 16,
            sample_rate_mismatch_offset: 0.0,
            callback_sleep: Some(Duration::from_micros(250)),
            trigger_reset_at_cb: None,
            reset_fired: Arc::new(AtomicBool::new(false)),
            reset_storm_every_cb: None,
            reset_storm_max: 0,
            total_resets_fired: Arc::new(AtomicU64::new(0)),
            trigger_latencies_changed_at_cb: None,
            latencies_changed_fired: Arc::new(AtomicBool::new(false)),
            trigger_overload_at_cb: None,
            overload_fired: Arc::new(AtomicBool::new(false)),
            total_callbacks: Arc::new(AtomicU64::new(0)),
            current_io_format: Arc::new(AtomicI32::new(kASIOPCMFormat)),
            buffers_disposed: Arc::new(AtomicBool::new(false)),
            last_created_buffer_size: Arc::new(AtomicI32::new(0)),
            open_count: Arc::new(AtomicU64::new(0)),
            call_order: Arc::new(Mutex::new(Vec::new())),
            capture_ch0_words: false,
            captured_ch0_words: Arc::new(Mutex::new(Vec::new())),
        }
    }
}

impl FakeDriverConfig {
    /// Right-aligned 32-bit container profile (`ASIOSTInt32LSB16/18/20/24`).
    #[must_use]
    pub fn right_aligned(sample_type: AsioSampleType) -> Self {
        Self {
            sample_type,
            capture_ch0_words: true,
            ..Self::default()
        }
    }

    /// Float-only ASIO driver profile (`ASIOSTFloat32LSB` / `ASIOSTFloat64LSB`).
    #[must_use]
    pub fn float_only(sample_type: AsioSampleType) -> Self {
        Self {
            sample_type,
            ..Self::default()
        }
    }

    /// ASIO wrapper profile (`ASIO4ALL v2`, `FlexASIO`, etc.).
    #[must_use]
    pub fn wrapper(driver_name: &str) -> Self {
        Self {
            driver_name: driver_name.into(),
            ..Self::default()
        }
    }

    /// Driver reset storm profile firing `kAsioResetRequest` on callback `every_cb` of each
    /// session up to `max_resets` total requests.
    #[must_use]
    pub fn reset_storm(every_cb: u64, max_resets: u64) -> Self {
        Self {
            preferred_buffer_size: 128,
            callback_sleep: Some(Duration::from_millis(1)),
            reset_storm_every_cb: Some(every_cb),
            reset_storm_max: max_resets,
            ..Self::default()
        }
    }

    /// Profile with custom buffer bounds and granularity (`-1` = power-of-two).
    #[must_use]
    pub fn with_buffer_granularity(min_s: i32, max_s: i32, pref_s: i32, gran: i32) -> Self {
        Self {
            min_buffer_size: min_s,
            max_buffer_size: max_s,
            preferred_buffer_size: pref_s,
            granularity: gran,
            ..Self::default()
        }
    }
}
