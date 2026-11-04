// SPDX-License-Identifier: GPL-3.0-or-later

//! Real-time render path. Runs on the WASAPI RT thread: no allocation in the period loop,
//! no locks, I/O or panics; depends on no other zone of this crate.

pub mod render_loop;
pub(crate) mod render_session;
