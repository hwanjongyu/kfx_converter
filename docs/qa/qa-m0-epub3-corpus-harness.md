# QA Report — M0: External Standard EPUB 3 Corpus Harness & Real Baseline Scorecard

- **Date:** `2026-12-22`
- **Role:** Test Automation Engineer (Phase 2 QA Verification — read-only on code, manifests, tests, and workflows)
- **Target Specification:** [spec-epub3-corpus-support.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/spec-epub3-corpus-support.md)
- **Scorecard Artifact:** [corpus-scorecard.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/corpus-scorecard.md)
- **Baseline Artifact:** [epub3_corpus_baseline.json](file:///home/drew/github/hwanjongyu/kfx_converter/tests/fixtures/epub3_corpus_baseline.json)
- **Manifest Artifact:** [epub3_corpus_manifest.json](file:///home/drew/github/hwanjongyu/kfx_converter/tests/fixtures/epub3_corpus_manifest.json)
- **Workflow Artifact:** [epub3-corpus.yml](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/epub3-corpus.yml)
- **Overall Verdict:** **PASS** (with 2 factual notes recorded for `M0.5` — see Section 6)

---

## 1. Command Pass/Fail Matrix

| # | Check / Command | Exit Code | Result | Evidence Summary |
| :--- | :--- | ---: | :--- | :--- |
| 1 | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | **PASS** | `Ran 50 tests in 6.887s` — `OK` (includes 16/16 tests in `test_run_epub3_corpus.py`, 4 in `test_build_wasm_demo.py`, 15 in `test_calibre_plugin.py`, 15 in `test_package_manifests.py`) |
| 2 | PyYAML security audit of `.github/workflows/epub3-corpus.yml` | `0` | **PASS** | Valid YAML mapping; triggers strictly `['workflow_dispatch', 'schedule']`; `permissions: {'contents': 'read'}`; `persist-credentials: False` on checkout; 5/5 `uses:` pinned to 40-char lowercase hex SHAs; `0` `${{` interpolations in `run:` blocks |
| 3 | `python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json` | `0` | **PASS** | `[diff] regressions=0 improvements=0 new_cases=0` |
| 4 | Scorecard, Baseline JSON & Report JSON consistency audit | `0` | **PASS** | Exact total `254` across all breakdowns (`w3c-epub-tests`: `209`, `idpf-epub3-samples`: `45`); manifest SHA-256 identical across disk, baseline, and report (`b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645`); `0` `PASS` cases have `warning_count > 0` |
| 5 | Manifest SHA-256 & opt-in guardrail audit | `0` | **PASS** | Both enabled corpora (`w3c-epub-tests`, `idpf-epub3-samples`) have valid 64-char lowercase hex SHA-256 checksums; `standard-ebooks` is `opt_in: true` (5 items with `sha256: null`) |
| 6 | Git hygiene & `.gitignore` audit (`git status --short`, `git ls-files`, `git diff .gitignore`) | `0` | **PASS** | Zero edits to `src/`, `Cargo.toml`, `Cargo.lock`, `wasm/`; zero tracked/untracked `.epub`, `.kfx`, `.cache/`, or `logs/` files; `.gitignore` contains both `logs/` and `.cache/` |
| 7 | `src/main.rs` `word_wise` factual check (`lines 45-55`, `84-210`, `target/release/kfx-conv --help`) | `0` | **PASS (Note)** | Confirmed `word_wise` defaults to `true` (`ArgAction::Set`, `require_equals = true`) and `normalize_cli_args` supports `--word-wise=false` (spec line 55 is stale — see Section 6) |

---

## 2. Detailed Verification Outputs

### 2.1 Python Test Suite (`test_*.py`)

Command:
```bash
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v
```
Exit code: `0` — `Ran 50 tests in 6.887s` — `OK`.

All 16 tests in `test_run_epub3_corpus.py` passed:
- `ClassificationAndDiffTests`: `test_classify_all_five_statuses`, `test_diff_detects_regressions_and_improvements`, `test_end_to_end_run_with_mock_kfx_conv_never_passes_word_wise_false`
- `EpubPackingTests`: `test_discover_epub_dirs_stops_at_epub_root`, `test_pack_epub_mimetype_first_stored_and_rest_sorted_deflated`
- `ManifestValidationTests`: `test_real_repo_manifest_is_valid`, `test_rejects_bad_schema_and_duplicate_ids`, `test_rejects_non_https_and_bad_pins`, `test_rejects_non_opt_in_epub_list_without_sha256`
- `NetworkAndChecksumTests`: `test_cached_file_sha256_mismatch_aborts`, `test_download_sha256_mismatch_aborts_and_removes_part`, `test_redirect_handler_rejects_downgrade_to_http`, `test_redirect_handler_rejects_relative_or_file_scheme`
- `SafeExtractionTests`: `test_tar_enforces_entry_and_byte_limits`, `test_tar_rejects_path_traversal_absolute_drive_and_links`, `test_zip_rejects_traversal_and_symlink`

### 2.2 GitHub Actions Workflow Security Audit (`.github/workflows/epub3-corpus.yml`)

Validated via PyYAML (`yaml.safe_load`) against all security invariants:

| Security Check | Expected | Observed | Verdict |
| :--- | :--- | :--- | :--- |
| Root YAML type | `dict` (mapping) | `dict` (`valid_mapping: True`) | **PASS** |
| Triggers (`on:`) | Only `workflow_dispatch` and `schedule` | `['workflow_dispatch', 'schedule']` (no `push`, no `pull_request`) | **PASS** |
| Top-level `permissions` | `{'contents': 'read'}` | `{'contents': 'read'}` | **PASS** |
| Checkout `persist-credentials` | `false` on every `actions/checkout` | `[('epub3-corpus', 'Checkout repository', False)]` | **PASS** |
| External `uses:` SHA pinning | 100% pinned to 40-char lowercase hex SHA | 5/5 match `^[^@\s]+@[0-9a-f]{40}$` | **PASS** |
| `${{` inside any `run:` block | `0` occurrences | `0` occurrences (inputs passed via `env:`) | **PASS** |

Pinned `uses:` inventory:
- `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1` (`# v7.0.1`)
- `dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca` (`# stable`)
- `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0` (`# v2`)
- `actions/cache@55cc8345863c7cc4c66a329aec7e433d2d1c52a9` (`# v6.1.0`)
- `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9` (`# v7.0.2`)

### 2.3 Baseline Diff Check

Command:
```bash
python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json
```
Exit code: `0`
```text
[diff] regressions=0 improvements=0 new_cases=0
```

Note on report vs baseline schema: both share identical `summary` counts across `total`, `by_status`, `by_corpus`, `by_tier`, and `by_category`. `logs/corpus-report.json` additionally carries `panics`, `slowest_cases`, `top_fail_reasons`, and `top_warnings` inside `summary`, while `tests/fixtures/epub3_corpus_baseline.json` keeps only the compact aggregate counts plus per-case status/metadata map (`2021` lines total).

---

## 3. Baseline Scorecard Summary (Verified Total = `254`)

- **Generated:** `2026-12-22T22:23:45Z`
- **Binary:** `kfx-conv 0.1.5`
- **Manifest SHA-256 (verified identical across disk, baseline, and report):** `b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645`
- **Total Test Cases:** `254` (`PASS`: `241`, `PASS_WITH_WARNINGS`: `4`, `EXPECTED_UNSUPPORTED`: `8`, `FAIL`: `1`, `PANIC`: `0`)

### 3.1 By Status

| Status | Count | Percent |
| :--- | ---: | ---: |
| `PASS` | 241 | 94.9% |
| `PASS_WITH_WARNINGS` | 4 | 1.6% |
| `EXPECTED_UNSUPPORTED` | 8 | 3.1% |
| `FAIL` | 1 | 0.4% |
| `PANIC` | 0 | 0.0% |
| **Sum** | **254** | **100.0%** |

### 3.2 By Corpus

| Corpus | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `idpf-epub3-samples` | 45 | 43 | 0 | 2 | 0 | 0 |
| `w3c-epub-tests` | 209 | 198 | 4 | 6 | 1 | 0 |
| **Sum** | **254** | **241** | **4** | **8** | **1** | **0** |

### 3.3 By Expected Tier

| Tier | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |
| :--- | ---: | ---: | ---: | ---: | ---: | ---: |
| `tier_1` | 95 | 90 | 4 | 0 | 1 | 0 |
| `tier_2` | 30 | 30 | 0 | 0 | 0 | 0 |
| `tier_3` | 129 | 121 | 0 | 8 | 0 | 0 |
| **Sum** | **254** | **241** | **4** | **8** | **1** | **0** |

### 3.4 By W3C Category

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
| **Sum** | **254** | **241** | **4** | **8** | **1** | **0** |

Cross-check: every breakdown (`by_status`, `by_corpus`, `by_tier`, `by_category`) matches `docs/corpus-scorecard.md` identically and sums strictly to `254`.

---

## 4. Non-PASS Case Inventory (All 13 Cases)

### 4.1 The 1 `FAIL` Case (`tier_1`, `core-media-types`)

| Case ID | Exit Code | Duration (ms) | Input (B) | Output (B) | Error Excerpt |
| :--- | ---: | ---: | ---: | ---: | :--- |
| `w3c-epub-tests/pub-foreign_bad-fallback` | `1` | `2.35` | `24027` | `0` | `[ERROR] Conversion failed: EPUB read error: Security error: Member 'EPUB/foo.dmg' has compression ratio 777.0:1 exceeding limit` |

Note: `kfx-conv` rejected the foreign `.dmg` zip member via its ZIP compression-ratio security guard (`777.0:1` exceeding limit) rather than falling back or panicking. No panic occurred.

### 4.2 The 8 `EXPECTED_UNSUPPORTED` Cases (Images-in-Spine, `tier_3`, `fxl`)

All 8 exited `0` with non-empty KFX output and emitted UTF-8 decoding + XHTML parse warnings because raster image files (`.jpg` / `.png`) appear directly in the spine and are currently decoded as chapter XHTML:

| Case ID | Corpus | Exit | Duration (ms) | Input (B) | Output (B) | Warnings | Representative Warning Pattern |
| :--- | :--- | ---: | ---: | ---: | ---: | ---: | :--- |
| `idpf-epub3-samples/haruko-jpeg` | `idpf-epub3-samples` | `0` | `120.5` | `2268454` | `2437602` | `26` | `WARNING_CHAPTER_OPS_IMAGES_{01..12}_JPG_IS_NOT_VALID_UTF_8_DECODED_USI`, `...ABOUTTHISDOCUMENT_PNG...`, `WARNING_XHTML_PARSE_ERROR_...` |
| `idpf-epub3-samples/page-blanche-bitmaps-in-spine` | `idpf-epub3-samples` | `0` | `292.24` | `3132217` | `3273614` | `18` | `WARNING_CHAPTER_EPUB_IMAGE_COVER_JPG_IS_NOT_VALID_UTF_8_DECODED_`, `...PAGEBLANCHE_PAGE_001..008_JPG...`, `WARNING_XHTML_PARSE_ERROR_...` |
| `w3c-epub-tests/lay-pp-images-in-spine` | `w3c-epub-tests` | `0` | `1508.63` | `27744911` | `28130080` | `18` | `WARNING_CHAPTER_EPUB_IMAGES_{A..H,TITLE}_PNG_IS_NOT_VALID_UTF_8_DECODED...`, `WARNING_XHTML_PARSE_ERROR_AT_BYTE_OFFSET_223_ILL_FORMED_DOCUMENT` |
| `w3c-epub-tests/lay-pp-images-mixed` | `w3c-epub-tests` | `0` | `1405.32` | `30449306` | `27818557` | `4` | `WARNING_CHAPTER_EPUB_IMAGES_{C,D}_PNG_IS_NOT_VALID_UTF_8_DECODED_USI`, `WARNING_XHTML_PARSE_ERROR_AT_BYTE_OFFSET_223_ILL_FORMED_DOCUMENT` |
| `w3c-epub-tests/lay-pp-spine-overrides_image-spine-pp` | `w3c-epub-tests` | `0` | `58.58` | `191085` | `55958` | `2` | `WARNING_CHAPTER_EPUB_IMAGES_PAGE_1_PNG_IS_NOT_VALID_UTF_8_DECODE`, `WARNING_XHTML_PARSE_ERROR_AT_BYTE_OFFSET_151_ILL_FORMED_DOCUMENT` |
| `w3c-epub-tests/lay-pp-spine-overrides_image-spine-reflow` | `w3c-epub-tests` | `0` | `59.41` | `190189` | `60160` | `2` | `WARNING_CHAPTER_EPUB_IMAGES_PAGE_2_PNG_IS_NOT_VALID_UTF_8_DECODE`, `WARNING_XHTML_PARSE_ERROR_AT_BYTE_OFFSET_151_ILL_FORMED_DOCUMENT` |
| `w3c-epub-tests/lay-roll-images-in-spine` | `w3c-epub-tests` | `0` | `1512.55` | `27745296` | `28130075` | `18` | `WARNING_CHAPTER_EPUB_IMAGES_{A..H,TITLE}_PNG_IS_NOT_VALID_UTF_8_DECODED...`, `WARNING_XHTML_PARSE_ERROR_AT_BYTE_OFFSET_223_ILL_FORMED_DOCUMENT` |
| `w3c-epub-tests/lay-roll-images-mixed` | `w3c-epub-tests` | `0` | `1358.16` | `30449296` | `27818552` | `4` | `WARNING_CHAPTER_EPUB_IMAGES_{C,D}_PNG_IS_NOT_VALID_UTF_8_DECODED_USI`, `WARNING_XHTML_PARSE_ERROR_AT_BYTE_OFFSET_223_ILL_FORMED_DOCUMENT` |

### 4.3 The 4 `PASS_WITH_WARNINGS` Cases (Modern/Foreign Image Warnings, `tier_1`, `core-media-types`)

All 4 exited `0` with valid KFX output and emitted 2 cover-image decode/thumbnail warnings each:

| Case ID | Exit | Duration (ms) | Input (B) | Output (B) | Warning Codes |
| :--- | ---: | ---: | ---: | ---: | :--- |
| `w3c-epub-tests/pub-cmt-avif` | `0` | `267.6` | `22092` | `4512` | `WARNING_COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_`, `WARNING_COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DEC` |
| `w3c-epub-tests/pub-cmt-jxl` | `0` | `457.81` | `84531` | `4512` | `WARNING_COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_`, `WARNING_COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DEC` |
| `w3c-epub-tests/pub-cmt-webp` | `0` | `23.05` | `27915` | `4509` | `WARNING_COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_`, `WARNING_COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DEC` |
| `w3c-epub-tests/pub-foreign_image` | `0` | `185.66` | `713200` | `704875` | `WARNING_COVER_IMAGE_RESOURCE_IMAGE_TIFF_HAS_CORRUPT_OR_UNRECOGNI`, `WARNING_COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMAGE_TIFF_IMAGE` |

---

## 5. Hygiene & Guardrails Audit

### 5.1 `git status --porcelain=v1 --untracked-files=all`

```text
 M .gitignore
?? .github/workflows/epub3-corpus.yml
?? docs/corpus-scorecard.md
?? docs/spec-epub3-corpus-support.md
?? scripts/run_epub3_corpus.py
?? tests/fixtures/epub3_corpus_baseline.json
?? tests/fixtures/epub3_corpus_manifest.json
?? tests/test_run_epub3_corpus.py
```

- Zero edits to `src/`, `Cargo.toml`, `Cargo.lock`, or `wasm/`.
- `git ls-files -- .cache logs '*.epub' '*.kfx'` returned empty output (zero binaries, cache files, or logs tracked).
- `git diff .gitignore` confirms `.cache/` was added alongside the existing `logs/` entry:
  ```diff
   target/
   logs/
  +.cache/
   __pycache__/
   *.py[cod]
  ```

### 5.2 Manifest SHA-256 Pinning Audit

| Corpus ID | `opt_in` | Type | SHA-256 Status |
| :--- | :--- | :--- | :--- |
| `w3c-epub-tests` | `false` | `tarball` | Valid 64-hex: `b6d51a13dffcfb1655bda6d097641ba1e658ca9dd5b3a2ea43e453a0f6437467` |
| `idpf-epub3-samples` | `false` | `tarball` | Valid 64-hex: `59a3e60d86e36f2573f85fbf5665958619775093441c8b23b22446c80263faa9` |
| `standard-ebooks` | `true` | `epub_list` | 5 items, all `sha256: null` (strictly opt-in; excluded by default) |

No placeholder or missing SHA-256 exists on any enabled corpus.

---

## 6. Factual Notes for `M0.5` (`src/main.rs` `word_wise` Ground Truth)

1. **`word_wise` default & CLI flag parsing (correction to spec):**
   - [spec-epub3-corpus-support.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/spec-epub3-corpus-support.md#L55) states: *"Word Wise defaults to `false`; never pass `--word-wise=false` because `-w/--word-wise` is a `SetTrue` boolean flag and Clap exits `2`!"*
   - **Verified ground truth in [src/main.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/main.rs#L45-L55):**
     - `word_wise: bool` actually uses `default_value_t = true`, `default_missing_value = "true"`, `num_args = 0..=1`, `require_equals = true`, and `action = clap::ArgAction::Set` (not `SetTrue`).
     - `normalize_cli_args` ([src/main.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/main.rs#L84-L210)) explicitly normalizes `-w true|false`, `--word-wise true|false`, `=`-joined case variants (`--word-wise=FALSE`, `-w=TRUE`), and combined short flags (`-sw false`) before Clap parsing.
     - Confirmed directly against the compiled binary (`target/release/kfx-conv --help`):
       ```text
       -w, --word-wise[=<WORD_WISE>]      Generate Word Wise sidecar (.kll) [default: true] [default: true] [possible values: true, false]
       ```
   - **Impact on M0 baseline:** [run_epub3_corpus.py](file:///home/drew/github/hwanjongyu/kfx_converter/scripts/run_epub3_corpus.py#L885-L888) conservatively invokes `[str(kfx_conv), str(epub_path), "-o", str(out_kfx)]` without `--word-wise=false`, which means the M0 baseline ran with `word_wise = true` (CLI default). In `M0.5`, decide explicitly whether the corpus harness should keep `word_wise = true` or pass `--word-wise=false` (and update `docs/spec-epub3-corpus-support.md:55` + `test_end_to_end_run_with_mock_kfx_conv_never_passes_word_wise_false` accordingly).
2. **Duplicate `[default: ...]` help string (minor polish for `M0.5`):** Because the doc comments on `word_wise` (`src/main.rs:45`) and `content_type` (`src/main.rs:73`) include literal `[default: true]` / `[default: EBOK]`, Clap prints `[default: true] [default: true]` and `[default: EBOK] [default: EBOK]` in `--help`.

---

## 7. Final QA Verdict

**PASS** — All M0 acceptance checks executed cleanly with exit code `0`, zero regressions (`regressions=0 improvements=0 new_cases=0`), zero panics across all 254 pinned external EPUB 3.3 test cases, full workflow security compliance, clean Git hygiene, and accurate SHA-256 pinning. Only this QA report file was created; zero source, test, manifest, or workflow files were modified.
