// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(
    not(test),
    deny(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::todo,
        clippy::unimplemented,
        clippy::indexing_slicing,
        clippy::disallowed_methods,
        clippy::disallowed_types,
        clippy::disallowed_macros,
        clippy::float_arithmetic
    )
)]

//! Real-time ring reader, silence fill and hash tap. Runs on the render callback: no
//! allocation, locks, I/O or panics. May use `contract` and `codec`.

pub mod hash_tap;
pub(crate) mod rt_bytes;
pub mod rt_ring_reader;
pub mod rt_silence;
