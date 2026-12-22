# EPUB 3.3 Corpus Conformance Scorecard

- **Generated:** `2026-12-22T22:23:45Z`
- **Binary:** `kfx-conv 0.1.5`
- **Manifest SHA-256:** `b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645`
- **Total Test Cases:** **254**

## Overall Status Summary

| Status | Count | Percent |
| :--- | ---: | ---: |
| `PASS` | 241 | 94.9% |
| `PASS_WITH_WARNINGS` | 4 | 1.6% |
| `EXPECTED_UNSUPPORTED` | 8 | 3.1% |
| `FAIL` | 1 | 0.4% |
| `PANIC` | 0 | 0.0% |

## Breakdown by Corpus

| Corpus | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `idpf-epub3-samples` | 45 | 43 | 0 | 2 | 0 | 0 |
| `w3c-epub-tests` | 209 | 198 | 4 | 6 | 1 | 0 |

## Breakdown by Expected Tier

| Tier | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tier_1` | 95 | 90 | 4 | 0 | 1 | 0 |
| `tier_2` | 30 | 30 | 0 | 0 | 0 | 0 |
| `tier_3` | 129 | 121 | 0 | 8 | 0 | 0 |

## Breakdown by W3C Category

| Category | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `a11y` | 3 | 3 | 0 | 0 | 0 | 0 |
| `content-xhtml` | 9 | 9 | 0 | 0 | 0 | 0 |
| `core-media-types` | 17 | 12 | 4 | 0 | 1 | 0 |
| `css` | 7 | 7 | 0 | 0 | 0 | 0 |
| `fonts` | 11 | 11 | 0 | 0 | 0 | 0 |
| `footnotes-semantics` | 4 | 4 | 0 | 0 | 0 | 0 |
| `fxl` | 73 | 65 | 0 | 8 | 0 | 0 |
| `i18n-rtl-cjk-ruby` | 22 | 22 | 0 | 0 | 0 | 0 |
| `media-overlays` | 25 | 25 | 0 | 0 | 0 | 0 |
| `nav` | 9 | 9 | 0 | 0 | 0 | 0 |
| `pkg-opf` | 36 | 36 | 0 | 0 | 0 | 0 |
| `scripting` | 25 | 25 | 0 | 0 | 0 | 0 |
| `svg-mathml` | 10 | 10 | 0 | 0 | 0 | 0 |
| `template` | 3 | 3 | 0 | 0 | 0 | 0 |

## PANICs (P0 Blockers)

None (0 panics across all tested corpus cases).

## Top FAIL Reasons

| Count | Error Excerpt |
| ---: | :--- |
| 1 | `[ERROR] Conversion failed: EPUB read error: Security error: Member 'EPUB<path>' has compression ratio 777.0:1 exceeding limit` |

## Top 10 Warning Codes

| Warning Code | Cases |
| :--- | ---: |
| `WARNING_CHAPTER_EPUB_IMAGES_C_PNG_IS_NOT_VALID_UTF_8_DECODED_USI` | 4 |
| `WARNING_CHAPTER_EPUB_IMAGES_D_PNG_IS_NOT_VALID_UTF_8_DECODED_USI` | 4 |
| `WARNING_XHTML_PARSE_ERROR_AT_BYTE_OFFSET_223_ILL_FORMED_DOCUMENT` | 4 |
| `WARNING_COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_` | 3 |
| `WARNING_COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DEC` | 3 |
| `WARNING_CHAPTER_EPUB_IMAGES_A_PNG_IS_NOT_VALID_UTF_8_DECODED_USI` | 2 |
| `WARNING_CHAPTER_EPUB_IMAGES_B_PNG_IS_NOT_VALID_UTF_8_DECODED_USI` | 2 |
| `WARNING_CHAPTER_EPUB_IMAGES_E_PNG_IS_NOT_VALID_UTF_8_DECODED_USI` | 2 |
| `WARNING_CHAPTER_EPUB_IMAGES_F_PNG_IS_NOT_VALID_UTF_8_DECODED_USI` | 2 |
| `WARNING_CHAPTER_EPUB_IMAGES_G_PNG_IS_NOT_VALID_UTF_8_DECODED_USI` | 2 |

## Slowest 10 Conversions

| Case ID | Category | Status | Duration (ms) | Input (B) | Output (B) |
| :--- | :--- | :--- | ---: | ---: | ---: |
| `idpf-epub3-samples/vertically-scrollable-manga` | `fxl` | `PASS` | 2239.1 | 5826298 | 2083508 |
| `w3c-epub-tests/lay-roll-images-in-spine` | `fxl` | `EXPECTED_UNSUPPORTED` | 1512.5 | 27745296 | 28130075 |
| `w3c-epub-tests/lay-pp-images-in-spine` | `fxl` | `EXPECTED_UNSUPPORTED` | 1508.6 | 27744911 | 28130080 |
| `w3c-epub-tests/pkg-lang_but_not_content` | `i18n-rtl-cjk-ruby` | `PASS` | 1464.1 | 2189 | 4422 |
| `w3c-epub-tests/lay-pp-images-mixed` | `fxl` | `EXPECTED_UNSUPPORTED` | 1405.3 | 30449306 | 27818557 |
| `w3c-epub-tests/lay-pp-embedded-images-svg` | `fxl` | `PASS` | 1374.9 | 27433831 | 27819275 |
| `w3c-epub-tests/lay-roll-images-mixed` | `fxl` | `EXPECTED_UNSUPPORTED` | 1358.2 | 30449296 | 27818552 |
| `w3c-epub-tests/lay-roll-embedded-images` | `fxl` | `PASS` | 1347.2 | 27434673 | 27818429 |
| `w3c-epub-tests/lay-roll-embedded-images-svg` | `fxl` | `PASS` | 1314.3 | 27433845 | 27819279 |
| `w3c-epub-tests/lay-pp-embedded-images` | `fxl` | `PASS` | 1311.8 | 27434761 | 27818434 |
