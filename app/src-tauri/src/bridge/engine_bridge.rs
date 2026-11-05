// SPDX-License-Identifier: GPL-3.0-or-later

//! `EngineHandle`: thread-safe bridge between Tauri commands/UI ticker and `bitmusic_engine_core::Player`.

use crate::bridge::device_watch_bridge::DeviceWatchState;
use crate::bridge::dynamic_output::{AppAudioOutput, OutputTargetConfig};
use crate::bridge::effective_output::{resolve_effective_output, resolve_startup_device_id};
use crate::bridge::library_handle::{
    LibraryHandle, inspect_track_spec_warnings, resolve_source_label,
};
use crate::settings::app_settings::AppSettings;
use crate::wire::dto::{
    BitPerfectDto, PlayerSnapshotDto, TrackDto, VolumeCapsDto, player_state_str,
};
use crate::wire::incompat_payload::{IncompatPayload, map_incompat};
use crate::wire::output_error_translation::translate_output_error;
use crate::wire::spec_formatting::{backend_wire_key, format_device_label};
use bitmusic_engine_core::{OutputError, Player, PlayerEvent, PlayerOptions};
use bitmusic_output_wasapi::ensure_mta;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::{path::PathBuf, sync::Arc, sync::Mutex};

type SpecCacheEntry = (i64, Vec<String>, Option<u8>);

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
    #[cfg(test)]
    pub(crate) sound_settings_opens: Arc<AtomicUsize>,
    spec_cache: Arc<Mutex<Option<SpecCacheEntry>>>,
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
            #[cfg(test)]
            sound_settings_opens: Arc::default(),
            spec_cache: Arc::default(),
        })
    }
    #[must_use]
    pub fn player(&self) -> &Arc<Player> {
        &self.player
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
        evs
    }
    pub fn rich_snapshot(&self, lib: &LibraryHandle) -> PlayerSnapshotDto {
        let snap = self.player.snapshot();
        let (s, eff) = (self.settings(), self.effective_output());
        let tid_i64 = snap.track_id.map(|t| t.0 as i64);
        let lt = tid_i64.and_then(|id| lib.track_by_id(id).ok().flatten());
        let (spec_warnings, declared_bits) = lt.as_ref().map_or((Vec::new(), None), |t| {
            let hit = self.spec_cache.lock().ok().and_then(|g| g.clone());
            if let Some((_, w, db)) = hit.filter(|(c, _, _)| *c == t.id) {
                return (w, db);
            }
            let (w, db) = inspect_track_spec_warnings(t);
            if let Ok(mut g) = self.spec_cache.lock() {
                *g = Some((t.id, w.clone(), db));
            }
            (w, db)
        });
        let td = lt.map(TrackDto::from);
        let (src_fmt, dev_fmt) = (snap.source_format.as_ref(), snap.device_format.as_ref());
        let dur_t = td.as_ref().map_or(0, |t| t.duration_ms);
        let underruns = snap
            .track_id
            .map_or(0, |id| self.player.track_underruns(id));
        let last_error = self.last_error.lock().ok().and_then(|g| g.clone());
        PlayerSnapshotDto {
            state: player_state_str(snap.state).to_string(),
            track_id: tid_i64,
            position_ms: snap.position_ms,
            duration_ms: snap.duration_ms.max(dur_t),
            underruns_track: underruns,
            backend: s.backend,
            effective_backend: backend_wire_key(eff.backend).to_string(),
            effective_device_id: eff.device_id,
            device_id: s.device_id,
            dsd_mode: s.dsd_mode,
            dop_enabled: eff.dop_enabled,
            shared_devices: s.shared_devices,
            source_label: resolve_source_label(src_fmt, td.as_ref(), declared_bits),
            device_label: dev_fmt.map(|df| format_device_label(df, snap.backend)),
            track: td,
            spec_warnings,
            bit_perfect: BitPerfectDto::from(&snap.bit_perfect),
            volume_caps: VolumeCapsDto::from(&snap.volume_caps),
            volume_db: snap.volume_db,
            last_error,
            last_incompat: self.last_incompat(),
            reconnect_prompt: self.reconnect_prompt(),
        }
    }
}
