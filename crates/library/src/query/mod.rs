// SPDX-License-Identifier: GPL-3.0-or-later

//! Read-side catalog queries (tracks, albums, artists) and sanitized FTS5 search. May use
//! `store`.

pub mod fts_search;
pub mod library_album_queries;
pub mod library_queries;
