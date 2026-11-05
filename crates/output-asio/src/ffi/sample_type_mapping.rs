// SPDX-License-Identifier: GPL-3.0-or-later

//! Maps ASIO output channel sample types (`ASIOSTInt16LSB`, `ASIOSTInt24LSB`, `ASIOSTInt32LSB`,
//! right-aligned `ASIOSTInt32LSB16..24`, `ASIOSTDSDInt8MSB1`) to `DeviceFormat` and computes
//! granularity-aligned ASIO buffer sizes; per-period de/re-interleaving lives in `rt`.

use crate::ffi::ffi_iasio_vtable::{
    ASIOSTDSDInt8MSB1, ASIOSTFloat32LSB, ASIOSTFloat64LSB, ASIOSTInt16LSB, ASIOSTInt24LSB,
    ASIOSTInt32LSB, ASIOSTInt32LSB16, ASIOSTInt32LSB18, ASIOSTInt32LSB20, ASIOSTInt32LSB24,
    AsioSampleType,
};
use bitmusic_engine_core::{DeviceFormat, Encoding, OutputError};
use std::fmt;

/// Typed errors specific to the ASIO output backend.
#[derive(Debug, Clone, PartialEq)]
pub enum AsioSpecificError {
    DriverRegistrationOverridden { clsid: String },
    DriverNotFound(String),
    AsioBusy,
    SampleRateMismatch { requested: u32, actual: f64 },
    UnsupportedAsioSampleType(i32),
    DsdIoFormatSwitchFailed { status: i32 },
    DsdModeNotActive { actual_sample_type: i32 },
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
            Self::DsdIoFormatSwitchFailed { status } => write!(
                f,
                "DsdIoFormatSwitchFailed: IASIO::future(kAsioSetIoFormat) returned 0x{status:08X}"
            ),
            Self::DsdModeNotActive { actual_sample_type } => write!(
                f,
                "DsdModeNotActive: expected ASIOSTDSDInt8MSB1 (33) after createBuffers, got {actual_sample_type}"
            ),
            Self::DriverError(msg) => write!(f, "AsioDriverError: {msg}"),
        }
    }
}

impl std::error::Error for AsioSpecificError {}

impl From<AsioSpecificError> for OutputError {
    fn from(err: AsioSpecificError) -> Self {
        match err {
            AsioSpecificError::UnsupportedAsioSampleType(st)
                if st == ASIOSTFloat32LSB || st == ASIOSTFloat64LSB =>
            {
                Self::AsioFloatOnly
            }
            other => Self::BackendError(other.to_string()),
        }
    }
}

#[must_use]
pub fn map_sample_type_err(err: AsioSpecificError, fmt: &DeviceFormat) -> OutputError {
    match err {
        AsioSpecificError::UnsupportedAsioSampleType(st)
            if st == ASIOSTFloat32LSB || st == ASIOSTFloat64LSB =>
        {
            OutputError::AsioFloatOnly
        }
        _ => OutputError::FormatNotSupported(*fmt),
    }
}

/// Maps an ASIO output `sampleType` to `(container_bytes, valid_bits)`.
/// Supports LSB packed (`16..=18`) and right-aligned 32-bit container (`24..=27`).
/// Rejects `ASIOSTFloat32LSB/Float64LSB (19/20)` and MSB formats.
#[expect(
    non_upper_case_globals,
    reason = "match arms use ASIO SDK sample-type constant names verbatim"
)]
pub fn asio_sample_type_to_pcm_container(
    sample_type: AsioSampleType,
) -> Result<(u8, u8), AsioSpecificError> {
    match sample_type {
        ASIOSTInt16LSB => Ok((2, 16)),
        ASIOSTInt24LSB => Ok((3, 24)),
        ASIOSTInt32LSB => Ok((4, 32)),
        ASIOSTInt32LSB16 => Ok((4, 16)),
        ASIOSTInt32LSB18 => Ok((4, 18)),
        ASIOSTInt32LSB20 => Ok((4, 20)),
        ASIOSTInt32LSB24 => Ok((4, 24)),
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
    if fmt.channels != 2 {
        return Ok(false);
    }
    match fmt.encoding {
        Encoding::Pcm => {
            let (cb, vb) = asio_sample_type_to_pcm_container(sample_type)?;
            Ok(fmt.container_bytes == cb && fmt.valid_bits == vb)
        }
        Encoding::Dop => {
            let (cb, vb) = asio_sample_type_to_pcm_container(sample_type)?;
            Ok(sample_type == ASIOSTInt32LSB && fmt.container_bytes == cb && fmt.valid_bits == vb)
        }
        Encoding::NativeDsd => {
            Ok(sample_type == ASIOSTDSDInt8MSB1 && fmt.container_bytes == 1 && fmt.valid_bits == 8)
        }
    }
}

/// Selects the ASIO buffer size from `getBufferSize(min, max, preferred, granularity)`,
/// preferring `preferred` while honoring `granularity` (`-1` = power of two, `> 0` = step).
#[must_use]
pub fn select_asio_buffer_size(
    min_s: i32,
    max_s: i32,
    pref_s: i32,
    gran: i32,
    is_dsd: bool,
) -> i32 {
    let def_sz = if is_dsd { 32_768 } else { 1024 };
    let mut sz = if pref_s > 0 { pref_s } else { def_sz };
    if min_s > 0 && max_s >= min_s {
        sz = sz.clamp(min_s, max_s);
    }
    if gran == -1 {
        let mut p2 = (sz.max(1) as u32).next_power_of_two().min(1 << 30) as i32;
        while max_s > 0 && p2 > max_s && p2 > min_s.max(1) {
            p2 >>= 1;
        }
        while min_s > 0 && p2 < min_s && p2 < (1 << 30) {
            p2 <<= 1;
        }
        sz = p2;
    } else if gran > 0 && min_s > 0 && max_s >= min_s && (sz - min_s) % gran != 0 {
        let steps = (sz - min_s) / gran;
        sz = (min_s + steps * gran).clamp(min_s, max_s);
    }
    if is_dsd { (sz & !7).max(8) } else { sz.max(1) }
}
