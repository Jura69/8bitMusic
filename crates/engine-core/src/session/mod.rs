// SPDX-License-Identifier: GPL-3.0-or-later
#![cfg_attr(not(test), deny(clippy::float_arithmetic))]

//! Output sessions and pipelines (null/file outputs, pipeline sessions). May use every
//! engine zone except `playback`.

pub mod file_output;
pub mod null_output;
pub mod pipeline;
pub mod pipeline_session;
