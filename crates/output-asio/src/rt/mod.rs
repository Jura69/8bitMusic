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

//! Real-time ASIO callbacks, the published RT context slot and per-period interleaving.
//! Runs on the driver callback thread: no allocation, locks, I/O or panics. May use `ffi`.

pub mod channel_interleave;
pub mod right_aligned_int32_packing;
pub mod rt_callbacks;
pub mod rt_context;
pub mod rt_context_slot;
