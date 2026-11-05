// SPDX-License-Identifier: GPL-3.0-or-later

//! Single source of truth (`resolve_effective_output`) for computing the effective
//! `BackendKind`, `device_id`, and `dop_enabled` flag used by both `OutputTargetConfig`
//! (real device open) and `PlayerOptions` (`NegotiateCtx`).

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::output_device_enumeration::enumerate_backend_devices;
use crate::settings::app_settings::{AppSettings, BackendChoice, DsdModeChoice};
use crate::wire::dto::OutputDeviceDto;
use bitmusic_engine_core::{BackendKind, PlayerCommand};
use bitmusic_output_wasapi::list_render_devices;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EffectiveOutput {
    pub backend: BackendKind,
    pub device_id: Option<String>,
    pub dop_enabled: bool,
}

/// Computes the effective output configuration from persistent `AppSettings` and the
/// runtime `resolved_device_id` (used when `settings.device_id` is `None`).
///
/// This is the ONLY function in the application that maps `AppSettings` to `BackendKind`.
#[must_use]
pub fn resolve_effective_output(
    settings: &AppSettings,
    resolved_device_id: Option<&str>,
) -> EffectiveOutput {
    let device_id = settings
        .device_id
        .as_deref()
        .or(resolved_device_id)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let backend = match settings.backend {
        BackendChoice::WasapiExclusive => {
            if settings.is_shared_enabled_for(device_id.as_deref()) {
                BackendKind::WasapiShared
            } else {
                BackendKind::WasapiExclusive
            }
        }
        BackendChoice::Asio => BackendKind::Asio,
        BackendChoice::Null => BackendKind::Null,
    };
    let dop_enabled =
        backend != BackendKind::WasapiShared && settings.is_dop_enabled_for(device_id.as_deref());
    EffectiveOutput {
        backend,
        device_id,
        dop_enabled,
    }
}

/// Resolves the concrete device ID at startup or output selection when `settings.device_id` is `None`.
#[must_use]
pub fn resolve_startup_device_id(
    settings: &AppSettings,
    enumerated: &[OutputDeviceDto],
    allow_hw_query: bool,
) -> Option<String> {
    if let Some(explicit) = settings
        .device_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Some(explicit.to_owned());
    }
    if let Some(def) = enumerated.iter().find(|d| d.is_default) {
        return Some(def.id.clone());
    }
    if allow_hw_query && settings.backend == BackendChoice::WasapiExclusive {
        return list_render_devices()
            .ok()
            .and_then(|devs| devs.into_iter().find(|d| d.is_default).map(|d| d.id));
    }
    None
}

impl EngineHandle {
    #[must_use]
    pub fn effective_output(&self) -> EffectiveOutput {
        let s = self.settings();
        let res = self.resolved_device_id.lock().ok().and_then(|g| g.clone());
        resolve_effective_output(&s, res.as_deref())
    }

    #[must_use]
    pub fn effective_device_id(&self) -> Option<String> {
        self.effective_output().device_id
    }

    pub fn sync_effective_output(&self) -> Result<(), String> {
        let s = self.settings();
        let res = self.resolved_device_id.lock().ok().and_then(|g| g.clone());
        let eff = resolve_effective_output(&s, res.as_deref());
        if let Ok(mut t) = self.target.lock() {
            (t.backend, t.device_id) = (eff.backend, eff.device_id.clone());
        }
        let cmd = PlayerCommand::SetOutput {
            backend: eff.backend,
            device_id: eff.device_id.clone(),
            dsd_mode: s.dsd_mode.into(),
        };
        self.record_command_result(self.player.send(cmd))?;
        self.record_command_result(self.player.set_dop_enabled(eff.device_id, eff.dop_enabled))
    }

    fn resolve_default_now(&self, s: &AppSettings) -> Option<String> {
        #[cfg(test)]
        let allow_hw = !self.is_mock_mode();
        #[cfg(not(test))]
        let allow_hw = true;
        let watch_def = self
            .watch
            .lock()
            .ok()
            .and_then(|w| w.default_device_id.clone());
        resolve_startup_device_id(s, &[], allow_hw).or(watch_def)
    }

    pub fn ensure_playback_output_resolved(&self) {
        let s = self.settings();
        if s.device_id.is_none()
            && let Some(res) = self.resolve_default_now(&s)
            && self
                .resolved_device_id
                .lock()
                .is_ok_and(|mut r| r.replace(res) != *r)
        {
            let _ = self.sync_effective_output();
        }
    }

    pub fn list_devices(&self, backend: BackendChoice) -> Result<Vec<OutputDeviceDto>, String> {
        let out = enumerate_backend_devices(&self.settings(), backend)?;
        if let Ok(mut g) = self.enumerated_devices.lock() {
            *g = out.iter().map(|d| d.id.clone()).collect();
        }
        if let Ok(mut w) = self.watch.lock() {
            for d in &out {
                w.record_device_name(&d.id, &d.name);
                if d.is_default {
                    w.default_device_id = Some(d.id.clone());
                    w.default_device_label = Some(d.name.clone());
                }
            }
        }
        Ok(out)
    }

    pub fn select_output(
        &self,
        backend: BackendChoice,
        device_id: Option<String>,
        dsd_mode: DsdModeChoice,
    ) -> Result<AppSettings, String> {
        let clean = device_id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref id) = clean
            && !self.is_known_enumerated_device(id)
        {
            return Err("Thiết bị không nằm trong danh sách vừa liệt kê.".into());
        }
        let _ = self.player.stop();
        self.clear_compat_state();
        let updated = {
            let mut g = self.settings.lock().map_err(|_| "lock err".to_string())?;
            (g.backend, g.device_id, g.dsd_mode) = (backend, clean.clone(), dsd_mode);
            let _ = g.save(&self.settings_path);
            g.clone()
        };
        let resolved = clean.or_else(|| self.resolve_default_now(&updated));
        if let Ok(mut r) = self.resolved_device_id.lock() {
            *r = resolved;
        }
        self.sync_effective_output()?;
        Ok(updated)
    }

    pub fn set_dop_enabled(&self, device_id: &str, enabled: bool) -> Result<AppSettings, String> {
        let _ = self.player.stop();
        let mut g = self.settings.lock().map_err(|_| "lock err".to_string())?;
        g.set_dop_enabled(device_id, enabled);
        let _ = g.save(&self.settings_path);
        let updated = g.clone();
        drop(g);
        self.sync_effective_output()?;
        Ok(updated)
    }
}
