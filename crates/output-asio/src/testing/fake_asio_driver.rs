// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure-Rust fake `IASIO` COM driver (`IAsioVtable`) with a background RT callback thread
//! for deterministic CI testing (PCM, DoP, and Native DSD) without physical ASIO hardware.

use crate::control::asio_output::AsioOutput;
use crate::control::driver_thread::AsioDriverFactory;
use crate::ffi::ffi_iasio_vtable::{AsioCallbacks, IAsio, IAsioVtable};
use crate::testing::fake_asio_driver_vtable::FAKE_ASIO_VTABLE;
pub use crate::testing::fake_asio_profiles::FakeDriverConfig;
use bitmusic_engine_core::{
    AudioOutput, BackendKind, Candidate, DeviceFormat, Encoding, OpenFailure, OpenOptions,
    OutputError, OutputShared, SessionReport,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

pub(crate) type P = *mut IAsio;

#[repr(C)]
pub struct FakeAsioDriver {
    pub vtbl: *const IAsioVtable,
    pub cfg: FakeDriverConfig,
    pub current_rate: f64,
    pub created_buf_sz: usize,
    pub buffers: [[Vec<u8>; 2]; 2],
    pub shared_ch0_bufs: Arc<Mutex<[Vec<u8>; 2]>>,
    pub callbacks: Option<AsioCallbacks>,
    pub running: Arc<AtomicBool>,
    pub worker: Option<JoinHandle<()>>,
}

impl FakeAsioDriver {
    pub fn into_factory(cfg: FakeDriverConfig) -> AsioDriverFactory {
        Arc::new(move || {
            cfg.open_count.fetch_add(1, Ordering::AcqRel);
            let b = Box::new(Self {
                vtbl: &FAKE_ASIO_VTABLE,
                cfg: cfg.clone(),
                current_rate: 48_000.0,
                created_buf_sz: 0,
                buffers: Default::default(),
                shared_ch0_bufs: Arc::new(Mutex::new([Vec::new(), Vec::new()])),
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

/// Test decorator around `AsioOutput` counting `device_is_wrapper()` invocations.
pub struct CountingAsioOutput(pub AsioOutput, pub Arc<AtomicU64>);
impl CountingAsioOutput {
    #[must_use]
    pub fn from_config(cfg: &FakeDriverConfig) -> AsioOutput {
        AsioOutput::with_driver_factory(FakeAsioDriver::into_factory(cfg.clone()))
    }
}
impl AudioOutput for CountingAsioOutput {
    fn backend(&self) -> BackendKind {
        self.0.backend()
    }
    fn device_is_wrapper(&self) -> bool {
        self.1.fetch_add(1, Ordering::Relaxed);
        self.0.device_is_wrapper()
    }
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError> {
        self.0.supports(f)
    }
    fn open(
        &mut self,
        f: &DeviceFormat,
        c: rtrb::Consumer<u8>,
        s: Arc<OutputShared>,
        o: OpenOptions,
    ) -> Result<(), OpenFailure> {
        self.0.open(f, c, s, o)
    }
    fn start(&mut self) -> Result<(), OutputError> {
        self.0.start()
    }
    fn stop(&mut self) -> Result<(), OutputError> {
        self.0.stop()
    }
    fn close(&mut self) -> Result<SessionReport, OutputError> {
        self.0.close()
    }
}

#[must_use]
pub const fn dev_fmt(rate: u32, cb: u8, vb: u8, encoding: Encoding) -> DeviceFormat {
    DeviceFormat {
        rate,
        channels: 2,
        container_bytes: cb,
        valid_bits: vb,
        encoding,
    }
}

#[must_use]
pub const fn dev_cand(rate: u32, cb: u8, vb: u8, encoding: Encoding) -> Candidate {
    Candidate {
        format: dev_fmt(rate, cb, vb, encoding),
        bit_perfect_possible: true,
    }
}

#[must_use]
pub fn fake_asio(cfg: &FakeDriverConfig) -> AsioOutput {
    CountingAsioOutput::from_config(cfg)
}

#[must_use]
pub fn fake_named_asio(name: &str, cfg: &FakeDriverConfig) -> AsioOutput {
    AsioOutput::with_named_driver_factory(name, FakeAsioDriver::into_factory(cfg.clone()))
}

#[must_use]
pub fn open_err(out: &mut AsioOutput, f: DeviceFormat, native_bits: Option<u8>) -> OutputError {
    let (_p, cons) = rtrb::RingBuffer::new(256);
    let opts = OpenOptions {
        hash_tap: native_bits.is_some(),
        native_bits,
    };
    out.open(&f, cons, Arc::new(OutputShared::new()), opts)
        .unwrap_err()
        .error
}

pub fn assert_rejects_format(out: &mut AsioOutput, f: DeviceFormat) {
    assert_eq!(out.supports(&f), Err(OutputError::FormatNotSupported(f)));
    assert_eq!(open_err(out, f, None), OutputError::FormatNotSupported(f));
}
