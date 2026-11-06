// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::{NegotiateError, OutputError};
use std::fmt::Display;
use std::path::Path;

pub const ERROR_DETAIL_SEPARATOR: char = '\u{1F}';

#[must_use]
pub fn sanitize_error_detail(detail: &str) -> String {
    let flat: String = detail
        .chars()
        .map(|c| match c {
            '\r' | '\n' | ERROR_DETAIL_SEPARATOR => ' ',
            other => other,
        })
        .collect();
    flat.trim().to_string()
}

#[must_use]
pub fn with_error_detail(main: &str, detail: impl Display) -> String {
    let detail = sanitize_error_detail(&detail.to_string());
    if detail.is_empty() {
        main.to_string()
    } else {
        format!("{main}{ERROR_DETAIL_SEPARATOR}{detail}")
    }
}

#[must_use]
pub fn display_file_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    )
}

#[must_use]
pub fn translate_output_error(err: &OutputError) -> String {
    match err {
        OutputError::NegotiationFailed(NegotiateError::DsdRequiresExclusive) => with_error_detail(
            "Bài DSD chỉ phát được ở ASIO hoặc Exclusive.",
            "DsdRequiresExclusive",
        ),
        OutputError::NegotiationFailed(NegotiateError::DopNotEnabledForDevice) => {
            with_error_detail(
                "Thiết bị này chưa bật DoP nên chưa phát được DSD.",
                "DopNotEnabledForDevice",
            )
        }
        OutputError::NegotiationFailed(e) => {
            with_error_detail("Không tìm được định dạng phù hợp với thiết bị.", e)
        }
        OutputError::DeviceInUse => {
            with_error_detail("Một app khác đang giữ riêng thiết bị này.", "DeviceInUse")
        }
        OutputError::ExclusiveDisabled => with_error_detail(
            "Windows đang tắt quyền dùng riêng thiết bị này.",
            "ExclusiveDisabled",
        ),
        OutputError::ServiceUnavailable => with_error_detail(
            "Dịch vụ âm thanh của Windows đang tắt, hãy khởi động lại máy.",
            "ServiceUnavailable (Audiosrv)",
        ),
        OutputError::DriverRejected { hresult } => {
            let u = u32::from_ne_bytes(hresult.to_ne_bytes());
            with_error_detail(
                "Driver âm thanh từ chối mở luồng phát.",
                format!("HRESULT 0x{u:08X}"),
            )
        }
        OutputError::EventsNotFiring => with_error_detail(
            "Driver nhận lệnh nhưng không phát âm thanh.",
            "EventsNotFiring",
        ),
        OutputError::DeviceInvalidated => {
            with_error_detail("Thiết bị đã bị rút hoặc tắt.", "DeviceInvalidated")
        }
        OutputError::FormatNotSupported(fmt) => with_error_detail(
            "Thiết bị không nhận định dạng của bài này.",
            format!("{} Hz, {:?}", fmt.rate, fmt.encoding),
        ),
        OutputError::VolumeLocked => with_error_detail("Chỉnh âm lượng trên DAC.", "VolumeLocked"),
        OutputError::DriverResetRequest => with_error_detail(
            "Driver vừa đổi cài đặt, app đang mở lại thiết bị.",
            "DriverResetRequest",
        ),
        OutputError::DriverResetLoop => with_error_detail(
            "Driver liên tục khởi động lại nên app đã dừng phát.",
            "DriverResetLoop (> 3 lần / 10 giây)",
        ),
        OutputError::DriverOverload => with_error_detail(
            "Driver báo quá tải, thử đóng bớt app nặng.",
            "DriverOverload",
        ),
        OutputError::RtStalled => {
            with_error_detail("Phát nhạc bị treo, hãy bấm phát lại.", "RtStalled")
        }
        OutputError::AsioFloatOnly => with_error_detail(
            "Driver ASIO này chỉ nhận số thực, app không phát được.",
            "AsioFloatOnly",
        ),
        OutputError::DecodeError(m) | OutputError::DecodePanic(m) => {
            with_error_detail("Không đọc được file này, có thể file bị hỏng.", m)
        }
        OutputError::IoError(m) => {
            with_error_detail("Không đọc được file, hãy kiểm tra ổ đĩa hoặc thư mục.", m)
        }
        OutputError::InvalidState(m) => with_error_detail("Trình phát đang bận, hãy thử lại.", m),
        OutputError::Unsupported => with_error_detail(
            "Thao tác hoặc định dạng này chưa được hỗ trợ.",
            "Unsupported",
        ),
        OutputError::BackendError(m) => with_error_detail("Thiết bị âm thanh báo lỗi.", m),
    }
}
