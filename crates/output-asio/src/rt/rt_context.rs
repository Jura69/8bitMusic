// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time ASIO session context read by `bufferSwitch`: pre-allocated scratch, ring
//! consumer, hash tap and the driver buffer pointers. Built in `control::rt_context_alloc`.

use crate::ffi::ffi_iasio_vtable::IAsio;
use bitmusic_engine_core::{DeviceFormat, HashTap, OutputShared, RtRingReader};
use std::sync::Arc;

pub struct AsioRtContext {
    pub format: DeviceFormat,
    pub buffer_size: usize,
    pub ch0_buffers: [*mut u8; 2],
    pub ch1_buffers: [*mut u8; 2],
    pub consumer: rtrb::Consumer<u8>,
    pub reader: RtRingReader,
    pub shared: Arc<OutputShared>,
    pub tap: Option<HashTap>,
    pub interleaved_scratch: Vec<u8>,
    pub verify_scratch: Vec<u8>,
    pub min_prime_bytes: usize,
    pub asio_ptr: *mut IAsio,
    pub supports_output_ready: bool,
}
impl AsioRtContext {
    pub fn check_flush_stopped(&mut self) -> bool {
        self.reader
            .check_flush(&mut self.consumer, &self.shared, self.tap.as_mut())
    }
}
