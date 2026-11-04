// SPDX-License-Identifier: GPL-3.0-or-later

//! `EngineHandle`: thread-safe bridge between Tauri commands/UI ticker and `bitmusic_engine_core::Player`.

use crate::bridge::dynamic_output::{AppAudioOutput, OutputTargetConfig};
use crate::bridge::library_handle::{
    LibraryHandle, inspect_track_spec_warnings, resolve_source_label,
};
use crate::bridge::output_device_enumeration::enumerate_backend_devices;
use crate::settings::app_settings::{AppSettings, BackendChoice, DsdModeChoice};
use crate::wire::dto::{
    BitPerfectDto, OutputDeviceDto, PlayerSnapshotDto, TrackDto, VolumeCapsDto, player_state_str,
};
use crate::wire::output_error_translation::translate_output_error;
use crate::wire::spec_formatting::format_device_label;
use bitmusic_engine_core::{OutputError, Player, PlayerCommand, PlayerEvent, PlayerOptions};
use bitmusic_output_wasapi::ensure_mta;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

type SpecCacheEntry = (i64, Vec<String>, Option<u8>);

#[derive(Clone)]
pub struct EngineHandle {
    player: Arc<Player>,
    target: Arc<Mutex<OutputTargetConfig>>,
    settings: Arc<Mutex<AppSettings>>,
    settings_path: PathBuf,
    enumerated_devices: Arc<Mutex<Vec<String>>>,
    last_error: Arc<Mutex<Option<String>>>,
    spec_cache: Arc<Mutex<Option<SpecCacheEntry>>>,
}

impl EngineHandle {
    pub fn new(settings_path: impl Into<PathBuf>) -> Result<Self, String> {
        let settings_path = settings_path.into();
        let s = AppSettings::load_or_default(&settings_path);
        let target = Arc::new(Mutex::new(OutputTargetConfig {
            backend: s.backend.into(),
            device_id: s.device_id.clone(),
        }));
        let mta_hook = Arc::new(|| {
            let _ = ensure_mta();
        });
        let opts = PlayerOptions {
            backend: s.backend.into(),
            device_id: s.device_id.clone(),
            dsd_mode: s.dsd_mode.into(),
            dop_enabled_for_device: s.is_dop_enabled_for(s.device_id.as_deref()),
            thread_init_hook: Some(mta_hook),
            ..PlayerOptions::default()
        };
        let player = Player::with_options(AppAudioOutput::new(Arc::clone(&target)), opts)
            .map_err(|e| translate_output_error(&e))?;
        Ok(Self {
            player: Arc::new(player),
            target,
            settings: Arc::new(Mutex::new(s)),
            settings_path,
            enumerated_devices: Arc::new(Mutex::new(Vec::new())),
            last_error: Arc::new(Mutex::new(None)),
            spec_cache: Arc::new(Mutex::new(None)),
        })
    }

    #[must_use]
    pub fn player(&self) -> &Arc<Player> {
        &self.player
    }
    pub fn settings(&self) -> AppSettings {
        self.settings
            .lock()
            .map_or_else(|e| e.into_inner().clone(), |g| g.clone())
    }
    pub fn set_last_error(&self, msg: Option<String>) {
        if let Ok(mut g) = self.last_error.lock() {
            *g = msg;
        }
    }

    pub fn record_command_result<T>(&self, res: Result<T, OutputError>) -> Result<T, String> {
        res.inspect(|_| self.set_last_error(None)).map_err(|e| {
            let msg = translate_output_error(&e);
            self.set_last_error(Some(msg.clone()));
            msg
        })
    }

    pub fn list_devices(&self, backend: BackendChoice) -> Result<Vec<OutputDeviceDto>, String> {
        let out = enumerate_backend_devices(&self.settings(), backend)?;
        if let Ok(mut g) = self.enumerated_devices.lock() {
            *g = out.iter().map(|d| d.id.clone()).collect();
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
        if !self
            .enumerated_devices
            .lock()
            .is_ok_and(|l| clean.as_ref().is_none_or(|r| l.contains(r)))
        {
            return Err("Thiết bị không nằm trong danh sách vừa liệt kê.".into());
        }
        let _ = self.player.stop();
        if let Ok(mut t) = self.target.lock() {
            (t.backend, t.device_id) = (backend.into(), clean.clone());
        }
        let mut g = self.settings.lock().map_err(|_| "lock err".to_string())?;
        (g.backend, g.device_id, g.dsd_mode) = (backend, clean.clone(), dsd_mode);
        let _ = g.save(&self.settings_path);
        let (updated, dop) = (g.clone(), g.is_dop_enabled_for(clean.as_deref()));
        drop(g);
        let cmd = PlayerCommand::SetOutput {
            backend: backend.into(),
            device_id: clean.clone(),
            dsd_mode: dsd_mode.into(),
        };
        self.record_command_result(self.player.send(cmd))?;
        self.record_command_result(self.player.set_dop_enabled(clean, dop))?;
        Ok(updated)
    }

    pub fn set_dop_enabled(&self, device_id: &str, enabled: bool) -> Result<AppSettings, String> {
        let mut g = self.settings.lock().map_err(|_| "lock err".to_string())?;
        g.set_dop_enabled(device_id, enabled);
        let _ = g.save(&self.settings_path);
        let updated = g.clone();
        drop(g);
        let res = self
            .player
            .set_dop_enabled(Some(device_id.trim().into()), enabled);
        self.record_command_result(res)?;
        Ok(updated)
    }

    pub fn drain_player_events(&self) -> Vec<PlayerEvent> {
        let evs = self.player.drain_events();
        for ev in &evs {
            if let PlayerEvent::OutputError { kind } = ev {
                self.set_last_error(Some(translate_output_error(kind)));
            }
        }
        evs
    }

    pub fn rich_snapshot(&self, lib: &LibraryHandle) -> PlayerSnapshotDto {
        let (snap, s) = (self.player.snapshot(), self.settings());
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
        let src_fmt = snap.source_format.as_ref();
        let dev_fmt = snap.device_format.as_ref();
        PlayerSnapshotDto {
            state: player_state_str(snap.state).to_string(),
            track_id: tid_i64,
            position_ms: snap.position_ms,
            duration_ms: snap
                .duration_ms
                .max(td.as_ref().map_or(0, |t| t.duration_ms)),
            underruns_track: snap
                .track_id
                .map_or(0, |id| self.player.track_underruns(id)),
            backend: snap.backend.into(),
            device_id: s.device_id.clone(),
            dsd_mode: s.dsd_mode,
            dop_enabled: s.is_dop_enabled_for(s.device_id.as_deref()),
            source_label: resolve_source_label(src_fmt, td.as_ref(), declared_bits),
            device_label: dev_fmt.map(|df| format_device_label(df, snap.backend)),
            track: td,
            spec_warnings,
            bit_perfect: BitPerfectDto::from(&snap.bit_perfect),
            volume_caps: VolumeCapsDto::from(&snap.volume_caps),
            volume_db: snap.volume_db,
            last_error: self.last_error.lock().ok().and_then(|g| g.clone()),
        }
    }
}
