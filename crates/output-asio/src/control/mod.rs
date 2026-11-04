// SPDX-License-Identifier: GPL-3.0-or-later

//! Control plane: driver registry, probing, the STA driver thread, the `AudioOutput`
//! implementation and RT context allocation. May use `ffi` and `rt`.

pub mod asio_output;
pub mod asio_probe;
pub mod driver_registry;
pub mod driver_thread;
pub mod rt_context_alloc;
