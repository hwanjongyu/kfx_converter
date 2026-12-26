# QA Verification Report — M4 Final Gate (EPUB 3 Standard Corpus Support)

- **Verdict:** **PASS**
- **Milestone:** `M4` — M3 Review Polish + `M1`–`M3` `proptest` Expansion + Final Baseline Scorecard & Spec Sign-Off
- **Repository:** `/home/drew/github/hwanjongyu/kfx_converter`
- **Base Commit (`HEAD`):** `fb3dab5` (`feat(epub,packager): implement M3 rich-content degradation and M2 review polish`)
- **Working Tree:** 8 modified files (`docs/corpus-scorecard.md`, `docs/spec-epub3-corpus-support.md`, `src/epub/tests.rs`, `src/epub/xhtml/parser.rs`, `src/epub/xhtml/tests.rs`, `tests/fixtures/epub3_corpus_baseline.json`, `tests/prop_css_and_xhtml.rs`, `tests/prop_packager_and_symbols.rs`; `631 insertions(+), 31 deletions(-)`)
- **QA Role:** Strictly read-only on source, tests, scripts, manifests, and workflows. Only this report was written.
- **Date (UTC):** `2026-12-26`

---

## 1. Verification Matrix Summary

| # | Command | Exit Code | Verdict | Notes / Output Summary |
| :--- | :--- | :---: | :---: | :--- |
| 1 | `cargo fmt -- --check` | `0` | **PASS** | No formatting diffs. |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | **PASS** | Finished in `1.47s`; zero warnings on workspace crates (only pre-existing future-incompat notice for `proc-macro-error2 v2.0.1`). |
| 3 | `cargo test --locked --all-features` | `0` | **PASS** | **723 passed, 0 failed, 0 ignored** across 14 test binaries + doc-tests (`14s` wall clock). `tests/prop_*.rs`: **64 passed in `1.33s`**. |
| 4 | `cargo test --locked --lib --no-default-features` | `0` | **PASS** | **513 passed, 0 failed, 0 ignored** (`finished in 11.08s`). |
| 5 | `cargo test --locked --no-default-features --features cli` | `0` | **PASS** | **663 passed, 0 failed, 0 ignored** across lib, `kfx-conv` bin, integration, prop, and doc-tests. |
| 6 | `cargo test --locked --no-default-features --features gui --bin kfx-studio` | `0` | **PASS** | **60 passed, 0 failed, 0 ignored** (`finished in 0.01s`). |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | `0` | **PASS** | Finished in `5.33s`; zero rustdoc warnings. |
| 8 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | `0` | **PASS** | Finished in `1.68s`; clean WASM check. |
| 9 | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | **PASS** | **Ran 53 tests in `5.230s` — `OK`**. Includes live Calibre integration and all `run_epub3_corpus.py` unit tests. |
| 10 | `python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json` | `0` | **PASS** | `[diff] regressions=0 improvements=0 new_cases=0`. |

---

## 2. Detailed Rust Test Breakdown

### 2.1 `cargo test --locked --all-features` (Exit `0`, Total: `723 passed`)

| Test Target | Passed | Failed | Ignored | Runtime |
| :--- | ---: | ---: | ---: | ---: |
| `src/lib.rs` (unit tests) | 513 | 0 | 0 | `11.14s` |
| `src/main.rs` (`kfx_conv`) | 6 | 0 | 0 | `0.00s` |
| `src/ui/main.rs` (`kfx_studio`) | 60 | 0 | 0 | `0.01s` |
| `tests/cli_tests.rs` | 25 | 0 | 0 | `0.08s` |
| `tests/container_boundary_tests.rs` | 21 | 0 | 0 | `0.00s` |
| `tests/pipeline_tests.rs` | 17 | 0 | 0 | `0.09s` |
| `tests/prop_container.rs` | 7 | 0 | 0 | `0.03s` |
| `tests/prop_css_and_xhtml.rs` | 11 | 0 | 0 | `0.23s` |
| `tests/prop_ion.rs` | 16 | 0 | 0 | `0.09s` |
| `tests/prop_packager_and_symbols.rs` | 8 | 0 | 0 | `0.53s` |
| `tests/prop_sync_sanitize.rs` | 9 | 0 | 0 | `0.08s` |
| `tests/prop_word_wise.rs` | 13 | 0 | 0 | `0.37s` |
| `tests/sync_sanitize_tests.rs` | 13 | 0 | 0 | `0.04s` |
| `tests/word_wise_quality_tests.rs` | 4 | 0 | 0 | `0.00s` |
| Doc-tests (`kfx_converter`) | 0 | 0 | 0 | `0.00s` |
| **Total** | **723** | **0** | **0** | **`14s` wall clock** |

### 2.2 `tests/prop_*.rs` Runtime Roll-Up (`--all-features`)

| Property Test Binary | Passed | Failed | Runtime |
| :--- | ---: | ---: | ---: |
| `tests/prop_container.rs` | 7 | 0 | `0.03s` |
| `tests/prop_css_and_xhtml.rs` | 11 | 0 | `0.23s` |
| `tests/prop_ion.rs` | 16 | 0 | `0.09s` |
| `tests/prop_packager_and_symbols.rs` | 8 | 0 | `0.53s` |
| `tests/prop_sync_sanitize.rs` | 9 | 0 | `0.08s` |
| `tests/prop_word_wise.rs` | 13 | 0 | `0.37s` |
| **Total (`tests/prop_*.rs`)** | **64** | **0** | **`1.33s`** |

### 2.3 M4-Added Tests Verified Passing

- `epub::tests::prop_m4_cyclic_manifest_fallback_terminates`
- `epub::xhtml::tests::test_m4_nested_vector_svg_inside_raster_svg_still_warns`
- `epub::xhtml::tests::test_m4_table_cell_svg_raster_image_marks_frame_without_false_warning`
- `prop_m4_css_id_and_combinators_no_cache_collision` (`tests/prop_css_and_xhtml.rs`)
- `prop_m4_svg_math_media_zero_text_leak` (`tests/prop_css_and_xhtml.rs`)
- `prop_m4_pre_and_html5_blocks_never_merge_or_panic` (`tests/prop_css_and_xhtml.rs`)
- `prop_m4_epub_switch_skips_case_preserves_default` (`tests/prop_css_and_xhtml.rs`)
- `prop_m4_i18n_landmarks_and_m2_styles_pass_preflight` (`tests/prop_packager_and_symbols.rs`)

### 2.4 Feature-Gated Matrix Summary

- **`--lib --no-default-features`:** `513 passed; 0 failed; 0 ignored` (`11.08s`) — exit `0`.
- **`--no-default-features --features cli`:** `663 passed; 0 failed; 0 ignored` (`lib`: 513 in `11.36s`, `kfx_conv`: 6, `cli_tests`: 25, `container_boundary_tests`: 21, `pipeline_tests`: 17, `prop_container`: 7, `prop_css_and_xhtml`: 11, `prop_ion`: 16, `prop_packager_and_symbols`: 8, `prop_sync_sanitize`: 9, `prop_word_wise`: 13, `sync_sanitize_tests`: 13, `word_wise_quality_tests`: 4, doc-tests: 0) — exit `0`.
- **`--no-default-features --features gui --bin kfx-studio`:** `60 passed; 0 failed; 0 ignored` (`0.01s`) — exit `0`.

---

## 3. Python Suite & EPUB 3 Corpus Scorecard Cross-Check

### 3.1 Python Unittest Suite
- Command: `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v`
- Result: `Ran 53 tests in 5.230s` — `OK` (exit `0`).
- Covers `test_build_wasm_demo.py`, `test_calibre_plugin.py` (including `test_live_calibre_ebook_convert_e2e`), `test_package_manifests.py`, and `test_run_epub3_corpus.py`.

### 3.2 Corpus Diff & Scorecard Integrity
- Command: `python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json`
- Output: `[diff] regressions=0 improvements=0 new_cases=0` (exit `0`).
- Cross-check of `logs/corpus-report.json`, `tests/fixtures/epub3_corpus_baseline.json`, and `docs/corpus-scorecard.md`:
  - `manifest_sha256`: `b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645` (matches `sha256sum tests/fixtures/epub3_corpus_manifest.json` exactly).
  - `generated_at`: `2026-12-26T15:58:34Z`
  - Total test cases: **254** (`w3c-epub-tests`: `209`, `idpf-epub3-samples`: `45`)
  - Status breakdown (report == baseline == scorecard):
    - `PASS`: **102** (`40.2%`)
    - `PASS_WITH_WARNINGS`: **40** (`15.7%`)
    - `EXPECTED_UNSUPPORTED`: **112** (`44.1%`)
    - `FAIL`: **0** (`0.0%`)
    - `PANIC`: **0** (`0.0%`)

---

## 4. Guardrail Audit

| Guardrail | Check Command / Source | Result |
| :--- | :--- | :---: |
| `Cargo.toml`, `Cargo.lock`, `wasm/` untouched | `git diff -- Cargo.toml Cargo.lock wasm/` → empty output, exit `0` | **PASS** |
| `is_non_body_nav` untouched vs `0f5617c` (`src/epub/xhtml/helpers.rs:554`) | `git show 0f5617c:src/epub/xhtml/helpers.rs \| sed -n '545,615p'` compared against `sed -n '550,620p' src/epub/xhtml/helpers.rs` — byte-for-byte identical; `git diff 0f5617c -- src/epub/xhtml/helpers.rs` shows only M2/M3 additions (`is_anchor_target_tag` + `detect_pagebreak_marker`, `is_unsupported_media_tag`, `is_silent_ignore_tag`, `is_epub_*_tag`, `extract_math_alttext`). | **PASS** |
| Zero `unsafe` in `git diff -- "*.rs"` | `git diff -- "*.rs" \| grep -n "unsafe"` → `NONE` | **PASS** |
| Zero hard `sleep` in `git diff` | `git diff \| grep -iE 'sleep\|thread::sleep'` → `NONE` | **PASS** |
| Zero `.epub`/`.kfx`/`.cache/`/`logs/` in `git status --short` | `git status --short \| grep -E '\.(epub\|kfx)$\|\.cache/\|logs/'` → `NONE` | **PASS** |
| `docs/spec-epub3-corpus-support.md` status & Kindle checklist | Line 3: `> **Status:** Complete (M0–M4 Verified)`; Section 7 (`lines 273-281`): `## 7. Kindle Device Smoke Verification Checklist` present with 5 real-world sample checks. | **PASS** |
| `standard-ebooks` honest manifest entry | `tests/fixtures/epub3_corpus_manifest.json` (`lines 36-85`): `opt_in: true`, 5 curated items, **all 5** have `"sha256": null` (documented honest probe: `standardebooks.org` returned HTTP 200 `application/xhtml+xml` instead of an `.epub` ZIP binary). | **PASS** |
| M4 parser polish review (`src/epub/xhtml/parser.rs`) | Replaced single `svg_had_raster_image: bool` with per-frame `svg_had_raster_stack: Vec<bool>` synced to `svg_stack`, marks frame when `handle_void_img` sees a non-empty `src`/`xlink:href`/`href` inside a table cell within `<svg>`, and checks remaining frames on EOF flush. Clean, zero `unsafe`, bounded by `BoundedTagStack`. | **PASS** |

---

## 5. Non-Blocking Observations

1. **Upstream Cargo future-incompat notice:** `proc-macro-error2 v2.0.1` emits Cargo's standard future-incompat warning during `clippy`, `doc`, and `test`. Not introduced by M4 (`Cargo.toml`/`Cargo.lock` untouched).
2. **Physical Kindle device verification:** All 5 checkboxes in Section 7 of `docs/spec-epub3-corpus-support.md` remain intentionally unchecked until manual hardware testing (`libYJSDK`) is executed prior to promoting any future Tier 2 native encoder from opt-in to default-on.
3. **Standard Ebooks automated fetch:** Remains opt-in (`opt_in: true`, `sha256: null`) per the honest HTTP probe documented in `docs/spec-epub3-corpus-support.md` line 281.

---

## 6. Final Verdict

**PASS** — All 10 verification matrix commands exited `0`, all 723 Rust tests (`--all-features`, including 64 `tests/prop_*.rs` tests in `1.33s`), all feature-gated matrix targets (`--no-default-features`, `--features cli`, `--features gui`), WASM check, rustdoc, clippy, fmt, 53 Python unit/E2E tests, and the 254-case EPUB 3.3 corpus baseline diff (`regressions=0`, `FAIL=0`, `PANIC=0`) succeeded. Every repository guardrail passed without exception.
