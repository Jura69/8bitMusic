// SPDX-License-Identifier: GPL-3.0-or-later

//! DSF and DSDIFF (`.dff`) tag and ID3v2 reader helpers for `tag_reader`.

use crate::scan::tag_reader::{TrackTags, non_empty};
use bitmusic_engine_core::{dff_parser::parse_dff_header, dsf_parser::parse_dsf_header};
use id3::TagLike;
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom};
use std::path::Path;

pub(crate) fn lower_ext(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub(crate) fn default_tags_for_path(path: &Path) -> TrackTags {
    let stem = path.file_stem().or_else(|| path.file_name());
    let title = stem.map_or_else(String::new, |s| s.to_string_lossy().into_owned());
    TrackTags {
        title,
        artist: String::new(),
        album: String::new(),
        album_artist: String::new(),
        track_no: None,
        disc_no: None,
        year: None,
        genre: None,
    }
}

pub(crate) fn apply_id3_to_tags(id3_tag: &id3::Tag, t: &mut TrackTags) {
    t.title = non_empty(id3_tag.title()).unwrap_or_else(|| t.title.clone());
    t.artist = non_empty(id3_tag.artist()).unwrap_or_else(|| t.artist.clone());
    t.album = non_empty(id3_tag.album()).unwrap_or_else(|| t.album.clone());
    t.album_artist = non_empty(id3_tag.album_artist()).unwrap_or_else(|| t.artist.clone());
    (t.track_no, t.disc_no) = (id3_tag.track(), id3_tag.disc());
    let yr = id3_tag
        .year()
        .or_else(|| id3_tag.date_recorded().map(|d| d.year));
    t.year = yr.and_then(|y| u32::try_from(y).ok());
    t.genre = non_empty(id3_tag.genre_parsed().as_deref());
}

pub(crate) fn read_dsd_tags_and_id3(
    path: &Path,
    is_dsf: bool,
    mut tags: TrackTags,
) -> (TrackTags, Option<id3::Tag>) {
    let Ok(file) = File::open(path) else {
        return (tags, None);
    };
    let mut r = BufReader::new(file);
    let mut id3_out = None;
    if is_dsf {
        if let Ok(info) = parse_dsf_header(&mut r)
            && let Some(off) = info.metadata_pointer
            && r.seek(SeekFrom::Start(off)).is_ok()
            && let Ok(id3_tag) = id3::Tag::read_from2(&mut r)
        {
            apply_id3_to_tags(&id3_tag, &mut tags);
            id3_out = Some(id3_tag);
        }
    } else if let Ok(info) = parse_dff_header(&mut r) {
        tags.title = non_empty(info.diin_title.as_deref()).unwrap_or(tags.title);
        if let Some(a) = non_empty(info.diin_artist.as_deref()) {
            (tags.artist, tags.album_artist) = (a.clone(), a);
        }
        if let Some((off, len)) = info.id3_offset_len
            && r.seek(SeekFrom::Start(off)).is_ok()
            && let Ok(id3_tag) = id3::Tag::read_from2(&mut r.take(len))
        {
            apply_id3_to_tags(&id3_tag, &mut tags);
            id3_out = Some(id3_tag);
        }
    }
    (tags, id3_out)
}

pub(crate) fn read_dsd_id3_only(path: &Path, is_dsf: bool) -> Option<id3::Tag> {
    let file = File::open(path).ok()?;
    let mut r = BufReader::new(file);
    if is_dsf {
        let info = parse_dsf_header(&mut r).ok()?;
        let off = info.metadata_pointer?;
        r.seek(SeekFrom::Start(off)).ok()?;
        id3::Tag::read_from2(&mut r).ok()
    } else {
        let info = parse_dff_header(&mut r).ok()?;
        let (off, len) = info.id3_offset_len?;
        r.seek(SeekFrom::Start(off)).ok()?;
        id3::Tag::read_from2(&mut r.take(len)).ok()
    }
}
