// SPDX-License-Identifier: GPL-3.0-or-later

use crate::wire::spec_formatting::format_rate_khz_short;
use bitmusic_engine_core::{BackendKind, DeviceFormat, Encoding, NegotiateError, OutputError};
use serde::{Deserialize, Serialize};

pub const VOLUME_WARNING_VI: &str = "Ở ASIO và Exclusive, volume Windows có thể không hạ được âm lượng nữa — kiểm tra âm lượng DAC trước khi phát";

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

#[must_use]
pub fn map_incompat(
    err: &OutputError,
    backend: BackendKind,
    device_id: Option<&str>,
) -> Option<IncompatPayload> {
    let mk = |k: &str, msg: &str, det: Vec<String>, acts: &[&str]| {
        Some(build_payload(k, msg, det, acts, backend, device_id))
    };
    match err {
        OutputError::FormatNotSupported(fmt) => {
            let spec = format_tried_device_spec(fmt);
            mk(
                "format_unsupported",
                "DAC không nhận định dạng bài này ở chế độ hiện tại.",
                vec![
                    format!("Định dạng đã thử: {spec}"),
                    "HRESULT: 0x88890008 (AUDCLNT_E_UNSUPPORTED_FORMAT)".into(),
                ],
                &["use_shared", "skip_track", "choose_device"],
            )
        }
        OutputError::ExclusiveDisabled => mk(
            "exclusive_disabled",
            "Windows đang tắt quyền dùng riêng thiết bị này.",
            vec!["HRESULT: 0x8889000E (AUDCLNT_E_EXCLUSIVE_MODE_NOT_ALLOWED)".into()],
            &[
                "open_sound_settings",
                "use_shared",
                "retry",
                "choose_device",
            ],
        ),
        OutputError::DeviceInUse => mk(
            "device_busy",
            "Một app khác đang giữ riêng thiết bị này.",
            vec!["HRESULT: 0x8889000A (AUDCLNT_E_DEVICE_IN_USE)".into()],
            &["retry", "use_shared", "choose_device"],
        ),
        OutputError::DeviceInvalidated => mk(
            "device_lost",
            "Thiết bị đã bị rút hoặc tắt.",
            vec!["HRESULT: 0x88890004 (AUDCLNT_E_DEVICE_INVALIDATED)".into()],
            &["choose_device", "retry"],
        ),
        OutputError::EventsNotFiring | OutputError::RtStalled => mk(
            "events_not_firing",
            "Driver nhận lệnh nhưng không phát âm thanh.",
            vec!["Watchdog thời gian thực không nhận được sự kiện bộ đệm.".into()],
            &["use_shared", "retry", "choose_device"],
        ),
        OutputError::AsioFloatOnly => mk(
            "asio_float_only",
            "Driver ASIO này chỉ nhận số thực, app không phát được.",
            vec![err.to_string()],
            &["choose_device"],
        ),
        OutputError::NegotiationFailed(neg) => match neg {
            NegotiateError::DsdRequiresExclusive | NegotiateError::DopNotEnabledForDevice => {
                let is_dsd = *neg == NegotiateError::DsdRequiresExclusive;
                let msg = if is_dsd {
                    "Bài DSD chỉ phát được ở ASIO hoặc Exclusive."
                } else {
                    "Thiết bị này chưa bật DoP nên chưa phát được DSD."
                };
                let acts: &[&str] = if is_dsd {
                    &["use_exclusive", "skip_track", "choose_device"]
                } else {
                    &["skip_track", "choose_device"]
                };
                mk("dsd_requires_exclusive", msg, vec![neg.to_string()], acts)
            }
            _ => mk(
                "format_unsupported",
                "Không tìm được định dạng phù hợp với thiết bị.",
                vec![neg.to_string()],
                &["skip_track", "choose_device"],
            ),
        },
        OutputError::DriverRejected { hresult } => {
            let u = u32::from_ne_bytes(hresult.to_ne_bytes());
            mk(
                "driver_error",
                "Driver âm thanh từ chối mở luồng phát.",
                vec![format!("HRESULT: 0x{u:08X}")],
                &["retry", "use_shared", "choose_device"],
            )
        }
        OutputError::ServiceUnavailable
        | OutputError::DriverResetLoop
        | OutputError::DriverOverload => mk(
            "driver_error",
            "Driver hoặc dịch vụ âm thanh báo lỗi.",
            vec![err.to_string()],
            &["retry", "use_shared", "choose_device"],
        ),
        OutputError::BackendError(m) => mk(
            "driver_error",
            "Thiết bị âm thanh báo lỗi.",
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
