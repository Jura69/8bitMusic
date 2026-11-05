// SPDX-License-Identifier: GPL-3.0-or-later

//! Single source of truth for mapping `OutputError` into `IncompatPayload` (`map_incompat`).
//! Used by both synchronous command results (`EngineHandle::record_command_result`) and the
//! asynchronous 20 ms playback ticker (`playback_ticker::emit_player_events`).

use crate::wire::spec_formatting::format_rate_khz_short;
use bitmusic_engine_core::{BackendKind, DeviceFormat, Encoding, NegotiateError, OutputError};
use serde::{Deserialize, Serialize};

pub const VOLUME_WARNING_VI: &str =
    "Exclusive bỏ qua âm lượng Windows — kiểm tra âm lượng trên DAC trước khi phát";

/// Prompt shown when a previously disconnected playback device is re-attached (`Added`/`Active`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconnectPromptDto {
    pub device_id: String,
    pub device_name: String,
    pub label_vi: String,
}

impl ReconnectPromptDto {
    #[must_use]
    pub fn new(device_id: impl Into<String>, device_name: impl Into<String>) -> Self {
        let (device_id, device_name) = (device_id.into(), device_name.into());
        let label_vi = format!("Phát tiếp trên {device_name}");
        Self {
            device_id,
            device_name,
            label_vi,
        }
    }
}

/// Structured incompatibility payload for `IncompatibilityDialog.svelte`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IncompatPayload {
    pub kind: String,
    pub message_vi: String,
    pub details: Vec<String>,
    pub actions: Vec<String>,
    pub device_id: Option<String>,
    pub volume_warning_vi: String,
}

#[must_use]
pub fn format_tried_device_spec(fmt: &DeviceFormat) -> String {
    let (rate, ch, vb, cb) = (
        format_rate_khz_short(fmt.rate),
        fmt.channels,
        fmt.valid_bits,
        fmt.container_bytes,
    );
    match fmt.encoding {
        Encoding::Pcm => format!("PCM {vb}-bit ({cb}B) / {rate} kHz / {ch} kênh"),
        Encoding::Dop => format!("DoP {vb}-bit / {rate} kHz / {ch} kênh"),
        Encoding::NativeDsd => format!("Native DSD ({rate} kHz) / {ch} kênh"),
    }
}

fn filter_action_for_backend(action: &str, backend: BackendKind) -> bool {
    match action {
        "use_shared" => backend == BackendKind::WasapiExclusive,
        "use_exclusive" => backend == BackendKind::WasapiShared,
        "open_sound_settings" => backend != BackendKind::Asio,
        _ => true,
    }
}

fn build_payload(
    kind: &str,
    message_vi: impl Into<String>,
    details: Vec<String>,
    actions: &[&str],
    backend: BackendKind,
    device_id: Option<&str>,
) -> IncompatPayload {
    let filtered = actions
        .iter()
        .copied()
        .filter(|a| filter_action_for_backend(a, backend))
        .map(str::to_owned)
        .collect();
    IncompatPayload {
        kind: kind.to_string(),
        message_vi: message_vi.into(),
        details,
        actions: filtered,
        device_id: device_id.map(str::to_owned),
        volume_warning_vi: VOLUME_WARNING_VI.to_string(),
    }
}

/// Single mapper turning an `OutputError` and effective `BackendKind` into an `Option<IncompatPayload>`.
#[must_use]
pub fn map_incompat(
    err: &OutputError,
    backend: BackendKind,
    device_id: Option<&str>,
) -> Option<IncompatPayload> {
    let mk = |k: &str, msg: String, det: Vec<String>, acts: &[&str]| {
        Some(build_payload(k, msg, det, acts, backend, device_id))
    };
    match err {
        OutputError::FormatNotSupported(fmt) => {
            let spec = format_tried_device_spec(fmt);
            mk(
                "format_unsupported",
                format!("Thiết bị đầu ra không hỗ trợ định dạng {spec} ở chế độ hiện tại."),
                vec![
                    format!("Định dạng đã thử: {spec}"),
                    "HRESULT: 0x88890008 (AUDCLNT_E_UNSUPPORTED_FORMAT)".into(),
                ],
                &["use_shared", "skip_track", "choose_device"],
            )
        }
        OutputError::ExclusiveDisabled => mk(
            "exclusive_disabled",
            "Chế độ độc quyền (Exclusive Mode) đang bị tắt trong cài đặt âm thanh Windows cho thiết bị này.".into(),
            vec!["HRESULT: 0x8889000E (AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED)".into()],
            &["open_sound_settings", "use_shared", "retry", "choose_device"],
        ),
        OutputError::DeviceInUse => mk(
            "device_busy",
            "Thiết bị đang bận hoặc bị ứng dụng khác chiếm quyền độc quyền.".into(),
            vec!["HRESULT: 0x8889000A (AUDCLNT_E_DEVICE_IN_USE)".into()],
            &["retry", "use_shared", "choose_device"],
        ),
        OutputError::DeviceInvalidated => mk(
            "device_lost",
            "Thiết bị đã ngắt kết nối.".into(),
            vec!["HRESULT: 0x88890004 (AUDCLNT_E_DEVICE_INVALIDATED)".into()],
            &["choose_device", "retry"],
        ),
        OutputError::EventsNotFiring | OutputError::RtStalled => mk(
            "events_not_firing",
            "Driver không phát tín hiệu sự kiện bộ đệm (event-driven buffer events not firing).".into(),
            vec!["Watchdog thời gian thực không nhận được sự kiện bộ đệm.".into()],
            &["use_shared", "retry", "choose_device"],
        ),
        OutputError::AsioFloatOnly => mk(
            "asio_float_only",
            "Driver ASIO chỉ báo hỗ trợ mẫu số thực (float), vi phạm đường truyền số nguyên bit-perfect.".into(),
            vec![err.to_string()],
            &["choose_device"],
        ),
        OutputError::NegotiationFailed(neg) => match neg {
            NegotiateError::DsdRequiresExclusive | NegotiateError::DopNotEnabledForDevice => {
                let is_dsd = *neg == NegotiateError::DsdRequiresExclusive;
                let msg = if is_dsd {
                    "Nguồn DSD yêu cầu chế độ độc quyền (Exclusive) — không thể phát qua WASAPI Shared hoặc driver trung gian để tránh tiếng ồn trắng."
                } else {
                    "Thiết bị chưa được bật tùy chọn DoP (DSD over PCM) trong cài đặt."
                };
                let acts: &[&str] = if is_dsd {
                    &["use_exclusive", "skip_track", "choose_device"]
                } else {
                    &["skip_track", "choose_device"]
                };
                mk("dsd_requires_exclusive", msg.into(), vec![neg.to_string()], acts)
            }
            _ => mk(
                "format_unsupported",
                format!("Không thể thương lượng định dạng đầu ra: {neg}"),
                vec![neg.to_string()],
                &["skip_track", "choose_device"],
            ),
        },
        OutputError::DriverRejected { hresult } => {
            let u = u32::from_ne_bytes(hresult.to_ne_bytes());
            mk(
                "driver_error",
                format!("Driver âm thanh từ chối mở luồng (HRESULT 0x{u:08X})."),
                vec![format!("HRESULT: 0x{u:08X}")],
                &["retry", "use_shared", "choose_device"],
            )
        }
        OutputError::ServiceUnavailable
        | OutputError::DriverResetLoop
        | OutputError::DriverOverload => mk(
            "driver_error",
            format!("Lỗi driver hoặc dịch vụ âm thanh: {err}"),
            vec![err.to_string()],
            &["retry", "use_shared", "choose_device"],
        ),
        OutputError::BackendError(m) => mk(
            "driver_error",
            format!("Lỗi thiết bị đầu ra: {m}"),
            vec![m.clone()],
            &["retry", "use_shared", "choose_device"],
        ),
        OutputError::Unsupported
        | OutputError::VolumeLocked
        | OutputError::InvalidState(_)
        | OutputError::DriverResetRequest
        | OutputError::DecodeError(_)
        | OutputError::DecodePanic(_)
        | OutputError::IoError(_) => None,
    }
}
