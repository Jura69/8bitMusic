// SPDX-License-Identifier: GPL-3.0-or-later

use crate::settings::endpoint_volume_settings::EndpointVolumeSettings;
use bitmusic_engine_core::{BackendKind, DsdMode, is_known_dop_device};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;

pub const XI1_WASAPI_ID: &str = "{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}";
pub const XI1_ASIO_NAME: &str = "ONIX_XI1 ASIO";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackendChoice {
    #[default]
    WasapiExclusive,
    Asio,
    Null,
}

impl From<BackendChoice> for BackendKind {
    fn from(value: BackendChoice) -> Self {
        match value {
            BackendChoice::WasapiExclusive => Self::WasapiExclusive,
            BackendChoice::Asio => Self::Asio,
            BackendChoice::Null => Self::Null,
        }
    }
}

impl From<BackendKind> for BackendChoice {
    fn from(value: BackendKind) -> Self {
        match value {
            BackendKind::Asio => Self::Asio,
            BackendKind::Null | BackendKind::File => Self::Null,
            BackendKind::WasapiExclusive | BackendKind::WasapiShared => Self::WasapiExclusive,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum DsdModeChoice {
    #[default]
    Dop,
    Native,
}

impl From<DsdModeChoice> for DsdMode {
    fn from(value: DsdModeChoice) -> Self {
        match value {
            DsdModeChoice::Dop => Self::Dop,
            DsdModeChoice::Native => Self::Native,
        }
    }
}

impl From<DsdMode> for DsdModeChoice {
    fn from(value: DsdMode) -> Self {
        match value {
            DsdMode::Dop => Self::Dop,
            DsdMode::Native => Self::Native,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub backend: BackendChoice,
    pub device_id: Option<String>,
    pub dsd_mode: DsdModeChoice,
    #[serde(default)]
    pub dop_enabled_devices: Vec<String>,
    #[serde(default)]
    pub dop_disabled_devices: Vec<String>,
    #[serde(default)]
    pub shared_devices: Vec<String>,
    #[serde(default)]
    pub endpoint_volume: EndpointVolumeSettings,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            backend: BackendChoice::WasapiExclusive,
            device_id: None,
            dsd_mode: DsdModeChoice::Dop,
            dop_enabled_devices: vec![XI1_WASAPI_ID.to_string(), XI1_ASIO_NAME.to_string()],
            dop_disabled_devices: Vec::new(),
            shared_devices: Vec::new(),
            endpoint_volume: EndpointVolumeSettings::default(),
        }
    }
}

impl AppSettings {
    #[must_use]
    pub fn is_dop_enabled_for(&self, device_id: Option<&str>) -> bool {
        let Some(raw) = device_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return false;
        };
        if self
            .dop_disabled_devices
            .iter()
            .any(|d| d.eq_ignore_ascii_case(raw))
        {
            return false;
        }
        if self
            .dop_enabled_devices
            .iter()
            .any(|d| d.eq_ignore_ascii_case(raw))
        {
            return true;
        }
        is_known_dop_device(raw)
    }

    pub fn set_dop_enabled(&mut self, device_id: &str, enabled: bool) {
        let clean = device_id.trim();
        if clean.is_empty() {
            return;
        }
        self.dop_enabled_devices
            .retain(|d| !d.eq_ignore_ascii_case(clean));
        self.dop_disabled_devices
            .retain(|d| !d.eq_ignore_ascii_case(clean));
        if enabled {
            self.dop_enabled_devices.push(clean.to_string());
        } else {
            self.dop_disabled_devices.push(clean.to_string());
        }
    }

    #[must_use]
    pub fn is_shared_enabled_for(&self, device_id: Option<&str>) -> bool {
        let Some(raw) = device_id.map(str::trim).filter(|s| !s.is_empty()) else {
            return false;
        };
        self.shared_devices
            .iter()
            .any(|d| d.eq_ignore_ascii_case(raw))
    }

    pub fn set_shared_enabled(&mut self, device_id: &str, enabled: bool) {
        let clean = device_id.trim();
        if clean.is_empty() {
            return;
        }
        self.shared_devices
            .retain(|d| !d.eq_ignore_ascii_case(clean));
        if enabled {
            self.shared_devices.push(clean.to_string());
        }
    }

    pub fn load_or_default(path: &Path) -> Self {
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(path, json.as_bytes()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_enables_known_dop_and_roundtrips_json() {
        let mut s = AppSettings::default();
        assert!(s.is_dop_enabled_for(Some(XI1_WASAPI_ID)));
        assert!(s.is_dop_enabled_for(Some(XI1_ASIO_NAME)));
        assert!(!s.is_dop_enabled_for(Some("Generic USB DAC")));

        s.set_dop_enabled("Generic USB DAC", true);
        assert!(s.is_dop_enabled_for(Some("Generic USB DAC")));

        s.set_dop_enabled(XI1_ASIO_NAME, false);
        assert!(!s.is_dop_enabled_for(Some(XI1_ASIO_NAME)));

        let dir = std::env::temp_dir().join("bitmusic_app_settings_test");
        let file = dir.join("settings.json");
        s.save(&file).expect("save settings");
        let loaded = AppSettings::load_or_default(&file);
        assert_eq!(loaded, s);
        let _ = fs::remove_dir_all(&dir);
    }
}
