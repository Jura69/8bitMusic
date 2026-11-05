// SPDX-License-Identifier: GPL-3.0-or-later

//! Pure-Rust fake `IASIO` driver for CI; compiled only with the `fake-driver` feature so it
//! never links into the app or the probe.

pub mod fake_asio_driver;
mod fake_asio_driver_streaming;
mod fake_asio_driver_vtable;
pub mod fake_asio_profiles;
