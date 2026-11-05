// SPDX-License-Identifier: GPL-3.0-or-later

//! Command surface exposed to the Tauri webview (explicitly allowlisted in `build.rs`).

pub mod compat_commands;
pub mod library_commands;
pub mod library_scan_commands;
pub mod open_commands;
pub mod output_commands;
pub mod player_commands;
pub mod playlist_commands;

pub use compat_commands::*;
pub use library_commands::*;
pub use library_scan_commands::*;
pub use open_commands::*;
pub use output_commands::*;
pub use player_commands::*;
pub use playlist_commands::*;
