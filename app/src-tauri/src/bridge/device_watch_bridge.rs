// SPDX-License-Identifier: GPL-3.0-or-later

//! Bridges `bitmusic_output_wasapi::DeviceWatchHandle` events into `EngineHandle`:
//! routes active-device removal through `Player::notify_device_removed` (single dedupe point),
//! tracks reconnected device prompt (`"Phát tiếp trên X"` without auto-play), and updates
//! the Windows default label on `DefaultRenderChanged` without switching active output.

use crate::bridge::engine_bridge::EngineHandle;
use crate::wire::incompat_payload::ReconnectPromptDto;
use bitmusic_output_wasapi::{DeviceWatchHandle, WasapiDeviceEvent};
use std::collections::HashMap;

#[derive(Debug, Default, Clone)]
pub struct DeviceWatchPollReport {
    pub devices_changed: bool,
    pub device_removed_active: bool,
    pub reconnected: Option<ReconnectPromptDto>,
    pub default_label_updated: Option<String>,
}

pub struct DeviceWatchState {
    pub handle: Option<DeviceWatchHandle>,
    pub known_names: HashMap<String, String>,
    pub last_lost_device: Option<(String, String)>,
    pub reconnect_prompt: Option<ReconnectPromptDto>,
    pub default_device_id: Option<String>,
    pub default_device_label: Option<String>,
}

impl DeviceWatchState {
    #[must_use]
    pub fn new(spawn_real: bool) -> Self {
        Self {
            handle: if spawn_real {
                DeviceWatchHandle::spawn().ok()
            } else {
                None
            },
            known_names: HashMap::new(),
            last_lost_device: None,
            reconnect_prompt: None,
            default_device_id: None,
            default_device_label: None,
        }
    }

    pub fn record_device_name(&mut self, id: &str, name: &str) {
        self.known_names.insert(id.to_string(), name.to_string());
    }

    #[must_use]
    pub fn friendly_name(&self, id: &str) -> String {
        self.known_names
            .get(id)
            .cloned()
            .unwrap_or_else(|| id.to_string())
    }
}

impl EngineHandle {
    #[cfg(test)]
    pub fn install_mock_device_watch(&self) -> std::sync::mpsc::SyncSender<WasapiDeviceEvent> {
        let (handle, tx) = DeviceWatchHandle::new_mock();
        if let Ok(mut g) = self.watch.lock() {
            g.handle = Some(handle);
        }
        tx
    }

    #[cfg(test)]
    pub fn register_mock_device(&self, id: &str, name: &str, is_default: bool) {
        if let Ok(mut list) = self.enumerated_devices.lock()
            && !list.iter().any(|x| x == id)
        {
            list.push(id.to_string());
        }
        if let Ok(mut w) = self.watch.lock() {
            w.record_device_name(id, name);
            if is_default {
                w.default_device_id = Some(id.to_string());
                w.default_device_label = Some(name.to_string());
            }
        }
    }

    #[must_use]
    pub fn reconnect_prompt(&self) -> Option<ReconnectPromptDto> {
        self.watch
            .lock()
            .ok()
            .and_then(|g| g.reconnect_prompt.clone())
    }

    pub fn clear_reconnect_prompt(&self) {
        if let Ok(mut g) = self.watch.lock() {
            g.reconnect_prompt = None;
        }
    }

    #[must_use]
    pub fn default_device_label(&self) -> Option<String> {
        self.watch
            .lock()
            .ok()
            .and_then(|g| g.default_device_label.clone())
    }

    pub fn poll_device_watch(&self) -> DeviceWatchPollReport {
        let events = {
            let Ok(guard) = self.watch.lock() else {
                return DeviceWatchPollReport::default();
            };
            let Some(ref h) = guard.handle else {
                return DeviceWatchPollReport::default();
            };
            h.drain_events()
        };
        if events.is_empty() {
            return DeviceWatchPollReport::default();
        }
        let mut report = DeviceWatchPollReport::default();
        let active_id = self.effective_device_id();
        for ev in events {
            match &ev {
                WasapiDeviceEvent::Removed { device_id }
                | WasapiDeviceEvent::StateChanged { device_id, .. }
                    if ev.is_loss_of(device_id) =>
                {
                    report.devices_changed = true;
                    if active_id.as_deref() == Some(device_id.as_str()) {
                        report.device_removed_active = true;
                        if let Ok(mut w) = self.watch.lock() {
                            let name = w.friendly_name(device_id);
                            w.last_lost_device = Some((device_id.clone(), name));
                            w.reconnect_prompt = None;
                        }
                        self.player.notify_device_removed();
                    }
                }
                WasapiDeviceEvent::Added { .. }
                | WasapiDeviceEvent::Removed { .. }
                | WasapiDeviceEvent::StateChanged { .. } => {
                    if let Some(id) = ev.active_or_added_id() {
                        report.devices_changed = true;
                        if let Ok(mut list) = self.enumerated_devices.lock()
                            && !list.iter().any(|x| x == id)
                        {
                            list.push(id.to_string());
                        }
                        if let Ok(mut w) = self.watch.lock()
                            && let Some((lost_id, lost_name)) = &w.last_lost_device
                            && lost_id == id
                        {
                            let name = lost_name.clone();
                            let prompt = ReconnectPromptDto {
                                device_id: id.to_string(),
                                device_name: name.clone(),
                                label_vi: format!("Phát tiếp trên {name}"),
                            };
                            w.reconnect_prompt = Some(prompt.clone());
                            report.reconnected = Some(prompt);
                        }
                    }
                }
                WasapiDeviceEvent::DefaultRenderChanged {
                    device_id: new_default_id,
                } => {
                    report.devices_changed = true;
                    if let Ok(mut w) = self.watch.lock() {
                        let label = new_default_id.as_deref().map(|id| w.friendly_name(id));
                        w.default_device_label = label.clone();
                        report.default_label_updated = label;
                    }
                }
            }
        }
        report
    }
}
