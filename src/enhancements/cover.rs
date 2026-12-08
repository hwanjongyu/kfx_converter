//! Cover Image Optimizer for All Kindle Devices (Paperwhite, Oasis, Scribe, Basic, Colorsoft, Voyage)
//!
//! Transcodes cover images to Kindle OS baseline JPEG format (RGB, no progressive scan,
//! standard thumbnail dimensions max 440x660) to guarantee lockscreen cover compatibility.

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
fn is_progressive_jpeg(data: &[u8]) -> bool {
    inspect_jpeg_sof(data).0
}

fn is_cmyk_or_non_baseline_jpeg(data: &[u8]) -> bool {
    inspect_jpeg_sof(data).1
}

pub struct CoverOptimizer;

impl CoverOptimizer {
    fn map_image_error(err: image::ImageError) -> CoverError {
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

        // Fast-path: query header dimensions without full raster pixel decode
        if let Some((w, h)) = Self::get_image_dimensions(data) {
            if w > MAX_SAFE_IMAGE_DIMENSION
                || h > MAX_SAFE_IMAGE_DIMENSION
                || (w as u64) * (h as u64) > MAX_SAFE_IMAGE_PIXELS
            {
                return Err(CoverError::ImageTooLarge(w, h));
            }
            if w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode {
                return Ok(data.to_vec());
            }
        }

        let img = Self::decode_with_safety_limits(data)?;
        let (w, h) = (img.width(), img.height());

        if w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode {
            // Already safe dimensions and standard baseline format, zero-cost bypass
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
    fn to_rgb_with_white_bg(img: &DynamicImage) -> image::RgbImage {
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
mod tests {
    use super::*;
    use image::{ImageFormat, RgbaImage};

    #[test]
    fn test_optimize_rgba_png_to_jpeg() {
        // Create an 800x1200 RGBA test image in memory
        let mut rgba = RgbaImage::new(800, 1200);
        for pixel in rgba.pixels_mut() {
            *pixel = image::Rgba([100, 150, 200, 128]); // Semi-transparent blue
        }

        let mut png_bytes = Cursor::new(Vec::new());
        rgba.write_to(&mut png_bytes, ImageFormat::Png).unwrap();

        let optimized = CoverOptimizer::optimize_thumbnail(&png_bytes.into_inner()).unwrap();
        assert!(!optimized.is_empty());
        assert_eq!(&optimized[0..2], b"\xff\xd8"); // Valid JPEG SOI marker

        // Verify decoded dimensions are within 440x660
        let decoded = image::load_from_memory(&optimized).unwrap();
        assert!(decoded.width() <= 440);
        assert!(decoded.height() <= 660);
    }

    #[test]
    fn test_optimize_content_image_downscaling() {
        // 1. Image already within bounds (500x500) -> bytes returned untouched
        let small_img = RgbaImage::new(500, 500);
        let mut small_bytes = Cursor::new(Vec::new());
        small_img
            .write_to(&mut small_bytes, ImageFormat::Png)
            .unwrap();
        let small_raw = small_bytes.into_inner();
        let result = CoverOptimizer::optimize_content_image(&small_raw, 2560).unwrap();
        assert_eq!(result, small_raw);

        // 2. Oversized image (3000x2000) -> resized down to within 2560
        let big_img = RgbaImage::new(3000, 2000);
        let mut big_bytes = Cursor::new(Vec::new());
        big_img.write_to(&mut big_bytes, ImageFormat::Png).unwrap();
        let result_big =
            CoverOptimizer::optimize_content_image(&big_bytes.into_inner(), 2560).unwrap();
        let decoded_big = image::load_from_memory(&result_big).unwrap();
        assert!(decoded_big.width() <= 2560);
        assert!(decoded_big.height() <= 2560);
    }

    #[test]
    fn test_optimize_content_image_progressive_jpeg_converted_to_baseline() {
        // A minimal valid Progressive JPEG (SOF2 marker [0xFF, 0xC2])
        let prog_jpeg: [u8; 521] = [
            255, 216, 255, 224, 0, 16, 74, 70, 73, 70, 0, 1, 1, 0, 0, 1, 0, 1, 0, 0, 255, 219, 0,
            67, 0, 8, 6, 6, 7, 6, 5, 8, 7, 7, 7, 9, 9, 8, 10, 12, 20, 13, 12, 11, 11, 12, 25, 18,
            19, 15, 20, 29, 26, 31, 30, 29, 26, 28, 28, 32, 36, 46, 39, 32, 34, 44, 35, 28, 28, 40,
            55, 41, 44, 48, 49, 52, 52, 52, 31, 39, 57, 61, 56, 50, 60, 46, 51, 52, 50, 255, 219,
            0, 67, 1, 9, 9, 9, 12, 11, 12, 24, 13, 13, 24, 50, 33, 28, 33, 50, 50, 50, 50, 50, 50,
            50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50,
            50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50, 50,
            255, 194, 0, 17, 8, 0, 10, 0, 10, 3, 1, 34, 0, 2, 17, 1, 3, 17, 1, 255, 196, 0, 21, 0,
            1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 255, 196, 0, 21, 1, 1, 1, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 5, 6, 255, 218, 0, 12, 3, 1, 0, 2, 16, 3, 16, 0, 0,
            1, 138, 12, 184, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            32, 255, 218, 0, 8, 1, 1, 0, 1, 5, 2, 31, 255, 196, 0, 20, 17, 1, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 3, 1, 1, 63, 1, 127, 255, 196, 0, 20, 17,
            1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 2, 1, 1, 63, 1,
            127, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 255, 218,
            0, 8, 1, 1, 0, 6, 63, 2, 31, 255, 196, 0, 20, 16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 32, 255, 218, 0, 8, 1, 1, 0, 1, 63, 33, 31, 255, 218, 0, 12, 3, 1, 0, 2, 0,
            3, 0, 0, 0, 16, 7, 255, 196, 0, 20, 17, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
            0, 255, 218, 0, 8, 1, 3, 1, 1, 63, 16, 127, 255, 196, 0, 20, 17, 1, 0, 0, 0, 0, 0, 0,
            0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 218, 0, 8, 1, 2, 1, 1, 63, 16, 127, 255, 196, 0, 20,
            16, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 255, 218, 0, 8, 1, 1, 0, 1, 63,
            16, 31, 255, 217,
        ];
        assert!(prog_jpeg.windows(2).any(|w| w == [0xff, 0xc2]));

        let baseline_res = CoverOptimizer::optimize_content_image(&prog_jpeg, 2560).unwrap();

        // Verify converted to baseline JPEG (has SOF0 [0xFF, 0xC0] and NO SOF2 [0xFF, 0xC2])
        assert!(baseline_res.windows(2).any(|w| w == [0xff, 0xc0]));
        assert!(!baseline_res.windows(2).any(|w| w == [0xff, 0xc2]));
    }

    #[test]
    fn test_image_bomb_dimension_rejection() {
        // Minimal valid PNG (65 bytes) with 10,000 x 10,000 dimensions
        let png_bytes: [u8; 65] = [
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 39, 16, 0, 0, 39,
            16, 8, 0, 0, 0, 0, 159, 37, 61, 251, 0, 0, 0, 8, 73, 68, 65, 84, 120, 156, 3, 0, 0, 0,
            0, 1, 72, 6, 137, 210, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
        ];

        let res = CoverOptimizer::optimize_content_image(&png_bytes, 2560);
        assert!(matches!(res, Err(CoverError::ImageTooLarge(10000, 10000))));
    }

    #[test]
    fn test_optimize_cover_image_transcodes_png_to_baseline_jpeg() {
        let mut rgba = RgbaImage::new(1200, 1600);
        for pixel in rgba.pixels_mut() {
            *pixel = image::Rgba([50, 100, 150, 255]);
        }
        let mut png_bytes = Cursor::new(Vec::new());
        rgba.write_to(&mut png_bytes, ImageFormat::Png).unwrap();

        let cover_jpeg =
            CoverOptimizer::optimize_cover_image(&png_bytes.into_inner(), 2560).unwrap();
        println!("Cover JPEG header: {:02x?}", &cover_jpeg[..20]);
        assert_eq!(&cover_jpeg[0..2], b"\xff\xd8"); // Baseline JPEG SOI
        let decoded = image::load_from_memory(&cover_jpeg).unwrap();
        assert_eq!(decoded.width(), 1200);
        assert_eq!(decoded.height(), 1600);
    }

    #[test]
    fn test_cover_optimizer_fast_path_opaque_rgb() {
        use image::RgbImage;
        let mut rgb = RgbImage::new(400, 600);
        for pixel in rgb.pixels_mut() {
            *pixel = image::Rgb([120, 80, 200]);
        }
        let dynamic = DynamicImage::ImageRgb8(rgb);
        assert!(!dynamic.color().has_alpha());

        let converted = CoverOptimizer::to_rgb_with_white_bg(&dynamic);
        assert_eq!(converted.width(), 400);
        assert_eq!(converted.height(), 600);
        assert_eq!(converted.get_pixel(10, 10).0, [120, 80, 200]);

        // Also test thumbnail optimization with opaque image
        let mut jpeg_bytes = Cursor::new(Vec::new());
        dynamic
            .write_to(&mut jpeg_bytes, ImageFormat::Jpeg)
            .unwrap();
        let thumb_bytes = CoverOptimizer::optimize_thumbnail(&jpeg_bytes.into_inner()).unwrap();
        assert_eq!(&thumb_bytes[0..2], b"\xff\xd8");
        let decoded_thumb = image::load_from_memory(&thumb_bytes).unwrap();
        assert!(decoded_thumb.width() <= KINDLE_THUMB_MAX_WIDTH);
        assert!(decoded_thumb.height() <= KINDLE_THUMB_MAX_HEIGHT as u32);
    }

    #[test]
    fn test_cover_optimizer_empty_and_corrupt_data() {
        assert!(matches!(
            CoverOptimizer::optimize_thumbnail(&[]),
            Err(CoverError::EmptyData)
        ));
        assert!(matches!(
            CoverOptimizer::optimize_cover_image(&[], 2560),
            Err(CoverError::EmptyData)
        ));
        assert!(matches!(
            CoverOptimizer::optimize_content_image(&[], 2560),
            Err(CoverError::EmptyData)
        ));
        assert_eq!(CoverOptimizer::get_image_dimensions(&[]), None);
        assert_eq!(
            CoverOptimizer::get_image_dimensions(b"NOT_A_JPEG_OR_PNG"),
            None
        );

        // Corrupted random bytes
        let corrupt = b"CORRUPTED_IMAGE_RANDOM_DATA_HEADER";
        assert!(matches!(
            CoverOptimizer::optimize_thumbnail(corrupt),
            Err(CoverError::Decode(_))
        ));
    }

    #[test]
    fn test_fallback_placeholder_jpeg_is_valid_1x1_baseline() {
        assert_eq!(&FALLBACK_PLACEHOLDER_JPEG[0..3], b"\xFF\xD8\xFF");
        assert!(
            FALLBACK_PLACEHOLDER_JPEG
                .windows(2)
                .any(|w| w == [0xFF, 0xC0]),
            "Fallback JPEG must contain SOF0 baseline marker"
        );
        assert!(
            !FALLBACK_PLACEHOLDER_JPEG
                .windows(2)
                .any(|w| w == [0xFF, 0xC2]),
            "Fallback JPEG must not contain SOF2 progressive marker"
        );
        let decoded = image::load_from_memory(FALLBACK_PLACEHOLDER_JPEG)
            .expect("FALLBACK_PLACEHOLDER_JPEG must decode cleanly");
        assert_eq!((decoded.width(), decoded.height()), (1, 1));
        assert_eq!(
            CoverOptimizer::get_image_dimensions(FALLBACK_PLACEHOLDER_JPEG),
            Some((1, 1))
        );
    }

    #[test]
    fn test_detect_image_format_magic_bytes_and_fallback() {
        // PNG magic bytes override spoofed .jpg hint
        assert_eq!(
            detect_image_format(b"\x89PNG\r\n\x1A\nMOCK", "jpg"),
            ("png", 284, "image/png")
        );
        // JPEG magic bytes override spoofed .png hint
        assert_eq!(
            detect_image_format(b"\xFF\xD8\xFF\xE0MOCK", "png"),
            ("jpg", 285, "image/jpeg")
        );
        // GIF magic bytes override spoofed .jpg hint
        assert_eq!(
            detect_image_format(b"GIF89aMOCK", "jpg"),
            ("gif", 286, "image/gif")
        );
        assert_eq!(
            detect_image_format(b"GIF87aMOCK", "png"),
            ("gif", 286, "image/gif")
        );
        // Unknown magic falls back to ext_hint, defaulting unknown to JPEG
        assert_eq!(
            detect_image_format(b"UNKNOWN", "image/png"),
            ("png", 284, "image/png")
        );
        assert_eq!(
            detect_image_format(b"UNKNOWN", ".gif"),
            ("gif", 286, "image/gif")
        );
        assert_eq!(
            detect_image_format(b"UNKNOWN", "webp"),
            ("jpg", 285, "image/jpeg")
        );
    }

    #[test]
    fn test_map_image_error_maps_limits_to_limit_exceeded() {
        let limit_err = image::ImageError::Limits(image::error::LimitError::from_kind(
            image::error::LimitErrorKind::DimensionError,
        ));
        assert!(matches!(
            CoverOptimizer::map_image_error(limit_err),
            CoverError::LimitExceeded(_)
        ));
    }

    #[test]
    fn test_optimize_thumbnail_oversized_alpha_png_resizes_and_composites_white_bg() {
        // Oversized 1200x1800 RGBA PNG: top half fully transparent, bottom half semi-transparent blue
        let mut rgba = RgbaImage::new(1200, 1800);
        for (x, y, pixel) in rgba.enumerate_pixels_mut() {
            let _ = x;
            if y < 900 {
                *pixel = image::Rgba([0, 0, 0, 0]);
            } else {
                *pixel = image::Rgba([20, 60, 200, 255]);
            }
        }

        let mut png_bytes = Cursor::new(Vec::new());
        rgba.write_to(&mut png_bytes, ImageFormat::Png).unwrap();

        let thumb = CoverOptimizer::optimize_thumbnail(&png_bytes.into_inner()).unwrap();
        assert_eq!(&thumb[0..2], b"\xff\xd8");
        assert!(thumb.windows(2).any(|w| w == [0xff, 0xc0]));
        assert!(!thumb.windows(2).any(|w| w == [0xff, 0xc2]));

        let decoded = image::load_from_memory(&thumb).unwrap().to_rgb8();
        assert_eq!(decoded.width(), KINDLE_THUMB_MAX_WIDTH);
        assert_eq!(decoded.height(), KINDLE_THUMB_MAX_HEIGHT as u32);

        // Transparent top region must composite cleanly onto white
        let top_px = decoded.get_pixel(220, 100).0;
        assert!(
            top_px[0] >= 245 && top_px[1] >= 245 && top_px[2] >= 245,
            "Expected white background in transparent region, got {:?}",
            top_px
        );

        // Opaque bottom region must preserve blue tint
        let bot_px = decoded.get_pixel(220, 560).0;
        assert!(
            bot_px[2] > 170 && bot_px[2] > bot_px[0] + 100,
            "Expected blue region in opaque half, got {:?}",
            bot_px
        );
    }

    #[test]
    fn test_gif_dimensions_and_known_raster_magic_and_safe_limit_fast_path() {
        // GIF89a with 320x240 logical screen descriptor (LE u16)
        let mut gif89 = b"GIF89a".to_vec();
        gif89.extend_from_slice(&320u16.to_le_bytes());
        gif89.extend_from_slice(&240u16.to_le_bytes());
        gif89.extend_from_slice(&[0x00, 0x00, 0x00, 0x3B]);
        assert_eq!(
            CoverOptimizer::get_image_dimensions(&gif89),
            Some((320, 240))
        );
        assert!(has_known_raster_magic(&gif89));
        let opt_gif = CoverOptimizer::optimize_content_image(&gif89, 2560).unwrap();
        assert_eq!(opt_gif, gif89);

        // GIF87a with 16x32
        let mut gif87 = b"GIF87a".to_vec();
        gif87.extend_from_slice(&16u16.to_le_bytes());
        gif87.extend_from_slice(&32u16.to_le_bytes());
        assert_eq!(CoverOptimizer::get_image_dimensions(&gif87), Some((16, 32)));
        assert!(has_known_raster_magic(&gif87));

        // Zero-dimension or truncated GIF returns None
        let gif_zero = b"GIF89a\x00\x00\x10\x00";
        assert_eq!(CoverOptimizer::get_image_dimensions(gif_zero), None);
        assert_eq!(CoverOptimizer::get_image_dimensions(b"GIF89a\x01"), None);

        // Oversized GIF rejected even if caller passes max_dim > MAX_SAFE_IMAGE_DIMENSION
        let mut huge_gif = b"GIF89a".to_vec();
        huge_gif.extend_from_slice(&9000u16.to_le_bytes());
        huge_gif.extend_from_slice(&100u16.to_le_bytes());
        assert!(matches!(
            CoverOptimizer::optimize_content_image(&huge_gif, 10_000),
            Err(CoverError::ImageTooLarge(9000, 100))
        ));

        // Magic helper checks
        assert!(has_known_raster_magic(b"\xFF\xD8\xFF\xE0"));
        assert!(has_known_raster_magic(b"\x89PNG\r\n\x1A\n"));
        assert!(!has_known_raster_magic(
            b"<svg xmlns='http://www.w3.org/2000/svg'/>"
        ));
        assert!(!has_known_raster_magic(b""));
        assert!(!has_known_raster_magic(b"CORRUPT"));
    }

    #[test]
    fn test_baseline_jpeg_with_0xff_0xc2_in_com_or_scan_not_treated_as_progressive() {
        // Inject a valid COM segment [0xFF, 0xFE, 0x00, 0x04, 0xFF, 0xC2] right after SOI (0xFF 0xD8)
        let mut baseline_with_com = Vec::with_capacity(FALLBACK_PLACEHOLDER_JPEG.len() + 6);
        baseline_with_com.extend_from_slice(&FALLBACK_PLACEHOLDER_JPEG[..2]);
        baseline_with_com.extend_from_slice(&[0xFF, 0xFE, 0x00, 0x04, 0xFF, 0xC2]);
        baseline_with_com.extend_from_slice(&FALLBACK_PLACEHOLDER_JPEG[2..]);

        assert!(!is_progressive_jpeg(&baseline_with_com));
        assert!(!is_cmyk_or_non_baseline_jpeg(&baseline_with_com));

        let out = CoverOptimizer::optimize_content_image(&baseline_with_com, 2560).unwrap();
        assert_eq!(
            out, baseline_with_com,
            "Baseline JPEG with 0xFF 0xC2 inside COM segment must return original bytes verbatim"
        );

        // Also inject 0xFF 0xC2 inside SOS scan payload (before EOI 0xFF 0xD9)
        let mut baseline_with_scan_bytes = FALLBACK_PLACEHOLDER_JPEG.to_vec();
        let eoi_pos = baseline_with_scan_bytes.len() - 2;
        baseline_with_scan_bytes.splice(eoi_pos..eoi_pos, [0xFF, 0xC2]);
        assert!(!is_progressive_jpeg(&baseline_with_scan_bytes));
        assert!(!is_cmyk_or_non_baseline_jpeg(&baseline_with_scan_bytes));

        // Real progressive SOF2 (0xFF 0xC2) before SOS MUST be detected
        let progressive_probe = [
            0xFF, 0xD8, 0xFF, 0xC2, 0x00, 0x0B, 8, 0, 1, 0, 1, 3, 1, 17, 0,
        ];
        assert!(is_progressive_jpeg(&progressive_probe));
        assert!(is_cmyk_or_non_baseline_jpeg(&progressive_probe));

        // 4-channel CMYK SOF0 must also be flagged for RGB baseline re-encode
        let cmyk_probe = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0E, 8, 0, 1, 0, 1, 4, 1, 17, 0, 2, 17, 0,
        ];
        assert!(!is_progressive_jpeg(&cmyk_probe));
        assert!(is_cmyk_or_non_baseline_jpeg(&cmyk_probe));
    }

    #[test]
    fn test_gif_cover_and_oversized_gif_transcoded_to_baseline_jpeg() {
        // 1. Decodable 320x240 GIF cover -> transcoded to baseline JPEG via optimize_cover_image & optimize_thumbnail
        let mut small_img = RgbaImage::new(320, 240);
        for px in small_img.pixels_mut() {
            *px = image::Rgba([20, 90, 180, 255]);
        }
        let mut small_gif = Vec::new();
        {
            let encoder = image::codecs::gif::GifEncoder::new(&mut small_gif);
            image::ImageEncoder::write_image(
                encoder,
                small_img.as_raw(),
                320,
                240,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
        assert!(small_gif.starts_with(b"GIF89a"));

        // Content fast-path for <= 2560px preserves GIF verbatim
        let content_small = CoverOptimizer::optimize_content_image(&small_gif, 2560).unwrap();
        assert_eq!(content_small, small_gif);

        // Cover and thumbnail transcode GIF to baseline JPEG
        let cover_jpg = CoverOptimizer::optimize_cover_image(&small_gif, 2560).unwrap();
        assert!(cover_jpg.starts_with(b"\xFF\xD8\xFF"));
        assert!(!is_progressive_jpeg(&cover_jpg));
        let thumb_jpg = CoverOptimizer::optimize_thumbnail(&small_gif).unwrap();
        assert!(thumb_jpg.starts_with(b"\xFF\xD8\xFF"));
        assert!(!is_progressive_jpeg(&thumb_jpg));

        // 2. Oversized 2600x100 GIF (> 2560px) -> decoded, resized <= 2560px, transcoded to baseline JPEG
        let mut big_img = RgbaImage::new(2600, 100);
        for px in big_img.pixels_mut() {
            *px = image::Rgba([200, 50, 50, 255]);
        }
        let mut big_gif = Vec::new();
        {
            let encoder = image::codecs::gif::GifEncoder::new(&mut big_gif);
            image::ImageEncoder::write_image(
                encoder,
                big_img.as_raw(),
                2600,
                100,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
        let resized_jpg = CoverOptimizer::optimize_content_image(&big_gif, 2560).unwrap();
        assert!(resized_jpg.starts_with(b"\xFF\xD8\xFF"));
        assert!(!is_progressive_jpeg(&resized_jpg));
        let (rw, rh) = CoverOptimizer::get_image_dimensions(&resized_jpg).unwrap();
        assert!(rw <= 2560 && rh <= 2560);
    }

    #[test]
    fn test_non_baseline_sof_markers_and_magic_gate() {
        // 1. Extended sequential (0xC1), lossless (0xC3), and arithmetic (0xC9) SOFs must be flagged
        //    as non-baseline while keeping is_progressive_jpeg == false.
        for sof_marker in [0xC1u8, 0xC3, 0xC5, 0xC7, 0xC9, 0xCB, 0xCD, 0xCF] {
            let probe = [
                0xFF, 0xD8, 0xFF, sof_marker, 0x00, 0x0B, 8, 0, 1, 0, 1, 3, 1, 17, 0,
            ];
            assert!(
                !is_progressive_jpeg(&probe),
                "SOF 0x{sof_marker:02X} must not set progressive"
            );
            assert!(
                is_cmyk_or_non_baseline_jpeg(&probe),
                "SOF 0x{sof_marker:02X} must be flagged as non-baseline"
            );
        }

        // 2. 1-channel (grayscale) and 3-channel (YCbCr) SOF0 (0xC0) baseline JPEGs are allowed.
        let gray_sof0 = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 8, 0, 1, 0, 1, 1, 1, 17, 0,
        ];
        let ycbcr_sof0 = [
            0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x0B, 8, 0, 1, 0, 1, 3, 1, 17, 0,
        ];
        assert!(!is_cmyk_or_non_baseline_jpeg(&gray_sof0));
        assert!(!is_cmyk_or_non_baseline_jpeg(&ycbcr_sof0));

        // 3. Inputs lacking known raster magic must never pass through verbatim via fast-path
        for malformed in [
            b"\xFF\xD8\x00\xC0\x00\x0B\x08\x00\x01\x00\x01\x03\x01\x11\x00".as_slice(),
            b"RIFF\x10\x00\x00\x00WEBP".as_slice(),
            b"BM\x1E\x00\x00\x00\x00\x00\x00\x00".as_slice(),
        ] {
            assert!(!has_known_raster_magic(malformed));
            let res = CoverOptimizer::optimize_content_image(malformed, 2560);
            assert!(
                res.is_err(),
                "Non-raster-magic input must be rejected rather than passed through verbatim"
            );
        }
    }
}
