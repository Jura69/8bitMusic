// SPDX-License-Identifier: GPL-3.0-or-later

//! Vietnamese localization helper for `OutputError`.

use bitmusic_engine_core::OutputError;

#[must_use]
pub fn translate_output_error(err: &OutputError) -> String {
    match err {
        OutputError::DeviceInUse => {
            "Thiết bị đang bị ứng dụng khác giữ độc quyền (DeviceBusy / Exclusive). Không chuyển sang Shared mode.".to_string()
        }
        OutputError::DeviceInvalidated => {
            "Thiết bị âm thanh (DAC) đã bị rút hoặc ngắt kết nối.".to_string()
        }
        OutputError::FormatNotSupported(fmt) => {
            format!(
                "Thiết bị không hỗ trợ định dạng yêu cầu ({} Hz, {:?}).",
                fmt.rate, fmt.encoding
            )
        }
        OutputError::VolumeLocked => {
            "Volume phần cứng khóa ở 100% (0 dB) — chỉnh trên DAC/amp.".to_string()
        }
        OutputError::DriverResetRequest => {
            "Driver yêu cầu khởi tạo lại (Reset Request).".to_string()
        }
        OutputError::DriverOverload => "Driver báo quá tải luồng thời gian thực.".to_string(),
        OutputError::RtStalled => "Luồng thời gian thực (RT) không phản hồi.".to_string(),
        OutputError::DecodeError(m) => format!("Lỗi giải mã tệp âm thanh: {m}"),
        OutputError::DecodePanic(m) => format!("Bộ giải mã gặp lỗi nghiêm trọng: {m}"),
        OutputError::IoError(m) => format!("Lỗi đọc/ghi tệp âm thanh: {m}"),
        OutputError::InvalidState(m) => format!("Trạng thái không hợp lệ: {m}"),
        OutputError::Unsupported => "Định dạng hoặc thao tác không được hỗ trợ.".to_string(),
        OutputError::BackendError(m) => format!("Lỗi backend âm thanh: {m}"),
    }
}
