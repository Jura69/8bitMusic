// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time ASIO session context (`AsioRtContext`), process-wide single-instance guard
//! (`AsioInstanceGuard`), and PCM buffer configuration helper.

use crate::driver_registry::AsioSpecificError;
use crate::ffi_iasio_vtable::{ASE_OK, ASIO_FALSE, AsioBufferInfo, AsioChannelInfo, IAsio};
use crate::rt_callbacks::asio_callbacks_table;
use crate::sample_type_mapping::device_format_matches_asio_sample_type;
use bitmusic_engine_core::{
    DeviceFormat, Encoding, HashTap, OutputError, OutputShared, RtRingReader, device_frame_bytes,
    ring_frame_bytes,
};
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

static ASIO_INSTANCE_BUSY: AtomicBool = AtomicBool::new(false);

/// Process-wide RAII guard ensuring only a single ASIO instance is open at a time.
#[derive(Debug)]
pub struct AsioInstanceGuard(());

impl AsioInstanceGuard {
    pub fn try_acquire() -> Result<Self, AsioSpecificError> {
        ASIO_INSTANCE_BUSY
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map(|_| Self(()))
            .map_err(|_| AsioSpecificError::AsioBusy)
    }
}

impl Drop for AsioInstanceGuard {
    fn drop(&mut self) {
        ASIO_INSTANCE_BUSY.store(false, Ordering::Release);
    }
}

/// Real-time state owned by the active ASIO session. All buffers are pre-allocated during `open`.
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
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        format: DeviceFormat,
        buffer_size: usize,
        ch0_buffers: [*mut u8; 2],
        ch1_buffers: [*mut u8; 2],
        consumer: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        tap: Option<HashTap>,
        asio_ptr: *mut IAsio,
        supports_output_ready: bool,
    ) -> Self {
        let (dev_fb, ring_fb) = (
            device_frame_bytes(&format),
            ring_frame_bytes(&format).max(1),
        );
        let half_cap = consumer.buffer().capacity() / 2;
        let min_prime_bytes = (buffer_size * ring_fb).min(half_cap).max(ring_fb);
        let period_bytes = buffer_size * dev_fb;
        let init_epoch = shared.flush_epoch_req.load(Ordering::Acquire);
        Self {
            format,
            buffer_size,
            ch0_buffers,
            ch1_buffers,
            consumer,
            reader: RtRingReader::new(format, 2, init_epoch),
            shared,
            tap,
            interleaved_scratch: vec![0u8; period_bytes],
            verify_scratch: vec![0u8; period_bytes],
            min_prime_bytes,
            asio_ptr,
            supports_output_ready,
        }
    }

    pub fn check_flush_stopped(&mut self) -> bool {
        self.reader
            .check_flush(&mut self.consumer, &self.shared, self.tap.as_mut())
    }
}

pub type PcmBuffersConfig = (usize, [*mut u8; 2], [*mut u8; 2], bool);

/// Validates PCM rate/channels/sampleType on `asio` and creates 2 output buffers of `preferred_size`.
///
/// # Safety
/// `asio` must be an initialized `*mut IAsio` on the calling STA thread.
pub unsafe fn configure_asio_pcm_buffers(
    asio: *mut IAsio,
    fmt: &DeviceFormat,
) -> Result<PcmBuffersConfig, OutputError> {
    if fmt.encoding != Encoding::Pcm || fmt.channels != 2 {
        return Err(OutputError::FormatNotSupported(*fmt));
    }
    // SAFETY: `asio` is an initialized `IAsio` instance on the current STA thread.
    unsafe {
        let vtbl = &*(*asio).lp_vtbl;
        let (mut ins, mut outs) = (0i32, 0i32);
        if (vtbl.get_channels)(asio, &mut ins, &mut outs) != ASE_OK || outs < 2 {
            return Err(OutputError::FormatNotSupported(*fmt));
        }
        for ch in 0..2 {
            let mut ci = AsioChannelInfo {
                channel: ch,
                ..Default::default()
            };
            if (vtbl.get_channel_info)(asio, &mut ci) != ASE_OK {
                return Err(AsioSpecificError::DriverError("getChannelInfo failed".into()).into());
            }
            if !device_format_matches_asio_sample_type(fmt, ci.sample_type)? {
                return Err(OutputError::FormatNotSupported(*fmt));
            }
        }
        let req_rate = f64::from(fmt.rate);
        if (vtbl.can_sample_rate)(asio, req_rate) != ASE_OK {
            return Err(OutputError::FormatNotSupported(*fmt));
        }
        if (vtbl.set_sample_rate)(asio, req_rate) != ASE_OK {
            return Err(AsioSpecificError::DriverError("setSampleRate failed".into()).into());
        }
        let mut actual = 0.0f64;
        if (vtbl.get_sample_rate)(asio, &mut actual) != ASE_OK || (actual - req_rate).abs() > 0.5 {
            return Err(AsioSpecificError::SampleRateMismatch {
                requested: fmt.rate,
                actual,
            }
            .into());
        }
        let (mut min_s, mut max_s, mut pref_s, mut gran) = (0i32, 0i32, 0i32, 0i32);
        if (vtbl.get_buffer_size)(asio, &mut min_s, &mut max_s, &mut pref_s, &mut gran) != ASE_OK {
            return Err(AsioSpecificError::DriverError("getBufferSize failed".into()).into());
        }
        let buf_sz = if pref_s > 0 { pref_s } else { 1024 };
        let mut infos = [0, 1].map(|ch| AsioBufferInfo {
            is_input: ASIO_FALSE,
            channel_num: ch,
            buffers: [ptr::null_mut(); 2],
        });
        let cbs = asio_callbacks_table();
        if (vtbl.create_buffers)(asio, infos.as_mut_ptr(), 2, buf_sz, &cbs) != ASE_OK {
            return Err(AsioSpecificError::DriverError("createBuffers failed".into()).into());
        }
        let out_ready = (vtbl.output_ready)(asio) == ASE_OK;
        let ch0 = infos[0].buffers.map(|p| p.cast::<u8>());
        let ch1 = infos[1].buffers.map(|p| p.cast::<u8>());
        Ok((buf_sz as usize, ch0, ch1, out_ready))
    }
}
