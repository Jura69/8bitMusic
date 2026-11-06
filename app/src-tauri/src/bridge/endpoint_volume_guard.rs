// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::asio_endpoint_match::match_asio_driver_to_endpoint;
use crate::bridge::effective_output::EffectiveOutput;
use crate::bridge::endpoint_volume_guard_state::{
    EndpointReading, EndpointVolumeAccess, GuardDevice,
};
use crate::bridge::engine_bridge::EngineHandle;
use crate::settings::app_settings::AppSettings;
use crate::wire::dto_endpoint_volume::EndpointVolumeStatusDto;
use bitmusic_engine_core::{BackendKind, EndpointVolumeIntegrity};
use bitmusic_output_wasapi::{
    EndpointVolumeState, ensure_mta, list_render_devices, pin_endpoint_to_unity,
    read_endpoint_volume_state,
};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Runtime};

#[cfg(all(test, feature = "hw-tests"))]
pub use bitmusic_output_wasapi::assert_xi1_endpoint_unity_for_hw;

pub const GUARD_INTERVAL: Duration = Duration::from_millis(100);
const ENDPOINT_LIST_TTL: Duration = Duration::from_secs(3);

pub type EndpointList = Vec<(String, String)>;

fn reading(s: &EndpointVolumeState) -> EndpointReading {
    EndpointReading {
        percent: s.master_percent(),
        muted: s.muted,
        unity: s.is_unity(),
    }
}

pub struct WasapiEndpointAccess;

impl EndpointVolumeAccess for WasapiEndpointAccess {
    fn read(&mut self, endpoint_id: &str) -> Result<EndpointReading, String> {
        read_endpoint_volume_state(endpoint_id)
            .map(|s| reading(&s))
            .map_err(|e| e.to_string())
    }

    fn pin(&mut self, endpoint_id: &str) -> Result<EndpointReading, String> {
        pin_endpoint_to_unity(endpoint_id)
            .map(|s| reading(&s))
            .map_err(|e| e.to_string())
    }
}

#[derive(Clone, Default)]
pub struct EndpointGuardShared {
    status: Arc<Mutex<EndpointVolumeStatusDto>>,
    endpoints: Arc<Mutex<Option<(Instant, EndpointList)>>>,
    pub(crate) pushed: Arc<Mutex<Option<EndpointVolumeIntegrity>>>,
}

impl EndpointGuardShared {
    #[must_use]
    pub fn status(&self) -> EndpointVolumeStatusDto {
        self.status.lock().map(|g| g.clone()).unwrap_or_default()
    }

    pub(crate) fn replace_status(&self, next: EndpointVolumeStatusDto) -> bool {
        let Ok(mut g) = self.status.lock() else {
            return false;
        };
        let changed = *g != next;
        *g = next;
        changed
    }

    #[must_use]
    pub fn endpoints(&self) -> EndpointList {
        let Ok(mut g) = self.endpoints.lock() else {
            return Vec::new();
        };
        if let Some((at, list)) = g.as_ref()
            && at.elapsed() < ENDPOINT_LIST_TTL
        {
            return list.clone();
        }
        let list: EndpointList = list_render_devices()
            .map(|ds| ds.into_iter().map(|d| (d.id, d.friendly_name)).collect())
            .unwrap_or_default();
        *g = Some((Instant::now(), list.clone()));
        list
    }
}

#[must_use]
pub fn resolve_guard_device(
    eff: &EffectiveOutput,
    s: &AppSettings,
    endpoints: &[(String, String)],
) -> GuardDevice {
    match eff.backend {
        BackendKind::WasapiExclusive => eff
            .device_id
            .clone()
            .map_or(GuardDevice::Unmatched, GuardDevice::Endpoint),
        BackendKind::Asio => {
            let Some(name) = eff.device_id.as_deref() else {
                return GuardDevice::Unmatched;
            };
            if let Some(id) = s.endpoint_link(name) {
                return GuardDevice::Endpoint(id.to_owned());
            }
            match_asio_driver_to_endpoint(name, endpoints).map_or(GuardDevice::Unmatched, |id| {
                GuardDevice::Endpoint(id.to_owned())
            })
        }
        BackendKind::WasapiShared | BackendKind::Null | BackendKind::File => {
            GuardDevice::NotApplicable
        }
    }
}

pub fn spawn_endpoint_volume_guard<R: Runtime>(app: AppHandle<R>, engine: EngineHandle) {
    let _ = thread::Builder::new()
        .name("bitmusic-endpoint-guard".into())
        .spawn(move || {
            let _ = ensure_mta();
            let mut access = WasapiEndpointAccess;
            loop {
                let eps = engine.endpoint_guard.endpoints();
                let r = engine.guard_tick(&mut access, &eps);
                if let Some(p) = r.reverted {
                    let _ = app.emit("endpoint-volume-reverted", p);
                }
                if r.status_changed {
                    let _ = app.emit("endpoint-volume-changed", &r.status);
                }
                thread::sleep(GUARD_INTERVAL);
            }
        });
}
