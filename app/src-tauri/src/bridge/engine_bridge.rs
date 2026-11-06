// SPDX-License-Identifier: GPL-3.0-or-later

use crate::bridge::device_watch_bridge::DeviceWatchState;
use crate::bridge::dynamic_output::{AppAudioOutput, OutputTargetConfig};
use crate::bridge::effective_output::{resolve_effective_output, resolve_startup_device_id};
use crate::bridge::endpoint_volume_guard::EndpointGuardShared;
use crate::bridge::engine_event_fanout::{EngineEventFanout, build_rich_snapshot};
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::queue_persistence::AppQueueState;
use crate::settings::app_settings::AppSettings;
use crate::wire::dto::PlayerSnapshotDto;
use crate::wire::incompat_payload::{IncompatPayload, map_incompat};
use crate::wire::output_error_translation::translate_output_error;
use bitmusic_engine_core::{OutputError, Player, PlayerEvent, PlayerOptions};
use bitmusic_output_wasapi::ensure_mta;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::{path::PathBuf, sync::Arc, sync::Mutex};

pub(crate) type SpecCacheEntry = (i64, Vec<String>, Option<u8>);

#[derive(Clone)]
pub struct EngineHandle {
    pub(crate) player: Arc<Player>,
    pub(crate) target: Arc<Mutex<OutputTargetConfig>>,
    pub(crate) settings: Arc<Mutex<AppSettings>>,
    pub(crate) settings_path: PathBuf,
    pub(crate) resolved_device_id: Arc<Mutex<Option<String>>>,
    pub(crate) enumerated_devices: Arc<Mutex<Vec<String>>>,
    pub(crate) last_error: Arc<Mutex<Option<String>>>,
    pub(crate) last_incompat: Arc<Mutex<Option<IncompatPayload>>>,
    pub(crate) pending_incompat: Arc<Mutex<Vec<IncompatPayload>>>,
    pub(crate) watch: Arc<Mutex<DeviceWatchState>>,
    pub(crate) fanout: EngineEventFanout,
    pub(crate) queue_state: AppQueueState,
    #[cfg(test)]
    pub(crate) sound_settings_opens: Arc<AtomicUsize>,
    pub(crate) spec_cache: Arc<Mutex<Option<SpecCacheEntry>>>,
    pub(crate) endpoint_guard: EndpointGuardShared,
}

impl EngineHandle {
    pub fn new(settings_path: impl Into<PathBuf>) -> Result<Self, String> {
        Self::new_with_mode(settings_path.into(), false)
    }
    #[cfg(test)]
    pub fn new_mock(settings_path: impl Into<PathBuf>) -> Result<Self, String> {
        Self::new_with_mode(settings_path.into(), true)
    }
    fn new_with_mode(settings_path: PathBuf, mock_mode: bool) -> Result<Self, String> {
        let s = AppSettings::load_or_default(&settings_path);
        let resolved = resolve_startup_device_id(&s, &[], !mock_mode);
        let eff = resolve_effective_output(&s, resolved.as_deref());
        let cfg = OutputTargetConfig::new(eff.backend, eff.device_id.clone());
        #[cfg(test)]
        let cfg = {
            let mut c = cfg;
            c.test.mock_mode = mock_mode;
            c
        };
        let target = Arc::new(Mutex::new(cfg));
        let opts = PlayerOptions {
            backend: eff.backend,
            device_id: eff.device_id,
            dsd_mode: s.dsd_mode.into(),
            dop_enabled_for_device: eff.dop_enabled,
            thread_init_hook: Some(Arc::new(|| drop(ensure_mta()))),
            ..PlayerOptions::default()
        };
        let p = Player::with_options(AppAudioOutput::new(Arc::clone(&target)), opts)
            .map_err(|e| translate_output_error(&e))?;
        Ok(Self {
            player: Arc::new(p),
            target,
            settings: Arc::new(Mutex::new(s)),
            settings_path,
            resolved_device_id: Arc::new(Mutex::new(resolved)),
            enumerated_devices: Arc::default(),
            last_error: Arc::default(),
            last_incompat: Arc::default(),
            pending_incompat: Arc::default(),
            watch: Arc::new(Mutex::new(DeviceWatchState::new(!mock_mode))),
            fanout: EngineEventFanout::new(),
            queue_state: AppQueueState::new(),
            #[cfg(test)]
            sound_settings_opens: Arc::default(),
            spec_cache: Arc::default(),
            endpoint_guard: EndpointGuardShared::default(),
        })
    }
    #[must_use]
    pub fn player(&self) -> &Arc<Player> {
        &self.player
    }
    #[must_use]
    pub fn fanout(&self) -> &EngineEventFanout {
        &self.fanout
    }
    #[must_use]
    pub fn queue_state(&self) -> &AppQueueState {
        &self.queue_state
    }
    #[cfg(test)]
    #[must_use]
    pub fn is_mock_mode(&self) -> bool {
        self.target.lock().is_ok_and(|g| g.test.mock_mode)
    }
    pub fn settings(&self) -> AppSettings {
        let g = self.settings.lock();
        g.map_or_else(|e| e.into_inner().clone(), |g| g.clone())
    }
    pub fn clear_compat_state(&self) {
        if let Ok(mut g) = self.last_error.lock() {
            *g = None;
        }
        if let Ok(mut g) = self.last_incompat.lock() {
            *g = None;
        }
        self.clear_reconnect_prompt();
    }
    pub(crate) fn record_output_error(&self, err: &OutputError, queue_pending: bool) -> String {
        let msg = translate_output_error(err);
        if let Ok(mut g) = self.last_error.lock() {
            *g = Some(msg.clone());
        }
        let eff = self.effective_output();
        let inc = map_incompat(err, eff.backend, eff.device_id.as_deref());
        if let Ok(mut g) = self.last_incompat.lock() {
            *g = inc.clone();
        }
        if queue_pending
            && let Some(p) = inc
            && let Ok(mut q) = self.pending_incompat.lock()
        {
            q.push(p);
        }
        msg
    }
    pub fn record_command_result<T>(&self, res: Result<T, OutputError>) -> Result<T, String> {
        res.inspect(|_| self.clear_compat_state())
            .map_err(|e| self.record_output_error(&e, true))
    }
    pub fn drain_pending_incompat(&self) -> Vec<IncompatPayload> {
        let g = self.pending_incompat.lock();
        g.map_or_else(|_| Vec::new(), |mut q| std::mem::take(&mut *q))
    }
    #[must_use]
    pub fn last_incompat(&self) -> Option<IncompatPayload> {
        self.last_incompat.lock().ok().and_then(|g| g.clone())
    }
    pub fn drain_player_events(&self) -> Vec<PlayerEvent> {
        let evs = self.player.drain_events();
        for ev in &evs {
            if let PlayerEvent::OutputError { kind } = ev {
                let _ = self.record_output_error(kind, false);
            }
        }
        self.fanout.broadcast(&evs);
        evs
    }
    pub fn rich_snapshot(&self, lib: &LibraryHandle) -> PlayerSnapshotDto {
        build_rich_snapshot(self, lib)
    }
}
