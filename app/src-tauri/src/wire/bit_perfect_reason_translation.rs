// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_engine_core::NotBitPerfectReason;

#[must_use]
pub fn translate_bit_perfect_reason(reason: &NotBitPerfectReason) -> String {
    match *reason {
        NotBitPerfectReason::NoActiveSession => "Chưa có phiên phát đang hoạt động".to_string(),
        NotBitPerfectReason::NonExclusiveBackend => {
            "Backend đầu ra không ở chế độ độc quyền (Exclusive)".to_string()
        }
        NotBitPerfectReason::LossyTransport => {
            "Đường truyền Bluetooth mã hóa lại âm thanh bằng codec nén mất dữ liệu (SBC/AAC/LDAC/LC3)".to_string()
        }
        NotBitPerfectReason::UnverifiedAsioWrapper => {
            "Driver cầu nối trung gian không đảm bảo bit-perfect".to_string()
        }
        NotBitPerfectReason::LossySource => "Nguồn lossy".to_string(),
        NotBitPerfectReason::FloatSource => "Nguồn PCM số thực (float)".to_string(),
        NotBitPerfectReason::FormatMismatch => {
            "Định dạng thiết bị không khớp bit-perfect với nguồn".to_string()
        }
        NotBitPerfectReason::Underrun { count } => {
            format!("Xảy ra hụt bộ đệm (underrun): {count} lần")
        }
        NotBitPerfectReason::SilenceInsideData { frames } => {
            format!("Chèn {frames} frame im lặng giữa luồng dữ liệu")
        }
        NotBitPerfectReason::WriteFailures { count } => {
            format!("Lỗi ghi dữ liệu xuống thiết bị ({count} lần)")
        }
        NotBitPerfectReason::PaddingViolation { count } => {
            format!("Vi phạm byte đệm 0 trong khung mẫu ({count} mẫu)")
        }
        NotBitPerfectReason::DopMarkerViolation { count } => {
            format!("Vi phạm chuỗi marker DoP 0x05/0xFA ({count} khung)")
        }
        NotBitPerfectReason::EndpointVolumeAltered => {
            "Volume Windows đã giảm tín hiệu (không ở 100%) trong bài này".to_string()
        }
        NotBitPerfectReason::EndpointVolumeUnverified => {
            "Chưa xác minh được volume Windows của thiết bị".to_string()
        }
    }
}
