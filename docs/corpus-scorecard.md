# EPUB 3.3 Corpus Conformance Scorecard

- **Generated:** `2026-12-22T22:43:14Z`
- **Binary:** `kfx-conv 0.1.5`
- **Manifest SHA-256:** `b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645`
- **Total Test Cases:** **254**

## Overall Status Summary

| Status | Count | Percent |
| :--- | ---: | ---: |
| `PASS` | 132 | 52.0% |
| `PASS_WITH_WARNINGS` | 21 | 8.3% |
| `EXPECTED_UNSUPPORTED` | 101 | 39.8% |
| `FAIL` | 0 | 0.0% |
| `PANIC` | 0 | 0.0% |

## Breakdown by Corpus

| Corpus | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `idpf-epub3-samples` | 45 | 26 | 7 | 12 | 0 | 0 |
| `w3c-epub-tests` | 209 | 106 | 14 | 89 | 0 | 0 |

## Breakdown by Expected Tier

| Tier | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tier_1` | 95 | 79 | 16 | 0 | 0 | 0 |
| `tier_2` | 30 | 25 | 5 | 0 | 0 | 0 |
| `tier_3` | 129 | 28 | 0 | 101 | 0 | 0 |

## Breakdown by W3C Category

| Category | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `a11y` | 3 | 2 | 1 | 0 | 0 | 0 |
| `content-xhtml` | 9 | 8 | 1 | 0 | 0 | 0 |
| `core-media-types` | 17 | 11 | 5 | 1 | 0 | 0 |
| `css` | 7 | 7 | 0 | 0 | 0 | 0 |
| `fonts` | 11 | 10 | 1 | 0 | 0 | 0 |
| `footnotes-semantics` | 4 | 4 | 0 | 0 | 0 | 0 |
| `fxl` | 73 | 18 | 0 | 55 | 0 | 0 |
| `i18n-rtl-cjk-ruby` | 22 | 19 | 3 | 0 | 0 | 0 |
| `media-overlays` | 25 | 2 | 0 | 23 | 0 | 0 |
| `nav` | 9 | 9 | 0 | 0 | 0 | 0 |
| `pkg-opf` | 36 | 31 | 5 | 0 | 0 | 0 |
| `scripting` | 25 | 3 | 0 | 22 | 0 | 0 |
| `svg-mathml` | 10 | 6 | 4 | 0 | 0 | 0 |
| `template` | 3 | 2 | 1 | 0 | 0 | 0 |

## PANICs (P0 Blockers)

None (0 panics across all tested corpus cases).

## Top FAIL Reasons

None.

## Top 10 Warning Codes

| Warning Code | Cases |
| :--- | ---: |
| `FXL_NOT_SUPPORTED` | 65 |
| `SCRIPTING_UNSUPPORTED` | 27 |
| `MEDIA_OVERLAY_UNSUPPORTED` | 25 |
| `FOREIGN_SPINE_SKIPPED` | 14 |
| `COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SU` | 3 |
| `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DECODE_ERRO` | 3 |
| `UNSUPPORTED_IMAGE_FORMAT` | 3 |
| `MULTI_RENDITION` | 2 |
| `REMOTE_RESOURCES_SKIPPED` | 2 |
| `COVER_IMAGE_RESOURCE_BAR_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SUBST` | 1 |

## Slowest 10 Conversions

| Case ID | Category | Status | Duration (ms) | Input (B) | Output (B) |
| :--- | :--- | :--- | ---: | ---: | ---: |
| `idpf-epub3-samples/vertically-scrollable-manga` | `fxl` | `PASS` | 2330.2 | 5826298 | 2083508 |
| `w3c-epub-tests/lay-roll-embedded-images` | `fxl` | `PASS` | 1458.9 | 27434673 | 27818429 |
| `w3c-epub-tests/lay-roll-embedded-images-svg` | `fxl` | `EXPECTED_UNSUPPORTED` | 1395.0 | 27433845 | 27813497 |
| `w3c-epub-tests/lay-pp-images-in-spine` | `fxl` | `EXPECTED_UNSUPPORTED` | 1313.7 | 27744911 | 28128109 |
| `w3c-epub-tests/lay-pp-embedded-images-svg` | `fxl` | `EXPECTED_UNSUPPORTED` | 1307.0 | 27433831 | 27813493 |
| `idpf-epub3-samples/mahabharata` | `i18n-rtl-cjk-ruby` | `PASS` | 1278.9 | 11118090 | 18845073 |
| `w3c-epub-tests/lay-roll-images-mixed` | `fxl` | `PASS` | 1255.7 | 30449296 | 27818041 |
| `w3c-epub-tests/lay-roll-images-in-spine` | `fxl` | `PASS` | 1252.2 | 27745296 | 28128104 |
| `w3c-epub-tests/lay-pp-embedded-images` | `fxl` | `EXPECTED_UNSUPPORTED` | 1251.6 | 27434761 | 27818434 |
| `w3c-epub-tests/lay-pp-images-mixed` | `fxl` | `EXPECTED_UNSUPPORTED` | 1242.4 | 30449306 | 27818046 |
