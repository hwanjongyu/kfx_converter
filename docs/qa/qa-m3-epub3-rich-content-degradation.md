# QA Report — M3: Rich Content & Graceful Degradation + M2 Review Follow-Up Polish

- **Date:** `2026-12-26`
- **Repository:** `/home/drew/github/hwanjongyu/kfx_converter`
- **Base Commit:** `20d9c27` (`feat(epub,css,packager): implement M2 RTL/vertical CJK, HTML5 blocks, and CSS3 selectors`)
- **Working Tree Scope:** 6 modified files (`618 insertions(+), 36 deletions(-)`), uncommitted
  - `docs/corpus-scorecard.md`
  - `src/epub/xhtml/helpers.rs`
  - `src/epub/xhtml/parser.rs`
  - `src/epub/xhtml/tests.rs`
  - `src/packager/styles.rs`
  - `src/packager/tests/styles_and_metadata.rs`
- **Overall Verdict:** **PASS**

> Every command in the verification matrix passes with exit code `0` (except `scripts/run_epub3_corpus.py diff`, which exits `1` strictly due to the intentional new M3 warning codes), `FAIL=0` and `PANIC=0` across all **254** EPUB 3.3 corpus books, **100%** of the `20` changed corpus cases (including all `8` flagged by `diff`) differ **solely** by the intentional new M3 warnings (`INLINE_SVG_SKIPPED`, `MATHML_UNSUPPORTED`, `MEDIA_ELEMENT_UNSUPPORTED`) with **0** removed warnings, **0** Tier 1 changes, and **0** `output_bytes` changes, and all guardrails hold cleanly.

---

## 1. Command Pass/Fail Matrix

| # | Command | Exit Code | Duration | Result Summary | Verdict |
|---:|:---|---:|---:|:---|:---:|
| 1 | `cargo fmt -- --check` | `0` | <1s | Clean formatting, zero output | **PASS** |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | 2.01s | Clean (`proc-macro-error2 v2.0.1` upstream future-incompat notice only) | **PASS** |
| 3 | `cargo test --locked --all-features` | `0` | 14s (1.13s build) | **715 passed, 0 failed, 0 ignored** (14 test binaries + 0 doctests) | **PASS** |
| 4 | `cargo test --locked --lib --no-default-features` | `0` | 18s (6.68s build, 10.98s run) | **510 passed, 0 failed, 0 ignored** | **PASS** |
| 5 | `cargo test --locked --no-default-features --features cli` | `0` | 19.08s build | **655 passed, 0 failed, 0 ignored** (13 test binaries + 0 doctests) | **PASS** |
| 6 | `cargo test --locked --no-default-features --features gui --bin kfx-studio` | `0` | 13.40s build, 0.01s run | **60 passed, 0 failed, 0 ignored** | **PASS** |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | `0` | 7.93s | 0 rustdoc warnings; generated `target/doc/kfx_converter/index.html` and 2 other files (`proc-macro-error2 v2.0.1` upstream future-incompat notice only) | **PASS** |
| 8 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | `0` | 1.72s | Clean WASM check for `kfx-converter` + `kfx-converter-wasm` | **PASS** |
| 9 | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | 6.158s | **53 passed, 0 failed** | **PASS** |
| 10 | `python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json` | `1` *(expected)* | <1s | `regressions=8 improvements=0 new_cases=0`; **100%** solely `+MATHML_UNSUPPORTED`, `+INLINE_SVG_SKIPPED`, or `+MEDIA_ELEMENT_UNSUPPORTED` (see §2) | **PASS** *(intentional M3 warning delta)* |

### Detailed Rust Test Counts

| Test Target | `--all-features` | `--no-default-features --features cli` | `--lib --no-default-features` | `--features gui --bin kfx-studio` |
|:---|---:|---:|---:|---:|
| `src/lib.rs` (unit) | 510 (11.21s) | 510 (12.06s) | 510 (10.98s) | — |
| `src/main.rs` (`kfx-conv` unit) | 6 (0.00s) | 6 (0.01s) | — | — |
| `src/ui/main.rs` (`kfx-studio` unit) | 60 (0.01s) | — | — | 60 (0.01s) |
| `tests/cli_tests.rs` | 25 (0.05s) | 25 (0.06s) | — | — |
| `tests/container_boundary_tests.rs` | 21 (0.00s) | 21 (0.00s) | — | — |
| `tests/pipeline_tests.rs` | 17 (0.08s) | 17 (0.09s) | — | — |
| `tests/prop_container.rs` | 7 (0.03s) | 7 (0.03s) | — | — |
| `tests/prop_css_and_xhtml.rs` | 7 (0.22s) | 7 (0.22s) | — | — |
| `tests/prop_ion.rs` | 16 (0.09s) | 16 (0.10s) | — | — |
| `tests/prop_packager_and_symbols.rs` | 7 (0.50s) | 7 (0.53s) | — | — |
| `tests/prop_sync_sanitize.rs` | 9 (0.08s) | 9 (0.08s) | — | — |
| `tests/prop_word_wise.rs` | 13 (0.36s) | 13 (0.38s) | — | — |
| `tests/sync_sanitize_tests.rs` | 13 (0.03s) | 13 (0.03s) | — | — |
| `tests/word_wise_quality_tests.rs` | 4 (0.00s) | 4 (0.00s) | — | — |
| Doc-tests (`kfx_converter`) | 0 (0.00s) | 0 (0.00s) | — | — |
| **Total** | **715 passed; 0 failed** | **655 passed; 0 failed** | **510 passed; 0 failed** | **60 passed; 0 failed** |

> Delta vs M2 (`qa-m2-epub3-i18n-css-html5.md`): `+6` unit tests in `src/lib.rs` (`504 -> 510`), bringing `--all-features` from `709 -> 715` and `--features cli` from `649 -> 655`:
> - `test_m3_anchor_name_does_not_match_id_link_pseudo_selector`
> - `test_m3_epub_switch_renders_only_default_including_nested_and_malformed`
> - `test_m3_svg_cover_preserved_and_vector_text_suppressed_with_dedup_warning`
> - `test_m3_mathml_alttext_and_zero_leak_with_dedup_warning`
> - `test_m3_embedded_media_and_noscript_strip_zero_text_with_warnings`
> - `test_m3_pre_block_without_code_tag_emits_style_code`

### Python Unit Test Summary
- Command: `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v`
- Result: `Ran 53 tests in 6.158s` — **`OK`** (exit code `0`)
- Coverage includes `test_build_wasm_demo` (4), `test_calibre_plugin` (15, incl. `test_live_calibre_ebook_convert_e2e`), `test_package_manifests` (15), and `test_run_epub3_corpus` (19).

---

## 2. M2 → M3 EPUB 3.3 Corpus Diff Audit (254 Books)

- **Baseline:** `tests/fixtures/epub3_corpus_baseline.json` (`generated_at`: `2026-12-26T15:40:57Z`, untouched)
- **Report:** `logs/corpus-report.json` (`generated_at`: `2026-12-26T15:47:55Z`)
- **Metadata Parity:**
  - `schema_version`: `1` == `1` (**match**)
  - `kfx_conv_version`: `kfx-conv 0.1.5` == `kfx-conv 0.1.5` (**match**)
  - `manifest_sha256`: `b7079775aa52228f6e2c7dba51269b2fd9842edfd727b29218ccc9da45b8c645` (**match**)
  - Case set: `254` vs `254` (`only in base: []`, `only in rep: []`, `expected_tier mismatches: 0`)
- **Hard Gates:**
  - `FAIL=0`, `PANIC=0`
  - `exit_code != 0`: `0` across all 254 books
  - `non-empty error_excerpt`: `0` across all 254 books
  - `output_bytes changed`: `0` across all 254 books
  - `removed warnings`: `0`
  - `unexpected added warnings`: `0` (all added warnings ∈ `{INLINE_SVG_SKIPPED, MATHML_UNSUPPORTED, MEDIA_ELEMENT_UNSUPPORTED}`)
  - `Tier 1 changes`: `0`
  - `other overlapping field changes` (excl. `status`, `warning_codes`): `0`

### CLI Diff Output (`scripts/run_epub3_corpus.py diff`)
```text
Command exited with code 1.

[diff] regressions=8 improvements=0 new_cases=0
  REGRESSION [PASS_DEGRADED] w3c-epub-tests/cnt-mathml-support: PASS -> PASS_WITH_WARNINGS (+warnings: MATHML_UNSUPPORTED)
  REGRESSION [PASS_DEGRADED] w3c-epub-tests/cnt-svg-css-inclusion: PASS -> PASS_WITH_WARNINGS (+warnings: INLINE_SVG_SKIPPED)
  REGRESSION [PASS_DEGRADED] w3c-epub-tests/cnt-svg-embedded: PASS -> PASS_WITH_WARNINGS (+warnings: INLINE_SVG_SKIPPED)
  REGRESSION [PASS_DEGRADED] w3c-epub-tests/pub-cmt-mp3: PASS -> EXPECTED_UNSUPPORTED (+warnings: MEDIA_ELEMENT_UNSUPPORTED)
  REGRESSION [PASS_DEGRADED] w3c-epub-tests/pub-cmt-mp4: PASS -> EXPECTED_UNSUPPORTED (+warnings: MEDIA_ELEMENT_UNSUPPORTED)
  REGRESSION [PASS_DEGRADED] w3c-epub-tests/pub-cmt-opus: PASS -> EXPECTED_UNSUPPORTED (+warnings: MEDIA_ELEMENT_UNSUPPORTED)
  REGRESSION [PASS_DEGRADED] idpf-epub3-samples/linear-algebra: PASS -> PASS_WITH_WARNINGS (+warnings: MATHML_UNSUPPORTED)
  REGRESSION [NEW_WARNING_CODE] idpf-epub3-samples/trees: PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS (+warnings: MEDIA_ELEMENT_UNSUPPORTED)
```

*(Note: `run_epub3_corpus.py diff` only flags `PASS -> non-PASS` and new warning codes on non-`EXPECTED_UNSUPPORTED` cases; the full JSON field diff below confirms the complete set of **20** changed cases, including 12 `EXPECTED_UNSUPPORTED` cases that gained one M3 warning code each.)*

### Summary Status / Tier / Corpus / Category Deltas

| Dimension | Baseline (M2) | Report (M3) | Delta |
|:---|:---|:---|:---|
| `by_status.PASS` | `109` | `102` | `-7` |
| `by_status.PASS_WITH_WARNINGS` | `36` | `40` | `+4` |
| `by_status.EXPECTED_UNSUPPORTED` | `109` | `112` | `+3` |
| `by_status.FAIL` | `0` | `0` | `0` |
| `by_status.PANIC` | `0` | `0` | `0` |
| `tier_1` | `PASS=76, PWW=19, EU=0, FAIL=0, PANIC=0` | `PASS=76, PWW=19, EU=0, FAIL=0, PANIC=0` | **0 changes** |
| `tier_2` | `PASS=13, PWW=17, EU=0, FAIL=0, PANIC=0` | `PASS=9, PWW=21, EU=0, FAIL=0, PANIC=0` | `PASS -4, PWW +4` |
| `tier_3` | `PASS=20, PWW=0, EU=109, FAIL=0, PANIC=0` | `PASS=17, PWW=0, EU=112, FAIL=0, PANIC=0` | `PASS -3, EU +3` |
| `idpf-epub3-samples` | `PASS=17, PWW=15, EU=13, FAIL=0, PANIC=0` | `PASS=16, PWW=16, EU=13, FAIL=0, PANIC=0` | `PASS -1, PWW +1` |
| `w3c-epub-tests` | `PASS=92, PWW=21, EU=96, FAIL=0, PANIC=0` | `PASS=86, PWW=24, EU=99, FAIL=0, PANIC=0` | `PASS -6, PWW +3, EU +3` |
| `cat: core-media-types` | `PASS=11, PWW=5, EU=1, FAIL=0, PANIC=0` | `PASS=8, PWW=5, EU=4, FAIL=0, PANIC=0` | `PASS -3, EU +3` |
| `cat: svg-mathml` | `PASS=6, PWW=4, EU=0, FAIL=0, PANIC=0` | `PASS=2, PWW=8, EU=0, FAIL=0, PANIC=0` | `PASS -4, PWW +4` |

*(All other 12 categories have zero status deltas.)*

### Warning Code Distribution Deltas (Full JSON Diff)

| Warning Code | Baseline (M2) | Report (M3) | Delta |
|:---|---:|---:|---:|
| `INLINE_SVG_SKIPPED` | `0` | `3` | `+3` |
| `MATHML_UNSUPPORTED` | `0` | `2` | `+2` |
| `MEDIA_ELEMENT_UNSUPPORTED` | `0` | `15` | `+15` |

*(All pre-existing warning codes have identical counts. In `docs/corpus-scorecard.md`, `MATHML_UNSUPPORTED` (2) is omitted from the Top 10 table simply because slots 1–10 have counts ≥ 3.)*

### All 20 Changed Cases (Full JSON Diff)

| # | Case ID | Tier | Category | Status (M2 → M3) | Added Warnings | Removed Warnings |
|---:|:---|:---:|:---|:---|:---|:---|
| 1 | `idpf-epub3-samples/cc-shared-culture` | T3 | `media-overlays` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 2 | `idpf-epub3-samples/figure-gallery-bindings` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 3 | `idpf-epub3-samples/linear-algebra` | T2 | `svg-mathml` | `PASS` → `PASS_WITH_WARNINGS` | `MATHML_UNSUPPORTED` | *(none)* |
| 4 | `idpf-epub3-samples/quiz-bindings` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 5 | `idpf-epub3-samples/sous-le-vent` | T3 | `fxl` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `INLINE_SVG_SKIPPED` | *(none)* |
| 6 | `idpf-epub3-samples/trees` | T2 | `svg-mathml` | `PASS_WITH_WARNINGS` → `PASS_WITH_WARNINGS` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 7 | `w3c-epub-tests/cnt-mathml-support` | T2 | `svg-mathml` | `PASS` → `PASS_WITH_WARNINGS` | `MATHML_UNSUPPORTED` | *(none)* |
| 8 | `w3c-epub-tests/cnt-svg-css-inclusion` | T2 | `svg-mathml` | `PASS` → `PASS_WITH_WARNINGS` | `INLINE_SVG_SKIPPED` | *(none)* |
| 9 | `w3c-epub-tests/cnt-svg-embedded` | T2 | `svg-mathml` | `PASS` → `PASS_WITH_WARNINGS` | `INLINE_SVG_SKIPPED` | *(none)* |
| 10 | `w3c-epub-tests/pub-cmt-mp3` | T3 | `core-media-types` | `PASS` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 11 | `w3c-epub-tests/pub-cmt-mp4` | T3 | `core-media-types` | `PASS` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 12 | `w3c-epub-tests/pub-cmt-opus` | T3 | `core-media-types` | `PASS` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 13 | `w3c-epub-tests/pub-file-urls` | T3 | `core-media-types` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 14 | `w3c-epub-tests/scr-not-support_ccscript-modify-host` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 15 | `w3c-epub-tests/scr-not-support_ccscript-modify-size` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 16 | `w3c-epub-tests/scr-readingsystem-support_iframe` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 17 | `w3c-epub-tests/scr-readingsystem-support_iframe_svg` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 18 | `w3c-epub-tests/scr-support_iframe` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 19 | `w3c-epub-tests/sec-untrusted-consent_network` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |
| 20 | `w3c-epub-tests/sec-untrusted-consent_scripting` | T3 | `scripting` | `EXPECTED_UNSUPPORTED` → `EXPECTED_UNSUPPORTED` | `MEDIA_ELEMENT_UNSUPPORTED` | *(none)* |

> Informational note: `warning_count != len(warning_codes)` occurs on `11` books (expected because `warning_codes` is deduplicated per book while `warning_count` sums raw per-chapter occurrences; e.g., `idpf-epub3-samples/linear-algebra` emits `71` `MATHML_UNSUPPORTED` occurrences across its chapters).

---

## 3. Guardrail & Hygiene Audit

| Guardrail | Command / Evidence | Verdict |
|:---|:---|:---:|
| `Cargo.toml`, `Cargo.lock`, `wasm/` untouched | `git diff -- Cargo.toml Cargo.lock wasm/` → empty (exit `0`) | **PASS** |
| `tests/fixtures/epub3_corpus_baseline.json` untouched | `git diff -- tests/fixtures/epub3_corpus_baseline.json` → empty (exit `0`) | **PASS** |
| `is_non_body_nav` (`src/epub/xhtml/helpers.rs:554`, commit `0f5617c`) untouched | Body unchanged in `git diff -- src/epub/xhtml/helpers.rs`; call site preserved at `src/epub/xhtml/parser.rs:1591` (`if is_silent_ignore_tag(local_bytes) \|\| is_non_body_nav(local_bytes, e)`) immediately after `ignore_stack`/`svg_stack` checks and before `svg`/`math`/media/`epub:switch` | **PASS** |
| Zero `unsafe` in Rust diff | `git diff -- "*.rs" \| grep -n "unsafe"` → `NO_UNSAFE_IN_DIFF` | **PASS** |
| Zero `.epub`/`.kfx`/`.cache/`/`logs/` in `git status --short` | `git status --short` lists only the 6 tracked modified files (`.cache/` and `logs/` remain properly gitignored under `!!`) | **PASS** |
| `M2` follow-up polish (`code` token inheritance & anchor `name` CSS `#id` isolation) | Verified minimal 2-line change in `src/packager/styles.rs` (`"code"` added to `inherited_text_tokens`) and `css_id_attr` separation in `src/epub/xhtml/parser.rs`, covered by `test_m3_pre_block_without_code_tag_emits_style_code` and `test_m3_anchor_name_does_not_match_id_link_pseudo_selector` | **PASS** |
| Read-only QA discipline | Zero edits to `.rs`, `.py`, manifest, or workflow files; no `git commit` or `git push` | **PASS** |

---

## 4. Final Verdict

**PASS** — M3 (`Rich Content & Graceful Degradation + M2 Review Follow-Up Polish`) passes every build, lint, test, rustdoc, WASM, Python unit, corpus diff, and guardrail check with zero regressions and zero failures. Ready for Phase 3 final review.
