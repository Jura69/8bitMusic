// SPDX-License-Identifier: GPL-3.0-or-later

//! Non-RT ASIO control plane: registry lookup with HKCU hijack check, STA driver thread,
//! format/rate/DSD probing, wrapper detection, and the `AudioOutput` implementation.

pub mod asio_output;
pub mod asio_probe;
pub mod asio_wrapper_detection;
pub mod driver_registry;
pub mod driver_thread;
pub mod rt_context_alloc;
