// SPDX-License-Identifier: GPL-3.0-or-later

//! Integration tests for Phase 4 OGG Vorbis and CAF library scanning, tag/cover extraction,
//! unsupported `.ogg` (Opus) non-quarantine handling, and `SUPPORTED_EXTENSIONS` lock (Scenarios 5-6).

use bitmusic_library::{
    CoverContext, CoverInFlight, SUPPORTED_EXTENSIONS, add_folder, compute_cover_id,
    has_all_cover_files, is_supported_audio_file, list_tracks, open_and_migrate, scan_folder,
};
use bitmusic_test_fixtures::{
    committed_fixtures_dir,
    cover_fixtures::{build_rgb_png, write_committed_copy_with_covers},
    fixture_cache::fixture_cache_dir,
    tagged_fixtures::FixtureTags,
};
use lofty::picture::{MimeType, PictureType};
use std::{fs, path::Path, sync::Arc};

#[test]
fn s05_scan_folder_imports_ogg_vorbis_with_cover_and_caf_tracks_while_skipping_opus_without_quarantine()
 {
    let root = fixture_cache_dir().join("phase04_ogg_caf_scan");
    let _ = fs::remove_dir_all(&root);
    let music_dir = root.join("music");
    fs::create_dir_all(&music_dir).expect("create music dir");

    let png = build_rgb_png(96, 96, 40, 160, 220);
    let expected_cover_id = compute_cover_id(&png);
    let mut vorbis_tags = FixtureTags::sample("Vorbis Nocturne", "Ogg Ensemble", "Ogg Chamber");
    vorbis_tags.track_no = Some(4);
    vorbis_tags.disc_no = Some(1);
    vorbis_tags.year = Some(2026);
    vorbis_tags.genre = Some("Electronic".to_string());

    let ogg_path = music_dir.join("01_vorbis.ogg");
    write_committed_copy_with_covers(
        "vorbis_44100.ogg",
        &ogg_path,
        &vorbis_tags,
        &[(PictureType::CoverFront, MimeType::Png, png)],
    )
    .expect("write tagged vorbis ogg with METADATA_BLOCK_PICTURE");

    let committed = committed_fixtures_dir();
    fs::copy(
        committed.join("alac_16_44100.caf"),
        music_dir.join("02_alac.caf"),
    )
    .expect("copy alac caf");
    fs::copy(
        committed.join("pcm24_48000.caf"),
        music_dir.join("03_pcm24.caf"),
    )
    .expect("copy pcm24 caf");
    fs::copy(
        committed.join("opus_48000.ogg"),
        music_dir.join("04_unsupported_opus.ogg"),
    )
    .expect("copy opus ogg");

    let db_path = root.join("library.db");
    let covers_dir = root.join("covers");
    let ctx = CoverContext::with_in_flight(covers_dir.clone(), Arc::new(CoverInFlight::new()));
    let conn = open_and_migrate(&db_path).expect("open and migrate db");
    let folder_id = add_folder(&conn, &music_dir).expect("add folder");

    let report_first =
        scan_folder(&db_path, folder_id, &ctx, |_, _| {}).expect("first folder scan");
    assert_eq!(report_first.total_files_seen, 4);
    assert_eq!(report_first.tags_read_count, 3);
    assert_eq!(
        report_first.quarantined_count, 0,
        "unsupported codec in .ogg must not be quarantined on first scan"
    );

    let report_second =
        scan_folder(&db_path, folder_id, &ctx, |_, _| {}).expect("second folder scan");
    assert_eq!(
        report_second.quarantined_count, 0,
        "unsupported codec in .ogg must not be quarantined on subsequent scans"
    );
    assert_eq!(report_second.skipped_unchanged_count, 3);

    let tracks = list_tracks(&conn, 0, 10).expect("list tracks");
    assert_eq!(tracks.len(), 3);

    let vorbis_track = tracks
        .iter()
        .find(|t| t.codec == "OGG Vorbis")
        .expect("OGG Vorbis track present");
    assert_eq!(vorbis_track.title, "Vorbis Nocturne");
    assert_eq!(vorbis_track.artist, "Ogg Ensemble");
    assert_eq!(vorbis_track.album, "Ogg Chamber");
    assert_eq!(vorbis_track.track_no, Some(4));
    assert_eq!(vorbis_track.disc_no, Some(1));
    assert_eq!(vorbis_track.year, Some(2026));
    assert_eq!(vorbis_track.genre.as_deref(), Some("Electronic"));
    assert_eq!(vorbis_track.sample_rate, 44_100);
    assert_eq!(vorbis_track.channels, 2);
    assert_eq!(vorbis_track.bit_depth, None);
    assert!(!vorbis_track.lossless);
    assert_eq!(
        vorbis_track.cover_id.as_deref(),
        Some(expected_cover_id.as_str())
    );
    assert!(has_all_cover_files(&covers_dir, &expected_cover_id));

    let caf_alac = tracks
        .iter()
        .find(|t| t.codec == "CAF ALAC")
        .expect("CAF ALAC track present");
    assert_eq!(caf_alac.title, "02_alac");
    assert_eq!(caf_alac.artist, "");
    assert_eq!(caf_alac.album, "");
    assert_eq!(caf_alac.sample_rate, 44_100);
    assert_eq!(caf_alac.channels, 2);
    assert_eq!(caf_alac.bit_depth, Some(16));
    assert!(caf_alac.lossless);

    let caf_pcm = tracks
        .iter()
        .find(|t| t.codec == "CAF PCM")
        .expect("CAF PCM track present");
    assert_eq!(caf_pcm.title, "03_pcm24");
    assert_eq!(caf_pcm.artist, "");
    assert_eq!(caf_pcm.album, "");
    assert_eq!(caf_pcm.sample_rate, 48_000);
    assert_eq!(caf_pcm.channels, 2);
    assert_eq!(caf_pcm.bit_depth, Some(24));
    assert!(caf_pcm.lossless);
}

#[test]
fn s06_supported_extensions_single_source_of_truth_locked() {
    assert_eq!(
        SUPPORTED_EXTENSIONS,
        &[
            "flac", "m4a", "alac", "wav", "aif", "aiff", "mp3", "aac", "ogg", "oga", "caf", "dsf",
            "dff",
        ]
    );
    for ext in SUPPORTED_EXTENSIONS {
        let p = format!("track.{ext}");
        let upper = format!("TRACK.{}", ext.to_ascii_uppercase());
        assert!(is_supported_audio_file(Path::new(&p)));
        assert!(is_supported_audio_file(Path::new(&upper)));
    }
    for unsupported in ["opus", "wv", "ape", "wma", "txt", "cue"] {
        let p = format!("track.{unsupported}");
        assert!(!is_supported_audio_file(Path::new(&p)));
    }
}
