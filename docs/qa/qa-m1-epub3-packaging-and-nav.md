# QA Report: M0.5 + M1 — CLI `--json`, OPF 3.3, Fallback Chains, Bitmap Spine, Real Landmarks, `hidden` Nav, and `pagebreak`

- **Verdict:** **PASS**
- **Phase:** Phase 2 QA Verification (strict read-only on source/tests/scripts/workflows; QA report only)
- **Date (UTC):** `2026-12-22`
- **Repository:** `/home/drew/github/hwanjongyu/kfx_converter`
- **Binary Verified:** `kfx-conv 0.1.5` (`target/release/kfx-conv`)
- **Corpus Manifest SHA-256:** `b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645`
- **Corpus Report Timestamp:** `2026-12-22T22:43:14Z` (`logs/corpus-report.json`)

---

## 1. Command Pass/Fail Matrix

| # | Command | Exit Code | Duration | Result Summary | Verdict |
| ---: | :--- | ---: | ---: | :--- | :---: |
| 1 | `cargo fmt -- --check` | `0` | `1.30s` | Clean formatting, no diffs | **PASS** |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | `2.49s` | Zero warnings/errors (only upstream `proc-macro-error2 v2.0.1` future-incompat notice) | **PASS** |
| 3 | `cargo test --locked --all-features` | `0` | `14.64s` | **704 passed**, 0 failed, 0 ignored (14 test binaries + 0 doc-tests) | **PASS** |
| 4 | `cargo test --locked --lib --no-default-features` | `0` | `28.04s` | **499 passed**, 0 failed, 0 ignored | **PASS** |
| 5 | `cargo test --locked --no-default-features --features cli` | `0` | `48.10s` | **644 passed**, 0 failed, 0 ignored (13 test binaries + 0 doc-tests) | **PASS** |
| 6 | `cargo test --locked --no-default-features --features gui --bin kfx-studio` | `0` | `19.48s` | **60 passed**, 0 failed, 0 ignored | **PASS** |
| 7 | `cargo test --locked --lib --no-default-features -- non_body_nav` | `0` | `0.24s` | **2 passed**, 0 failed, 497 filtered out (`test_is_non_body_nav_exhaustive_matrix`, `test_non_body_nav_without_hidden_attr_and_role_doc_pagelist_skipped`) | **PASS** |
| 8 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | `0` | `7.65s` | Zero rustdoc warnings/errors (only upstream `proc-macro-error2 v2.0.1` future-incompat notice) | **PASS** |
| 9 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | `0` | `3.33s` | Clean WASM target check | **PASS** |
| 10 | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | `6.85s` (`6.636s` unittest) | **52 passed**, 0 failed (`OK`) | **PASS** |
| 11 | `python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json` | `0` | `0.09s` | `[diff] regressions=0 improvements=0 new_cases=0` | **PASS** |

---

## 2. Rust Test Breakdown by Binary

| Test Binary | `--all-features` | `--lib --no-default-features` | `--no-default-features --features cli` | `--no-default-features --features gui --bin kfx-studio` |
| :--- | ---: | ---: | ---: | ---: |
| `src/lib.rs` (`kfx_converter`) | 499 passed | 499 passed | 499 passed | — |
| `src/main.rs` (`kfx_conv`) | 6 passed | — | 6 passed | — |
| `src/ui/main.rs` (`kfx_studio`) | 60 passed | — | — | 60 passed |
| `tests/cli_tests.rs` | 25 passed | — | 25 passed | — |
| `tests/container_boundary_tests.rs` | 21 passed | — | 21 passed | — |
| `tests/pipeline_tests.rs` | 17 passed | — | 17 passed | — |
| `tests/prop_container.rs` | 7 passed | — | 7 passed | — |
| `tests/prop_css_and_xhtml.rs` | 7 passed | — | 7 passed | — |
| `tests/prop_ion.rs` | 16 passed | — | 16 passed | — |
| `tests/prop_packager_and_symbols.rs` | 7 passed | — | 7 passed | — |
| `tests/prop_sync_sanitize.rs` | 9 passed | — | 9 passed | — |
| `tests/prop_word_wise.rs` | 13 passed | — | 13 passed | — |
| `tests/sync_sanitize_tests.rs` | 13 passed | — | 13 passed | — |
| `tests/word_wise_quality_tests.rs` | 4 passed | — | 4 passed | — |
| `Doc-tests kfx_converter` | 0 passed | — | 0 passed | — |
| **Total** | **704 passed / 0 failed** | **499 passed / 0 failed** | **644 passed / 0 failed** | **60 passed / 0 failed** |

Notes:
- All Cargo commands emitted only the benign upstream future-incompatibility notice: `warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1` (zero crate warnings).
- Explicit `non_body_nav` regression check output:
  ```text
  running 2 tests
  test epub::xhtml::tests::test_non_body_nav_without_hidden_attr_and_role_doc_pagelist_skipped ... ok
  test epub::xhtml::tests::test_is_non_body_nav_exhaustive_matrix ... ok

  test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 497 filtered out; finished in 0.00s
  ```

---

## 3. EPUB 3.3 Corpus Delta: M0 (`HEAD` baseline) → M1 (`logs/corpus-report.json` / working-tree baseline)

- **Baseline source M0:** `git show HEAD:tests/fixtures/epub3_corpus_baseline.json` (`generated_at: 2026-12-22T22:23:45Z`)
- **Report/Baseline M1:** `logs/corpus-report.json` and `tests/fixtures/epub3_corpus_baseline.json` (`generated_at: 2026-12-22T22:43:14Z`)
- **Total cases:** `254` (all `254` cases exited with `exit_code == 0` in M1; `0` crashes, `0` panics)
- **M1 Report vs M1 Baseline parity:** `0` status/error diffs, `0` warning-code diffs
- **M1 Report vs `docs/corpus-scorecard.md` parity:** `28/28` checks passed (total, timestamp, manifest SHA-256, binary version, all statuses, all 14 categories, all 3 tiers, both corpora)

### 3.1 Overall Status Summary (M0 → M1)

| Status | M0 Count | M1 Count | Delta | M1 Share |
| :--- | ---: | ---: | ---: | ---: |
| `PASS` | 241 | 132 | `-109` | 52.0% |
| `PASS_WITH_WARNINGS` | 4 | 21 | `+17` | 8.3% |
| `EXPECTED_UNSUPPORTED` | 8 | 101 | `+93` | 39.8% |
| `FAIL` | 1 | 0 | `-1` | 0.0% |
| `PANIC` | 0 | 0 | `0` | 0.0% |
| **Total** | **254** | **254** | **`0`** | **100.0%** |

> **Context on `PASS` → `EXPECTED_UNSUPPORTED` / `PASS_WITH_WARNINGS`:** M1 emits structured feature-diagnostic warnings (`FXL_NOT_SUPPORTED`, `SCRIPTING_UNSUPPORTED`, `MEDIA_OVERLAY_UNSUPPORTED`, `FOREIGN_SPINE_SKIPPED`, `MULTI_RENDITION`, `REMOTE_RESOURCES_SKIPPED`) that previously were silent in M0, so cases containing unsupported EPUB 3 features are now surfaced accurately instead of silently reported as clean `PASS`.

### 3.2 Breakdown by Corpus (M0 → M1)

| Corpus | Total | M0 (`PASS` / `WARN` / `EXP_UNS` / `FAIL` / `PANIC`) | M1 (`PASS` / `WARN` / `EXP_UNS` / `FAIL` / `PANIC`) |
| :--- | ---: | :---: | :---: |
| `idpf-epub3-samples` | 45 | `43 / 0 / 2 / 0 / 0` | `26 / 7 / 12 / 0 / 0` |
| `w3c-epub-tests` | 209 | `198 / 4 / 6 / 1 / 0` | `106 / 14 / 89 / 0 / 0` |

### 3.3 Breakdown by Expected Tier (M0 → M1)

| Tier | Total | M0 (`PASS` / `WARN` / `EXP_UNS` / `FAIL` / `PANIC`) | M1 (`PASS` / `WARN` / `EXP_UNS` / `FAIL` / `PANIC`) |
| :--- | ---: | :---: | :---: |
| `tier_1` | 95 | `90 / 4 / 0 / 1 / 0` | `79 / 16 / 0 / 0 / 0` |
| `tier_2` | 30 | `30 / 0 / 0 / 0 / 0` | `25 / 5 / 0 / 0 / 0` |
| `tier_3` | 129 | `121 / 0 / 8 / 0 / 0` | `28 / 0 / 101 / 0 / 0` |

### 3.4 Status Transition Matrix (M0 → M1)

| Transition (`M0 -> M1`) | Case Count |
| :--- | ---: |
| `FAIL -> PASS_WITH_WARNINGS` | **1** (`w3c-epub-tests/pub-foreign_bad-fallback`) |
| `EXPECTED_UNSUPPORTED -> PASS` | **3** (`lay-pp-spine-overrides_image-spine-reflow`, `lay-roll-images-in-spine`, `lay-roll-images-mixed`) |
| `EXPECTED_UNSUPPORTED -> EXPECTED_UNSUPPORTED` | **5** (now zero UTF-8/XHTML parse warnings; clean `FXL_NOT_SUPPORTED` only) |
| `PASS -> PASS` | **129** |
| `PASS -> PASS_WITH_WARNINGS` | **16** |
| `PASS -> EXPECTED_UNSUPPORTED` | **96** |
| `PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS` | **4** |
| **Total** | **254** (116 changed status, 138 unchanged status) |

### 3.5 Notable Case Transitions (M0 → M1)

| Case ID | M0 Status & Warnings | M1 Status & Warnings | M1 `output_bytes` |
| :--- | :--- | :--- | ---: |
| `w3c-epub-tests/pub-foreign_bad-fallback` | `FAIL` (compression ratio `777.0:1` error) | `PASS_WITH_WARNINGS` (`FOREIGN_SPINE_SKIPPED`, corrupt cover `bar` warnings) | `4428` |
| `idpf-epub3-samples/haruko-jpeg` | `EXPECTED_UNSUPPORTED` (13× `NOT_VALID_UTF_8` + 12× `XHTML_PARSE_ERROR`) | `EXPECTED_UNSUPPORTED` (`FXL_NOT_SUPPORTED`) | `2319363` |
| `idpf-epub3-samples/page-blanche-bitmaps-in-spine` | `EXPECTED_UNSUPPORTED` (9× `NOT_VALID_UTF_8` + 2× `XHTML_PARSE_ERROR`) | `EXPECTED_UNSUPPORTED` (`FXL_NOT_SUPPORTED`) | `3265970` |
| `w3c-epub-tests/lay-pp-images-in-spine` | `EXPECTED_UNSUPPORTED` (9× `NOT_VALID_UTF_8` + 1× `XHTML_PARSE_ERROR`) | `EXPECTED_UNSUPPORTED` (`FXL_NOT_SUPPORTED`) | `28128109` |
| `w3c-epub-tests/lay-pp-images-mixed` | `EXPECTED_UNSUPPORTED` (2× `NOT_VALID_UTF_8` + 1× `XHTML_PARSE_ERROR`) | `EXPECTED_UNSUPPORTED` (`FXL_NOT_SUPPORTED`) | `27818046` |
| `w3c-epub-tests/lay-roll-images-in-spine` | `EXPECTED_UNSUPPORTED` (9× `NOT_VALID_UTF_8` + 1× `XHTML_PARSE_ERROR`) | `PASS` (no warnings) | `28128104` |
| `w3c-epub-tests/lay-roll-images-mixed` | `EXPECTED_UNSUPPORTED` (2× `NOT_VALID_UTF_8` + 1× `XHTML_PARSE_ERROR`) | `PASS` (no warnings) | `27818041` |
| `w3c-epub-tests/lay-pp-spine-overrides_image-spine-pp` | `EXPECTED_UNSUPPORTED` (1× `NOT_VALID_UTF_8` + 1× `XHTML_PARSE_ERROR`) | `EXPECTED_UNSUPPORTED` (`FXL_NOT_SUPPORTED`) | `55409` |
| `w3c-epub-tests/lay-pp-spine-overrides_image-spine-reflow` | `EXPECTED_UNSUPPORTED` (1× `NOT_VALID_UTF_8` + 1× `XHTML_PARSE_ERROR`) | `PASS` (no warnings) | `60109` |
| `idpf-epub3-samples/moby-dick-mo` | `PASS` (no warnings) | `EXPECTED_UNSUPPORTED` (`MEDIA_OVERLAY_UNSUPPORTED`) | `1732542` |
| `idpf-epub3-samples/WCAG` | `PASS` (no warnings) | `PASS_WITH_WARNINGS` (`MULTI_RENDITION`) | `4294292` |
| `w3c-epub-tests/ocf-package_multiple` | `PASS` (no warnings) | `PASS_WITH_WARNINGS` (`MULTI_RENDITION`) | `3541` |

### 3.6 `NOT_VALID_UTF_8` / `XHTML_PARSE_ERROR` Elimination

- **M0:** **8 cases** emitted `NOT_VALID_UTF_8` and/or `XHTML_PARSE_ERROR` warnings on bitmap-in-spine items (`haruko-jpeg`, `page-blanche-bitmaps-in-spine`, `lay-pp-images-in-spine`, `lay-pp-images-mixed`, `lay-pp-spine-overrides_image-spine-pp`, `lay-pp-spine-overrides_image-spine-reflow`, `lay-roll-images-in-spine`, `lay-roll-images-mixed`).
- **M1:** **0 cases** across all `254` corpus entries emit `NOT_VALID_UTF_8` or `XHTML_PARSE_ERROR`.

---

## 4. M1 Warning Breakdown (All 13 Distinct Warning Codes)

- **Cases with ≥ 1 warning:** `122` / `254`
- **Total raw warning occurrences (`sum(warning_count)`):** `184`
- **Unstructured `WARNING_*` prefixed codes:** `0` (all M0 `WARNING_COVER_*`, `WARNING_CHAPTER_*_NOT_VALID_UTF_8*`, and `WARNING_XHTML_PARSE_ERROR*` codes eliminated or normalized)

| Warning Code | Unique Cases | M0 → M1 Delta |
| :--- | ---: | ---: |
| `FXL_NOT_SUPPORTED` | 65 | `+65` |
| `SCRIPTING_UNSUPPORTED` | 27 | `+27` |
| `MEDIA_OVERLAY_UNSUPPORTED` | 25 | `+25` |
| `FOREIGN_SPINE_SKIPPED` | 14 | `+14` |
| `COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SU` | 3 | `+3` (normalized from `WARNING_COVER_...` M0=3) |
| `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DECODE_ERRO` | 3 | `+3` (normalized from `WARNING_COVER_...` M0=3) |
| `UNSUPPORTED_IMAGE_FORMAT` | 3 | `+3` |
| `MULTI_RENDITION` | 2 | `+2` |
| `REMOTE_RESOURCES_SKIPPED` | 2 | `+2` |
| `COVER_IMAGE_RESOURCE_BAR_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SUBST` | 1 | `+1` |
| `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_BAR_IMAGE_DECODE_ERROR_F` | 1 | `+1` |
| `COVER_IMAGE_RESOURCE_IMAGE_TIFF_HAS_CORRUPT_OR_UNRECOGNIZED_BYTE` | 1 | `+1` (normalized from `WARNING_COVER_...` M0=1) |
| `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMAGE_TIFF_IMAGE_DECODE_` | 1 | `+1` (normalized from `WARNING_COVER_...` M0=1) |

---

## 5. Guardrail & Regression Audit

| Guardrail Check | Evidence | Verdict |
| :--- | :--- | :---: |
| `Cargo.toml`, `Cargo.lock`, `wasm/` untouched | `git diff -- Cargo.toml Cargo.lock wasm/` produced 0 bytes; `git status --short -- Cargo.toml Cargo.lock wasm/ .github/workflows/epub3-corpus.yml` empty | **PASS** |
| Zero `unsafe` added in `git diff` | Scanned all added lines (`+`) across `git diff -- "*.rs"` for `\bunsafe\b`: `added_unsafe_count=0` | **PASS** |
| `is_non_body_nav` (`src/epub/xhtml/helpers.rs`, `0f5617c`) untouched & tests pass | Diff in `src/epub/xhtml/helpers.rs` only appends `detect_pagebreak_marker` after line 615 (body of `is_non_body_nav` completely unchanged; `src/epub/xhtml/parser.rs` call site untouched). Both `test_is_non_body_nav_exhaustive_matrix` and `test_non_body_nav_without_hidden_attr_and_role_doc_pagelist_skipped` passed (`2 passed; 0 failed`). | **PASS** |
| `target/release/kfx-conv --help` has no duplicate `[default: ...]` | Exited `0`. Shows `[default: true] [possible values: true, false]` and `[default: EBOK] [possible values: EBOK, PDOC]`, plus `--json`. Regex `(\[default: [^\]]+\])\s+\1` returned `[]`. | **PASS** |
| Scorecard / baseline / report match (`total=254`, `FAIL=0`, `PANIC=0`, bitmap-spine UTF-8/XHTML errors = `0`) | `28/28` scorecard parity checks passed; `0` report-vs-baseline diffs; `254/254` cases exit `0`; `FAIL=0`, `PANIC=0`, `NOT_VALID_UTF_8`/`XHTML_PARSE_ERROR` = `0`. | **PASS** |
| `.github/workflows/epub3-corpus.yml` valid YAML, SHA-pinned, zero `${{` in `run:` | `yaml.safe_load` succeeded; `5/5` `uses:` pinned to 40-char commit SHAs (`unpinned: []`); `0` `run:` blocks contain `${{`. | **PASS** |
| `git status --short` has zero `.epub`/`.kfx`/`.cache/`/`logs/` files | 29 modified tracked files; `forbidden_in_git_status: []`. | **PASS** |

---

## 6. Verbatim `target/release/kfx-conv --help` Output

```text
High-performance native EPUB to Amazon KFX converter

Usage: kfx-conv [OPTIONS] [INPUT]

Arguments:
  [INPUT]  Input EPUB or KFX file path

Options:
  -o, --output <OUTPUT>              Output destination path
  -i, --inspect                      Inspect / dump KFX container metadata and chunks
  -s, --sync                         Automatically synchronize converted book to connected Kindle device
  -w, --word-wise[=<WORD_WISE>]      Generate Word Wise sidecar (.kll) [default: true] [possible values: true, false]
      --word-wise-dict <PATH>        Explicit path to a Word Wise dictionary cache (.wwk1) or Kindle .klld database
      --import-klld <PATH>           Import lemma index metadata (no definitions) from a Kindle .klld file into the local WWK1 cache
  -c, --content-type <CONTENT_TYPE>  Kindle content definition environment type (EBOK for books/lockscreen, PDOC for personal documents) [default: EBOK] [possible values: EBOK, PDOC]
      --json                         Emit a single deterministic JSON result object to stdout on conversion
  -h, --help                         Print help
  -V, --version                      Print version
```

---

## 7. Verification Scope & Constraints

- Zero source, test, script, manifest, or workflow files were modified during QA.
- Only this report (`docs/qa/qa-m1-epub3-packaging-and-nav.md`) was created.
- No `git commit` or `git push` was performed.
- No hard sleeps were used.
