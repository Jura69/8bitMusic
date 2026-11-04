// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time ASIO callbacks, the published RT context slot and per-period interleaving.
//! Runs on the driver callback thread: no allocation, locks, I/O or panics. May use `ffi`.

pub mod channel_interleave;
pub mod rt_callbacks;
pub mod rt_context;
pub mod rt_context_slot;
