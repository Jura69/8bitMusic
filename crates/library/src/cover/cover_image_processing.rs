// SPDX-License-Identifier: GPL-3.0-or-later

//! Safe cover image decoding (`image::Limits`, `catch_unwind`, concurrency semaphore <= 2),
//! 3-size JPEG q85 thumbnail generation (`xs=96`, `s=320`, `l=800`), and WCAG-compliant dominant color extraction.

use crate::cover::cover_picture_select::is_acceptable_cover_bytes;
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageFormat, ImageReader, Limits};
use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex};

pub const MAX_IMAGE_DIMENSION: u32 = 6000;
pub const MAX_IMAGE_ALLOC_BYTES: u64 = 128 * 1024 * 1024;
pub const DEFAULT_GRAY_DOMINANT_COLOR: &str = "#181D27";
pub const COVER_SIZES: &[(&str, u32)] = &[("xs", 96), ("s", 320), ("l", 800)];

const MAX_CONCURRENT_DECODES: usize = 2;
static DECODE_SEM: (Mutex<usize>, Condvar) = (Mutex::new(0), Condvar::new());
static COVER_DECODE_COUNT: AtomicUsize = AtomicUsize::new(0);

struct DecodePermit;

impl DecodePermit {
    fn acquire() -> Self {
        let (lock, cvar) = &DECODE_SEM;
        let mut active = lock.lock().unwrap_or_else(|e| e.into_inner());
        while *active >= MAX_CONCURRENT_DECODES {
            active = cvar.wait(active).unwrap_or_else(|e| e.into_inner());
        }
        *active += 1;
        Self
    }
}

impl Drop for DecodePermit {
    fn drop(&mut self) {
        let (lock, cvar) = &DECODE_SEM;
        let mut active = lock.lock().unwrap_or_else(|e| e.into_inner());
        *active = active.saturating_sub(1);
        cvar.notify_one();
    }
}

pub fn reset_cover_decode_count() {
    COVER_DECODE_COUNT.store(0, Ordering::SeqCst);
}

#[must_use]
pub fn cover_decode_count() -> usize {
    COVER_DECODE_COUNT.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessedCover {
    pub source_width: u32,
    pub source_height: u32,
    pub dominant_color: String,
    pub xs_jpeg: Vec<u8>,
    pub s_jpeg: Vec<u8>,
    pub l_jpeg: Vec<u8>,
}

fn srgb_channel_to_linear(c: u8) -> f64 {
    let s = f64::from(c) / 255.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[must_use]
pub fn relative_luminance(r: u8, g: u8, b: u8) -> f64 {
    0.2126 * srgb_channel_to_linear(r)
        + 0.7152 * srgb_channel_to_linear(g)
        + 0.0722 * srgb_channel_to_linear(b)
}

/// Computes WCAG 2.x contrast ratio between `(r, g, b)` and foreground text `#EEF1F6`.
#[must_use]
pub fn contrast_ratio_with_eef1f6(r: u8, g: u8, b: u8) -> f64 {
    let (l_fg, l_bg) = (
        relative_luminance(0xEE, 0xF1, 0xF6),
        relative_luminance(r, g, b),
    );
    (l_fg.max(l_bg) + 0.05) / (l_fg.min(l_bg) + 0.05)
}

#[must_use]
pub fn extract_dominant_color(img: &DynamicImage) -> String {
    let small = img.thumbnail_exact(16, 16).to_rgb8();
    let mut buckets = vec![(0.0f64, 0.0f64, 0.0f64, 0.0f64); 4096];
    let mut max_chroma = 0.0f64;

    for px in small.pixels() {
        let [r, g, b] = px.0;
        let (rf, gf, bf) = (
            f64::from(r) / 255.0,
            f64::from(g) / 255.0,
            f64::from(b) / 255.0,
        );
        let (max_c, min_c) = (rf.max(gf).max(bf), rf.min(gf).min(bf));
        let chroma = max_c - min_c;
        max_chroma = max_chroma.max(chroma);
        let sat = if max_c > 1e-5 { chroma / max_c } else { 0.0 };
        let weight = if chroma < 0.04 { 0.01 } else { 0.2 + sat * 2.0 };
        let idx = (((r >> 4) as usize) << 8) | (((g >> 4) as usize) << 4) | ((b >> 4) as usize);
        let bkt = &mut buckets[idx];
        bkt.0 += weight;
        bkt.1 += f64::from(r) * weight;
        bkt.2 += f64::from(g) * weight;
        bkt.3 += f64::from(b) * weight;
    }

    if max_chroma < 0.04 {
        return DEFAULT_GRAY_DOMINANT_COLOR.to_string();
    }
    let best = buckets.iter().max_by(|a, b| a.0.total_cmp(&b.0)).unwrap();
    let (mut rf, mut gf, mut bf) = (best.1 / best.0, best.2 / best.0, best.3 / best.0);
    for _ in 0..48 {
        let (ru, gu, bu) = (
            rf.round().clamp(0.0, 255.0) as u8,
            gf.round().clamp(0.0, 255.0) as u8,
            bf.round().clamp(0.0, 255.0) as u8,
        );
        if contrast_ratio_with_eef1f6(ru, gu, bu) >= 4.5 {
            return format!("#{ru:02X}{gu:02X}{bu:02X}");
        }
        (rf, gf, bf) = (rf * 0.88, gf * 0.88, bf * 0.88);
    }
    DEFAULT_GRAY_DOMINANT_COLOR.to_string()
}

fn encode_thumbnail_jpeg(img: &DynamicImage, max_edge: u32) -> Option<Vec<u8>> {
    let resized = if img.width() <= max_edge && img.height() <= max_edge {
        img.clone()
    } else {
        img.thumbnail(max_edge, max_edge)
    };
    let mut out = Vec::new();
    JpegEncoder::new_with_quality(&mut out, 85)
        .encode_image(&resized.to_rgb8())
        .ok()?;
    Some(out)
}

/// Safely decodes `bytes` and produces 3 JPEG thumbnails (`xs=96`, `s=320`, `l=800`) + dominant color.
#[must_use]
pub fn process_cover_image(bytes: &[u8]) -> Option<ProcessedCover> {
    if !is_acceptable_cover_bytes(bytes) {
        return None;
    }
    let _permit = DecodePermit::acquire();
    COVER_DECODE_COUNT.fetch_add(1, Ordering::SeqCst);
    catch_unwind(AssertUnwindSafe(|| {
        let mut reader = ImageReader::new(Cursor::new(bytes))
            .with_guessed_format()
            .ok()?;
        if !matches!(reader.format(), Some(ImageFormat::Jpeg | ImageFormat::Png)) {
            return None;
        }
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_IMAGE_DIMENSION);
        limits.max_image_height = Some(MAX_IMAGE_DIMENSION);
        limits.max_alloc = Some(MAX_IMAGE_ALLOC_BYTES);
        reader.limits(limits);
        let img = reader.decode().ok()?;
        let (source_width, source_height) = (img.width(), img.height());
        if source_width == 0 || source_height == 0 {
            return None;
        }
        let dominant_color = extract_dominant_color(&img);
        let xs_jpeg = encode_thumbnail_jpeg(&img, 96)?;
        let s_jpeg = encode_thumbnail_jpeg(&img, 320)?;
        let l_jpeg = encode_thumbnail_jpeg(&img, 800)?;
        Some(ProcessedCover {
            source_width,
            source_height,
            dominant_color,
            xs_jpeg,
            s_jpeg,
            l_jpeg,
        })
    }))
    .ok()
    .flatten()
}
