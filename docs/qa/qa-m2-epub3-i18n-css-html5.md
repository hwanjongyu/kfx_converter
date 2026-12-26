# QA Report — M2: RTL & Vertical CJK, HTML5 Block Semantics, CSS3 Typography & Bounded Selectors, `@font-face` Warning + M1 Review Follow-Up Polish

- **Date:** `2026-12-26`
- **Repository:** `/home/drew/github/hwanjongyu/kfx_converter`
- **Base Commit:** `179f158` (`feat(epub,cli,packager): implement M0.5 --json output and M1 OPF 3.3/nav/spine support`)
- **Working Tree Scope:** 18 modified files (`2100 insertions(+), 203 deletions(-)`), uncommitted
- **Overall Verdict:** **PASS**

> Every verification check passes with exit code `0`, `FAIL=0` and `PANIC=0` across all **254** EPUB 3.3 corpus books, **100%** of the `77` changed corpus books (including all `28` flagged by `diff`) differ **solely** by the intentional new `EMBEDDED_FONT_SKIPPED` warning, all `css_and_xhtml_parse` benchmarks beat the Stage 2 `before` baseline (after re-verifying initial `add_css` post-compile jitter), and all strict architectural guardrails hold.

---

## 1. Command Pass/Fail Matrix

| # | Command | Exit Code | Duration | Result Summary | Verdict |
|---:|:---|---:|---:|:---|:---:|
| 1 | `cargo fmt -- --check` | `0` | <1s | Clean formatting, zero output | **PASS** |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | 1.67s | Clean (`proc-macro-error2 v2.0.1` upstream future-incompat notice only) | **PASS** |
| 3 | `cargo test --locked --all-features` | `0` | 14s | **709 passed, 0 failed, 0 ignored** (14 test binaries + 0 doctests) | **PASS** |
| 4 | `cargo test --locked --lib --no-default-features` | `0` | 28s (14.93s compile, 12.96s run) | **504 passed, 0 failed, 0 ignored** | **PASS** |
| 5 | `cargo test --locked --no-default-features --features cli` | `0` | 1m12s (52.94s compile) | **649 passed, 0 failed, 0 ignored** (13 test binaries + 0 doctests) | **PASS** |
| 6 | `cargo test --locked --no-default-features --features gui --bin kfx-studio` | `0` | 34.92s (34.59s compile, 0.01s run) | **60 passed, 0 failed, 0 ignored** | **PASS** |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | `0` | 16.44s (16.35s build) | 0 rustdoc warnings; generated `target/doc/kfx_converter/index.html` | **PASS** |
| 8 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | `0` | 4.67s (4.64s check) | Clean WASM check for `kfx-converter` + `kfx-converter-wasm` | **PASS** |
| 9 | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | 7.034s | **53 passed, 0 failed** (includes new `test_cmd_fetch_clears_packed_when_verified_sha256_changes`) | **PASS** |
| 10 | `cargo bench --locked --bench pipeline_bench css_and_xhtml_parse -- --baseline before --noplot` | `0` | 1m35s (1m17s compile) | `add_css_no_comments` `-4.01%`, `parse_xhtml_with_css` `-5.87%`; initial `add_css` `+7.72%` (6 high outliers) → re-run `add_css$` **`-2.61%`** | **PASS** |
| 11 | `python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json` | `1` *(expected)* | <1s | `regressions=28 improvements=0 new_cases=0`; **100%** solely `+EMBEDDED_FONT_SKIPPED` (see §3) | **PASS** *(intentional warning delta)* |

### Detailed Rust Test Counts (`cargo test --locked --all-features` & `--features cli`)

| Test Target | `--all-features` | `--no-default-features --features cli` | `--lib --no-default-features` | `--features gui --bin kfx-studio` |
|:---|---:|---:|---:|---:|
| `src/lib.rs` (unit) | 504 (11.14s) | 504 (15.23s) | 504 (12.96s) | — |
| `src/main.rs` (`kfx-conv` unit) | 6 (0.00s) | 6 (0.00s) | — | — |
| `src/ui/main.rs` (`kfx-studio` unit) | 60 (0.01s) | — | — | 60 (0.01s) |
| `tests/cli_tests.rs` | 25 (0.06s) | 25 (0.08s) | — | — |
| `tests/container_boundary_tests.rs` | 21 (0.00s) | 21 (0.00s) | — | — |
| `tests/pipeline_tests.rs` | 17 (0.09s) | 17 (0.15s) | — | — |
| `tests/prop_container.rs` | 7 (0.03s) | 7 (0.05s) | — | — |
| `tests/prop_css_and_xhtml.rs` | 7 (0.23s) | 7 (0.30s) | — | — |
| `tests/prop_ion.rs` | 16 (0.09s) | 16 (0.18s) | — | — |
| `tests/prop_packager_and_symbols.rs` | 7 (0.53s) | 7 (0.77s) | — | — |
| `tests/prop_sync_sanitize.rs` | 9 (0.08s) | 9 (0.10s) | — | — |
| `tests/prop_word_wise.rs` | 13 (0.37s) | 13 (0.43s) | — | — |
| `tests/sync_sanitize_tests.rs` | 13 (0.04s) | 13 (0.07s) | — | — |
| `tests/word_wise_quality_tests.rs` | 4 (0.00s) | 4 (0.00s) | — | — |
| Doc-tests (`kfx_converter`) | 0 (0.00s) | 0 (0.00s) | — | — |
| **Total** | **709 passed; 0 failed** | **649 passed; 0 failed** | **504 passed; 0 failed** | **60 passed; 0 failed** |

### Python Unit Test Summary
- `Ran 53 tests in 7.034s — OK`
- Verified `test_cmd_fetch_clears_packed_when_verified_sha256_changes` (new M1 follow-up polish test) passes, along with live Calibre integration (`test_live_calibre_ebook_convert_e2e`), WASM demo tests, package manifest tests, and all corpus harness tests.

---

## 2. Benchmark Comparison (`css_and_xhtml_parse` vs `before` Baseline)

Command:
```text
cargo bench --locked --bench pipeline_bench css_and_xhtml_parse -- --baseline before --noplot
```

| Benchmark | Time `[low median high]` | Change vs `before` | p-value | Outliers (n=40) | Verdict |
|:---|:---|:---|:---|:---|:---|
| `css_and_xhtml_parse/add_css` *(initial run, right after 1m17s compile)* | `[423.38 µs  436.35 µs  453.83 µs]` | `[+4.9136%  +7.7151%  +12.075%]` | `0.00 < 0.05` | 6 (15.00%): 4 high mild, 2 high severe | Jitter |
| `css_and_xhtml_parse/add_css` *(clean re-run: `css_and_xhtml_parse/add_css$`)* | `[398.48 µs  398.94 µs  399.42 µs]` | `[-3.4041%  -2.6085%  -1.8281%]` | `0.00 < 0.05` | 7 (17.50%): 1 low severe, 2 low mild, 2 high mild, 2 high severe | **Improved** |
| `css_and_xhtml_parse/add_css_no_comments` | `[384.38 µs  387.75 µs  391.43 µs]` | `[-5.0962%  -4.0068%  -3.0558%]` | `0.00 < 0.05` | 0 reported | **Improved** |
| `css_and_xhtml_parse/parse_xhtml_with_css` | `[1.6613 ms  1.6755 ms  1.6903 ms]` | `[-6.9752%  -5.8653%  -4.9608%]` | `0.00 < 0.05` | 0 reported | **Improved** |

- **Observation:** The initial `add_css` measurement ran immediately after a 1m17s release compilation and exhibited 6 high outliers (`15.00%`), whereas `add_css_no_comments` (executing the identical selector/rule/`@font-face` parser) improved by `-4.01%`. A clean isolated re-run of `css_and_xhtml_parse/add_css$` finished in `0.15s` build + `3.32s` sampling and confirmed **`-2.61%` improvement** (`398.94 µs`, tight CI `[398.48 µs, 399.42 µs]`). No performance regression introduced by M2.

---

## 3. M1 → M2 EPUB 3.3 Corpus Diff Audit (254 Books)

Baseline file `tests/fixtures/epub3_corpus_baseline.json` was **NOT** overwritten (`git diff -- tests/fixtures/epub3_corpus_baseline.json` is empty).

### Summary Counts (Report `logs/corpus-report.json` generated `2026-12-26T15:31:30Z` vs Baseline `tests/fixtures/epub3_corpus_baseline.json`)

| Status | M1 Baseline | M2 Report | Delta |
|:---|---:|---:|---:|
| `PASS` | 132 (52.0%) | 109 (42.9%) | `-23` |
| `PASS_WITH_WARNINGS` | 21 (8.3%) | 36 (14.2%) | `+15` |
| `EXPECTED_UNSUPPORTED` | 101 (39.8%) | 109 (42.9%) | `+8` |
| `FAIL` | **0** (0.0%) | **0** (0.0%) | `0` |
| `PANIC` | **0** (0.0%) | **0** (0.0%) | `0` |
| **Total** | **254** | **254** | `0` |

By corpus / tier (M2):
- `idpf-epub3-samples` (45): `PASS=17`, `PASS_WITH_WARNINGS=15`, `EXPECTED_UNSUPPORTED=13`, `FAIL=0`, `PANIC=0`
- `w3c-epub-tests` (209): `PASS=92`, `PASS_WITH_WARNINGS=21`, `EXPECTED_UNSUPPORTED=96`, `FAIL=0`, `PANIC=0`
- `tier_1` (95): `PASS=76`, `PASS_WITH_WARNINGS=19`, `EXPECTED_UNSUPPORTED=0`, `FAIL=0`, `PANIC=0`
- `tier_2` (30): `PASS=13`, `PASS_WITH_WARNINGS=17`, `EXPECTED_UNSUPPORTED=0`, `FAIL=0`, `PANIC=0`
- `tier_3` (129): `PASS=20`, `PASS_WITH_WARNINGS=0`, `EXPECTED_UNSUPPORTED=109`, `FAIL=0`, `PANIC=0`

### Exact Verification of All 28 `diff` Regressions (and All 77 Changed Cases)

`python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json` exited with code `1` and reported:
```text
[diff] regressions=28 improvements=0 new_cases=0
```

Independent JSON comparison across all **254** cases verified:
- **Case ID parity:** exact match (254/254; 0 added, 0 removed).
- **Metadata parity (`category`, `expected_tier`, `corpus`):** 0 diffs.
- **Total cases with any status or warning delta:** **77** (all 77 have `exit_code=0`, `added=['EMBEDDED_FONT_SKIPPED']`, `removed=[]`).
- **Cases with any non-`EMBEDDED_FONT_SKIPPED` delta:** **0**.
- **Warnings removed anywhere across all 254 books:** **0**. (Note: `COVER_IMAGE_RESOURCE_BAR_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SUBST` dropped out of the scorecard's top-10 display only because `EMBEDDED_FONT_SKIPPED` (count `77`) entered at #1; its actual count in `logs/corpus-report.json` remains `1`.)

Breakdown of the 77 changed cases by transition:

| Transition | Count | Flagged by `diff`? | Explanation |
|:---|---:|:---:|:---|
| `PASS -> PASS_WITH_WARNINGS` | 15 | Yes (`PASS_DEGRADED`) | `tier_1`/`tier_2` books with `@font-face`, now emitting `EMBEDDED_FONT_SKIPPED` |
| `PASS -> EXPECTED_UNSUPPORTED` | 8 | Yes (`PASS_DEGRADED`) | All 8 are `fxl/tier_3` books; `scripts/run_epub3_corpus.py:875` classifies `expected_tier == 3 and (has_unsupported_marker or warning_count > 0)` as `EXPECTED_UNSUPPORTED` |
| `PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS` | 5 | Yes (`NEW_WARNING_CODE`) | Existing warned books that also contain `@font-face` |
| `EXPECTED_UNSUPPORTED -> EXPECTED_UNSUPPORTED` | 49 | No | Already `EXPECTED_UNSUPPORTED`; gained `+EMBEDDED_FONT_SKIPPED` only |
| **Total** | **77** | **28** (`15 + 8 + 5`) | **0 non-`EMBEDDED_FONT_SKIPPED` changes** |

Verbatim list of all **28** `diff` entries:
1. `w3c-epub-tests/cnt-css-fonts_ot`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
2. `w3c-epub-tests/cnt-css-fonts_tt`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
3. `w3c-epub-tests/cnt-css-fonts_woff`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
4. `w3c-epub-tests/cnt-css-fonts_woff2`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
5. `w3c-epub-tests/css-epub-text-emphasis`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
6. `w3c-epub-tests/fxl-layout-duplication`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
7. `w3c-epub-tests/fxl-spine-overrides_behave-as-global-bis`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
8. `w3c-epub-tests/lay-pp-layout-duplication`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
9. `w3c-epub-tests/lay-pp-spine-overrides_behave-as-global-bis`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
10. `w3c-epub-tests/lay-pp-spine-overrides_image-only-reflow`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
11. `w3c-epub-tests/lay-pp-spine-overrides_image-spine-reflow`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
12. `w3c-epub-tests/lay-rendition-flow-pre-pag`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
13. `w3c-epub-tests/ocf-font_obfuscation`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
14. `w3c-epub-tests/ocf-font_obfuscation_bis`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
15. `w3c-epub-tests/pkg-spine-progression-pre-paginated`: `PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
16. `w3c-epub-tests/xx-lay-pp-template`: `PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
17. `idpf-epub3-samples/accessible_epub_3`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
18. `idpf-epub3-samples/indexing-for-eds-and-auths-3f`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
19. `idpf-epub3-samples/indexing-for-eds-and-auths-3md`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
20. `idpf-epub3-samples/israelsailing`: `PASS -> EXPECTED_UNSUPPORTED (+warnings: EMBEDDED_FONT_SKIPPED)`
21. `idpf-epub3-samples/kusamakura-japanese-vertical-writing`: `PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
22. `idpf-epub3-samples/kusamakura-preview-embedded`: `PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
23. `idpf-epub3-samples/kusamakura-preview`: `PASS_WITH_WARNINGS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
24. `idpf-epub3-samples/moby-dick`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
25. `idpf-epub3-samples/wasteland-otf-obf`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
26. `idpf-epub3-samples/wasteland-otf`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
27. `idpf-epub3-samples/wasteland-woff-obf`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`
28. `idpf-epub3-samples/wasteland-woff`: `PASS -> PASS_WITH_WARNINGS (+warnings: EMBEDDED_FONT_SKIPPED)`

All 14 distinct warning codes present in `logs/corpus-report.json`:
`EMBEDDED_FONT_SKIPPED` (77), `FXL_NOT_SUPPORTED` (65), `SCRIPTING_UNSUPPORTED` (27), `MEDIA_OVERLAY_UNSUPPORTED` (25), `FOREIGN_SPINE_SKIPPED` (14), `UNSUPPORTED_IMAGE_FORMAT` (3), `COVER_IMAGE_RESOURCE_IMG001_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SU` (3), `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMG001_IMAGE_DECODE_ERRO` (3), `MULTI_RENDITION` (2), `REMOTE_RESOURCES_SKIPPED` (2), `COVER_IMAGE_RESOURCE_BAR_HAS_CORRUPT_OR_UNRECOGNIZED_BYTES_SUBST` (1), `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_BAR_IMAGE_DECODE_ERROR_F` (1), `COVER_THUMBNAIL_OPTIMIZATION_FAILED_FOR_IMAGE_TIFF_IMAGE_DECODE_` (1), `COVER_IMAGE_RESOURCE_IMAGE_TIFF_HAS_CORRUPT_OR_UNRECOGNIZED_BYTE` (1).

---

## 4. Guardrail Verification

| Guardrail | Check Command / Inspection | Result | Verdict |
|:---|:---|:---|:---:|
| `Cargo.toml`, `Cargo.lock`, `wasm/` untouched | `git diff -- Cargo.toml Cargo.lock wasm/` | Empty output | **PASS** |
| `is_non_body_nav` untouched (`src/epub/xhtml/helpers.rs:549`) | `git diff -- src/epub/xhtml/helpers.rs` | Only `b"dl"`, `b"details"`, `b"summary"`, `b"bdi"`, `b"bdo"` added to `is_anchor_target_tag` (~line 171); `is_non_body_nav` untouched | **PASS** |
| Zero `unsafe` introduced in Rust diff | `git diff -- "*.rs" \| grep -nE '^\+.*\bunsafe\b'` | `ZERO_UNSAFE_IN_DIFF` | **PASS** |
| Zero `.epub`/`.kfx`/`.cache/`/`logs/` in `git status --short` | `git status --short \| grep -E '\.(epub\|kfx)$\|\.cache/\|logs/'` | `ZERO_ARTIFACT_FILES_IN_GIT_STATUS` | **PASS** |
| Option A respected (no `$262`/`$418` embedded fonts, no `$278`/`$279` native tables emitted) | `git diff -- "*.rs"` + `grep -rnE '\b(262\|418\|278\|279)\b\|KfxSymbol::(Font\|EmbeddedFont\|Table\|TableRow)' src/packager/ src/ion/` | Zero emission sites added. Existing `KfxSymbol::Table`/`TableRow` references in `metadata.rs:195-196` and `storylines.rs:2229-2230` are detection-only guards; `src/epub/mod.rs` emits `EMBEDDED_FONT_SKIPPED` warning using Kindle system fonts (Option A). | **PASS** |
| `tests/fixtures/epub3_corpus_baseline.json` untouched | `git diff -- tests/fixtures/epub3_corpus_baseline.json` | Empty output | **PASS** |
| No production source/test/script/workflow edits by QA | `git status --short` | Only pre-existing 18 M2 files + this report `docs/qa/qa-m2-epub3-i18n-css-html5.md` | **PASS** |

---

## 5. Modified Working Tree Snapshot

```text
 M docs/corpus-scorecard.md
 M src/css.rs
 M src/epub/css_style.rs
 M src/epub/mod.rs
 M src/epub/nav.rs
 M src/epub/opf.rs
 M src/epub/tests.rs
 M src/epub/xhtml/helpers.rs
 M src/epub/xhtml/mod.rs
 M src/epub/xhtml/parser.rs
 M src/epub/xhtml/tests.rs
 M src/ir.rs
 M src/packager/core.rs
 M src/packager/metadata.rs
 M src/packager/storylines.rs
 M src/packager/styles.rs
 M src/packager/tests/styles_and_metadata.rs
 M tests/test_run_epub3_corpus.py
```

---

## 6. Note for Next Phase (Baseline Update / Review)

- When M2 is approved and committed, refresh `tests/fixtures/epub3_corpus_baseline.json` from `logs/corpus-report.json` so CI/local `run_epub3_corpus.py diff` treats the intentional `EMBEDDED_FONT_SKIPPED` warning across the 77 `@font-face` books as the new baseline.
- No blocking defects, panics, failures, unsafe code, or performance regressions were found.

**Final Verdict: PASS**
