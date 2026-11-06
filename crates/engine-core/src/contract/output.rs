// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat};
use crate::contract::negotiate::NegotiateError;
use crate::contract::output_shared::OutputShared;
pub use crate::contract::volume_caps_rules::{VolumeCaps, VolumeControlInfo, VolumeLockReason};
use std::fmt;
use std::sync::Arc;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OpenOptions {
    pub hash_tap: bool,
    pub native_bits: Option<u8>,
}

#[derive(Debug)]
pub struct OpenFailure {
    pub error: OutputError,
    pub consumer: rtrb::Consumer<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TapReport {
    pub md5_native: [u8; 16],
    pub md5_device_raw: [u8; 16],
    pub data_frames: u64,
    pub padding_violations: u64,
    pub marker_violations: u64,
    pub silence_inside_data: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SessionReport {
    pub tap: Option<TapReport>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OutputError {
    Unsupported,
    VolumeLocked,
    FormatNotSupported(DeviceFormat),
    InvalidState(&'static str),
    DeviceInUse,
    DeviceInvalidated,
    ExclusiveDisabled,
    ServiceUnavailable,
    DriverRejected { hresult: i32 },
    EventsNotFiring,
    DriverResetRequest,
    DriverResetLoop,
    DriverOverload,
    RtStalled,
    AsioFloatOnly,
    NegotiationFailed(NegotiateError),
    DecodeError(String),
    DecodePanic(String),
    IoError(String),
    BackendError(String),
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => write!(f, "operation is not supported by this backend"),
            Self::VolumeLocked => write!(f, "hardware volume is locked at 100% (0 dB)"),
            Self::FormatNotSupported(fmt) => write!(f, "device format not supported: {fmt:?}"),
            Self::InvalidState(msg) => write!(f, "invalid output state: {msg}"),
            Self::DeviceInUse => write!(f, "audio device is already in exclusive use"),
            Self::DeviceInvalidated => write!(f, "audio device was invalidated or unplugged"),
            Self::ExclusiveDisabled => write!(f, "exclusive mode is disabled for this device"),
            Self::ServiceUnavailable => write!(f, "Windows audio service is not running"),
            Self::DriverRejected { hresult } => {
                write!(f, "driver rejected the request (HRESULT 0x{hresult:08X})")
            }
            Self::EventsNotFiring => write!(f, "driver does not signal buffer events"),
            Self::DriverResetRequest => write!(f, "driver requested a reset"),
            Self::DriverResetLoop => write!(f, "driver keeps requesting resets"),
            Self::DriverOverload => write!(f, "driver reported realtime overload"),
            Self::RtStalled => write!(f, "realtime thread failed to acknowledge within timeout"),
            Self::AsioFloatOnly => write!(f, "ASIO driver only offers float sample types"),
            Self::NegotiationFailed(e) => write!(f, "format negotiation failed: {e}"),
            Self::DecodeError(msg) => write!(f, "decode error: {msg}"),
            Self::DecodePanic(msg) => write!(f, "decoder panic caught: {msg}"),
            Self::IoError(msg) => write!(f, "I/O error: {msg}"),
            Self::BackendError(msg) => write!(f, "backend error: {msg}"),
        }
    }
}

impl std::error::Error for OutputError {}

pub trait AudioOutput: Send {
    fn backend(&self) -> BackendKind;
    fn supports(&mut self, f: &DeviceFormat) -> Result<bool, OutputError>;
    fn open(
        &mut self,
        f: &DeviceFormat,
        src: rtrb::Consumer<u8>,
        shared: Arc<OutputShared>,
        opts: OpenOptions,
    ) -> Result<(), OpenFailure>;
    fn start(&mut self) -> Result<(), OutputError>;
    fn stop(&mut self) -> Result<(), OutputError>;
    fn close(&mut self) -> Result<SessionReport, OutputError>;
    fn volume_caps(&self) -> VolumeCaps {
        VolumeCaps::default()
    }
    fn set_hardware_volume(&mut self, _db: f32) -> Result<(), OutputError> {
        Err(OutputError::VolumeLocked)
    }
    fn lossy_transport(&self) -> bool {
        false
    }
    fn device_is_wrapper(&self) -> bool {
        false
    }
}
