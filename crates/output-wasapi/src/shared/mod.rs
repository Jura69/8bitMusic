// SPDX-License-Identifier: GPL-3.0-or-later

//! Explicit shared-mode fallback; the only module in the repository allowed to touch
//! `AUDCLNT_SHAREMODE_SHARED`, `AUDCLNT_STREAMFLAGS_AUTOCONVERTPCM` or `SRC_DEFAULT_QUALITY`.

pub mod shared_output;
pub(crate) mod shared_render_loop;
