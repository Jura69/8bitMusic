// SPDX-License-Identifier: GPL-3.0-or-later

//! Folder scanning, tag reading (incl. DSD tags), scan classification and cover backfill.
//! May use `store`, `cover`, `query`.

pub mod cover_backfill;
pub(crate) mod dsd_tag_reader;
pub mod external_track_db;
pub mod folder_scanner;
pub(crate) mod folder_scanner_db;
pub(crate) mod scan_classification;
pub mod startup_cover_backfill;
pub mod tag_reader;
