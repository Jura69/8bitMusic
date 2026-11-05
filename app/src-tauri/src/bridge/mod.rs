// SPDX-License-Identifier: GPL-3.0-or-later

//! Bridges to the engine and the library: the only app zone allowed to use the output
//! backends. May use `settings` and `wire`.

pub mod compat_actions;
pub mod device_watch_bridge;
pub mod dynamic_output;
pub mod effective_output;
pub mod engine_bridge;
pub mod library_handle;
pub mod output_device_enumeration;
pub mod playback_ticker;
