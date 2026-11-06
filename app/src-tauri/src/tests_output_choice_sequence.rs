// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::asio_endpoint_match::asio_endpoint_for;
use crate::bridge::engine_bridge::EngineHandle;
use crate::settings::app_settings::{AppSettings, BackendChoice, DsdModeChoice};
use crate::tests_endpoint_volume_guard::endpoints;
use std::fs;

const XI1_ASIO: &str = "ONIX_XI1 ASIO";
const XI1_ID: &str = "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}";

fn mock_engine(tag: &str) -> (EngineHandle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("bitmusic_output_choice_{tag}"));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("temp dir");
    let engine = EngineHandle::new_mock(dir.join("settings.json")).expect("mock engine");
    (engine, dir)
}

fn set_enumerated(engine: &EngineHandle, ids: &[&str]) {
    let mut g = engine.enumerated_devices.lock().expect("enumerated lock");
    *g = ids.iter().map(|s| (*s).to_string()).collect();
}

#[test]
fn manual_link_wins_over_name_match_and_ambiguity_gives_none() {
    let mut s = AppSettings::default();
    assert_eq!(
        asio_endpoint_for(XI1_ASIO, &s, &endpoints()).as_deref(),
        Some(XI1_ID)
    );
    s.set_endpoint_link(XI1_ASIO, Some("{realtek}"));
    assert_eq!(
        asio_endpoint_for(XI1_ASIO, &s, &endpoints()).as_deref(),
        Some("{realtek}")
    );
    assert_eq!(
        asio_endpoint_for(XI1_ASIO, &s, &[]).as_deref(),
        Some("{realtek}")
    );
    let dup = vec![
        ("a".to_string(), "Speakers (ONIX XI1)".to_string()),
        ("b".to_string(), "Headphones (ONIX XI1)".to_string()),
    ];
    assert_eq!(
        asio_endpoint_for(XI1_ASIO, &AppSettings::default(), &dup),
        None
    );
    assert_eq!(
        asio_endpoint_for(XI1_ASIO, &AppSettings::default(), &[]),
        None
    );
}

#[test]
fn shared_toggle_after_select_survives_a_later_asio_listing() {
    let (engine, dir) = mock_engine("select_then_shared");
    set_enumerated(&engine, &[XI1_ID]);
    engine
        .select_output(
            BackendChoice::WasapiExclusive,
            Some(XI1_ID.into()),
            DsdModeChoice::Dop,
        )
        .expect("select XI1");
    set_enumerated(&engine, &[XI1_ASIO]);
    let on = engine
        .set_shared_enabled(XI1_ID, true)
        .expect("shared on for the selected endpoint");
    assert!(on.is_shared_enabled_for(Some(XI1_ID)));
    let off = engine
        .set_shared_enabled(XI1_ID, false)
        .expect("shared off again");
    assert!(!off.is_shared_enabled_for(Some(XI1_ID)));
    assert_eq!(off.device_id.as_deref(), Some(XI1_ID));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shared_toggle_for_an_unlisted_device_is_refused() {
    let (engine, dir) = mock_engine("unlisted_shared");
    set_enumerated(&engine, &[XI1_ASIO]);
    assert!(engine.set_shared_enabled("{laptop}", true).is_err());
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn listing_asio_drivers_keeps_the_windows_default_endpoint() {
    let (engine, dir) = mock_engine("asio_keeps_default");
    if let Ok(mut w) = engine.watch.lock() {
        w.default_device_id = Some(XI1_ID.into());
    }
    let listed = engine.list_devices(BackendChoice::Asio).unwrap_or_default();
    let default_after = engine
        .watch
        .lock()
        .ok()
        .and_then(|w| w.default_device_id.clone());
    assert_eq!(default_after.as_deref(), Some(XI1_ID));
    assert!(listed.iter().all(|d| d.backend == BackendChoice::Asio));
    let _ = fs::remove_dir_all(&dir);
}
