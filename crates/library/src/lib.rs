// SPDX-License-Identifier: GPL-3.0-or-later
#![forbid(unsafe_code)]

//! Music library scanner, SQLite FTS5 catalog, cover art pipeline, and M3U8 playlist management.

mod cover;
mod playlist;
mod query;
mod scan;
mod store;

// Facade: the old flat module paths stay public; code inside the crate uses zone paths.
pub use cover::{
    cover_cache_store, cover_image_processing, cover_picture_select, cover_source_resolver,
};
pub use playlist::{m3u8_export, playlists, queue_store};
pub use query::{fts_search, library_album_queries, library_queries};
pub use scan::{
    cover_backfill, external_track_db, folder_scanner, startup_cover_backfill, tag_reader,
};
pub use store::{schema_migrations, schema_v2_covers_queue};

pub use cover_cache_store::{
    CoverContext, CoverInFlight, CoverRecord, compute_cover_id, cover_file_path,
    has_all_cover_files, is_valid_cover_id, is_valid_cover_size,
};
pub use cover_image_processing::{
    COVER_SIZES, DEFAULT_GRAY_DOMINANT_COLOR, MAX_IMAGE_ALLOC_BYTES, MAX_IMAGE_DIMENSION,
    ProcessedCover, contrast_ratio_with_eef1f6, cover_decode_count, extract_dominant_color,
    process_cover_image, relative_luminance, reset_cover_decode_count,
};
pub use cover_picture_select::{
    MAX_COVER_BYTES, has_jpeg_or_png_magic, is_acceptable_cover_bytes, select_id3_picture,
    select_lofty_picture,
};
pub use cover_source_resolver::{FolderSidecarMemo, resolve_cover_bytes};
pub use external_track_db::{
    ExternalImportReport, ExternalImportedTrack, TrackPathStatus, import_external_files,
    lookup_track_path_status, upsert_external_track,
};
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
pub use queue_store::{
    PersistedQueueItem, PersistedQueueState, QueueRestoreOutcome, RestoredQueueTrack,
    load_persisted_queue, restore_valid_queue, save_queue_and_state, update_playback_progress,
};
pub use schema_migrations::{
    LATEST_VERSION, LibraryError, MIGRATIONS, backup_db_path, configure_connection,
    migrate_with_list, open_and_migrate, open_connection,
};
pub use schema_v2_covers_queue::SCHEMA_V2;
pub use startup_cover_backfill::{StartupBackfillReport, backfill_pending_covers};
pub use tag_reader::{
    AnalyzedTrack, TrackTags, analyze_count, read_embedded_picture, read_track_metadata,
    reset_analyze_count, reset_tags_read_count, set_panic_on_filename, tags_read_count,
};
