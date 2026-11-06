// SPDX-License-Identifier: GPL-3.0-or-later

const ALLOWED_COMMANDS: &[&str] = &[
    "library_folders",
    "library_add_folder",
    "library_remove_folder",
    "library_rescan",
    "library_albums",
    "library_artists",
    "library_tracks",
    "library_search",
    "library_quarantined_tracks",
    "playlist_create",
    "playlist_rename",
    "playlist_delete",
    "playlist_add_tracks",
    "playlist_remove_item",
    "playlist_move_item",
    "playlist_list",
    "playlist_items",
    "playlist_export_m3u8",
    "output_devices",
    "output_select",
    "output_set_dop_enabled",
    "output_settings",
    "output_apply_compat_action",
    "endpoint_volume_status",
    "endpoint_volume_set_lock",
    "endpoint_volume_link",
    "endpoint_volume_choices",
    "player_snapshot",
    "player_load",
    "player_play",
    "player_pause",
    "player_resume",
    "player_stop",
    "player_next",
    "player_previous",
    "player_seek",
    "player_set_volume",
    "subscribe_playback",
    "pending_open_requests",
    "library_add_dropped_folder",
    "library_dismiss_dropped_folder",
];

fn main() {
    let manifest = tauri_build::AppManifest::new().commands(ALLOWED_COMMANDS);
    let attrs = tauri_build::Attributes::new().app_manifest(manifest);
    tauri_build::try_build(attrs).expect("failed to run tauri-build");
}
