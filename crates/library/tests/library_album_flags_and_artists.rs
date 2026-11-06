// SPDX-License-Identifier: GPL-3.0-or-later

use bitmusic_library::{list_albums, list_artists, open_and_migrate};
use bitmusic_test_fixtures::fixture_cache::fixture_cache_dir;
use rusqlite::{Connection, params};
use std::fs;

struct Row<'a> {
    artist: &'a str,
    album_artist: &'a str,
    album: &'a str,
    rate: u32,
    bits: Option<u32>,
    dsd: Option<u32>,
    lossless: bool,
}

fn fresh_db(name: &str) -> Connection {
    let dir = fixture_cache_dir().join("library_album_flags").join(name);
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("test dir");
    open_and_migrate(&dir.join("lib.sqlite3")).expect("open db")
}

fn insert(conn: &Connection, idx: usize, r: &Row<'_>) {
    conn.execute(
        "INSERT INTO tracks (path, mtime, size, title, artist, album, album_artist, duration_ms, \
         sample_rate, bit_depth, effective_bits, channels, codec, dsd_rate, lossless) \
         VALUES (?1, 0, 1, ?2, ?3, ?4, ?5, 1000, ?6, ?7, NULL, 2, 'FLAC', ?8, ?9);",
        params![
            format!("C:/m/{idx}.flac"),
            format!("Bài {idx}"),
            r.artist,
            r.album,
            r.album_artist,
            r.rate,
            r.bits,
            r.dsd,
            i64::from(r.lossless),
        ],
    )
    .expect("insert track");
}

fn row<'a>(album_artist: &'a str, album: &'a str, rate: u32, bits: Option<u32>) -> Row<'a> {
    Row {
        artist: album_artist,
        album_artist,
        album,
        rate,
        bits,
        dsd: None,
        lossless: true,
    }
}

#[test]
fn album_flags_follow_the_agreed_definitions() {
    let conn = fresh_db("flags");
    let rows = [
        row("A", "CD", 44_100, Some(16)),
        row("A", "Hi", 44_100, Some(16)),
        row("A", "Hi", 96_000, Some(24)),
        Row {
            dsd: Some(2_822_400),
            ..row("B", "Dsd", 352_800, None)
        },
        Row {
            lossless: false,
            ..row("C", "Mp3", 44_100, None)
        },
    ];
    for (i, r) in rows.iter().enumerate() {
        insert(&conn, i, r);
    }
    let albums = list_albums(&conn, 0, 20).expect("albums");
    let get = |name: &str| albums.iter().find(|a| a.album == name).expect("album");
    let (cd, hi, dsd, mp3) = (get("CD"), get("Hi"), get("Dsd"), get("Mp3"));
    assert_eq!((cd.hi_res, cd.has_dsd, cd.all_lossy), (false, false, false));
    assert_eq!((hi.hi_res, hi.has_dsd, hi.all_lossy), (true, false, false));
    assert_eq!(
        (dsd.hi_res, dsd.has_dsd, dsd.all_lossy),
        (false, true, false)
    );
    assert_eq!(
        (mp3.hi_res, mp3.has_dsd, mp3.all_lossy),
        (false, false, true)
    );
    assert!(hi.latest_track_id > cd.latest_track_id);
    assert!(mp3.latest_track_id > dsd.latest_track_id);
}

#[test]
fn artists_are_grouped_by_album_artist_with_guest_tracks_inside() {
    let conn = fresh_db("artists");
    let guest = Row {
        artist: "Guest",
        ..row("A", "First", 44_100, Some(16))
    };
    let rows = [
        row("A", "First", 44_100, Some(16)),
        guest,
        row("A", "Second", 44_100, Some(16)),
        row("B", "Solo", 44_100, Some(16)),
    ];
    for (i, r) in rows.iter().enumerate() {
        insert(&conn, i, r);
    }
    let artists = list_artists(&conn, 0, 20).expect("artists");
    let names: Vec<&str> = artists.iter().map(|a| a.artist.as_str()).collect();
    assert_eq!(names, ["A", "B"]);
    let a = &artists[0];
    assert_eq!((a.album_count, a.track_count), (2, 3));
    assert_eq!(a.cover_id, None);
}
