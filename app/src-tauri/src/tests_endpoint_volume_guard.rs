// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::asio_endpoint_match::match_asio_driver_to_endpoint;
use crate::bridge::endpoint_volume_guard_state::{
    EndpointReading, EndpointVolumeAccess, GuardDevice, GuardEvent, guard_step,
};
use crate::settings::app_settings::{AppSettings, BackendChoice, XI1_ASIO_NAME, XI1_WASAPI_ID};
use crate::settings::endpoint_volume_settings::EndpointLockChoice as Lock;
use bitmusic_engine_core::EndpointVolumeIntegrity as Evi;
use std::fs;

pub(crate) struct FakeAccess {
    pub(crate) percent: u8,
    pub(crate) muted: bool,
    pub(crate) fail: bool,
    pub(crate) pins: usize,
}

impl FakeAccess {
    pub(crate) const fn at(percent: u8) -> Self {
        Self {
            percent,
            muted: false,
            fail: false,
            pins: 0,
        }
    }
    const fn now(&self) -> EndpointReading {
        EndpointReading {
            percent: self.percent,
            muted: self.muted,
            unity: self.percent == 100 && !self.muted,
        }
    }
}

impl EndpointVolumeAccess for FakeAccess {
    fn read(&mut self, _: &str) -> Result<EndpointReading, String> {
        if self.fail {
            return Err("COM error".into());
        }
        Ok(self.now())
    }
    fn pin(&mut self, _: &str) -> Result<EndpointReading, String> {
        (self.percent, self.muted, self.pins) = (100, false, self.pins + 1);
        Ok(self.now())
    }
}

pub(crate) fn endpoints() -> Vec<(String, String)> {
    vec![
        (XI1_WASAPI_ID.into(), "Speakers (ONIX XI1)".into()),
        ("{realtek}".into(), "Speakers (3- Realtek(R) Audio)".into()),
    ]
}

#[test]
fn asio_driver_matches_only_a_unique_endpoint() {
    let eps = endpoints();
    assert_eq!(
        match_asio_driver_to_endpoint(XI1_ASIO_NAME, &eps),
        Some(XI1_WASAPI_ID)
    );
    assert_eq!(match_asio_driver_to_endpoint("ASIO4ALL v2", &eps), None);
    assert_eq!(match_asio_driver_to_endpoint("ASIO", &eps), None);
    let dup = vec![
        ("a".to_string(), "Speakers (ONIX XI1)".to_string()),
        ("b".to_string(), "Headphones (ONIX XI1)".to_string()),
    ];
    assert_eq!(match_asio_driver_to_endpoint(XI1_ASIO_NAME, &dup), None);
}

#[test]
fn guard_step_never_raises_volume_without_a_lock() {
    let dev = GuardDevice::Endpoint("x".into());
    let mut f = FakeAccess::at(48);
    let unset = guard_step(&dev, None, &mut f);
    assert_eq!(unset.integrity, Evi::Altered);
    assert!(matches!(
        unset.event,
        Some(GuardEvent::ConsentRequired { percent: 48, .. })
    ));
    assert_eq!((unset.persist_lock, f.pins), (None, 0));
    let unlocked = guard_step(&dev, Some(Lock::Unlocked), &mut f);
    assert_eq!(
        (unlocked.integrity, unlocked.event, f.pins),
        (Evi::Altered, None, 0)
    );
    let locked = guard_step(&dev, Some(Lock::Locked), &mut f);
    assert_eq!(locked.integrity, Evi::Altered);
    assert_eq!(f.pins, 1);
    assert!(locked.reading.is_some_and(|r| r.unity));
    let mut unity = FakeAccess::at(100);
    let auto = guard_step(&dev, None, &mut unity);
    assert_eq!(
        (auto.integrity, auto.persist_lock),
        (Evi::Untouched, Some(Lock::Locked))
    );
    let mut muted = FakeAccess::at(100);
    muted.muted = true;
    let m = guard_step(&dev, Some(Lock::Locked), &mut muted);
    assert!(matches!(
        m.event,
        Some(GuardEvent::Reverted {
            previous_muted: true,
            ..
        })
    ));
    let mut broken = FakeAccess::at(100);
    broken.fail = true;
    assert_eq!(
        guard_step(&dev, None, &mut broken).integrity,
        Evi::Unverified
    );
    let na = guard_step(&GuardDevice::NotApplicable, None, &mut f);
    assert_eq!(na.integrity, Evi::NotApplicable);
}

#[test]
fn settings_without_endpoint_volume_section_still_load() {
    let dir = std::env::temp_dir().join("bitmusic_endpoint_guard_legacy");
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("dir");
    let p = dir.join("settings.json");
    let legacy = r#"{"backend":"asio","device_id":"ONIX_XI1 ASIO","dsd_mode":"dop"}"#;
    fs::write(&p, legacy).expect("write");
    let s = AppSettings::load_or_default(&p);
    assert_eq!(s.backend, BackendChoice::Asio);
    assert!(s.endpoint_volume.locks.is_empty() && s.endpoint_volume.links.is_empty());
}
