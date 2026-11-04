// SPDX-License-Identifier: GPL-3.0-or-later

//! SQLite schema, migrations (`PRAGMA user_version`, pre-upgrade `VACUUM INTO` backup) and
//! the cover queue table. The only zone allowed to hold DDL; depends on no other zone.

pub mod schema_migrations;
pub mod schema_v2_covers_queue;
