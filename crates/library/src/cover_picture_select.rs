// SPDX-License-Identifier: GPL-3.0-or-later

//! Embedded cover picture selection for `lofty::file::TaggedFile` and `id3::Tag`
//! with `CoverFront > Other > first` priority, magic-byte sniffing, and 16 MiB size ceiling.

use id3::frame::PictureType as Id3PicType;
use lofty::file::TaggedFile;
use lofty::picture::PictureType as LoftyPicType;
use lofty::prelude::TaggedFileExt;

/// Maximum allowed raw cover art size (16 MiB). Blobs larger than this are ignored before hashing.
pub const MAX_COVER_BYTES: usize = 16 * 1024 * 1024;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
const JPEG_MAGIC: &[u8; 3] = &[0xFF, 0xD8, 0xFF];

/// Returns `true` iff `bytes` starts with JPEG (`FF D8 FF`) or PNG (`89 50 4E 47 0D 0A 1A 0A`) magic bytes.
#[must_use]
pub fn has_jpeg_or_png_magic(bytes: &[u8]) -> bool {
    bytes.starts_with(JPEG_MAGIC) || bytes.starts_with(PNG_MAGIC)
}

/// Validates that `bytes` is non-empty, within [`MAX_COVER_BYTES`], and starts with JPEG/PNG magic bytes.
#[must_use]
pub fn is_acceptable_cover_bytes(bytes: &[u8]) -> bool {
    !bytes.is_empty() && bytes.len() <= MAX_COVER_BYTES && has_jpeg_or_png_magic(bytes)
}

const fn lofty_rank(pt: LoftyPicType) -> u8 {
    match pt {
        LoftyPicType::CoverFront => 0,
        LoftyPicType::Other => 1,
        _ => 2,
    }
}

const fn id3_rank(pt: Id3PicType) -> u8 {
    match pt {
        Id3PicType::CoverFront => 0,
        Id3PicType::Other => 1,
        _ => 2,
    }
}

/// Selects the highest-priority valid cover picture across all tags in `tagged`.
#[must_use]
pub fn select_lofty_picture(tagged: &TaggedFile) -> Option<Vec<u8>> {
    let mut best: Option<(u8, &[u8])> = None;
    for tag in tagged.tags() {
        for pic in tag.pictures() {
            let data = pic.data();
            if !is_acceptable_cover_bytes(data) {
                continue;
            }
            let r = lofty_rank(pic.pic_type());
            if best.is_none_or(|(br, _)| r < br) {
                best = Some((r, data));
                if r == 0 {
                    return Some(data.to_vec());
                }
            }
        }
    }
    best.map(|(_, d)| d.to_vec())
}

/// Selects the highest-priority valid cover picture from an `id3::Tag`.
#[must_use]
pub fn select_id3_picture(tag: &id3::Tag) -> Option<Vec<u8>> {
    let mut best: Option<(u8, &[u8])> = None;
    for pic in tag.pictures() {
        let data = pic.data.as_slice();
        if !is_acceptable_cover_bytes(data) {
            continue;
        }
        let r = id3_rank(pic.picture_type);
        if best.is_none_or(|(br, _)| r < br) {
            best = Some((r, data));
            if r == 0 {
                return Some(data.to_vec());
            }
        }
    }
    best.map(|(_, d)| d.to_vec())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lofty::picture::{MimeType, Picture};
    use lofty::tag::{Tag, TagType};

    #[test]
    fn magic_bytes_and_size_limit_reject_invalid_or_oversized_blobs() {
        let png = b"\x89PNG\r\n\x1a\n1234";
        let jpg = &[0xFF, 0xD8, 0xFF, 0xE0, 0x00];
        let garbage = b"not an image even if mime says image/jpeg";
        assert!(is_acceptable_cover_bytes(png));
        assert!(is_acceptable_cover_bytes(jpg));
        assert!(!is_acceptable_cover_bytes(garbage));
        let mut huge = vec![0u8; MAX_COVER_BYTES + 1];
        huge[..3].copy_from_slice(JPEG_MAGIC);
        assert!(!is_acceptable_cover_bytes(&huge));
    }

    #[test]
    fn priority_prefers_cover_front_then_other_then_first() {
        let b_back = b"\x89PNG\r\n\x1a\nback".to_vec();
        let b_other = b"\x89PNG\r\n\x1a\nother".to_vec();
        let b_front = b"\x89PNG\r\n\x1a\nfront".to_vec();
        let mut tag = Tag::new(TagType::VorbisComments);
        tag.push_picture(
            Picture::unchecked(b_back)
                .pic_type(LoftyPicType::CoverBack)
                .mime_type(MimeType::Png)
                .build(),
        );
        tag.push_picture(
            Picture::unchecked(b_other.clone())
                .pic_type(LoftyPicType::Other)
                .mime_type(MimeType::Png)
                .build(),
        );
        let mut tf = TaggedFile::new(
            lofty::file::FileType::Flac,
            lofty::properties::FileProperties::default(),
            vec![tag],
        );
        assert_eq!(
            select_lofty_picture(&tf).as_deref(),
            Some(b_other.as_slice())
        );
        tf.tag_mut(TagType::VorbisComments).unwrap().push_picture(
            Picture::unchecked(b_front.clone())
                .pic_type(LoftyPicType::CoverFront)
                .mime_type(MimeType::Png)
                .build(),
        );
        assert_eq!(
            select_lofty_picture(&tf).as_deref(),
            Some(b_front.as_slice())
        );
    }
}
