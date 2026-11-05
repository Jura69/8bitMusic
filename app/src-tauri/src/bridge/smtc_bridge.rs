// SPDX-License-Identifier: GPL-3.0-or-later

//! Windows SMTC bridge on dedicated `"bitmusic-smtc"` thread via `souvlaki` 0.9.3.

use crate::bridge::engine_bridge::EngineHandle;
use crate::bridge::library_handle::LibraryHandle;
use crate::bridge::open_requests::normalize_canonical_path;
use bitmusic_engine_core::{PlayerEvent, PlayerState};
use bitmusic_library::{CoverContext, cover_file_path};
use std::{fs, path::Path, sync::mpsc::Receiver, time::Duration, time::Instant};

pub const SMTC_TIMELINE_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtcAction {
    Play,
    Pause,
    Toggle,
    Stop,
    Next,
    Previous,
    SeekAbsoluteMs(u64),
    SeekRelativeMs(i64),
}

#[must_use]
pub fn build_smtc_cover_url(covers_dir: &Path, cover_id: Option<&str>) -> Option<String> {
    let cid = cover_id?.trim();
    if cid.is_empty() {
        return None;
    }
    let candidate = cover_file_path(covers_dir, cid, "l")?;
    if !candidate.is_file() {
        return None;
    }
    let norm = normalize_canonical_path(fs::canonicalize(&candidate).unwrap_or(candidate));
    let win_path = norm.to_string_lossy().replace('/', r"\");
    Some(format!("file://{win_path}"))
}

#[cfg(target_os = "windows")]
#[must_use]
pub fn map_smtc_event(event: &souvlaki::MediaControlEvent) -> Option<SmtcAction> {
    use souvlaki::{MediaControlEvent as E, SeekDirection};
    let ms = |d: &Duration| d.as_millis() as i64;
    match event {
        E::Play => Some(SmtcAction::Play),
        E::Pause => Some(SmtcAction::Pause),
        E::Toggle => Some(SmtcAction::Toggle),
        E::Stop => Some(SmtcAction::Stop),
        E::Next => Some(SmtcAction::Next),
        E::Previous => Some(SmtcAction::Previous),
        E::SetPosition(pos) => Some(SmtcAction::SeekAbsoluteMs(pos.0.as_millis() as u64)),
        E::Seek(SeekDirection::Forward) => Some(SmtcAction::SeekRelativeMs(5_000)),
        E::Seek(SeekDirection::Backward) => Some(SmtcAction::SeekRelativeMs(-5_000)),
        E::SeekBy(SeekDirection::Forward, d) => Some(SmtcAction::SeekRelativeMs(ms(d))),
        E::SeekBy(SeekDirection::Backward, d) => Some(SmtcAction::SeekRelativeMs(-ms(d))),
        _ => None,
    }
}

/// Dispatches an `SmtcAction` exclusively through the `EngineHandle` control channel.
pub fn apply_smtc_action(engine: &EngineHandle, action: SmtcAction) -> Result<(), String> {
    let p = engine.player();
    match action {
        SmtcAction::Play | SmtcAction::Toggle => match p.snapshot().state {
            PlayerState::Playing if action == SmtcAction::Toggle => {
                engine.record_command_result(p.pause())
            }
            PlayerState::Paused => engine.record_command_result(p.resume()),
            _ => {
                engine.ensure_playback_output_resolved();
                engine.record_command_result(p.play())
            }
        },
        SmtcAction::Pause => engine.record_command_result(p.pause()),
        SmtcAction::Stop => engine.record_command_result(p.stop()),
        SmtcAction::Next => engine.record_command_result(p.next_track()),
        SmtcAction::Previous => engine.record_command_result(p.previous_track()),
        SmtcAction::SeekAbsoluteMs(ms) => {
            engine.record_command_result(p.seek(Duration::from_millis(ms)))
        }
        SmtcAction::SeekRelativeMs(delta_ms) => {
            let cur = p.snapshot().position_ms as i64;
            let target = (cur + delta_ms).max(0) as u64;
            engine.record_command_result(p.seek(Duration::from_millis(target)))
        }
    }
}

#[cfg(target_os = "windows")]
fn sync_smtc_state(
    controls: &mut souvlaki::MediaControls,
    engine: &EngineHandle,
    lib: &LibraryHandle,
    cover_ctx: &CoverContext,
    track_dirty: bool,
) {
    use souvlaki::{MediaMetadata, MediaPlayback, MediaPosition};
    let snap = engine.player().snapshot();
    if track_dirty {
        if let Some(tr) = snap
            .track_id
            .and_then(|t| lib.track_by_id(t.0 as i64).ok().flatten())
        {
            let cover_url = build_smtc_cover_url(&cover_ctx.covers_dir, tr.cover_id.as_deref());
            let dur_ms = snap.duration_ms.max(tr.duration_ms);
            let _ = controls.set_metadata(MediaMetadata {
                title: Some(tr.title.as_str()),
                artist: Some(tr.artist.as_str()),
                album: Some(tr.album.as_str()),
                cover_url: cover_url.as_deref(),
                duration: (dur_ms > 0).then(|| Duration::from_millis(dur_ms)),
            });
        } else {
            let _ = controls.set_metadata(MediaMetadata::default());
        }
    }
    let progress = Some(MediaPosition(Duration::from_millis(snap.position_ms)));
    let playback = match snap.state {
        PlayerState::Playing => MediaPlayback::Playing { progress },
        PlayerState::Paused => MediaPlayback::Paused { progress },
        PlayerState::Stopped | PlayerState::Error => MediaPlayback::Stopped,
    };
    let _ = controls.set_playback(playback);
}

#[cfg(target_os = "windows")]
fn run_smtc_loop(
    mut controls: souvlaki::MediaControls,
    rx: Receiver<PlayerEvent>,
    engine: EngineHandle,
    lib: LibraryHandle,
    cover_ctx: CoverContext,
) {
    sync_smtc_state(&mut controls, &engine, &lib, &cover_ctx, true);
    let mut last_timeline = Instant::now();
    loop {
        let (mut track_dirty, mut state_dirty) = (false, false);
        if let Ok(first) = rx.recv_timeout(Duration::from_millis(500)) {
            for ev in std::iter::once(first).chain(rx.try_iter()) {
                match ev {
                    PlayerEvent::TrackChanged { .. } => (track_dirty, state_dirty) = (true, true),
                    PlayerEvent::StateChanged(_) => state_dirty = true,
                    _ => {}
                }
            }
        }
        let is_playing = engine.player().snapshot().state == PlayerState::Playing;
        if track_dirty
            || state_dirty
            || (is_playing && last_timeline.elapsed() >= SMTC_TIMELINE_INTERVAL)
        {
            sync_smtc_state(&mut controls, &engine, &lib, &cover_ctx, track_dirty);
            last_timeline = Instant::now();
        }
    }
}

/// Spawns the dedicated `"bitmusic-smtc"` thread after obtaining the main window's Win32 `HWND`.
#[cfg(target_os = "windows")]
pub fn spawn_smtc_bridge(
    hwnd_raw: isize,
    engine: EngineHandle,
    lib: LibraryHandle,
    cover_ctx: CoverContext,
) {
    let rx = engine.fanout().subscribe();
    let _ = std::thread::Builder::new()
        .name("bitmusic-smtc".into())
        .spawn(move || {
            use souvlaki::{MediaControls, PlatformConfig};
            let config = PlatformConfig {
                dbus_name: "io.github.jura69.bitmusic",
                display_name: "8bitMusic",
                hwnd: Some(hwnd_raw as *mut std::ffi::c_void),
            };
            let mut controls = match MediaControls::new(config) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("[bitmusic-smtc] MediaControls init failed: {e:?}");
                    return;
                }
            };
            let eng_cb = engine.clone();
            if controls
                .attach(move |ev| {
                    if let Some(act) = map_smtc_event(&ev) {
                        let _ = apply_smtc_action(&eng_cb, act);
                    }
                })
                .is_ok()
            {
                run_smtc_loop(controls, rx, engine, lib, cover_ctx);
            }
        });
}
