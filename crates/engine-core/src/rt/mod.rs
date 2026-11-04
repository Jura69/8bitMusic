// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time ring reader, silence fill and hash tap. Runs on the render callback: no
//! allocation, locks, I/O or panics. May use `contract` and `codec`.

pub mod hash_tap;
pub mod rt_ring_reader;
pub mod rt_silence;
