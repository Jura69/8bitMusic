// SPDX-License-Identifier: GPL-3.0-or-later

use crate::wire::incompat_payload::map_incompat;
use crate::wire::output_error_translation::{
    ERROR_DETAIL_SEPARATOR, display_file_name, sanitize_error_detail, translate_output_error,
    with_error_detail,
};
use bitmusic_engine_core::{BackendKind, OutputError};
use std::path::Path;

fn split(msg: &str) -> (&str, Option<&str>) {
    match msg.split_once(ERROR_DETAIL_SEPARATOR) {
        Some((main, detail)) => (main, Some(detail)),
        None => (msg, None),
    }
}

#[test]
fn main_sentence_and_detail_are_joined_by_unit_separator() {
    let msg = with_error_detail(
        "Driver âm thanh từ chối mở luồng phát.",
        "HRESULT 0x88890008",
    );
    assert_eq!(
        split(&msg),
        (
            "Driver âm thanh từ chối mở luồng phát.",
            Some("HRESULT 0x88890008")
        )
    );
    assert_eq!(with_error_detail("Câu chính.", "  "), "Câu chính.");
}

#[test]
fn interpolated_detail_loses_line_breaks_and_extra_separators() {
    let raw = format!("dòng 1\r\ndòng 2{ERROR_DETAIL_SEPARATOR}dòng 3\n");
    assert_eq!(sanitize_error_detail(&raw), "dòng 1  dòng 2 dòng 3");
    let msg = translate_output_error(&OutputError::DecodeError(raw));
    assert_eq!(msg.matches(ERROR_DETAIL_SEPARATOR).count(), 1);
    assert!(!msg.contains('\n') && !msg.contains('\r'));
}

#[test]
fn hresult_and_technical_names_never_reach_the_main_sentence() {
    let errors = [
        OutputError::DriverRejected {
            hresult: 0x8889_000A_u32 as i32,
        },
        OutputError::DeviceInUse,
        OutputError::ExclusiveDisabled,
        OutputError::EventsNotFiring,
        OutputError::DriverResetLoop,
        OutputError::BackendError("COM 0x80070005".into()),
    ];
    for err in &errors {
        let msg = translate_output_error(err);
        let (main, detail) = split(&msg);
        assert!(detail.is_some(), "thiếu chi tiết kỹ thuật: {msg}");
        for term in ["HRESULT", "0x", "DeviceInUse", "Reset Loop", "event-driven"] {
            assert!(!main.contains(term), "câu chính chứa {term}: {main}");
        }
    }
}

#[test]
fn incompat_message_is_one_short_sentence_with_details_kept_apart() {
    let payload = map_incompat(
        &OutputError::DeviceInUse,
        BackendKind::WasapiExclusive,
        None,
    )
    .expect("device_busy payload");
    assert_eq!(payload.kind, "device_busy");
    assert!(!payload.message_vi.contains("HRESULT"));
    assert!(payload.details.iter().any(|d| d.contains("0x8889000A")));
    assert!(payload.volume_warning_vi.contains("kiểm tra âm lượng DAC"));
}

#[test]
fn file_notices_name_the_file_and_keep_the_path_as_detail() {
    assert_eq!(
        display_file_name(Path::new(r"C:\Nhạc\Album\01 Bài.flac")),
        "01 Bài.flac"
    );
    assert_eq!(display_file_name(Path::new("")), "");
}
