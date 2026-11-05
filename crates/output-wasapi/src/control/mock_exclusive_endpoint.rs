// SPDX-License-Identifier: GPL-3.0-or-later

//! Deterministic mock implementation of `ExclusiveEndpoint` modeling Windows audio hardware
//! profiles (XI1, Realtek HDA `24-in-32`, 7.1 surround, `WAVEFORMATEX`, Bluetooth, and retries).

use crate::control::device_enumeration::wasapi_error_from_hresult;
use crate::control::endpoint_transport_kind::{EndpointTransportKind, classify_endpoint_transport};
use crate::control::exclusive_endpoint_seam::ExclusiveEndpoint;
use bitmusic_engine_core::{OutputError, VolumeCaps, clamp_hardware_volume, decide_volume_caps};
use std::cell::RefCell;
use std::collections::VecDeque;
use std::time::Duration;
use wasapi::{WasapiError, WaveFormat};
use windows::Win32::Media::Audio::{
    AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED, AUDCLNT_E_UNSUPPORTED_FORMAT,
};
use windows::Win32::Media::KernelStreaming::WAVE_FORMAT_EXTENSIBLE;

#[derive(Debug, Clone, Copy)]
struct FormatRule {
    store_bits: u16,
    valid_bits: u16,
    require_wfex_tag: bool,
    required_mask: Option<u32>,
}

/// Deterministic mock `ExclusiveEndpoint` for CI/offline testing without physical audio hardware.
#[derive(Debug, Clone)]
pub struct MockExclusiveEndpoint {
    accepted: Vec<FormatRule>,
    probe_hresult: Option<i32>,
    pub default_period_hns: i64,
    pub min_period_hns: i64,
    pub buffer_frames: u32,
    init_script: VecDeque<Result<(), i32>>,
    require_default_period_err: Option<i32>,
    require_aligned_period_hns: Option<i64>,
    transport: EndpointTransportKind,
    caps: VolumeCaps,
    pub probe_log: RefCell<Vec<(u16, u16, u16, u32)>>,
    pub init_periods_hns: Vec<i64>,
    pub recreate_calls: usize,
    pub backoff_sleeps_ms: Vec<u64>,
    pub volume_set_calls: Vec<f32>,
}

impl Default for MockExclusiveEndpoint {
    fn default() -> Self {
        Self {
            accepted: Vec::new(),
            probe_hresult: None,
            default_period_hns: 100_000,
            min_period_hns: 30_000,
            buffer_frames: 192,
            init_script: VecDeque::new(),
            require_default_period_err: None,
            require_aligned_period_hns: None,
            transport: EndpointTransportKind::WiredOrUsb,
            caps: VolumeCaps::default(),
            probe_log: RefCell::new(Vec::new()),
            init_periods_hns: Vec::new(),
            recreate_calls: 0,
            backoff_sleeps_ms: Vec::new(),
            volume_set_calls: Vec::new(),
        }
    }
}

impl MockExclusiveEndpoint {
    pub fn xi1() -> Self {
        Self::default()
            .accept_extensible(16, 16, None)
            .accept_extensible(24, 24, None)
            .accept_extensible(32, 32, None)
            .with_volume_range(0x1, -0.248, 0.0, 0.00195)
    }
    pub fn realtek_24_in_32_only() -> Self {
        Self::default()
            .accept_extensible(16, 16, None)
            .accept_extensible(32, 24, None)
    }
    pub fn dac_4b32_for_24bit() -> Self {
        Self::default()
            .accept_extensible(16, 16, None)
            .accept_extensible(32, 32, None)
    }
    pub fn bluetooth(enumerator: &str) -> Self {
        let mut ep = Self::default().accept_extensible(16, 16, None);
        ep.transport = classify_endpoint_transport(Some(enumerator), None);
        ep
    }
    pub fn accept_extensible(mut self, sb: u16, vb: u16, required_mask: Option<u32>) -> Self {
        self.accepted.push(FormatRule {
            store_bits: sb,
            valid_bits: vb,
            require_wfex_tag: false,
            required_mask,
        });
        self
    }
    pub fn accept_waveformatex_only(mut self, sb: u16) -> Self {
        self.accepted.push(FormatRule {
            store_bits: sb,
            valid_bits: sb,
            require_wfex_tag: true,
            required_mask: None,
        });
        self
    }
    pub fn with_probe_hresult(mut self, hresult: i32) -> Self {
        self.probe_hresult = Some(hresult);
        self
    }
    pub fn with_init_script(mut self, outcomes: impl IntoIterator<Item = Result<(), i32>>) -> Self {
        self.init_script = outcomes.into_iter().collect();
        self
    }
    pub fn with_require_default_period(mut self, err_hresult: i32) -> Self {
        self.require_default_period_err = Some(err_hresult);
        self
    }
    pub fn with_require_aligned_period(mut self, aligned_frames: u32, aligned_hns: i64) -> Self {
        (self.buffer_frames, self.require_aligned_period_hns) = (aligned_frames, Some(aligned_hns));
        self
    }
    pub fn with_volume_range(mut self, mask: u32, min_db: f32, max_db: f32, step_db: f32) -> Self {
        self.caps = decide_volume_caps(mask, min_db, max_db, step_db);
        self
    }
}

impl ExclusiveEndpoint for MockExclusiveEndpoint {
    fn is_format_supported(&self, wf: &WaveFormat) -> Result<(), WasapiError> {
        let tag = wf.wave_fmt.Format.wFormatTag;
        let (sb, vb, mask) = (
            wf.get_bitspersample(),
            wf.get_validbitspersample(),
            wf.get_dwchannelmask(),
        );
        self.probe_log.borrow_mut().push((tag, sb, vb, mask));
        if let Some(hr) = self.probe_hresult {
            return Err(wasapi_error_from_hresult(hr));
        }
        let is_ext = u32::from(tag) == WAVE_FORMAT_EXTENSIBLE;
        if self.accepted.iter().any(|r| {
            r.store_bits == sb
                && r.valid_bits == vb
                && (r.require_wfex_tag == !is_ext)
                && r.required_mask.is_none_or(|m| m == mask)
        }) {
            Ok(())
        } else {
            Err(wasapi_error_from_hresult(AUDCLNT_E_UNSUPPORTED_FORMAT.0))
        }
    }
    fn get_device_period(&self) -> Result<(i64, i64), WasapiError> {
        Ok((self.default_period_hns, self.min_period_hns))
    }
    fn get_buffer_size(&self) -> Result<u32, WasapiError> {
        Ok(self.buffer_frames)
    }
    fn initialize_exclusive(&mut self, _wf: &WaveFormat, period: i64) -> Result<(), WasapiError> {
        self.init_periods_hns.push(period);
        if let Some(step) = self.init_script.pop_front() {
            return step.map_err(wasapi_error_from_hresult);
        }
        if let Some(hr) = self.require_default_period_err
            && period < self.default_period_hns
        {
            return Err(wasapi_error_from_hresult(hr));
        }
        if self.require_aligned_period_hns.is_some_and(|a| period != a) {
            return Err(wasapi_error_from_hresult(
                AUDCLNT_E_BUFFER_SIZE_NOT_ALIGNED.0,
            ));
        }
        Ok(())
    }
    fn recreate_client(&mut self) -> Result<(), WasapiError> {
        self.recreate_calls += 1;
        Ok(())
    }
    fn sleep_backoff(&mut self, duration: Duration) {
        self.backoff_sleeps_ms.push(duration.as_millis() as u64);
    }
    fn transport_kind(&self) -> EndpointTransportKind {
        self.transport
    }
    fn volume_caps(&self) -> VolumeCaps {
        self.caps
    }
    fn set_hardware_volume(&mut self, db: f32) -> Result<f32, OutputError> {
        let clamped = clamp_hardware_volume(&self.caps, db)?;
        self.volume_set_calls.push(clamped);
        Ok(clamped)
    }
}
