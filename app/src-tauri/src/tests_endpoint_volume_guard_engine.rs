// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::engine_bridge::EngineHandle;
use crate::commands::player_commands::core_player_set_volume;
use crate::settings::app_settings::{AppSettings, BackendChoice, XI1_ASIO_NAME, XI1_WASAPI_ID};
use crate::settings::endpoint_volume_settings::EndpointLockChoice as Lock;
use crate::tests_endpoint_volume_guard::{FakeAccess, endpoints};
use std::fs;
use std::path::PathBuf;

fn engine_with(name: &str, s: &AppSettings) -> EngineHandle {
    let dir: PathBuf = std::env::temp_dir()
        .join("bitmusic_endpoint_guard")
        .join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create dir");
    let path = dir.join("settings.json");
    s.save(&path).expect("save settings");
    EngineHandle::new_mock(path).expect("engine")
}

fn asio_settings(driver: &str) -> AppSettings {
    AppSettings {
        backend: BackendChoice::Asio,
        device_id: Some(driver.into()),
        ..AppSettings::default()
    }
}

#[test]
fn engine_tick_asks_consent_then_locks_and_reverts() {
    let e = engine_with("consent_lock_revert", &asio_settings(XI1_ASIO_NAME));
    let eps = endpoints();
    let mut f = FakeAccess::at(48);
    let first = e.guard_tick(&mut f, &eps);
    assert!(first.status.consent_required);
    assert_eq!(first.status.endpoint_id.as_deref(), Some(XI1_WASAPI_ID));
    assert_eq!(first.status.name.as_deref(), Some("Speakers (ONIX XI1)"));
    assert_eq!((first.status.lock.as_str(), f.pins), ("unset", 0));
    assert_eq!(e.settings().endpoint_lock(XI1_WASAPI_ID), None);
    let st = e
        .set_endpoint_lock_now(XI1_WASAPI_ID, true, &mut f, &eps)
        .expect("lock");
    assert_eq!(
        (st.lock.as_str(), st.integrity.as_str()),
        ("locked", "untouched")
    );
    assert_eq!(
        e.settings().endpoint_lock(XI1_WASAPI_ID),
        Some(Lock::Locked)
    );
    assert!(
        core_player_set_volume(&e, -6.0)
            .unwrap_err()
            .contains("khóa 100%")
    );
    f.percent = 30;
    let rev = e.guard_tick(&mut f, &eps);
    assert_eq!(rev.status.integrity, "altered");
    let payload = rev.reverted.expect("reverted payload");
    assert_eq!(payload["previous_percent"], 30);
    assert_eq!((f.percent, f.pins), (100, 2));
    assert_eq!(e.guard_tick(&mut f, &eps).status.integrity, "untouched");
}

#[test]
fn engine_tick_auto_locks_at_unity_and_respects_unlock() {
    let e = engine_with("auto_lock_unlock", &asio_settings(XI1_ASIO_NAME));
    let eps = endpoints();
    let mut f = FakeAccess::at(100);
    assert_eq!(e.guard_tick(&mut f, &eps).status.lock, "locked");
    e.set_endpoint_lock_now(XI1_WASAPI_ID, false, &mut f, &eps)
        .expect("unlock");
    f.percent = 40;
    let t = e.guard_tick(&mut f, &eps);
    assert_eq!(
        (t.status.integrity.as_str(), t.status.lock.as_str()),
        ("altered", "unlocked")
    );
    assert_eq!((t.reverted, f.pins), (None, 0));
}

#[test]
fn unmatched_asio_is_unverified_until_linked_and_shared_is_not_applicable() {
    let e = engine_with("unmatched_link", &asio_settings("Mystery Interface ASIO"));
    let eps = endpoints();
    let mut f = FakeAccess::at(100);
    let t = e.guard_tick(&mut f, &eps);
    assert_eq!(
        (t.status.integrity.as_str(), t.status.endpoint_id),
        ("unverified", None)
    );
    e.set_endpoint_link("Mystery Interface ASIO", Some("{realtek}"));
    let linked = e.guard_tick(&mut f, &eps);
    assert_eq!(linked.status.endpoint_id.as_deref(), Some("{realtek}"));
    assert_eq!(linked.status.integrity, "untouched");
    let mut shared = AppSettings {
        device_id: Some(XI1_WASAPI_ID.into()),
        ..AppSettings::default()
    };
    shared.set_shared_enabled(XI1_WASAPI_ID, true);
    let es = engine_with("shared_na", &shared);
    assert_eq!(
        es.guard_tick(&mut f, &eps).status.integrity,
        "not_applicable"
    );
}
