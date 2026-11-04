// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(not(test), deny(clippy::float_arithmetic))]

//! Lossless integer sample packing (PCM alignment, DoP, AAC gapless trim). May use
//! `contract` only.

pub mod aac_gapless_trim;
pub mod dop_frame_packing;
pub mod dop_packing;
pub mod pcm_buffer_pack;
pub mod sample_packing;
