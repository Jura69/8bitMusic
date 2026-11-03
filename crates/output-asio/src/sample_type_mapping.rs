// SPDX-License-Identifier: GPL-3.0-or-later

//! Maps ASIO output channel sample types (`ASIOSTInt16LSB`, `ASIOSTInt24LSB`, `ASIOSTInt32LSB`)
//! to `DeviceFormat` and performs zero-allocation stereo de-interleaving / re-interleaving.

use crate::ffi_iasio_vtable::{ASIOSTInt16LSB, ASIOSTInt24LSB, ASIOSTInt32LSB, AsioSampleType};
use bitmusic_engine_core::{DeviceFormat, Encoding, OutputError};
use std::fmt;
use std::ptr;

/// Typed errors specific to the ASIO output backend.
#[derive(Debug, Clone, PartialEq)]
pub enum AsioSpecificError {
    DriverRegistrationOverridden { clsid: String },
    DriverNotFound(String),
    AsioBusy,
    SampleRateMismatch { requested: u32, actual: f64 },
    UnsupportedAsioSampleType(i32),
    DriverError(String),
}

impl fmt::Display for AsioSpecificError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DriverRegistrationOverridden { clsid } => {
                write!(f, "DriverRegistrationOverridden: HKCU override for {clsid}")
            }
            Self::DriverNotFound(name) => write!(f, "DriverNotFound: {name}"),
            Self::AsioBusy => write!(f, "AsioBusy: an ASIO driver instance is already active"),
            Self::SampleRateMismatch { requested, actual } => {
                write!(f, "SampleRateMismatch: requested {requested}, got {actual}")
            }
            Self::UnsupportedAsioSampleType(st) => write!(f, "UnsupportedAsioSampleType({st})"),
            Self::DriverError(msg) => write!(f, "AsioDriverError: {msg}"),
        }
    }
}

impl std::error::Error for AsioSpecificError {}

impl From<AsioSpecificError> for OutputError {
    fn from(err: AsioSpecificError) -> Self {
        Self::BackendError(err.to_string())
    }
}

/// Maps an ASIO output `sampleType` to `(container_bytes, valid_bits)`.
/// Rejects right-aligned `ASIOSTInt32LSB16..24 (24..=27)`, Float, and MSB formats.
#[allow(non_upper_case_globals)]
pub fn asio_sample_type_to_pcm_container(
    sample_type: AsioSampleType,
) -> Result<(u8, u8), AsioSpecificError> {
    match sample_type {
        ASIOSTInt16LSB => Ok((2, 16)),
        ASIOSTInt24LSB => Ok((3, 24)),
        ASIOSTInt32LSB => Ok((4, 32)),
        other => Err(AsioSpecificError::UnsupportedAsioSampleType(other)),
    }
}

/// Builds a stereo PCM `DeviceFormat` from a sample rate and ASIO output `AsioSampleType`.
pub fn asio_sample_type_to_device_format(
    rate: u32,
    sample_type: AsioSampleType,
) -> Result<DeviceFormat, AsioSpecificError> {
    let (container_bytes, valid_bits) = asio_sample_type_to_pcm_container(sample_type)?;
    Ok(DeviceFormat {
        rate,
        channels: 2,
        container_bytes,
        valid_bits,
        encoding: Encoding::Pcm,
    })
}

/// Checks whether a candidate `DeviceFormat` matches the driver's reported output `AsioSampleType`.
pub fn device_format_matches_asio_sample_type(
    fmt: &DeviceFormat,
    sample_type: AsioSampleType,
) -> Result<bool, AsioSpecificError> {
    let (cb, vb) = asio_sample_type_to_pcm_container(sample_type)?;
    Ok(fmt.encoding == Encoding::Pcm
        && fmt.channels == 2
        && fmt.container_bytes == cb
        && fmt.valid_bits == vb)
}

/// De-interleaves stereo PCM frames from `interleaved_src` into non-interleaved `ch0_dst` (L)
/// and `ch1_dst` (R) ASIO double-buffer halves without heap allocation.
///
/// # Safety
/// - `ch0_dst` and `ch1_dst` must each be valid writable pointers for `frames * container_bytes` bytes.
#[inline]
pub unsafe fn deinterleave_stereo_to_asio_buffers(
    interleaved_src: &[u8],
    ch0_dst: *mut u8,
    ch1_dst: *mut u8,
    frames: usize,
    container_bytes: u8,
) {
    let cb = container_bytes as usize;
    let frame_stride = cb * 2;
    debug_assert!(interleaved_src.len() >= frames * frame_stride);
    let src_ptr = interleaved_src.as_ptr();

    match container_bytes {
        4 => {
            for i in 0..frames {
                let s = i * 8;
                let d = i * 4;
                // SAFETY: `s + 8 <= interleaved_src.len()` and `d + 4 <= frames * 4` in both channel buffers.
                unsafe {
                    ptr::copy_nonoverlapping(src_ptr.add(s), ch0_dst.add(d), 4);
                    ptr::copy_nonoverlapping(src_ptr.add(s + 4), ch1_dst.add(d), 4);
                }
            }
        }
        3 => {
            for i in 0..frames {
                let s = i * 6;
                let d = i * 3;
                // SAFETY: `s + 6 <= interleaved_src.len()` and `d + 3 <= frames * 3` in both channel buffers.
                unsafe {
                    ptr::copy_nonoverlapping(src_ptr.add(s), ch0_dst.add(d), 3);
                    ptr::copy_nonoverlapping(src_ptr.add(s + 3), ch1_dst.add(d), 3);
                }
            }
        }
        2 => {
            for i in 0..frames {
                let s = i * 4;
                let d = i * 2;
                // SAFETY: `s + 4 <= interleaved_src.len()` and `d + 2 <= frames * 2` in both channel buffers.
                unsafe {
                    ptr::copy_nonoverlapping(src_ptr.add(s), ch0_dst.add(d), 2);
                    ptr::copy_nonoverlapping(src_ptr.add(s + 2), ch1_dst.add(d), 2);
                }
            }
        }
        _ => {}
    }
}

/// Re-interleaves stereo PCM frames directly from the populated ASIO driver buffers `ch0_src` (L)
/// and `ch1_src` (R) into `interleaved_dst` so `HashTap` hashes the exact bytes inside the ASIO buffers.
///
/// # Safety
/// - `ch0_src` and `ch1_src` must each be valid readable pointers for `frames * container_bytes` bytes.
#[inline]
pub unsafe fn reinterleave_asio_buffers_to_scratch(
    ch0_src: *const u8,
    ch1_src: *const u8,
    interleaved_dst: &mut [u8],
    frames: usize,
    container_bytes: u8,
) {
    let cb = container_bytes as usize;
    let frame_stride = cb * 2;
    debug_assert!(interleaved_dst.len() >= frames * frame_stride);
    let dst_ptr = interleaved_dst.as_mut_ptr();

    for i in 0..frames {
        let s = i * cb;
        let d = i * frame_stride;
        // SAFETY: `s + cb` is within each channel buffer and `d + 2 * cb <= interleaved_dst.len()`.
        unsafe {
            ptr::copy_nonoverlapping(ch0_src.add(s), dst_ptr.add(d), cb);
            ptr::copy_nonoverlapping(ch1_src.add(s), dst_ptr.add(d + cb), cb);
        }
    }
}
