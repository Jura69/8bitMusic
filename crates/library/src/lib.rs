// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

//! Music library scanner, SQLite FTS5 catalog, and M3U8 playlist management.

pub mod folder_scanner;
pub(crate) mod folder_scanner_db;
pub mod fts_search;
pub mod library_queries;
pub mod m3u8_export;
pub mod playlists;
pub mod schema_migrations;
pub mod tag_reader;

pub use folder_scanner::{
    BATCH_SIZE, LibraryFolder, SUPPORTED_EXTENSIONS, ScanReport, add_folder,
    is_supported_audio_file, list_folders, remove_folder, scan_all_folders, scan_folder,
};
pub use fts_search::{sanitize_fts5_query, search_tracks};
pub use library_queries::{
    AlbumSummary, ArtistSummary, LibraryTrack, count_tracks, get_track_by_id, get_track_by_path,
    list_albums, list_artists, list_tracks, list_tracks_by_album, list_tracks_by_artist,
};
pub use m3u8_export::{
    export_playlist_m3u8, format_m3u8_entry_path, sanitize_m3u8_text, validate_m3u8_extension,
};
pub use playlists::{
    Playlist, PlaylistItemEntry, add_tracks_to_playlist, create_playlist, delete_playlist,
    list_playlist_items, list_playlists, move_playlist_item, remove_playlist_item, rename_playlist,
};
pub use schema_migrations::{
    LATEST_VERSION, LibraryError, MIGRATIONS, backup_db_path, configure_connection,
    migrate_with_list, open_and_migrate, open_connection,
};
pub use tag_reader::{
    AnalyzedTrack, TrackTags, read_track_metadata, reset_tags_read_count, set_panic_on_filename,
    tags_read_count,
};
