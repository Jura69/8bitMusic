// SPDX-License-Identifier: GPL-3.0-or-later

use crate::commands::open_commands::handle_window_drag_drop;
use serde_json::json;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{Emitter, Window, WindowEvent};

pub const WINDOW_MINIMIZED_EVENT: &str = "window-minimized-changed";

static LAST_REPORTED_MINIMIZED: AtomicBool = AtomicBool::new(false);

#[must_use]
pub fn minimized_state_changed(minimized: bool) -> bool {
    LAST_REPORTED_MINIMIZED.swap(minimized, Ordering::Relaxed) != minimized
}

pub fn handle_window_event(window: &Window, event: &WindowEvent) {
    handle_window_drag_drop(window, event);
    if matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_)) {
        let minimized = window.is_minimized().unwrap_or(false);
        if minimized_state_changed(minimized) {
            let _ = window.emit(WINDOW_MINIMIZED_EVENT, json!({ "minimized": minimized }));
        }
    }
}
