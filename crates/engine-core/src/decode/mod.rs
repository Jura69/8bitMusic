// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(not(test), deny(clippy::float_arithmetic))]

//! Source decoding and measurement (Symphonia PCM, DSD containers, bit-perfect status).
//! Every packet read is wrapped in `catch_unwind`. May use `contract`, `codec`, `rt`.

pub mod bit_perfect_status;
pub mod dsd;
pub mod flac_stream_source;
pub mod pcm_decoder;
pub mod source_codec_kind;
pub mod source_spec;
pub(crate) mod source_spec_accumulator;
pub mod symphonia_buffer_pack;
