// SPDX-License-Identifier: GPL-3.0-or-later

use crate::control::asio_probe::AsioDriverDetails;
use crate::control::driver_registry::resolve_registered_driver;
use crate::ffi::sample_type_mapping::{
    asio_sample_type_to_pcm_container, device_format_matches_asio_sample_type, map_sample_type_err,
};
use crate::rt::right_aligned_int32_packing::is_right_aligned_32bit_valid_bits;
use bitmusic_engine_core::{DeviceFormat, Encoding, OpenOptions, OutputError};

pub const KNOWN_ASIO_WRAPPER_PATTERNS: &[&str] = &[
    "ASIO4ALL*",
    "FlexASIO",
    "ASIO2WASAPI",
    "ASIO2KS",
    "KoordASIO",
    "Generic Low Latency ASIO Driver",
    "Realtek ASIO",
];

#[must_use]
pub fn is_asio_wrapper_driver(driver_name: &str) -> bool {
    let name = driver_name.trim();
    if name.is_empty() {
        return false;
    }
    for &pattern in KNOWN_ASIO_WRAPPER_PATTERNS {
        if let Some(prefix) = pattern.strip_suffix('*') {
            if name
                .get(..prefix.len())
                .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
            {
                return true;
            }
        } else if name.eq_ignore_ascii_case(pattern) {
            return true;
        }
    }
    false
}

#[must_use]
pub(crate) fn check_device_is_wrapper(
    driver_id: Option<&str>,
    cached: Option<&AsioDriverDetails>,
    has_custom_factory: bool,
) -> bool {
    if driver_id.is_some_and(is_asio_wrapper_driver) {
        return true;
    }
    if cached.is_some_and(|d| {
        is_asio_wrapper_driver(&d.driver_name_reported) || is_asio_wrapper_driver(&d.info.name)
    }) {
        return true;
    }
    if driver_id.is_some_and(|id| !id.trim_start().starts_with('{')) && cached.is_none() {
        return false;
    }
    !has_custom_factory
        && resolve_registered_driver(driver_id)
            .ok()
            .is_some_and(|d| d.is_wrapper())
}

pub(crate) fn check_asio_supports_format(
    f: &DeviceFormat,
    details: &AsioDriverDetails,
) -> Result<bool, OutputError> {
    if details.output_channels < 2 {
        return Ok(false);
    }
    match f.encoding {
        Encoding::Pcm | Encoding::Dop => {
            let (cb, vb) = asio_sample_type_to_pcm_container(details.output_sample_type)
                .map_err(|e| map_sample_type_err(e, f))?;
            if f.encoding == Encoding::Pcm
                && is_right_aligned_32bit_valid_bits(vb)
                && f.container_bytes == cb
                && f.valid_bits > vb
            {
                return Err(OutputError::FormatNotSupported(*f));
            }
            let ok = device_format_matches_asio_sample_type(f, details.output_sample_type)
                .map_err(|e| map_sample_type_err(e, f))?;
            Ok(ok && details.supported_pcm_rates.contains(&f.rate))
        }
        Encoding::NativeDsd => {
            let Some(dsd_st) = details.dsd_output_sample_type else {
                return Ok(false);
            };
            let ok = device_format_matches_asio_sample_type(f, dsd_st)
                .map_err(|_| OutputError::FormatNotSupported(*f))?;
            Ok(details.dsd_supported && ok && details.supported_dsd_rates.contains(&f.rate))
        }
    }
}

pub(crate) fn validate_asio_open_format(
    f: &DeviceFormat,
    opts: OpenOptions,
    is_wrapper: bool,
) -> Result<(), OutputError> {
    let reject_dsd = matches!(f.encoding, Encoding::Dop | Encoding::NativeDsd) && is_wrapper;
    let reject_bits =
        f.encoding == Encoding::Pcm && opts.native_bits.is_some_and(|nb| nb > f.valid_bits);
    if reject_dsd || reject_bits {
        return Err(OutputError::FormatNotSupported(*f));
    }
    Ok(())
}
