// SPDX-License-Identifier: GPL-3.0-or-later

//! Setup side of the ASIO RT context: the process-wide single-instance guard, the allocating
//! `AsioRtContext` constructor, and IO-format/buffer configuration on the STA thread.

use crate::ffi::ffi_iasio_vtable::*;
use crate::ffi::sample_type_mapping::{
    AsioSpecificError, device_format_matches_asio_sample_type, map_sample_type_err,
    select_asio_buffer_size,
};
use crate::rt::rt_callbacks::asio_callbacks_table;
use crate::rt::rt_context::AsioRtContext;
use bitmusic_engine_core::*;
use std::ptr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

static ASIO_INSTANCE_BUSY: AtomicBool = AtomicBool::new(false);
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
impl AsioRtContext {
    #[expect(
        clippy::too_many_arguments,
        reason = "RT context is built once from every pre-allocated buffer and shared handle it owns"
    )]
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
        let dev_fb = device_frame_bytes(&format);
        let ring_fb = ring_frame_bytes(&format).max(1);
        let half_cap = consumer.buffer().capacity() / 2;
        let min_prime_bytes = (buffer_size * ring_fb).min(half_cap).max(ring_fb);
        let pb = buffer_size * dev_fb;
        let ep = shared.flush_epoch_req.load(Ordering::Acquire);
        Self {
            format,
            buffer_size,
            ch0_buffers,
            ch1_buffers,
            consumer,
            reader: RtRingReader::new(format, 2, ep),
            shared,
            tap,
            interleaved_scratch: vec![0u8; pb],
            verify_scratch: vec![0u8; pb],
            min_prime_bytes,
            asio_ptr,
            supports_output_ready,
        }
    }
}
pub type PcmBuffersConfig = (usize, [*mut u8; 2], [*mut u8; 2], bool);
pub(crate) unsafe fn call_asio_future_io(asio: *mut IAsio, selector: i32, fmt_type: i32) -> i32 {
    let mut io = AsioIoFormat::new(fmt_type);
    // SAFETY: `asio` is an initialized `IAsio` on the STA thread and `io` is a valid `AsioIoFormat`.
    unsafe { ((*(*asio).lp_vtbl).future)(asio, selector, (&raw mut io).cast()) }
}
unsafe fn query_ch_sample_type(asio: *mut IAsio, channel: i32) -> Result<i32, OutputError> {
    let mut ci = AsioChannelInfo {
        channel,
        ..Default::default()
    };
    // SAFETY: `asio` is valid on the STA thread and `ci` is stack-allocated.
    let rc = unsafe { ((*(*asio).lp_vtbl).get_channel_info)(asio, &mut ci) };
    (rc == ASE_OK)
        .then_some(ci.sample_type)
        .ok_or_else(|| AsioSpecificError::DriverError("getChannelInfo".into()).into())
}
/// # Safety
/// `asio` must be an initialized `*mut IAsio` on the calling STA thread.
pub unsafe fn configure_asio_pcm_buffers(
    asio: *mut IAsio,
    fmt: &DeviceFormat,
) -> Result<PcmBuffersConfig, OutputError> {
    if fmt.channels != 2 {
        return Err(OutputError::FormatNotSupported(*fmt));
    }
    // SAFETY: `asio` is an initialized `IAsio` instance on the current STA thread.
    unsafe {
        let vtbl = &*(*asio).lp_vtbl;
        let (mut ins, mut outs, is_dsd) = (0, 0, fmt.encoding == Encoding::NativeDsd);
        if (vtbl.get_channels)(asio, &mut ins, &mut outs) != ASE_OK || outs < 2 {
            return Err(OutputError::FormatNotSupported(*fmt));
        }
        if is_dsd {
            if fmt.container_bytes != 1 || fmt.valid_bits != 8 {
                return Err(OutputError::FormatNotSupported(*fmt));
            }
            let _ = call_asio_future_io(asio, kAsioCanDoIoFormat, kASIODSDFormat);
            let st = call_asio_future_io(asio, kAsioSetIoFormat, kASIODSDFormat);
            if st != ASE_SUCCESS && st != ASE_OK {
                return Err(AsioSpecificError::DsdIoFormatSwitchFailed { status: st }.into());
            }
        } else {
            let _ = call_asio_future_io(asio, kAsioSetIoFormat, kASIOPCMFormat);
            for ch in 0..2 {
                let st = query_ch_sample_type(asio, ch)?;
                let ok = device_format_matches_asio_sample_type(fmt, st)
                    .map_err(|e| map_sample_type_err(e, fmt))?;
                if !ok {
                    return Err(OutputError::FormatNotSupported(*fmt));
                }
            }
        }
        let (req_rate, mut actual) = (f64::from(fmt.rate), 0.0f64);
        if (vtbl.can_sample_rate)(asio, req_rate) != ASE_OK {
            let _ = call_asio_future_io(asio, kAsioSetIoFormat, kASIOPCMFormat);
            return Err(OutputError::FormatNotSupported(*fmt));
        }
        let sr_ok = (vtbl.set_sample_rate)(asio, req_rate) == ASE_OK
            && (vtbl.get_sample_rate)(asio, &mut actual) == ASE_OK
            && (actual - req_rate).abs() <= 0.5;
        if !sr_ok {
            let _ = call_asio_future_io(asio, kAsioSetIoFormat, kASIOPCMFormat);
            let e = AsioSpecificError::SampleRateMismatch {
                requested: fmt.rate,
                actual,
            };
            return Err(e.into());
        }
        let (mut min_s, mut max_s, mut pref_s, mut gran) = (0, 0, 0, 0);
        if (vtbl.get_buffer_size)(asio, &mut min_s, &mut max_s, &mut pref_s, &mut gran) != ASE_OK {
            let _ = call_asio_future_io(asio, kAsioSetIoFormat, kASIOPCMFormat);
            return Err(AsioSpecificError::DriverError("getBufferSize failed".into()).into());
        }
        let raw_buf_sz = select_asio_buffer_size(min_s, max_s, pref_s, gran, is_dsd);
        let mut infos = [0, 1].map(|ch| AsioBufferInfo {
            is_input: ASIO_FALSE,
            channel_num: ch,
            buffers: [ptr::null_mut(); 2],
        });
        let cbs = asio_callbacks_table();
        if (vtbl.create_buffers)(asio, infos.as_mut_ptr(), 2, raw_buf_sz, &cbs) != ASE_OK {
            let _ = call_asio_future_io(asio, kAsioSetIoFormat, kASIOPCMFormat);
            return Err(AsioSpecificError::DriverError("createBuffers failed".into()).into());
        }
        if is_dsd {
            for ch in 0..2 {
                let st = query_ch_sample_type(asio, ch).unwrap_or(-1);
                if st != ASIOSTDSDInt8MSB1 {
                    let _ = (vtbl.dispose_buffers)(asio);
                    let _ = call_asio_future_io(asio, kAsioSetIoFormat, kASIOPCMFormat);
                    let e = AsioSpecificError::DsdModeNotActive {
                        actual_sample_type: st,
                    };
                    return Err(e.into());
                }
            }
        }
        let pf = if is_dsd {
            (raw_buf_sz as usize) / 8
        } else {
            raw_buf_sz as usize
        };
        let b0 = infos[0].buffers.map(|p| p.cast());
        let b1 = infos[1].buffers.map(|p| p.cast());
        Ok((pf, b0, b1, (vtbl.output_ready)(asio) == ASE_OK))
    }
}
