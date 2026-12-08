# Phase 2 QA Verification Report: Dec 8 Project Review — P2 Medium Remediation (`P2-1` through `P2-14`)

**Date:** 2026-12-08  
**Specification:** [spec-fix-p2-dec8-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p2-dec8-review.md)  
**Overall Verdict:** **PASS**

---

## 1. Executive Summary

All 14 P2 Medium fixes (`P2-1` through `P2-14`) were audited against [spec-fix-p2-dec8-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p2-dec8-review.md). Deterministic edge-case test coverage was expanded where gaps were identified, formatting was normalized with `cargo fmt --all`, and the complete verification matrix (`cargo fmt --all -- --check`, `cargo test`, `cargo test --features gui`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo check` for both binaries, `build.rs` standalone unit test binary, and static grep checks) passed cleanly after the final edit.

### QA Edge-Case Test Additions
1. **P2-1 (`src/enhancements/word_wise.rs`):** Extended `test_abbreviation_and_initial_periods_do_not_trigger_sentence_start` with an end-to-end `WordWiseBuilder::generate_from_book` check across `"Mr. {target_title} arrived."`, `"J. R. R. {target_title} wrote."`, and `"He left. {target_title} consequences followed."` (`pacing.min_distance = 0`, `pacing.min_word_gap = 0`), verifying only the post-sentence-period occurrence emits `target_sense`.
2. **P2-2 (`src/enhancements/cover.rs`):** Strengthened `test_non_baseline_sof_markers_and_magic_gate` to assert `res.is_err()` directly for non-raster-magic inputs (`0xFF 0xD8 0x00 ...`, `RIFF...WEBP`, `BM...`) rather than guarding the assertion inside `if let Ok(out)`.
3. **P2-9 (`src/epub/xhtml/tests.rs`):** Added `test_p2_9_link_pseudo_parser_caching_integration` verifying `<a class="ext" href="...">` populates and reuses `ElementStyleCache` (`link_unvisited_cache` / `link_visited_cache`) across `parse_xhtml_with_css_context_and_cache` invocations (with a second stylesheet proving cached reuse, invalidation after `shared_cache.clear()`, and non-href `<a>` exclusion).
4. **P2-11 (`src/ui/app/actions.rs`):** Extended `test_single_convert_and_drop_queue_status_transitions` to assert direct `InQueue -> Unconverted` transitions on `apply_conversion_outcome(..., ConversionOutcome::Cancelled)` for both direct paths and symlink drops (in addition to `Processing -> Unconverted`).
5. **P2-7 (`src/validator/tests.rs`):** Extended `test_validator_p2_7_location_map_location_pid_map_and_609_265_length_parity` with explicit rejection checks for duplicate `$174 section_name` in `$265` and mismatched `$174 section_name` in `$609`.

### Platform Cross-Check Note
- Local host environment is `x86_64-unknown-linux-gnu`. Consequently, `#[cfg(target_os = "macos")]` (`F_FULLFSYNC` in [transfer.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L310-L323)) and `#[cfg(windows)]` (`build.rs` PE resource compilation warning stream) branches were verified by static code inspection and `build.rs` cross-compilation guard unit tests rather than native macOS/Windows runtime execution.

---

## 2. Per-Requirement Audit Matrix (`P2-1` through `P2-14`)

| ID | Spec File(s) | Implementation & Test Evidence | Status |
|---|---|---|---|
| **P2-1** | [word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L134-L604) | `is_non_sentence_ending_dot_token` handles all 17 abbreviations case-insensitively and single uppercase initials after trimming `'`, `’`, `-`; `scan_text_for_glosses` evaluates `keep_mid_sentence` before flushing `word_char_start` and preserves `--`, whitespace before `.`, and `\n` resets. Verified by `test_abbreviation_and_initial_periods_do_not_trigger_sentence_start` (unit + `WordWiseBuilder::generate_from_book` E2E). | **PASS** |
| **P2-2** | [cover.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L139-L250) | `inspect_jpeg_sof` marks `non_baseline = true` for `is_any_sof && marker != 0xC0`; both fast-path bypasses in `optimize_content_image` require `known_raster` (`has_known_raster_magic`); `(is_png \|\| !known_raster) && resized.color().has_alpha()` encodes to PNG while `Cargo.toml` remains unchanged. Verified by `test_non_baseline_sof_markers_and_magic_gate` and `test_gif_cover_and_oversized_gif_transcoded_to_baseline_jpeg`. | **PASS** |
| **P2-3** | [pipeline.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L713-L719) | `sdr_deployed` requires `synced_to_device` when `skip_local_sdr` is `true` (`sdr_error.is_none()` otherwise). Verified by `test_pipeline_syncs_when_output_dir_matches_device_documents` (`word_wise_kll_emitted == true`) and `test_pipeline_word_wise_kll_emitted_false_when_skip_local_sdr_and_sync_fails` (`word_wise_kll_emitted == false`). | **PASS** |
| **P2-4** | [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1180-L1220), [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2650-L2660) | `strip_one_shot_start_tokens` removes `"page_break_before"` and `"p_first"` immediately after flushing a non-empty pre-image block in `handle_void_img` for both `Heading` and `Paragraph`/`List` items while preserving empty pre-image one-shot tokens. Verified by `test_p2_4_void_img_strips_one_shot_start_tokens` in [tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/tests.rs#L1546-L1642). | **PASS** |
| **P2-5** | [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1547), [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2205), [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2628-L2648) | Shared `open_implicit_paragraph` consumes `self.pending_page_break` and deduplicates `"page_break_before"` via `push_unique_tokens` in both `b"ruby"` and bare-text implicit paragraph arms. Verified by `test_p2_5_implicit_paragraphs_consume_pending_page_break` in [tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/tests.rs#L1645-L1717). | **PASS** |
| **P2-6** | [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2395-L2420), [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2528-L2627) | `finish_eof` drains `table_stack` before `flush_open_list_item`, flushes `in_li` and buffered `current_span_text`/`current_spans` regardless of `list_overflow_depth`, and preserves `saved_parent_blocks` in both `handle_end_table_or_list` and `finish_eof` when `list_stack.is_empty()`. Verified by `test_p2_6_eof_table_before_list_overflow_and_saved_parent_blocks` in [tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/tests.rs#L1720-L1775). | **PASS** |
| **P2-7** | [validator/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L571-L780), [validator/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1298-L1570) | Validates `$550 location_map` (structure, EIDs, UTF-16 offset bounds), `$621 yj.location_pid_map` (structure, non-negative strictly increasing PIDs, count parity with `$550`), and `$609`-vs-`$265` section `$144 length` parity (plus `$265` duplicate `section_name` & `$609` `section_name` match, and `validate_container` non-empty completeness). Verified by `test_validator_p2_7_location_map_location_pid_map_and_609_265_length_parity` and updated `test_validator_p1_11_required_singletons_609_and_181_contains` in [validator/tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/tests.rs#L2914-L3439). | **PASS** |
| **P2-8** | [epub/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L580-L790), [xhtml/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/mod.rs#L181-L289), [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L794-L802) | Deterministic `href_lc_to_id` pre-built from sorted `manifest_items` (`or_insert_with` for bare filename fallbacks), threaded as `Option<&HashMap<String, String>>`, replacing `href_to_id.iter()` scan in `parse_image_block` with $O(1)$ lookup while keeping public API untouched. Verified by `test_p2_8_mixed_case_image_paths_and_colliding_filenames`, `test_p2_8_href_lc_to_id_case_insensitive_image_lookup`, and static `grep`. | **PASS** |
| **P2-9** | [css.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L67-L206), [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1665-L1705) | `MAX_STYLE_CACHE_ENTRIES = 16_384` enforced uniformly across all 6 maps via `get_or_resolve_capped`; `get_or_resolve_link_unvisited` / `get_or_resolve_link_visited` added and cleared in `clear()`; `<a href>` wired to cache `:link`/`:visited` tokens. Verified by `test_element_style_cache_cap_and_link_pseudo_caching` in [css.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L2118-L2216) and `test_p2_9_link_pseudo_parser_caching_integration` in [tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/tests.rs#L1806-L1909). | **PASS** |
| **P2-10** | [converter.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/converter.rs#L31-L65) | Duplicate `.on_drop(...)` removed from `dropzone_card` while preserving `.drag_over::<ExternalPaths>` hover styling and sole `.on_drop(...)` on `single_converter_scroll`. Verified by `cargo check --bin kfx-studio --features gui` and static `grep -n "on_drop"`. | **PASS** |
| **P2-11** | [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L456-L586), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1650-L1930) | Removed premature `Processing` mutation from `try_prepare_single_convert`; `enqueue_drop_jobs_state` sets `LocalEpubStatus::InQueue`; `mark_drop_job_started_state` transitions task and folder item on worker dequeue; `find_folder_item_index` resolves canonical matches across progress/outcome for symlink drops. Verified by `test_single_convert_and_drop_queue_status_transitions`. | **PASS** |
| **P2-12** | [ui/app/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/mod.rs#L325-L327) | `KindleStudio::drop` takes `self.scan_cancel_token` and stores `true` with `Ordering::Release`. Verified by `test_drop_cancels_scan_cancel_token` in [ui/app/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/mod.rs#L405-L416). | **PASS** |
| **P2-13** | [build.rs](file:///home/drew/github/hwanjongyu/kfx_converter/build.rs#L4-L185) | `rerun-if-env-changed` emitted for `HOST`, `TARGET`, `CARGO_CFG_TARGET_ENV`; `should_probe_host_linux_libs` gates host `/usr/lib*` probing on native Linux host-target OS/arch/env/triple match with arch-matched candidates; Windows warning uses `println!`. Verified by standalone `build.rs` test binary and static `grep`. | **PASS** |
| **P2-14** | [transfer.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L310-L328), [device.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1072-L1136) | `transfer.rs` uses `libc::fcntl(f.as_raw_fd(), libc::F_FULLFSYNC)` under `#[cfg(target_os = "macos")]` with `libc::sync()` fallback on open/`fcntl` error; `device.rs` checks valid absolute `$XDG_RUNTIME_DIR/gvfs` before `/run/user/{uid}/gvfs` via `gvfs_candidate_dirs`. Verified by `test_gvfs_candidate_dirs_respects_xdg_runtime_dir` (including `tempfile::tempdir()` end-to-end `detect_gvfs_mtp_kindle_in_dir`) and static inspection of macOS `F_FULLFSYNC` block. | **PASS** |

---

## 3. Complete Verification Matrix (Post-Final-Edit Observed Outputs)

All commands below were executed **after** the final edit and `cargo fmt --all`.

### 3.1 Formatting Check
- **Command:** `cargo fmt --all -- --check`
- **Exit Code:** `0`
- **Observed Output:** Empty diff (all workspace files formatted cleanly).

### 3.2 Default Test Suite (`cargo test`)
- **Command:** `cargo test`
- **Exit Code:** `0`
- **Observed Breakdown:**
  - `src/lib.rs` unit tests: **408 passed, 0 failed, 0 ignored** (11.90s)
  - `src/main.rs` (`kfx-conv`) unit tests: **4 passed, 0 failed, 0 ignored** (0.00s)
  - `tests/cli_tests.rs`: **24 passed, 0 failed, 0 ignored** (0.13s)
  - `tests/container_boundary_tests.rs`: **19 passed, 0 failed, 0 ignored** (0.00s)
  - `tests/pipeline_tests.rs`: **15 passed, 0 failed, 0 ignored** (0.25s)
  - `tests/sync_sanitize_tests.rs`: **10 passed, 0 failed, 0 ignored** (0.00s)
  - Doc-tests `kfx_converter`: **0 passed, 0 failed** (0.00s)
- **Total:** **480 passed, 0 failed, 0 ignored**.

### 3.3 GUI Feature Test Suite (`cargo test --features gui`)
- **Command:** `cargo test --features gui`
- **Exit Code:** `0`
- **Observed Breakdown:**
  - `src/lib.rs` unit tests: **408 passed, 0 failed, 0 ignored** (10.73s)
  - `src/main.rs` (`kfx-conv`) unit tests: **4 passed, 0 failed, 0 ignored** (0.01s)
  - `src/ui/main.rs` (`kfx-studio`) unit tests: **55 passed, 0 failed, 0 ignored** (0.01s)
  - `tests/cli_tests.rs`: **24 passed, 0 failed, 0 ignored** (0.16s)
  - `tests/container_boundary_tests.rs`: **19 passed, 0 failed, 0 ignored** (0.00s)
  - `tests/pipeline_tests.rs`: **15 passed, 0 failed, 0 ignored** (0.34s)
  - `tests/sync_sanitize_tests.rs`: **10 passed, 0 failed, 0 ignored** (0.00s)
  - Doc-tests `kfx_converter`: **0 passed, 0 failed** (0.00s)
- **Total:** **535 passed, 0 failed, 0 ignored**.

### 3.4 Clippy & Binary Target Checks
- **Command:** `cargo clippy --all-targets --all-features -- -D warnings`
  - **Exit Code:** `0` (zero warnings/errors across all targets and features)
- **Command:** `cargo check --bin kfx-conv`
  - **Exit Code:** `0`
- **Command:** `cargo check --bin kfx-studio --features gui`
  - **Exit Code:** `0`

### 3.5 `build.rs` Unit Test Binary Verification
- **Command:** `rustc --edition 2024 --test build.rs -o /tmp/build_rs_test && /tmp/build_rs_test && rm -f /tmp/build_rs_test`
- **Exit Code:** `0`
- **Observed Output:**
  ```text
  running 1 test
  test tests::test_should_probe_host_linux_libs_guards ... ok

  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  ```

### 3.6 Static Verification Checks
- **`grep -n "on_drop" src/ui/app/converter.rs`:**
  ```text
  40:            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
  ```
  Single `.on_drop(...)` attached to `single_converter_scroll` (line 32); `dropzone_card` has zero `.on_drop` listeners.
- **`grep -n 'eprintln!("cargo:' build.rs`:** `0 matches`.
- **`grep -rn "href_to_id.iter()" src/`:** `0 matches`.
- **`grep -rn "thread::sleep" src/ tests/`:**
  - `tests/`: `0 matches`.
  - `src/`: 4 production retry/poll occurrences only (`src/storage.rs:122`, `src/sync/transfer.rs:331`, `src/sync/transfer.rs:414`, `src/sync/device.rs:598` — all outside `#[cfg(test)]`, where `mod tests` begins at lines `848`, `465`, and `1407` respectively). Zero hard sleeps in any test.

---

## 4. Final Verdict

**PASS** — All 14 P2 Medium remediation items (`P2-1` through `P2-14`) satisfy every acceptance criterion in [spec-fix-p2-dec8-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p2-dec8-review.md), all deterministic unit/integration/GUI/Clippy/`build.rs` checks pass after the final edit, and static checks confirm zero regressions.
