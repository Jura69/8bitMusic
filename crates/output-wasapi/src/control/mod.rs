// SPDX-License-Identifier: GPL-3.0-or-later

//! Control plane: device enumeration, endpoint volume, exclusive format negotiation, the
//! `AudioOutput` implementation and RT thread spawning. May use `rt`.

pub mod device_enumeration;
pub mod endpoint_hardware_volume;
pub mod exclusive_format;
pub mod exclusive_output;
pub(crate) mod render_thread_spawn;
