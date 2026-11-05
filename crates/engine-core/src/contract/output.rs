// SPDX-License-Identifier: GPL-3.0-or-later

use crate::contract::format::{BackendKind, DeviceFormat};
use crate::contract::negotiate::NegotiateError;
use crate::contract::output_shared::OutputShared;
pub use crate::contract::volume_caps_rules::{VolumeCaps, VolumeControlInfo, VolumeLockReason};
use std::fmt;
use std::sync::Arc;

/// Options passed to `AudioOutput::open`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OpenOptions {
    pub hash_tap: bool,
    /// Bit-depth gốc của nguồn PCM (`Some(16 | 24 | 32)`) để `HashTap` đưa container `4B/32`
    /// về bit-depth gốc; `None` thì dùng `DeviceFormat::valid_bits`.
    pub native_bits: Option<u8>,
}

/// Returned when `AudioOutput::open` fails, returning ownership of the ring `Consumer<u8>`.
#[derive(Debug)]
pub struct OpenFailure {
    pub error: OutputError,
    pub consumer: rtrb::Consumer<u8>,
}

/// Verification report emitted by `HashTap` at the end of a session or flush segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TapReport {
    /// MD5 over samples unpacked to their native bit-depth (PCM) or canonical DSD byte stream.
    pub md5_native: [u8; 16],
    /// MD5 đúng byte DỮ LIỆU đã ghi vào driver (gồm marker DoP và byte đệm), không gồm im lặng do engine chèn.
    pub md5_device_raw: [u8; 16],
    /// Total non-silence audio data frames committed.
    pub data_frames: u64,
    /// Count of padding bytes in `4B/32` or DoP containers that were non-zero.
    pub padding_violations: u64,
    /// Count of DoP frames whose marker byte failed the alternating `0x05`/`0xFA` sequence.
    pub marker_violations: u64,
    /// Count of silence frames inserted between two data frames (must be `0` for gapless/bit-perfect).
    pub silence_inside_data: u64,
}

/// Final report returned by `AudioOutput::close`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SessionReport {
    pub tap: Option<TapReport>,
}

/// Typed error for audio output backends and decode pipeline operations.
#[derive(Debug, Clone, PartialEq)]
pub enum OutputError {
    Unsupported,
    VolumeLocked,
    FormatNotSupported(DeviceFormat),
    InvalidState(&'static str),
    DeviceInUse,
    DeviceInvalidated,
    /// Windows blocks exclusive mode for this endpoint (`AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED`).
    ExclusiveDisabled,
    /// Windows audio service is not running (`AUDCLNT_E_SERVICE_NOT_RUNNING`).
    ServiceUnavailable,
    /// Driver rejected the request with an HRESULT that maps to no other variant.
    DriverRejected {
        hresult: i32,
    },
    /// Device clock advances but the driver never signals buffer events.
    EventsNotFiring,
    DriverResetRequest,
    /// The driver requested more than the allowed number of resets in a short window.
    DriverResetLoop,
    DriverOverload,
    RtStalled,
    /// The ASIO driver only offers float sample types (`Float32LSB`/`Float64LSB`); the engine
    /// never converts to float, so the device cannot play.
    AsioFloatOnly,
    /// `negotiate` produced no candidate (typed, so the app can group it, e.g. DSD on shared).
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

/// Platform-agnostic contract implemented by all audio output backends (`FileOutput`, `NullOutput`,
/// `WasapiExclusiveOutput`, `AsioOutput`).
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
    /// `true` when the endpoint re-encodes audio with a lossy wireless codec (Bluetooth), so the
    /// bit-perfect status must report `LossyTransport` even when the device opened exclusively.
    fn lossy_transport(&self) -> bool {
        false
    }
    /// `true` when the device is a known ASIO wrapper; `negotiate` then refuses DSD.
    fn device_is_wrapper(&self) -> bool {
        false
    }
}
