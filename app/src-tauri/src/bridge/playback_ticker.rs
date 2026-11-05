// SPDX-License-Identifier: GPL-3.0-or-later

//! 10 Hz (`100 ms`) non-RT UI bridge thread streaming `PlaybackTick` over `tauri::ipc::Channel`
//! and emitting discrete `PlayerEvent`s and device/incompatibility events via `tauri::Emitter`.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::queue_persistence::poll_persistence_subscriber;
use crate::wire::dto::{BitPerfectDto, PlaybackTick, VolumeCapsDto, player_state_str};
use crate::wire::incompat_payload::map_incompat;
use crate::wire::spec_formatting::{format_device_label, translate_output_error};
use bitmusic_engine_core::PlayerEvent;
use serde_json::json;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::ipc::Channel;
use tauri::{AppHandle, Emitter, Runtime};

pub const TICK_INTERVAL: Duration = Duration::from_millis(100);

#[must_use]
pub fn build_playback_tick(engine: &EngineHandle) -> PlaybackTick {
    let snap = engine.player().snapshot();
    let underruns_track = snap
        .track_id
        .map_or(0, |tid| engine.player().track_underruns(tid));
    PlaybackTick {
        position_ms: snap.position_ms,
        duration_ms: snap.duration_ms,
        state: player_state_str(snap.state).to_string(),
        underruns_track,
        bit_perfect_ok: snap.bit_perfect.ok,
    }
}

#[derive(Clone, Default)]
pub struct PlaybackSubscriberState {
    channel: Arc<Mutex<Option<Channel<PlaybackTick>>>>,
    last_sent: Arc<Mutex<Option<PlaybackTick>>>,
}

impl PlaybackSubscriberState {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn subscribe(&self, engine: &EngineHandle, ch: Channel<PlaybackTick>) {
        let initial = build_playback_tick(engine);
        let _ = ch.send(initial.clone());
        if let Ok(mut last) = self.last_sent.lock() {
            *last = Some(initial);
        }
        if let Ok(mut guard) = self.channel.lock() {
            *guard = Some(ch);
        }
    }

    pub fn send_if_needed(&self, tick: &PlaybackTick) {
        let Ok(mut guard) = self.channel.lock() else {
            return;
        };
        let Some(ref ch) = *guard else {
            return;
        };
        if let Ok(mut last) = self.last_sent.lock() {
            if last.as_ref() == Some(tick) && tick.state != "playing" {
                return;
            }
            *last = Some(tick.clone());
        }
        if ch.send(tick.clone()).is_err() {
            *guard = None;
        }
    }
}

pub fn emit_player_events<R: Runtime>(app: &AppHandle<R>, engine: &EngineHandle) {
    let watch_rep = engine.poll_device_watch();
    if watch_rep.devices_changed {
        let _ = app.emit(
            "devices-changed",
            json!({ "default_label": watch_rep.default_label_updated }),
        );
    }
    if let Some(prompt) = watch_rep.reconnected {
        let _ = app.emit("device-reconnected", &prompt);
    }
    for inc in engine.drain_pending_incompat() {
        let _ = app.emit("output-incompat", &inc);
    }
    let evs = engine.drain_player_events();
    if evs.is_empty() {
        return;
    }
    let backend = engine.effective_output().backend;
    let dev_id = engine.effective_device_id();
    for ev in evs {
        match ev {
            PlayerEvent::TrackChanged { track_id, index } => {
                let _ = app.emit(
                    "track-changed",
                    json!({ "track_id": track_id.0 as i64, "index": index }),
                );
            }
            PlayerEvent::StateChanged(st) => {
                let _ = app.emit("player-state", json!({ "state": player_state_str(st) }));
            }
            PlayerEvent::OutputError { kind } => {
                let msg = translate_output_error(&kind);
                let _ = app.emit("output-error", json!({ "message": msg }));
                if let Some(inc) = map_incompat(&kind, backend, dev_id.as_deref()) {
                    let _ = app.emit("output-incompat", &inc);
                }
            }
            PlayerEvent::BitPerfectChanged(bp) => {
                let _ = app.emit("bitperfect-changed", BitPerfectDto::from(&bp));
            }
            PlayerEvent::VolumeCapsChanged(caps) => {
                let _ = app.emit("volume-caps-changed", VolumeCapsDto::from(&caps));
            }
            PlayerEvent::FormatReopened { gap_ms, format } => {
                let label = format_device_label(&format, backend);
                let _ = app.emit(
                    "format-reopened",
                    json!({ "gap_ms": gap_ms, "device_label": label }),
                );
            }
        }
    }
}

pub fn spawn_playback_ticker<R: Runtime>(
    app: AppHandle<R>,
    engine: EngineHandle,
    lib: LibraryHandle,
    sub: PlaybackSubscriberState,
) {
    let persist_rx = engine.fanout().subscribe();
    let _ = thread::Builder::new()
        .name("bitmusic-ui-ticker".into())
        .spawn(move || {
            let mut last_persist = Instant::now();
            loop {
                thread::sleep(TICK_INTERVAL);
                emit_player_events(&app, &engine);
                poll_persistence_subscriber(&persist_rx, &engine, &lib, &mut last_persist);
                let tick = build_playback_tick(&engine);
                sub.send_if_needed(&tick);
            }
        });
}
