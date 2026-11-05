// SPDX-License-Identifier: GPL-3.0-or-later

//! Vietnamese localization helper for `OutputError`.

use bitmusic_engine_core::{NegotiateError, OutputError};

#[must_use]
pub fn translate_output_error(err: &OutputError) -> String {
    match err {
        OutputError::NegotiationFailed(NegotiateError::DsdRequiresExclusive) => {
            "Nguồn DSD yêu cầu chế độ độc quyền (Exclusive) — không thể phát qua WASAPI Shared hoặc driver trung gian.".to_string()
        }
        OutputError::NegotiationFailed(NegotiateError::DopNotEnabledForDevice) => {
            "Thiết bị chưa được bật tùy chọn DoP (DSD over PCM) trong cài đặt.".to_string()
        }
        OutputError::NegotiationFailed(e) => {
            format!("Không thể thương lượng định dạng đầu ra: {e}")
        }
        OutputError::DeviceInUse => {
            "Thiết bị đang bị ứng dụng khác giữ độc quyền (DeviceBusy / Exclusive). Không chuyển sang Shared mode.".to_string()
        }
        OutputError::ExclusiveDisabled => {
            "Chế độ độc quyền (Exclusive Mode) bị tắt trong cài đặt Sound của Windows cho thiết bị này.".to_string()
        }
        OutputError::ServiceUnavailable => {
            "Dịch vụ Windows Audio (Audiosrv) hiện không hoạt động.".to_string()
        }
        OutputError::DriverRejected { hresult } => {
            let u = u32::from_ne_bytes(hresult.to_ne_bytes());
            format!("Driver âm thanh từ chối mở luồng độc quyền (HRESULT 0x{u:08X}).")
        }
        OutputError::EventsNotFiring => {
            "Thiết bị không phát tín hiệu sự kiện bộ đệm (event-driven buffer events not firing).".to_string()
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
        OutputError::DriverResetLoop => {
            "Driver yêu cầu khởi tạo lại liên tục (Reset Loop > 3 lần trong 10 giây); đã dừng phát.".to_string()
        }
        OutputError::DriverOverload => "Driver báo quá tải luồng thời gian thực.".to_string(),
        OutputError::RtStalled => "Luồng thời gian thực (RT) không phản hồi.".to_string(),
        OutputError::AsioFloatOnly => {
            "Driver ASIO chỉ hỗ trợ mẫu số thực (float), vi phạm đường truyền số nguyên bit-perfect.".to_string()
        }
        OutputError::DecodeError(m) => format!("Lỗi giải mã tệp âm thanh: {m}"),
        OutputError::DecodePanic(m) => format!("Bộ giải mã gặp lỗi nghiêm trọng: {m}"),
        OutputError::IoError(m) => format!("Lỗi đọc/ghi tệp âm thanh: {m}"),
        OutputError::InvalidState(m) => format!("Trạng thái không hợp lệ: {m}"),
        OutputError::Unsupported => "Định dạng hoặc thao tác không được hỗ trợ.".to_string(),
        OutputError::BackendError(m) => format!("Lỗi backend âm thanh: {m}"),
    }
}
