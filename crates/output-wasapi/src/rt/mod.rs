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

//! Real-time render path. Runs on the WASAPI RT thread: no allocation in the period loop,
//! no locks, I/O or panics; depends on no other zone of this crate.

pub mod events_watchdog;
pub mod render_loop;
pub(crate) mod render_session;
