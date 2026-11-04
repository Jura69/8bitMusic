// SPDX-License-Identifier: GPL-3.0-or-later

//! The only engine zone allowed to touch floating-point samples: quantization of float and
//! lossy sources to integers (never reported bit-perfect). Callers: `decode::symphonia_buffer_pack`.

pub mod lossy_quantize;
