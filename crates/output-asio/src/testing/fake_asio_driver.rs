// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure-Rust fake `IASIO` COM driver (`IAsioVtable`) with a background RT callback thread
//! for deterministic CI testing (PCM, DoP, and Native DSD) without physical ASIO hardware.

use crate::control::driver_thread::AsioDriverFactory;
use crate::ffi::ffi_iasio_vtable::{
    ASIOSTDSDInt8MSB1, ASIOSTInt32LSB, AsioCallbacks, AsioSampleType, IAsio, IAsioVtable,
    kASIOPCMFormat,
};
use crate::testing::fake_asio_driver_vtable::FAKE_ASIO_VTABLE;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

pub(crate) type P = *mut IAsio;

#[derive(Clone)]
pub struct FakeDriverConfig {
    pub sample_type: AsioSampleType,
    pub dsd_sample_type_after_set: AsioSampleType,
    pub preferred_buffer_size: i32,
    pub sample_rate_mismatch_offset: f64,
    pub callback_sleep: Option<Duration>,
    pub trigger_reset_at_cb: Option<u64>,
    pub reset_fired: Arc<AtomicBool>,
    pub total_callbacks: Arc<AtomicU64>,
    pub current_io_format: Arc<AtomicI32>,
    pub buffers_disposed: Arc<AtomicBool>,
}

impl Default for FakeDriverConfig {
    fn default() -> Self {
        Self {
            sample_type: ASIOSTInt32LSB,
            dsd_sample_type_after_set: ASIOSTDSDInt8MSB1,
            preferred_buffer_size: 64,
            sample_rate_mismatch_offset: 0.0,
            callback_sleep: Some(Duration::from_micros(250)),
            trigger_reset_at_cb: None,
            reset_fired: Arc::new(AtomicBool::new(false)),
            total_callbacks: Arc::new(AtomicU64::new(0)),
            current_io_format: Arc::new(AtomicI32::new(kASIOPCMFormat)),
            buffers_disposed: Arc::new(AtomicBool::new(false)),
        }
    }
}

#[repr(C)]
pub struct FakeAsioDriver {
    pub vtbl: *const IAsioVtable,
    pub cfg: FakeDriverConfig,
    pub current_rate: f64,
    pub buffers: [[Vec<u8>; 2]; 2],
    pub callbacks: Option<AsioCallbacks>,
    pub running: Arc<AtomicBool>,
    pub worker: Option<JoinHandle<()>>,
}

impl FakeAsioDriver {
    pub fn into_factory(cfg: FakeDriverConfig) -> AsioDriverFactory {
        Arc::new(move || {
            let b = Box::new(Self {
                vtbl: &FAKE_ASIO_VTABLE,
                cfg: cfg.clone(),
                current_rate: 48_000.0,
                buffers: Default::default(),
                callbacks: None,
                running: Arc::new(AtomicBool::new(false)),
                worker: None,
            });
            Ok(Box::into_raw(b).cast::<IAsio>())
        })
    }

    pub(crate) fn stop_worker(&mut self) {
        self.running.store(false, Ordering::Release);
        if let Some(h) = self.worker.take() {
            let _ = h.join();
        }
    }
}

/// Reinterprets the COM `this` pointer as the owning `FakeAsioDriver`.
///
/// # Safety
/// `this` must come from `FakeAsioDriver::into_factory` and still be alive.
pub(crate) unsafe fn as_fake<'a>(this: P) -> &'a mut FakeAsioDriver {
    // SAFETY: `this` was allocated via `Box::into_raw(Box<FakeAsioDriver>)`.
    unsafe { &mut *this.cast::<FakeAsioDriver>() }
}
