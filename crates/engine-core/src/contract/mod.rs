// SPDX-License-Identifier: GPL-3.0-or-later

//! Frozen engine contracts: formats, `AudioOutput`, `OutputShared`, negotiation and volume
//! caps. Protected path; depends on no other zone.

pub mod format;
pub mod negotiate;
#[cfg(test)]
mod negotiate_tests;
pub mod output;
pub mod output_shared;
pub mod volume_caps_rules;
