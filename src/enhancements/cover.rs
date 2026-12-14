//! Cover Image Optimizer for All Kindle Devices (Paperwhite, Oasis, Scribe, Basic, Colorsoft, Voyage)
//!
//! Transcodes cover images to Kindle OS baseline JPEG format (RGB, no progressive scan,
//! standard thumbnail dimensions max 440x660) to guarantee lockscreen cover compatibility.

pub use crate::media::{
    CoverError, CoverOptimizer, FALLBACK_PLACEHOLDER_JPEG, KINDLE_MAX_CONTENT_IMAGE_DIM,
    KINDLE_THUMB_MAX_HEIGHT, KINDLE_THUMB_MAX_WIDTH, MAX_SAFE_IMAGE_DIMENSION,
    MAX_SAFE_IMAGE_PIXELS, detect_image_format, has_known_raster_magic,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::{is_cmyk_or_non_baseline_jpeg, is_progressive_jpeg};
    use image::{DynamicImage, ImageFormat, RgbaImage};
    use std::io::Cursor;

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
        // Real decodable GIF89a 320x240 -> verbatim fast-path after pixel decode validation
        let mut real_img = RgbaImage::new(320, 240);
        for px in real_img.pixels_mut() {
            *px = image::Rgba([20, 140, 80, 255]);
        }
        let mut real_gif89 = Vec::new();
        {
            let encoder = image::codecs::gif::GifEncoder::new(&mut real_gif89);
            image::ImageEncoder::write_image(
                encoder,
                real_img.as_raw(),
                320,
                240,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
        assert_eq!(
            CoverOptimizer::get_image_dimensions(&real_gif89),
            Some((320, 240))
        );
        assert!(has_known_raster_magic(&real_gif89));
        let opt_gif = CoverOptimizer::optimize_content_image(&real_gif89, 2560).unwrap();
        assert_eq!(opt_gif, real_gif89);

        // Header-only 0-frame GIF89a stub reports dimensions, but optimize_content_image rejects undecodable payload
        let mut gif89_stub = b"GIF89a".to_vec();
        gif89_stub.extend_from_slice(&320u16.to_le_bytes());
        gif89_stub.extend_from_slice(&240u16.to_le_bytes());
        gif89_stub.extend_from_slice(&[0x00, 0x00, 0x00, 0x3B]);
        assert_eq!(
            CoverOptimizer::get_image_dimensions(&gif89_stub),
            Some((320, 240))
        );
        assert!(has_known_raster_magic(&gif89_stub));
        assert!(matches!(
            CoverOptimizer::optimize_content_image(&gif89_stub, 2560),
            Err(CoverError::Decode(_))
        ));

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

    #[test]
    fn test_p2_2_header_valid_truncated_images_rejected_and_baseline_jpeg_preserved() {
        // 1. Header-valid SOF0 16x16 JPEG with truncated scan must fail pixel decode
        let mut truncated_jpeg = Vec::new();
        truncated_jpeg.extend_from_slice(&[0xFF, 0xD8, 0xFF, 0xC0, 0x00, 0x11, 8]);
        truncated_jpeg.extend_from_slice(&16u16.to_be_bytes());
        truncated_jpeg.extend_from_slice(&16u16.to_be_bytes());
        truncated_jpeg.extend_from_slice(&[3, 1, 0x11, 0, 2, 0x11, 1, 3, 0x11, 1]);
        truncated_jpeg.extend_from_slice(&[0xFF, 0xDA, 0x00, 0x08, 1, 1, 0, 0, 0x3F, 0x00]);
        assert_eq!(
            CoverOptimizer::get_image_dimensions(&truncated_jpeg),
            Some((16, 16))
        );
        assert!(matches!(
            CoverOptimizer::optimize_content_image(&truncated_jpeg, 2560),
            Err(CoverError::Decode(_))
        ));

        // 2. Header-valid 16x16 PNG (signature + IHDR + truncated IDAT) must fail pixel decode
        let mut png_img = RgbaImage::new(16, 16);
        for (x, y, px) in png_img.enumerate_pixels_mut() {
            *px = image::Rgba([
                ((x * 17 + y * 5) & 0xFF) as u8,
                ((x * 7 + y * 23) & 0xFF) as u8,
                ((x * 13 + y * 11) & 0xFF) as u8,
                255,
            ]);
        }
        let mut full_png = Vec::new();
        {
            let enc = image::codecs::png::PngEncoder::new(&mut full_png);
            image::ImageEncoder::write_image(
                enc,
                png_img.as_raw(),
                16,
                16,
                image::ExtendedColorType::Rgba8,
            )
            .unwrap();
        }
        assert!(full_png.len() > 60);
        let truncated_png = full_png[..45].to_vec();
        assert_eq!(
            CoverOptimizer::get_image_dimensions(&truncated_png),
            Some((16, 16))
        );
        assert!(matches!(
            CoverOptimizer::optimize_content_image(&truncated_png, 2560),
            Err(CoverError::Decode(_))
        ));

        // 3. Valid baseline JPEG within max_dim preserves original bytes verbatim
        let mut img = RgbaImage::new(24, 24);
        for px in img.pixels_mut() {
            *px = image::Rgba([80, 120, 200, 255]);
        }
        let mut valid_jpeg = Vec::new();
        {
            let rgb = image::DynamicImage::ImageRgba8(img).to_rgb8();
            let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut valid_jpeg, 90);
            enc.encode_image(&rgb).unwrap();
        }
        let out = CoverOptimizer::optimize_content_image(&valid_jpeg, 2560).unwrap();
        assert_eq!(out, valid_jpeg);
    }
}
