// SPDX-License-Identifier: GPL-3.0-or-later

//! Compatibility recovery actions (`CompatAction`) invoked from `IncompatibilityDialog`
//! or `DeviceSettings` via `output_apply_compat_action`.
//!
//! Enforces strict allowlisting of action variants, validates `device_id` against the
//! enumerated device list, stops playback without auto-replay on mode/device switches,
//! and launches fixed `control.exe mmsys.cpl` for `OpenSoundSettings`.

use crate::bridge::engine_bridge::EngineHandle;
use crate::settings::app_settings::AppSettings;
#[cfg(test)]
use bitmusic_engine_core::OutputError;
use bitmusic_engine_core::PlayerState;
#[cfg(test)]
use bitmusic_output_asio::AsioDriverFactory;
use serde::{Deserialize, Serialize};
use std::process::Command;
#[cfg(test)]
use std::sync::atomic::Ordering;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatAction {
    UseShared,
    UseExclusive,
    Retry,
    SkipTrack,
    ChooseDevice,
    OpenSoundSettings,
}

impl CompatAction {
    pub fn parse_wire(action: &str) -> Result<Self, String> {
        match action.trim() {
            "use_shared" => Ok(Self::UseShared),
            "use_exclusive" => Ok(Self::UseExclusive),
            "retry" => Ok(Self::Retry),
            "skip_track" => Ok(Self::SkipTrack),
            "choose_device" => Ok(Self::ChooseDevice),
            "open_sound_settings" => Ok(Self::OpenSoundSettings),
            other => Err(format!(
                "Hành động không hợp lệ hoặc không được hỗ trợ: {other}"
            )),
        }
    }
}

fn validate_device_id_chars(id: &str) -> Result<(), String> {
    if id.is_empty()
        || id.len() > 256
        || id.contains("..")
        || id.contains('/')
        || id.contains('\\')
        || id.contains('\0')
    {
        return Err("Định danh thiết bị không hợp lệ.".into());
    }
    Ok(())
}

impl EngineHandle {
    #[cfg(test)]
    pub fn set_mock_open_error_for_test(&self, err: Option<OutputError>) {
        if let Ok(mut t) = self.target.lock() {
            t.test.mock_open_error = err;
        }
    }

    #[cfg(test)]
    pub fn set_asio_factory_for_test(&self, factory: Option<AsioDriverFactory>) {
        if let Ok(mut t) = self.target.lock() {
            t.test.asio_factory = factory;
        }
    }

    #[cfg(test)]
    #[must_use]
    pub fn open_attempts(&self) -> usize {
        self.target
            .lock()
            .map_or(0, |t| t.test.open_attempts.load(Ordering::Relaxed))
    }

    #[cfg(test)]
    #[must_use]
    pub fn sound_settings_opens(&self) -> usize {
        self.sound_settings_opens.load(Ordering::Relaxed)
    }

    pub fn is_known_enumerated_device(&self, id: &str) -> bool {
        if self.effective_device_id().as_deref() == Some(id) {
            return true;
        }
        self.enumerated_devices
            .lock()
            .is_ok_and(|list| list.iter().any(|d| d == id))
    }

    pub fn set_shared_enabled(
        &self,
        device_id: &str,
        enabled: bool,
    ) -> Result<AppSettings, String> {
        let trimmed = device_id.trim();
        validate_device_id_chars(trimmed)?;
        if !self.is_known_enumerated_device(trimmed) {
            return Err("Thiết bị không nằm trong danh sách vừa liệt kê.".into());
        }
        let _ = self.player.stop();
        self.clear_compat_state();
        let updated = {
            let mut g = self.settings.lock().map_err(|_| "lock err".to_string())?;
            g.set_shared_enabled(trimmed, enabled);
            let _ = g.save(&self.settings_path);
            g.clone()
        };
        self.sync_effective_output()?;
        Ok(updated)
    }

    pub fn apply_compat_action(
        &self,
        action: CompatAction,
        device_id: Option<String>,
    ) -> Result<AppSettings, String> {
        let clean = device_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref id) = clean {
            validate_device_id_chars(id)?;
            if !self.is_known_enumerated_device(id) {
                return Err("Thiết bị không nằm trong danh sách vừa liệt kê.".into());
            }
        }
        match action {
            CompatAction::UseShared | CompatAction::UseExclusive => {
                let target_id = clean
                    .or_else(|| self.effective_device_id())
                    .ok_or_else(|| {
                        "Không xác định được thiết bị đầu ra để đổi chế độ.".to_string()
                    })?;
                let enable_shared = matches!(action, CompatAction::UseShared);
                self.set_shared_enabled(&target_id, enable_shared)
            }
            CompatAction::Retry => {
                self.clear_compat_state();
                self.ensure_playback_output_resolved();
                self.record_command_result(self.player.play())?;
                Ok(self.settings())
            }
            CompatAction::SkipTrack => {
                self.clear_compat_state();
                self.ensure_playback_output_resolved();
                self.record_command_result(self.player.next_track())?;
                if self.player.snapshot().state == PlayerState::Stopped {
                    self.record_command_result(self.player.play())?;
                }
                Ok(self.settings())
            }
            CompatAction::ChooseDevice => {
                let _ = self.player.stop();
                self.clear_compat_state();
                Ok(self.settings())
            }
            CompatAction::OpenSoundSettings => {
                #[cfg(test)]
                {
                    self.sound_settings_opens.fetch_add(1, Ordering::Relaxed);
                }
                #[cfg(not(test))]
                {
                    Command::new("control.exe")
                        .arg("mmsys.cpl")
                        .spawn()
                        .map_err(|e| format!("Không mở được Cài đặt Âm thanh Windows: {e}"))?;
                }
                #[cfg(test)]
                if !self.is_mock_mode() {
                    let _ = Command::new("control.exe").arg("mmsys.cpl").spawn();
                }
                Ok(self.settings())
            }
        }
    }
}
