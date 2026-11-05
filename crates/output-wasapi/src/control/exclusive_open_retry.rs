// SPDX-License-Identifier: GPL-3.0-or-later

//! Control-thread bounded retry logic for `IAudioClient::Initialize` in WASAPI Exclusive mode:
//! - `AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED`: 1 retry with HD Audio 128-byte aligned period from `GetBufferSize`.
//! - `AUDCLNT_E_INVALID_DEVICE_PERIOD` / `AUDCLNT_E_BUFFER_SIZE_ERROR` /
//!   `AUDCLNT_E_BUFDURATION_PERIOD_NOT_EQUAL`: 1 retry with `default_period` from `GetDevicePeriod`.
//! - `AUDCLNT_E_DEVICE_IN_USE`: up to 3 retries with `1 ms -> 10 ms -> 100 ms` backoff.

use crate::control::device_enumeration::map_wasapi_error;
use crate::control::exclusive_endpoint_seam::ExclusiveEndpoint;
use crate::control::exclusive_format::{
    device_format_to_wave_format, probe_endpoint_exclusive_format,
};
use bitmusic_engine_core::{
    Candidate, DeviceFormat, NegotiateCtx, OutputError, SourceFormat, negotiate,
};
use std::time::Duration;
use wasapi::{WasapiError, WaveFormat};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_BUFDURATION_PERIOD_NOT_EQUAL, AUDCLNT_E_BUFFER_SIZE_ERROR,
    AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, AUDCLNT_E_DEVICE_IN_USE, AUDCLNT_E_INVALID_DEVICE_PERIOD,
};

/// Backoff delays in milliseconds for `AUDCLNT_E_DEVICE_IN_USE` retries during exclusive open.
pub const DEVICE_IN_USE_BACKOFF_MS: [u64; 3] = [1, 10, 100];

/// Converts a buffer frame count at `rate` Hz into 100-nanosecond `REFERENCE_TIME` (`hns`) units.
#[must_use]
pub const fn frames_to_hns(frames: u32, rate: u32) -> i64 {
    let r = if rate == 0 { 1 } else { rate as u64 };
    ((frames as u64 * 10_000_000 + r / 2) / r) as i64
}

/// Outcome of a successful exclusive-mode endpoint initialization.
#[derive(Debug, Clone)]
pub struct InitializedExclusive {
    pub wave_format: WaveFormat,
    pub period_hns: i64,
    pub buffer_frames: u32,
}

/// Probes `fmt` and initializes `endpoint` in event-driven Exclusive mode with bounded retries.
pub fn open_exclusive_with_retry<E: ExclusiveEndpoint>(
    endpoint: &mut E,
    fmt: &DeviceFormat,
    override_period_hns: Option<i64>,
) -> Result<InitializedExclusive, OutputError> {
    let wf_req = device_format_to_wave_format(fmt)?;
    let Some(wf_actual) = probe_endpoint_exclusive_format(endpoint, Some(fmt), &wf_req, true)?
    else {
        return Err(OutputError::FormatNotSupported(*fmt));
    };

    let (def_period, min_period) = endpoint
        .get_device_period()
        .map_err(|e| map_wasapi_error(e, Some(fmt)))?;
    let mut period_hns = override_period_hns.unwrap_or(def_period).max(min_period);
    let mut in_use_retries = 0usize;
    let mut aligned_retried = false;
    let mut default_period_retried = false;

    loop {
        match endpoint.initialize_exclusive(&wf_actual, period_hns) {
            Ok(()) => {
                let buffer_frames = endpoint
                    .get_buffer_size()
                    .map_err(|e| map_wasapi_error(e, Some(fmt)))?;
                return Ok(InitializedExclusive {
                    wave_format: wf_actual,
                    period_hns,
                    buffer_frames,
                });
            }
            Err(WasapiError::Windows(ref werr)) if werr.code() == AUDCLNT_E_DEVICE_IN_USE => {
                let Some(&backoff_ms) = DEVICE_IN_USE_BACKOFF_MS.get(in_use_retries) else {
                    return Err(OutputError::DeviceInUse);
                };
                in_use_retries += 1;
                endpoint.sleep_backoff(Duration::from_millis(backoff_ms));
                endpoint
                    .recreate_client()
                    .map_err(|e| map_wasapi_error(e, Some(fmt)))?;
            }
            Err(WasapiError::Windows(ref werr))
                if werr.code() == AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED && !aligned_retried =>
            {
                aligned_retried = true;
                let aligned_frames = endpoint
                    .get_buffer_size()
                    .map_err(|e| map_wasapi_error(e, Some(fmt)))?;
                period_hns = frames_to_hns(aligned_frames, fmt.rate);
                endpoint
                    .recreate_client()
                    .map_err(|e| map_wasapi_error(e, Some(fmt)))?;
            }
            Err(WasapiError::Windows(ref werr))
                if matches!(
                    werr.code(),
                    AUDCLNT_E_INVALID_DEVICE_PERIOD
                        | AUDCLNT_E_BUFFER_SIZE_ERROR
                        | AUDCLNT_E_BUFDURATION_PERIOD_NOT_EQUAL
                ) && !default_period_retried =>
            {
                default_period_retried = true;
                period_hns = def_period;
                endpoint
                    .recreate_client()
                    .map_err(|e| map_wasapi_error(e, Some(fmt)))?;
            }
            Err(other) => return Err(map_wasapi_error(other, Some(fmt))),
        }
    }
}

/// Negotiates the first supported `Candidate` for `src` against `endpoint`.
pub fn negotiate_on_endpoint<E: ExclusiveEndpoint>(
    src: &SourceFormat,
    ctx: &NegotiateCtx,
    endpoint: &E,
) -> Result<Candidate, OutputError> {
    let cands = negotiate(src, ctx).map_err(|e| OutputError::BackendError(e.to_string()))?;
    let mut last_fmt: Option<DeviceFormat> = None;
    for cand in cands {
        last_fmt = Some(cand.format);
        let wf = device_format_to_wave_format(&cand.format)?;
        if probe_endpoint_exclusive_format(endpoint, Some(&cand.format), &wf, true)?.is_some() {
            return Ok(cand);
        }
    }
    Err(last_fmt.map_or(OutputError::Unsupported, OutputError::FormatNotSupported))
}
