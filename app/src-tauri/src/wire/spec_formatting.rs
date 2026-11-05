// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure formatting and Vietnamese localization helpers for `MeasuredSpec`, `DeviceFormat`,
//! `BitPerfectStatus`, and `OutputError`.

pub use crate::wire::bit_perfect_reason_translation::translate_bit_perfect_reason;
pub use crate::wire::output_error_translation::translate_output_error;
use bitmusic_engine_core::{
    BackendKind, DeviceFormat, Encoding, MeasuredSpec, SourceFormat, SourceKind, SpecField,
    SpecMismatch,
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
        BackendKind::WasapiShared => "WASAPI Shared — Không bit-perfect",
        BackendKind::Asio => "ASIO",
        BackendKind::File => "File",
        BackendKind::Null => "Null",
    }
}

#[must_use]
pub const fn backend_wire_key(backend: BackendKind) -> &'static str {
    match backend {
        BackendKind::WasapiExclusive => "wasapi_exclusive",
        BackendKind::WasapiShared => "wasapi_shared",
        BackendKind::Asio => "asio",
        BackendKind::File | BackendKind::Null => "null",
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
