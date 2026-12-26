# EPUB 3.3 Corpus Conformance Scorecard

- **Generated:** `2026-12-26T15:52:58Z`
- **Binary:** `kfx-conv 0.1.5`
- **Manifest SHA-256:** `b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645`
- **Total Test Cases:** **254**

## Overall Status Summary

| Status | Count | Percent |
| :--- | ---: | ---: |
| `PASS` | 102 | 40.2% |
| `PASS_WITH_WARNINGS` | 40 | 15.7% |
| `EXPECTED_UNSUPPORTED` | 112 | 44.1% |
| `FAIL` | 0 | 0.0% |
| `PANIC` | 0 | 0.0% |

## Breakdown by Corpus

| Corpus | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `idpf-epub3-samples` | 45 | 16 | 16 | 13 | 0 | 0 |
| `w3c-epub-tests` | 209 | 86 | 24 | 99 | 0 | 0 |

## Breakdown by Expected Tier

| Tier | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tier_1` | 95 | 76 | 19 | 0 | 0 | 0 |
| `tier_2` | 30 | 9 | 21 | 0 | 0 | 0 |
| `tier_3` | 129 | 17 | 0 | 112 | 0 | 0 |

## Breakdown by W3C Category

| Category | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `a11y` | 3 | 1 | 2 | 0 | 0 | 0 |
| `content-xhtml` | 9 | 7 | 2 | 0 | 0 | 0 |
| `core-media-types` | 17 | 8 | 5 | 4 | 0 | 0 |
| `css` | 7 | 6 | 1 | 0 | 0 | 0 |
| `fonts` | 11 | 0 | 11 | 0 | 0 | 0 |
| `footnotes-semantics` | 4 | 2 | 2 | 0 | 0 | 0 |
| `fxl` | 73 | 10 | 0 | 63 | 0 | 0 |
| `i18n-rtl-cjk-ruby` | 22 | 19 | 3 | 0 | 0 | 0 |
| `media-overlays` | 25 | 2 | 0 | 23 | 0 | 0 |
| `nav` | 9 | 9 | 0 | 0 | 0 | 0 |
| `pkg-opf` | 36 | 31 | 5 | 0 | 0 | 0 |
| `scripting` | 25 | 3 | 0 | 22 | 0 | 0 |
| `svg-mathml` | 10 | 2 | 8 | 0 | 0 | 0 |
| `template` | 3 | 2 | 1 | 0 | 0 | 0 |

## PANICs (P0 Blockers)

None (0 panics across all tested corpus cases).

## Top FAIL Reasons

None.

## Top 10 Warning Codes

| Warning Code | Cases |
| :--- | ---: |
| `EMBEDDED_FONT_SKIPPED` | 77 |
| `FXL_NOT_SUPPORTED` | 65 |
| `SCRIPTING_UNSUPPORTED` | 27 |
| `MEDIA_OVERLAY_UNSUPPORTED` | 25 |
| `MEDIA_ELEMENT_UNSUPPORTED` | 15 |
| `FOREIGN_SPINE_SKIPPED` | 14 |
| `INLINE_SVG_SKIPPED` | 3 |
| `COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SU` | 3 |
| `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DECODE_ERRO` | 3 |
| `UNSUPPORTED_IMAGE_FORMAT` | 3 |

## Slowest 10 Conversions

| Case ID | Category | Status | Duration (ms) | Input (B) | Output (B) |
| :--- | :--- | :--- | ---: | ---: | ---: |
| `idpf-epub3-samples/vertically-scrollable-manga` | `fxl` | `PASS` | 2215.1 | 5826298 | 2083525 |
| `w3c-epub-tests/lay-pp-images-mixed` | `fxl` | `EXPECTED_UNSUPPORTED` | 1448.4 | 30449306 | 27818063 |
| `w3c-epub-tests/lay-pp-embedded-images-svg` | `fxl` | `EXPECTED_UNSUPPORTED` | 1420.0 | 27433831 | 27813510 |
| `w3c-epub-tests/lay-roll-embedded-images-svg` | `fxl` | `EXPECTED_UNSUPPORTED` | 1411.2 | 27433845 | 27813514 |
| `w3c-epub-tests/lay-pp-images-in-spine` | `fxl` | `EXPECTED_UNSUPPORTED` | 1404.2 | 27744911 | 28128126 |
| `idpf-epub3-samples/mahabharata` | `i18n-rtl-cjk-ruby` | `PASS` | 1398.4 | 11118090 | 18845105 |
| `w3c-epub-tests/lay-roll-images-mixed` | `fxl` | `PASS` | 1385.8 | 30449296 | 27818058 |
| `w3c-epub-tests/lay-roll-embedded-images` | `fxl` | `PASS` | 1381.5 | 27434673 | 27818446 |
| `w3c-epub-tests/lay-roll-images-in-spine` | `fxl` | `PASS` | 1371.4 | 27745296 | 28128121 |
| `w3c-epub-tests/lay-pp-embedded-images` | `fxl` | `EXPECTED_UNSUPPORTED` | 1356.9 | 27434761 | 27818451 |
