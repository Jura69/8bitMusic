// SPDX-License-Identifier: GPL-3.0-or-later

//! WASAPI `IMMNotificationClient` hot-plug watcher (`bitmusic-device-watch` MTA thread).
//! Holds and drops `DeviceEventRegistration` on the watcher thread itself; COM callbacks only
//! `try_send` into a bounded channel without locking or re-entering `DeviceEnumerator`.

use crate::control::device_enumeration::ensure_mta;
use bitmusic_engine_core::OutputError;
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::thread::{self, JoinHandle};
use wasapi::{DeviceEnumerator, DeviceEventCallbacks, DeviceState, Direction, Role};

/// Simplified endpoint state reported by `IMMNotificationClient::OnDeviceStateChanged`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndpointState {
    Active,
    Disabled,
    NotPresent,
    Unplugged,
}

impl From<DeviceState> for EndpointState {
    fn from(s: DeviceState) -> Self {
        match s {
            DeviceState::Active => Self::Active,
            DeviceState::Disabled => Self::Disabled,
            DeviceState::NotPresent => Self::NotPresent,
            DeviceState::Unplugged => Self::Unplugged,
        }
    }
}

/// Hot-plug event emitted by the WASAPI device notification callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WasapiDeviceEvent {
    Added {
        device_id: String,
    },
    Removed {
        device_id: String,
    },
    StateChanged {
        device_id: String,
        state: EndpointState,
    },
    DefaultRenderChanged {
        device_id: Option<String>,
    },
}

impl WasapiDeviceEvent {
    /// Returns `true` if this event indicates `target_id` was removed or became non-Active.
    #[must_use]
    pub fn is_loss_of(&self, target_id: &str) -> bool {
        match self {
            Self::Removed { device_id } => device_id == target_id,
            Self::StateChanged { device_id, state } => {
                device_id == target_id && *state != EndpointState::Active
            }
            Self::Added { .. } | Self::DefaultRenderChanged { .. } => false,
        }
    }

    /// Returns `Some(device_id)` if this event indicates an endpoint was added or became Active.
    #[must_use]
    pub fn active_or_added_id(&self) -> Option<&str> {
        match self {
            Self::Added { device_id }
            | Self::StateChanged {
                device_id,
                state: EndpointState::Active,
            } => Some(device_id.as_str()),
            Self::Removed { .. }
            | Self::StateChanged { .. }
            | Self::DefaultRenderChanged { .. } => None,
        }
    }
}

/// Owns the `bitmusic-device-watch` MTA thread and receives hot-plug events.
pub struct DeviceWatchHandle {
    event_rx: Receiver<WasapiDeviceEvent>,
    stop_tx: Option<SyncSender<()>>,
    join: Option<JoinHandle<()>>,
}

impl DeviceWatchHandle {
    /// Spawns the `bitmusic-device-watch` MTA thread and registers `IMMNotificationClient`.
    pub fn spawn() -> Result<Self, OutputError> {
        let (event_tx, event_rx) = mpsc::sync_channel(64);
        let (stop_tx, stop_rx) = mpsc::sync_channel(1);
        let (init_tx, init_rx) = mpsc::sync_channel::<Result<(), OutputError>>(1);
        let join = thread::Builder::new()
            .name("bitmusic-device-watch".into())
            .spawn(move || run_watch_thread(event_tx, stop_rx, init_tx))
            .map_err(|e| OutputError::IoError(e.to_string()))?;
        match init_rx.recv() {
            Ok(Ok(())) => Ok(Self {
                event_rx,
                stop_tx: Some(stop_tx),
                join: Some(join),
            }),
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(e) => {
                let _ = join.join();
                Err(OutputError::BackendError(format!(
                    "device watch init channel closed: {e}"
                )))
            }
        }
    }

    /// Creates a deterministic mock `DeviceWatchHandle` paired with an event injector for tests.
    #[cfg(any(test, feature = "mock-endpoint"))]
    #[must_use]
    pub fn new_mock() -> (Self, SyncSender<WasapiDeviceEvent>) {
        let (event_tx, event_rx) = mpsc::sync_channel(64);
        let h = Self {
            event_rx,
            stop_tx: None,
            join: None,
        };
        (h, event_tx)
    }

    /// Drains all pending `WasapiDeviceEvent`s without blocking.
    #[must_use]
    pub fn drain_events(&self) -> Vec<WasapiDeviceEvent> {
        let mut out = Vec::new();
        while let Ok(ev) = self.event_rx.try_recv() {
            out.push(ev);
        }
        out
    }
}

impl Drop for DeviceWatchHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(j) = self.join.take() {
            let _ = j.join();
        }
    }
}

fn run_watch_thread(
    event_tx: SyncSender<WasapiDeviceEvent>,
    stop_rx: Receiver<()>,
    init_tx: SyncSender<Result<(), OutputError>>,
) {
    if let Err(e) = ensure_mta() {
        let _ = init_tx.send(Err(e));
        return;
    }
    let enumerator = match DeviceEnumerator::new() {
        Ok(en) => en,
        Err(e) => {
            let _ = init_tx.send(Err(OutputError::BackendError(e.to_string())));
            return;
        }
    };
    let mut cbs = DeviceEventCallbacks::new();
    let tx_added = event_tx.clone();
    cbs.set_device_added_callback(move |device_id| {
        let _ = tx_added.try_send(WasapiDeviceEvent::Added { device_id });
    });
    let tx_removed = event_tx.clone();
    cbs.set_device_removed_callback(move |device_id| {
        let _ = tx_removed.try_send(WasapiDeviceEvent::Removed { device_id });
    });
    let tx_state = event_tx.clone();
    cbs.set_device_state_callback(move |device_id, state| {
        let _ = tx_state.try_send(WasapiDeviceEvent::StateChanged {
            device_id,
            state: state.into(),
        });
    });
    cbs.set_default_device_callback(move |dir, role, device_id| {
        if matches!(dir, Direction::Render) && matches!(role, Role::Multimedia | Role::Console) {
            let _ = event_tx.try_send(WasapiDeviceEvent::DefaultRenderChanged { device_id });
        }
    });
    let _registration = match enumerator.register_notification_callback(cbs) {
        Ok(reg) => reg,
        Err(e) => {
            let _ = init_tx.send(Err(OutputError::BackendError(e.to_string())));
            return;
        }
    };
    let _ = init_tx.send(Ok(()));
    let _ = stop_rx.recv();
}
