// SPDX-License-Identifier: GPL-3.0-or-later

use crate::settings::app_settings::AppSettings;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndpointLockChoice {
    Locked,
    Unlocked,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct EndpointVolumeSettings {
    #[serde(default)]
    pub locks: BTreeMap<String, EndpointLockChoice>,
    #[serde(default)]
    pub links: BTreeMap<String, String>,
}

fn key(raw: &str) -> String {
    raw.trim().to_ascii_lowercase()
}

impl AppSettings {
    #[must_use]
    pub fn endpoint_lock(&self, endpoint_id: &str) -> Option<EndpointLockChoice> {
        self.endpoint_volume.locks.get(&key(endpoint_id)).copied()
    }

    pub fn set_endpoint_lock(&mut self, endpoint_id: &str, choice: EndpointLockChoice) {
        if !endpoint_id.trim().is_empty() {
            self.endpoint_volume.locks.insert(key(endpoint_id), choice);
        }
    }

    #[must_use]
    pub fn endpoint_link(&self, asio_name: &str) -> Option<&str> {
        self.endpoint_volume
            .links
            .get(&key(asio_name))
            .map(String::as_str)
    }

    pub fn set_endpoint_link(&mut self, asio_name: &str, endpoint_id: Option<&str>) {
        let k = key(asio_name);
        match endpoint_id.map(str::trim).filter(|s| !s.is_empty()) {
            Some(id) => {
                self.endpoint_volume.links.insert(k, id.to_owned());
            }
            None => {
                self.endpoint_volume.links.remove(&k);
            }
        }
    }
}
