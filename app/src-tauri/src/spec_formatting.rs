// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure formatting and Vietnamese localization helpers for `MeasuredSpec`, `DeviceFormat`,
//! `BitPerfectStatus`, and `OutputError`.

use bitmusic_engine_core::{
    BackendKind, DeviceFormat, Encoding, MeasuredSpec, NotBitPerfectReason, OutputError,
    SourceFormat, SourceKind, SpecField, SpecMismatch,
};

#[must_use]
pub fn format_rate_khz_short(rate_hz: u32) -> String {
    if rate_hz == 0 {
        return "0".to_string();
    }
    if rate_hz.is_multiple_of(1000) {
        format!("{}", rate_hz / 1000)
    } else if rate_hz.is_multiple_of(100) {
        format!("{}.{}", rate_hz / 1000, (rate_hz % 1000) / 100)
    } else {
        format!("{:.2}", f64::from(rate_hz) / 1000.0)
    }
}

#[must_use]
pub fn dsd_tier_name(dsd_rate_hz: u32) -> String {
    match dsd_rate_hz {
        2_822_400 | 3_072_000 => "DSD64".to_string(),
        5_644_800 | 6_144_000 => "DSD128".to_string(),
        11_289_600 | 12_288_000 => "DSD256".to_string(),
        22_579_200 | 24_576_000 => "DSD512".to_string(),
        45_158_400 | 49_152_000 => "DSD1024".to_string(),
        other => format!("DSD ({} Hz)", other),
    }
}

#[must_use]
pub const fn backend_display_name(backend: BackendKind) -> &'static str {
    match backend {
        BackendKind::WasapiExclusive => "WASAPI Exclusive",
        BackendKind::Asio => "ASIO",
        BackendKind::File => "File",
        BackendKind::Null => "Null",
    }
}

/// Formats the measured source stream label (e.g. `"FLAC 20/96 (thực tế 16-bit)"`, `"DSF DSD128"`).
#[must_use]
pub fn format_source_label(
    codec: &str,
    src: &SourceFormat,
    declared_bits: Option<u8>,
    effective_bits: Option<u8>,
) -> String {
    let codec_up = if codec.trim().is_empty() {
        "PCM"
    } else {
        codec.trim()
    };
    let rate_s = format_rate_khz_short(src.rate);
    match src.kind {
        SourceKind::Pcm { bits } => {
            let shown_bits = declared_bits.unwrap_or(bits);
            match effective_bits {
                Some(eff) if eff < shown_bits => {
                    format!("{codec_up} {shown_bits}/{rate_s} (thực tế {eff}-bit)")
                }
                _ => format!("{codec_up} {shown_bits}/{rate_s}"),
            }
        }
        SourceKind::Float { bits } => format!("{codec_up} {bits}-bit float/{rate_s}"),
        SourceKind::Lossy => format!("{codec_up} {rate_s} kHz (Lossy)"),
        SourceKind::Dsd { dsd_rate_hz } => {
            let tier = dsd_tier_name(dsd_rate_hz);
            if codec_up.eq_ignore_ascii_case("DSD") {
                tier
            } else {
                format!("{codec_up} {tier}")
            }
        }
    }
}

#[must_use]
pub fn format_measured_spec_label(codec: &str, spec: &MeasuredSpec) -> String {
    let declared_bits = spec
        .mismatches
        .iter()
        .find(|m| m.field == SpecField::BitsPerSample)
        .map(|m| m.declared as u8);
    format_source_label(codec, &spec.format, declared_bits, spec.effective_bits)
}

#[must_use]
pub fn format_spec_mismatch(m: &SpecMismatch) -> String {
    match m.field {
        SpecField::BitsPerSample => format!(
            "Header khai báo {}-bit, dữ liệu dùng {}-bit",
            m.declared, m.measured
        ),
        SpecField::SampleRate => format!(
            "Header khai báo {} Hz, dữ liệu thực tế {} Hz",
            m.declared, m.measured
        ),
        SpecField::Channels => format!(
            "Header khai báo {} kênh, dữ liệu thực tế {} kênh",
            m.declared, m.measured
        ),
        SpecField::TotalFrames => format!(
            "Header khai báo {} frame, dữ liệu thực tế {} frame",
            m.declared, m.measured
        ),
    }
}

/// Formats the negotiated hardware output stream label (e.g. `"24-bit packed 96 kHz, WASAPI Exclusive"`,
/// `"DSD128 Native, ASIO"`).
#[must_use]
pub fn format_device_label(fmt: &DeviceFormat, backend: BackendKind) -> String {
    let b_name = backend_display_name(backend);
    let rate_s = format_rate_khz_short(fmt.rate);
    match fmt.encoding {
        Encoding::Pcm => {
            if fmt.container_bytes == 3 && fmt.valid_bits == 24 {
                format!("24-bit packed {rate_s} kHz, {b_name}")
            } else if fmt.container_bytes * 8 != fmt.valid_bits {
                format!(
                    "{}-in-{}-bit {rate_s} kHz, {b_name}",
                    fmt.valid_bits,
                    fmt.container_bytes * 8
                )
            } else {
                format!("{}-bit {rate_s} kHz, {b_name}", fmt.valid_bits)
            }
        }
        Encoding::NativeDsd => format!("{} Native, {b_name}", dsd_tier_name(fmt.rate)),
        Encoding::Dop => {
            let dsd_tier = dsd_tier_name(fmt.rate.saturating_mul(16));
            format!("{dsd_tier} DoP ({rate_s} kHz), {b_name}")
        }
    }
}

#[must_use]
pub fn translate_bit_perfect_reason(reason: &NotBitPerfectReason) -> String {
    match *reason {
        NotBitPerfectReason::NoActiveSession => "Chưa có phiên phát đang hoạt động".to_string(),
        NotBitPerfectReason::NonExclusiveBackend => {
            "Backend đầu ra không ở chế độ độc quyền (Exclusive)".to_string()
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
    }
}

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
            format!("Thiết bị không hỗ trợ định dạng yêu cầu ({} Hz, {:?}).", fmt.rate, fmt.encoding)
        }
        OutputError::VolumeLocked => {
            "Volume phần cứng khóa ở 100% (0 dB) — chỉnh trên DAC/amp.".to_string()
        }
        OutputError::DriverResetRequest => "Driver yêu cầu khởi tạo lại (Reset Request).".to_string(),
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
