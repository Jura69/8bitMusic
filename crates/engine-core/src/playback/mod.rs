// SPDX-License-Identifier: GPL-3.0-or-later

//! Player transport, queue, decoder prefetch and gapless track boundaries; the top engine
//! zone.

pub mod decoder_prefetch;
pub mod play_queue;
pub mod player;
pub(crate) mod player_actions;
pub(crate) mod player_control;
pub(crate) mod player_session;
pub mod player_snapshot;
pub(crate) mod player_worker;
pub mod track_boundaries;
