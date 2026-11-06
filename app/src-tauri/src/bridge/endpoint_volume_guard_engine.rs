// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::endpoint_volume_guard::resolve_guard_device;
use crate::bridge::endpoint_volume_guard_state::{
    EndpointVolumeAccess, GuardDevice, GuardEvent, guard_step,
};
use crate::bridge::engine_bridge::EngineHandle;
use crate::settings::endpoint_volume_settings::EndpointLockChoice;
use crate::wire::dto_endpoint_volume::{
    EndpointChoiceDto, EndpointVolumeStatusDto, integrity_str, lock_str,
};
use bitmusic_engine_core::EndpointVolumeIntegrity;
use serde_json::{Value, json};

pub struct GuardTickResult {
    pub status: EndpointVolumeStatusDto,
    pub status_changed: bool,
    pub reverted: Option<Value>,
}

fn name_of(endpoints: &[(String, String)], id: &str) -> Option<String> {
    endpoints
        .iter()
        .find(|(e, _)| e.eq_ignore_ascii_case(id))
        .map(|(_, n)| n.clone())
}

impl EngineHandle {
    pub fn guard_tick(
        &self,
        access: &mut dyn EndpointVolumeAccess,
        endpoints: &[(String, String)],
    ) -> GuardTickResult {
        let (eff, s) = (self.effective_output(), self.settings());
        let device = resolve_guard_device(&eff, &s, endpoints);
        let id = match &device {
            GuardDevice::Endpoint(id) => Some(id.clone()),
            GuardDevice::NotApplicable | GuardDevice::Unmatched => None,
        };
        let lock = id.as_deref().and_then(|i| s.endpoint_lock(i));
        let out = guard_step(&device, lock, access);
        let mut lock_now = lock;
        if let (Some(choice), Some(i)) = (out.persist_lock, id.as_deref()) {
            self.persist_endpoint_lock(i, choice);
            lock_now = Some(choice);
        }
        self.push_endpoint_integrity(out.integrity);
        let name = id.as_deref().and_then(|i| name_of(endpoints, i));
        let reverted = match out.event {
            Some(GuardEvent::Reverted {
                previous_percent,
                previous_muted,
            }) => Some(json!({
                "name": name,
                "previous_percent": previous_percent,
                "previous_muted": previous_muted,
            })),
            Some(GuardEvent::ConsentRequired { .. }) | None => None,
        };
        let r = out.reading;
        let status = EndpointVolumeStatusDto {
            endpoint_id: id,
            name,
            percent: r.map(|x| x.percent),
            muted: r.is_some_and(|x| x.muted),
            integrity: integrity_str(out.integrity).to_owned(),
            lock: lock_str(lock_now).to_owned(),
            consent_required: matches!(out.event, Some(GuardEvent::ConsentRequired { .. })),
        };
        let status_changed = self.endpoint_guard.replace_status(status.clone());
        GuardTickResult {
            status,
            status_changed,
            reverted,
        }
    }

    fn push_endpoint_integrity(&self, i: EndpointVolumeIntegrity) {
        let Ok(mut pushed) = self.endpoint_guard.pushed.lock() else {
            return;
        };
        if *pushed != Some(i) && self.player.set_endpoint_volume_integrity(i).is_ok() {
            *pushed = Some(i);
        }
    }

    pub fn persist_endpoint_lock(&self, endpoint_id: &str, choice: EndpointLockChoice) {
        if let Ok(mut g) = self.settings.lock() {
            g.set_endpoint_lock(endpoint_id, choice);
            let _ = g.save(&self.settings_path);
        }
    }

    pub fn set_endpoint_lock_now(
        &self,
        endpoint_id: &str,
        lock: bool,
        access: &mut dyn EndpointVolumeAccess,
        endpoints: &[(String, String)],
    ) -> Result<EndpointVolumeStatusDto, String> {
        let choice = if lock {
            EndpointLockChoice::Locked
        } else {
            EndpointLockChoice::Unlocked
        };
        self.persist_endpoint_lock(endpoint_id, choice);
        if lock {
            access.pin(endpoint_id)?;
        }
        Ok(self.guard_tick(access, endpoints).status)
    }

    pub fn set_endpoint_link(&self, asio_name: &str, endpoint_id: Option<&str>) {
        if let Ok(mut g) = self.settings.lock() {
            g.set_endpoint_link(asio_name, endpoint_id);
            let _ = g.save(&self.settings_path);
        }
    }

    #[must_use]
    pub fn endpoint_volume_status(&self) -> EndpointVolumeStatusDto {
        self.endpoint_guard.status()
    }

    #[must_use]
    pub fn endpoint_choices(&self, endpoints: &[(String, String)]) -> Vec<EndpointChoiceDto> {
        endpoints
            .iter()
            .map(|(id, name)| EndpointChoiceDto {
                id: id.clone(),
                name: name.clone(),
            })
            .collect()
    }

    #[must_use]
    pub fn hardware_volume_blocked_by_lock(&self) -> bool {
        self.endpoint_guard.status().lock == "locked"
    }
}
