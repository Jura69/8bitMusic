// SPDX-License-Identifier: GPL-3.0-or-later

//! Maps ASIO output channel sample types (`ASIOSTInt16LSB`, `ASIOSTInt24LSB`, `ASIOSTInt32LSB`,
//! `ASIOSTDSDInt8MSB1`) to `DeviceFormat`; per-period de/re-interleaving lives in
//! `rt::channel_interleave`.

use crate::ffi::ffi_iasio_vtable::{
    ASIOSTDSDInt8MSB1, ASIOSTInt16LSB, ASIOSTInt24LSB, ASIOSTInt32LSB, AsioSampleType,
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
        Self::BackendError(err.to_string())
    }
}

/// Maps an ASIO output `sampleType` to `(container_bytes, valid_bits)`.
/// Rejects right-aligned `ASIOSTInt32LSB16..24 (24..=27)`, Float, and MSB formats.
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
