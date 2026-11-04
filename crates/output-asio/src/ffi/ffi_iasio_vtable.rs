// SPDX-License-Identifier: GPL-3.0-or-later

//! Minimal custom COM `IASIO` vtable and C struct FFI declarations for 64-bit Windows.
//! Derived from Steinberg ASIO SDK 2.3.4 (`common/asio.h`, `common/iasiodrv.h`) under GPLv3.

#[cfg(not(target_arch = "x86_64"))]
compile_error!("bitmusic-output-asio only supports x86_64 Windows ABI");

use core::ffi::c_void;

pub type AsioBool = i32;
pub type AsioError = i32;
pub type AsioSampleType = i32;
pub type AsioSampleRate = f64;

pub const ASIO_FALSE: AsioBool = 0;
pub const ASIO_TRUE: AsioBool = 1;
pub const ASE_OK: AsioError = 0;
pub const ASE_SUCCESS: AsioError = 0x3f48_47a0;
pub const ASE_NOT_PRESENT: AsioError = -1000;

#[expect(non_upper_case_globals, reason = "ASIO SDK names kept verbatim")]
pub mod sample_types {
    use super::AsioSampleType;
    pub const ASIOSTInt16LSB: AsioSampleType = 16;
    pub const ASIOSTInt24LSB: AsioSampleType = 17;
    pub const ASIOSTInt32LSB: AsioSampleType = 18;
    pub const ASIOSTFloat32LSB: AsioSampleType = 19;
    pub const ASIOSTFloat64LSB: AsioSampleType = 20;
    pub const ASIOSTInt32LSB16: AsioSampleType = 24;
    pub const ASIOSTInt32LSB18: AsioSampleType = 25;
    pub const ASIOSTInt32LSB20: AsioSampleType = 26;
    pub const ASIOSTInt32LSB24: AsioSampleType = 27;
    pub const ASIOSTDSDInt8LSB1: AsioSampleType = 31;
    pub const ASIOSTDSDInt8MSB1: AsioSampleType = 33;
    pub const ASIOSTDSDInt8NER8: AsioSampleType = 40;
    pub const ASIOST_DSD_INT8_LSB1: AsioSampleType = ASIOSTDSDInt8LSB1;
    pub const ASIOST_DSD_INT8_MSB1: AsioSampleType = ASIOSTDSDInt8MSB1;
    pub const ASIOST_DSD_INT8_NER8: AsioSampleType = ASIOSTDSDInt8NER8;
}
pub use sample_types::*;

#[expect(non_upper_case_globals, reason = "ASIO SDK names kept verbatim")]
pub mod selectors {
    pub const kAsioSetIoFormat: i32 = 0x2311_1961;
    pub const kAsioGetIoFormat: i32 = 0x2311_1983;
    pub const kAsioCanDoIoFormat: i32 = 0x2311_2004;
    pub const kASIOPCMFormat: i32 = 0;
    pub const kASIODSDFormat: i32 = 1;
    pub const K_ASIO_SET_IO_FORMAT: i32 = kAsioSetIoFormat;
    pub const K_ASIO_GET_IO_FORMAT: i32 = kAsioGetIoFormat;
    pub const K_ASIO_CAN_DO_IO_FORMAT: i32 = kAsioCanDoIoFormat;
    pub const ASIO_IO_FORMAT_PCM: i32 = kASIOPCMFormat;
    pub const ASIO_IO_FORMAT_DSD: i32 = kASIODSDFormat;
    pub const kAsioSelectorSupported: i32 = 1;
    pub const kAsioEngineVersion: i32 = 2;
    pub const kAsioResetRequest: i32 = 3;
    pub const kAsioBufferSizeChange: i32 = 4;
    pub const kAsioResyncRequest: i32 = 5;
    pub const kAsioLatenciesChanged: i32 = 6;
    pub const kAsioSupportsTimeInfo: i32 = 7;
    pub const kAsioSupportsTimeCode: i32 = 8;
    pub const kAsioOverload: i32 = 13;
}
pub use selectors::*;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AsioSamples {
    pub hi: u32,
    pub lo: u32,
}
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AsioTimeStamp {
    pub hi: u32,
    pub lo: u32,
}
#[repr(C)]
#[derive(Debug, Clone, Copy)]
pub struct AsioBufferInfo {
    pub is_input: AsioBool,
    pub channel_num: i32,
    pub buffers: [*mut c_void; 2],
}
#[repr(C)]
#[derive(Debug, Clone, Copy, Default)]
pub struct AsioChannelInfo {
    pub channel: i32,
    pub is_input: AsioBool,
    pub is_active: AsioBool,
    pub channel_group: i32,
    pub sample_type: AsioSampleType,
    pub name: [u8; 32],
}
#[repr(C, packed(4))]
#[derive(Debug, Clone, Copy)]
pub struct AsioTimeInfo {
    pub speed: f64,
    pub system_time: AsioTimeStamp,
    pub sample_position: AsioSamples,
    pub sample_rate: AsioSampleRate,
    pub flags: u32,
    pub reserved: [u8; 12],
}
#[repr(C, packed(4))]
#[derive(Debug, Clone, Copy)]
pub struct AsioTimeCode {
    pub speed: f64,
    pub time_code_samples: AsioSamples,
    pub flags: u32,
    pub future: [u8; 64],
}
#[repr(C, packed(4))]
#[derive(Debug, Clone, Copy)]
pub struct AsioTime {
    pub reserved: [i32; 4],
    pub time_info: AsioTimeInfo,
    pub time_code: AsioTimeCode,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AsioCallbacks {
    pub buffer_switch: unsafe extern "C" fn(double_buffer_index: i32, direct_process: AsioBool),
    pub sample_rate_did_change: unsafe extern "C" fn(s_rate: AsioSampleRate),
    pub asio_message:
        unsafe extern "C" fn(selector: i32, value: i32, message: *mut c_void, opt: *mut f64) -> i32,
    pub buffer_switch_time_info:
        unsafe extern "C" fn(params: *mut AsioTime, index: i32, direct: AsioBool) -> *mut AsioTime,
}
#[repr(C)]
#[derive(Clone, Copy)]
pub struct AsioIoFormat {
    pub format_type: i32,
    pub future: [u8; 508],
}
pub type ASIOIoFormat = AsioIoFormat;
impl AsioIoFormat {
    #[must_use]
    pub const fn new(format_type: i32) -> Self {
        Self {
            format_type,
            future: [0u8; 508],
        }
    }
}
#[repr(C)]
pub struct IAsio {
    pub lp_vtbl: *const IAsioVtable,
}

type QueryIfFn = unsafe extern "system" fn(*mut IAsio, *const c_void, *mut *mut c_void) -> i32;
type BufSizeFn =
    unsafe extern "system" fn(*mut IAsio, *mut i32, *mut i32, *mut i32, *mut i32) -> AsioError;
type SamplePosFn =
    unsafe extern "system" fn(*mut IAsio, *mut AsioSamples, *mut AsioTimeStamp) -> AsioError;
type CreateBufFn = unsafe extern "system" fn(
    *mut IAsio,
    *mut AsioBufferInfo,
    i32,
    i32,
    *const AsioCallbacks,
) -> AsioError;

#[repr(C)]
#[derive(Clone, Copy)]
pub struct IAsioVtable {
    pub query_interface: QueryIfFn,
    pub add_ref: unsafe extern "system" fn(*mut IAsio) -> u32,
    pub release: unsafe extern "system" fn(*mut IAsio) -> u32,
    pub init: unsafe extern "system" fn(*mut IAsio, *mut c_void) -> AsioBool,
    pub get_driver_name: unsafe extern "system" fn(*mut IAsio, *mut u8),
    pub get_driver_version: unsafe extern "system" fn(*mut IAsio) -> i32,
    pub get_error_message: unsafe extern "system" fn(*mut IAsio, *mut u8),
    pub start: unsafe extern "system" fn(*mut IAsio) -> AsioError,
    pub stop: unsafe extern "system" fn(*mut IAsio) -> AsioError,
    pub get_channels: unsafe extern "system" fn(*mut IAsio, *mut i32, *mut i32) -> AsioError,
    pub get_latencies: unsafe extern "system" fn(*mut IAsio, *mut i32, *mut i32) -> AsioError,
    pub get_buffer_size: BufSizeFn,
    pub can_sample_rate: unsafe extern "system" fn(*mut IAsio, AsioSampleRate) -> AsioError,
    pub get_sample_rate: unsafe extern "system" fn(*mut IAsio, *mut AsioSampleRate) -> AsioError,
    pub set_sample_rate: unsafe extern "system" fn(*mut IAsio, AsioSampleRate) -> AsioError,
    pub get_clock_sources:
        unsafe extern "system" fn(*mut IAsio, *mut c_void, *mut i32) -> AsioError,
    pub set_clock_source: unsafe extern "system" fn(*mut IAsio, i32) -> AsioError,
    pub get_sample_position: SamplePosFn,
    pub get_channel_info: unsafe extern "system" fn(*mut IAsio, *mut AsioChannelInfo) -> AsioError,
    pub create_buffers: CreateBufFn,
    pub dispose_buffers: unsafe extern "system" fn(*mut IAsio) -> AsioError,
    pub control_panel: unsafe extern "system" fn(*mut IAsio) -> AsioError,
    pub future: unsafe extern "system" fn(*mut IAsio, i32, *mut c_void) -> AsioError,
    pub output_ready: unsafe extern "system" fn(*mut IAsio) -> AsioError,
}

#[must_use]
pub fn read_bounded_cstr(bytes: &[u8]) -> String {
    let len = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..len]).into_owned()
}
