// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::NotBitPerfectReason;

#[must_use]
pub fn translate_bit_perfect_reason(reason: &NotBitPerfectReason) -> String {
    match *reason {
        NotBitPerfectReason::NoActiveSession => "Chưa phát bài nào".to_string(),
        NotBitPerfectReason::NonExclusiveBackend => "Đang ở chế độ chia sẻ (Shared)".to_string(),
        NotBitPerfectReason::LossyTransport => {
            "Bluetooth nén lại âm thanh trước khi phát".to_string()
        }
        NotBitPerfectReason::UnverifiedAsioWrapper => {
            "Driver ASIO trung gian, không đảm bảo Bit-perfect".to_string()
        }
        NotBitPerfectReason::LossySource => "File nén mất dữ liệu (như MP3, AAC)".to_string(),
        NotBitPerfectReason::FloatSource => {
            "File dạng số thực (float), app phải đổi trước khi gửi".to_string()
        }
        NotBitPerfectReason::FormatMismatch => "DAC đang chạy định dạng khác với file".to_string(),
        NotBitPerfectReason::Underrun { count } => {
            format!("Âm thanh bị ngắt quãng {count} lần")
        }
        NotBitPerfectReason::SilenceInsideData { frames } => {
            format!("Có khoảng lặng chen giữa bài ({frames} mẫu)")
        }
        NotBitPerfectReason::WriteFailures { count } => {
            format!("Gửi dữ liệu tới DAC bị lỗi {count} lần")
        }
        NotBitPerfectReason::PaddingViolation { count } => {
            format!("Dữ liệu gửi tới DAC bị sai ({count} mẫu)")
        }
        NotBitPerfectReason::DopMarkerViolation { count } => {
            format!("{count} khung DSD (DoP) bị sai, DAC có thể phát tiếng ồn")
        }
        NotBitPerfectReason::EndpointVolumeAltered => {
            "Volume Windows dưới 100% đã làm giảm tín hiệu".to_string()
        }
        NotBitPerfectReason::EndpointVolumeUnverified => {
            "Chưa đọc được volume Windows của thiết bị".to_string()
        }
    }
}
