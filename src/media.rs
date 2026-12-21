//! Pure raster media optimization, validation, and format-detection primitives.
//!
//! Transcodes cover images to Kindle OS baseline JPEG format (RGB, no progressive scan,
//! standard thumbnail dimensions max 440x660) to guarantee lockscreen cover compatibility,
//! and enforces safe memory/dimension bounds for content images.

use image::DynamicImage;
use image::imageops::FilterType;
use std::io::Cursor;
use thiserror::Error;

pub const KINDLE_THUMB_MAX_WIDTH: u32 = 440;
pub const KINDLE_THUMB_MAX_HEIGHT: u64 = 660;
pub const KINDLE_MAX_CONTENT_IMAGE_DIM: u32 = 2560;
pub const MAX_SAFE_IMAGE_DIMENSION: u32 = 8192;
pub const MAX_SAFE_IMAGE_PIXELS: u64 = 30_000_000;

#[derive(Error, Debug)]
pub enum CoverError {
    #[error("Image decode error: {0}")]
    Decode(#[from] image::ImageError),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Unsupported or empty image data")]
    EmptyData,
    #[error("Image dimensions ({0}x{1}) exceed safe limits")]
    ImageTooLarge(u32, u32),
    #[error("Image decoding limit exceeded: {0}")]
    LimitExceeded(String),
}

/// Valid minimal 1x1 white baseline RGB JPEG (JFIF) used as a safe fallback
/// when an oversized or limit-exceeding image cannot be safely embedded.
pub const FALLBACK_PLACEHOLDER_JPEG: &[u8] = &[
    255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 255, 219, 0, 67, 0, 5,
    3, 4, 4, 4, 3, 5, 4, 4, 4, 5, 5, 5, 6, 7, 12, 8, 7, 7, 7, 7, 15, 11, 11, 9, 12, 17, 15, 18, 18,
    17, 15, 17, 17, 19, 22, 28, 23, 19, 20, 26, 21, 17, 17, 24, 33, 24, 26, 29, 29, 31, 31, 31, 19,
    23, 34, 36, 34, 30, 36, 28, 30, 31, 30, 255, 219, 0, 67, 1, 5, 5, 5, 7, 6, 7, 14, 8, 8, 14, 30,
    20, 17, 20, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30, 30,
    30, 30, 30, 30, 30, 255, 192, 0, 17, 8, 0, 1, 0, 1, 3, 1, 34, 0, 2, 17, 1, 3, 17, 1, 255, 196,
    0, 31, 0, 0, 1, 5, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11,
    255, 196, 0, 181, 16, 0, 2, 1, 3, 3, 2, 4, 3, 5, 5, 4, 4, 0, 0, 1, 125, 1, 2, 3, 0, 4, 17, 5,
    18, 33, 49, 65, 6, 19, 81, 97, 7, 34, 113, 20, 50, 129, 145, 161, 8, 35, 66, 177, 193, 21, 82,
    209, 240, 36, 51, 98, 114, 130, 9, 10, 22, 23, 24, 25, 26, 37, 38, 39, 40, 41, 42, 52, 53, 54,
    55, 56, 57, 58, 67, 68, 69, 70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101,
    102, 103, 104, 105, 106, 115, 116, 117, 118, 119, 120, 121, 122, 131, 132, 133, 134, 135, 136,
    137, 138, 146, 147, 148, 149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169,
    170, 178, 179, 180, 181, 182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202,
    210, 211, 212, 213, 214, 215, 216, 217, 218, 225, 226, 227, 228, 229, 230, 231, 232, 233, 234,
    241, 242, 243, 244, 245, 246, 247, 248, 249, 250, 255, 196, 0, 31, 1, 0, 3, 1, 1, 1, 1, 1, 1,
    1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 255, 196, 0, 181, 17, 0, 2, 1, 2,
    4, 4, 3, 4, 7, 5, 4, 4, 0, 1, 2, 119, 0, 1, 2, 3, 17, 4, 5, 33, 49, 6, 18, 65, 81, 7, 97, 113,
    19, 34, 50, 129, 8, 20, 66, 145, 161, 177, 193, 9, 35, 51, 82, 240, 21, 98, 114, 209, 10, 22,
    36, 52, 225, 37, 241, 23, 24, 25, 26, 38, 39, 40, 41, 42, 53, 54, 55, 56, 57, 58, 67, 68, 69,
    70, 71, 72, 73, 74, 83, 84, 85, 86, 87, 88, 89, 90, 99, 100, 101, 102, 103, 104, 105, 106, 115,
    116, 117, 118, 119, 120, 121, 122, 130, 131, 132, 133, 134, 135, 136, 137, 138, 146, 147, 148,
    149, 150, 151, 152, 153, 154, 162, 163, 164, 165, 166, 167, 168, 169, 170, 178, 179, 180, 181,
    182, 183, 184, 185, 186, 194, 195, 196, 197, 198, 199, 200, 201, 202, 210, 211, 212, 213, 214,
    215, 216, 217, 218, 226, 227, 228, 229, 230, 231, 232, 233, 234, 242, 243, 244, 245, 246, 247,
    248, 249, 250, 255, 218, 0, 12, 3, 1, 0, 2, 17, 3, 17, 0, 63, 0, 251, 46, 138, 40, 160, 15,
    255, 217,
];

/// Returns `true` iff `data` begins with known raster image magic bytes (JPEG, PNG, GIF87a, GIF89a).
pub fn has_known_raster_magic(data: &[u8]) -> bool {
    data.starts_with(b"\xFF\xD8\xFF")
        || data.starts_with(b"\x89PNG\r\n\x1A\n")
        || data.starts_with(b"GIF87a")
        || data.starts_with(b"GIF89a")
}

/// Detects image format from magic bytes first, falling back to `ext_hint` (or JPEG if unknown).
/// Returns `(kfx_ext, format_sid, mime_type)`.
pub fn detect_image_format(data: &[u8], ext_hint: &str) -> (&'static str, u32, &'static str) {
    if data.starts_with(b"\xFF\xD8\xFF") {
        return ("jpg", 285, "image/jpeg");
    }
    if data.starts_with(b"\x89PNG\r\n\x1A\n") {
        return ("png", 284, "image/png");
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        return ("gif", 286, "image/gif");
    }

    let norm = ext_hint.trim().trim_start_matches('.').to_ascii_lowercase();
    match norm.as_str() {
        "png" | "image/png" => ("png", 284, "image/png"),
        "gif" | "image/gif" => ("gif", 286, "image/gif"),
        _ => ("jpg", 285, "image/jpeg"),
    }
}

/// Inspects JPEG marker segments up to SOS (`0xDA`) / EOI (`0xD9`) without scanning
/// entropy-coded payload or metadata internals.
/// Returns `(is_progressive, is_cmyk_or_non_baseline)`.
fn inspect_jpeg_sof(data: &[u8]) -> (bool, bool) {
    if data.len() < 4 || data[0] != 0xFF || data[1] != 0xD8 {
        return (false, false);
    }
    let mut pos = 2usize;
    let mut progressive = false;
    let mut non_baseline = false;
    while pos < data.len() {
        if data[pos] != 0xFF {
            break;
        }
        while pos < data.len() && data[pos] == 0xFF {
            pos += 1;
        }
        if pos >= data.len() {
            break;
        }
        let marker = data[pos];
        pos += 1;
        if marker == 0x00 {
            continue;
        }
        // Stop before entropy-coded scan data (SOS) or end-of-image (EOI).
        if marker == 0xDA || marker == 0xD9 {
            break;
        }
        // Standalone markers with no length field (RST0..RST7, SOI, TEM).
        if matches!(marker, 0xD0..=0xD8 | 0x01) {
            continue;
        }
        if pos + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[pos], data[pos + 1]]) as usize;
        if seg_len < 2 {
            break;
        }
        let Some(next_pos) = pos.checked_add(seg_len) else {
            break;
        };
        if next_pos > data.len() {
            break;
        }
        let is_progressive_sof = matches!(marker, 0xC2 | 0xC6 | 0xCA | 0xCE);
        let is_any_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_progressive_sof {
            progressive = true;
        }
        if is_any_sof && marker != 0xC0 {
            non_baseline = true;
        }
        if is_any_sof && seg_len >= 8 && data[pos + 7] == 4 {
            // 4-channel CMYK/YCCK JPEGs must be converted to baseline RGB for Kindle.
            non_baseline = true;
        }
        pos = next_pos;
    }
    (progressive, non_baseline)
}

#[cfg(test)]
pub(crate) fn is_progressive_jpeg(data: &[u8]) -> bool {
    inspect_jpeg_sof(data).0
}

pub(crate) fn is_cmyk_or_non_baseline_jpeg(data: &[u8]) -> bool {
    inspect_jpeg_sof(data).1
}

pub struct CoverOptimizer;

impl CoverOptimizer {
    pub(crate) fn map_image_error(err: image::ImageError) -> CoverError {
        match err {
            image::ImageError::Limits(lim) => CoverError::LimitExceeded(lim.to_string()),
            other => CoverError::Decode(other),
        }
    }

    /// Decodes an image with strict safety limits on dimensions and allocations (CWE-400 guard).
    fn decode_with_safety_limits(data: &[u8]) -> Result<DynamicImage, CoverError> {
        if let Some((w, h)) = Self::get_image_dimensions(data) {
            if w > MAX_SAFE_IMAGE_DIMENSION
                || h > MAX_SAFE_IMAGE_DIMENSION
                || (w as u64) * (h as u64) > MAX_SAFE_IMAGE_PIXELS
            {
                return Err(CoverError::ImageTooLarge(w, h));
            }
        } else {
            return Err(CoverError::Decode(image::ImageError::Decoding(
                image::error::DecodingError::from_format_hint(
                    image::error::ImageFormatHint::Unknown,
                ),
            )));
        }

        let mut reader = image::ImageReader::new(Cursor::new(data)).with_guessed_format()?;
        let mut limits = image::Limits::default();
        limits.max_image_width = Some(MAX_SAFE_IMAGE_DIMENSION);
        limits.max_image_height = Some(MAX_SAFE_IMAGE_DIMENSION);
        limits.max_alloc = Some(128 * 1024 * 1024);
        reader.limits(limits);
        reader.decode().map_err(Self::map_image_error)
    }

    /// Resizes down high-resolution content images exceeding max_dim (default 2560x2560) to protect
    /// Kindle devices with 512MB RAM from pmond OOM crashes, and re-encodes Progressive JPEGs
    /// (SOF2 marker 0xFFC2) to Baseline JPEG (SOF0) so Kindle's hardware decoder can render them.
    pub fn optimize_content_image(data: &[u8], max_dim: u32) -> Result<Vec<u8>, CoverError> {
        if data.is_empty() {
            return Err(CoverError::EmptyData);
        }

        let is_jpeg = data.starts_with(b"\xff\xd8");
        let known_raster = has_known_raster_magic(data);
        let needs_jpeg_reencode = is_jpeg && is_cmyk_or_non_baseline_jpeg(data);

        // Fast bomb guard: reject oversized dimensions from header before allocating decode buffers
        if let Some((w, h)) = Self::get_image_dimensions(data)
            && (w > MAX_SAFE_IMAGE_DIMENSION
                || h > MAX_SAFE_IMAGE_DIMENSION
                || (w as u64) * (h as u64) > MAX_SAFE_IMAGE_PIXELS)
        {
            return Err(CoverError::ImageTooLarge(w, h));
        }

        // Unconditionally validate pixel decodability within memory/dimension limits
        let img = Self::decode_with_safety_limits(data)?;
        let (w, h) = (img.width(), img.height());

        if w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode {
            // Already safe dimensions and standard baseline format; return original bytes without re-encoding
            return Ok(data.to_vec());
        }

        let resized = if w > max_dim || h > max_dim {
            img.resize(max_dim, max_dim, FilterType::Lanczos3)
        } else {
            img
        };

        let mut out = Cursor::new(Vec::new());
        let is_png = data.starts_with(b"\x89PNG\r\n\x1A\n");
        if (is_png || !known_raster) && resized.color().has_alpha() {
            resized
                .write_to(&mut out, image::ImageFormat::Png)
                .map_err(Self::map_image_error)?;
        } else {
            let rgb = Self::to_rgb_with_white_bg(&resized);
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
            encoder.encode_image(&rgb).map_err(Self::map_image_error)?;
        }

        Ok(out.into_inner())
    }

    /// Resizes `data` if larger than `max_width` x `max_height`, composites alpha over white,
    /// and encodes as a baseline JPEG with the given quality.
    fn transcode_to_baseline_jpeg(
        data: &[u8],
        max_width: u32,
        max_height: u32,
        quality: u8,
    ) -> Result<Vec<u8>, CoverError> {
        if data.is_empty() {
            return Err(CoverError::EmptyData);
        }

        let img = Self::decode_with_safety_limits(data)?;
        let (w, h) = (img.width(), img.height());

        let resized = if w > max_width || h > max_height {
            img.resize(max_width, max_height, FilterType::Lanczos3)
        } else {
            img
        };

        let rgb = Self::to_rgb_with_white_bg(&resized);
        let mut out = Cursor::new(Vec::new());
        let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, quality);
        encoder.encode_image(&rgb).map_err(Self::map_image_error)?;

        Ok(out.into_inner())
    }

    /// Transcodes a cover image to Kindle-compliant baseline RGB JPEG (JFIF) format (quality 90),
    /// alpha-compositing transparent pixels over white and downscaling if exceeding max_dim.
    /// This is strictly required for Kindle lockscreen ("Display Cover") compatibility.
    pub fn optimize_cover_image(data: &[u8], max_dim: u32) -> Result<Vec<u8>, CoverError> {
        Self::transcode_to_baseline_jpeg(data, max_dim, max_dim, 90)
    }

    /// Extracts pixel dimensions (width, height) efficiently without decoding full raster pixels.
    pub fn get_image_dimensions(data: &[u8]) -> Option<(u32, u32)> {
        if data.is_empty() {
            return None;
        }
        if data.len() >= 10 && (data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a")) {
            let w = u16::from_le_bytes([data[6], data[7]]) as u32;
            let h = u16::from_le_bytes([data[8], data[9]]) as u32;
            return if w > 0 && h > 0 { Some((w, h)) } else { None };
        }
        image::ImageReader::new(Cursor::new(data))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()
    }

    /// Normalizes raw image bytes into a Kindle-compliant baseline JPEG thumbnail.
    pub fn optimize_thumbnail(data: &[u8]) -> Result<Vec<u8>, CoverError> {
        Self::transcode_to_baseline_jpeg(
            data,
            KINDLE_THUMB_MAX_WIDTH,
            KINDLE_THUMB_MAX_HEIGHT as u32,
            85,
        )
    }

    /// Converts an image to RGB8, alpha-compositing transparent pixels over a white background.
    /// Fast path for opaque images (e.g. pure RGB JPEGs) directly converts to RGB8 without
    /// allocating an intermediate 4x byte RGBA buffer or iterating pixel coordinates.
    pub(crate) fn to_rgb_with_white_bg(img: &DynamicImage) -> image::RgbImage {
        if !img.color().has_alpha() {
            return img.to_rgb8();
        }

        let rgba = img.to_rgba8();
        let (width, height) = rgba.dimensions();
        let mut rgb = image::RgbImage::new(width, height);

        for (x, y, pixel) in rgba.enumerate_pixels() {
            let [r, g, b, a] = pixel.0;
            if a == 255 {
                rgb.put_pixel(x, y, image::Rgb([r, g, b]));
            } else if a == 0 {
                // Fully transparent -> white
                rgb.put_pixel(x, y, image::Rgb([255, 255, 255]));
            } else {
                // Alpha blend over white (255, 255, 255)
                let alpha = (a as f32) / 255.0;
                let bg_alpha = 1.0 - alpha;
                let blended_r = ((r as f32) * alpha + 255.0 * bg_alpha).round() as u8;
                let blended_g = ((g as f32) * alpha + 255.0 * bg_alpha).round() as u8;
                let blended_b = ((b as f32) * alpha + 255.0 * bg_alpha).round() as u8;
                rgb.put_pixel(x, y, image::Rgb([blended_r, blended_g, blended_b]));
            }
        }

        rgb
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        // INV: KFX-11, commits 34fc9f6, 6c12ee3
        #[test]
        fn prop_inspect_jpeg_sof_arbitrary_bytes_never_panic(
            bytes in prop::collection::vec(any::<u8>(), 0..=256)
        ) {
            let _ = inspect_jpeg_sof(&bytes);
        }

        // INV: KFX-11, commit 6c12ee3 (all non-0xC0 SOF markers flagged non_baseline)
        #[test]
        fn prop_inspect_jpeg_sof_marker_classification(
            marker in prop_oneof![
                0xC0u8..=0xC3u8,
                0xC5u8..=0xC7u8,
                0xC9u8..=0xCBu8,
                0xCDu8..=0xCFu8,
            ],
            channels in prop_oneof![Just(1u8), Just(3u8), Just(4u8)],
        ) {
            // SOI + SOF<n> (seg_len = 8 + 3*channels) + minimal body + EOI.
            let seg_len: u16 = 11;
            let mut jpeg = vec![0xFF, 0xD8, 0xFF, marker];
            jpeg.extend_from_slice(&seg_len.to_be_bytes());
            jpeg.extend_from_slice(&[8, 0, 1, 0, 1, channels, 1, 0x11, 0]);
            jpeg.extend_from_slice(&[0xFF, 0xD9]);
            let (progressive, non_baseline) = inspect_jpeg_sof(&jpeg);
            let expect_progressive = matches!(marker, 0xC2 | 0xC6 | 0xCA | 0xCE);
            prop_assert_eq!(progressive, expect_progressive);
            if marker != 0xC0 || channels == 4 {
                prop_assert!(
                    non_baseline,
                    "marker=0x{marker:02X}, channels={channels} must set non_baseline=true"
                );
            } else {
                prop_assert!(!non_baseline);
            }
        }
    }
}
