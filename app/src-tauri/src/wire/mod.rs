// SPDX-License-Identifier: GPL-3.0-or-later

//! IPC wire types (DTOs) and the formatting/translation that turns engine values into
//! user-facing text. May use `settings`.

pub mod bit_perfect_reason_translation;
pub mod dto;
pub mod dto_library;
pub mod dto_snapshot;
pub mod incompat_payload;
pub mod output_error_translation;
pub mod spec_formatting;
