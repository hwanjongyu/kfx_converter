# QA Verification Report: Dec 8 Multi-Model Review — P2 Medium Remediation (`P2-1`–`P2-10`)

**Spec:** [`docs/specs/spec-fix-p2-dec8-multimodel-review.md`](../specs/spec-fix-p2-dec8-multimodel-review.md)  
**Date:** 2026-12-14  
**Host Platform:** Linux (`x86_64`, local Cargo workspace)  
**Overall Verdict:** **PASS**

---

## 1. Per-Item Verification Matrix (`P2-1`–`P2-10`)

| ID | Spec Requirement | Primary Implementation Files | Verification Tests & Static Checks | Status |
|---|---|---|---|---|
| **P2-1** | Add `XhtmlParser::flush_open_ruby`, clear `in_ruby`/`in_rt`/`in_rp` in `RubyState::on_end_tag(b"ruby")`, flush open `<ruby>` on block/cell/caption boundaries, nested `<ruby>`, and `finish_eof`, and ignore stray `</ruby>` without popping `pending_anchors`. | [`src/epub/xhtml/parser.rs`](../../src/epub/xhtml/parser.rs), [`src/epub/ruby.rs`](../../src/epub/ruby.rs) | `epub::xhtml::tests::test_p2_1_unclosed_nested_eof_and_stray_ruby_flushing`, `epub::xhtml::tests::test_p1_b3_lists_ruby_images_caption_anchors_and_synthetic_ids` | **PASS** |
| **P2-2** | Keep fast header bomb check, unconditionally call `decode_with_safety_limits` in `CoverOptimizer::optimize_content_image` before zero-reencode return, remove `is_valid_safe_gif` bypass in `resolve_raster_payload`, and update 3 legacy 0-frame GIF test stubs. | [`src/media.rs`](../../src/media.rs), [`src/packager/resources.rs`](../../src/packager/resources.rs) | `enhancements::cover::tests::test_gif_dimensions_and_known_raster_magic_and_safe_limit_fast_path`, `enhancements::cover::tests::test_p2_2_header_valid_truncated_images_rejected_and_baseline_jpeg_preserved`, `packager::tests::resources::test_p2_2_header_valid_truncated_jpeg_and_png_fall_back_to_placeholder`, `packager::tests::resources::test_packager_zero_dim_and_truncated_gif_fall_back_to_placeholder`, `pipeline_tests::test_pipeline_p1_nov24_end_to_end_assets_collisions_utf16_list_images_and_nav` | **PASS** |
| **P2-3** | Seed `0` UTF-16 length for non-`$145` internal EIDs and check `style_events` without `$145`; enforce strict monotonic/non-overlapping PIDs and required `$174`/`$144` on `$265`; reject orphan `$609` and missing `$609` `$174`; enforce `$157` `$173 == entity_id`; validate non-empty `$417` & `$162` MIME formats. | [`src/validator/mod.rs`](../../src/validator/mod.rs), [`src/validator/walk.rs`](../../src/validator/walk.rs) | `validator::tests::test_validator_p2_3_zero_len_non_text_eids_and_style_events_without_content`, `validator::tests::test_validator_p2_3_pid_map_spidm_style_and_external_resource_hardening`, plus full `validator::tests::*` suite | **PASS** |
| **P2-4** | Sanitize C0/C1/ESC/newline/Unicode-line-separator control chars in `append_conversion_log_at`; expose `KindleSync::is_mounted_kindle_root` and require mounted root or `KINDLE_ROOT`/`KINDLE_MOUNT_PATH` match for ancestor auto-discovery. | [`src/pipeline.rs`](../../src/pipeline.rs), [`src/sync/mod.rs`](../../src/sync/mod.rs) | `pipeline::tests::test_pipeline_p2_4_log_sanitization_escapes_control_chars_and_prevents_line_injection`, `pipeline::tests::test_pipeline_relative_output_path_discovers_ancestor_kindle_root`, `pipeline::tests::test_auto_deploy_ignores_home_documents_and_dot_system_on_same_filesystem` | **PASS** |
| **P2-5** | Require `dir.is_absolute()` in `build_file_manager_command`, enforce `symlink_metadata` + canonicalization + bounded `try_wait()` child pool in `spawn_file_manager`, and upgrade CI `--features gui` step to `cargo test --locked --no-default-features --features gui --bin kfx-studio --verbose`. | [`src/ui/app/actions.rs`](../../src/ui/app/actions.rs), [`.github/workflows/ci.yml`](../../.github/workflows/ci.yml) | `app::actions::tests::test_build_file_manager_command_validation_and_argv`; live execution of `cargo test --locked --no-default-features --features gui --bin kfx-studio` (57 passed) | **PASS** |
| **P2-6** | Replace positional `852 + N` and `Some(890)` style SID assertions with `$ion_symbol_table` lookups via `decode_local_symbols_from_kfx_bytes` while keeping `build_styles` wire output intact. | [`src/packager/tests/styles_and_metadata.rs`](../../src/packager/tests/styles_and_metadata.rs), [`src/packager/styles.rs`](../../src/packager/styles.rs) | `packager::tests::styles_and_metadata::test_packager_emits_css_font_size_alignment_and_inherited_italic`, `test_packager_emits_ruby_style_and_content`, `test_packager_advanced_dropcap_and_indentation_fidelity`, `test_packager_font_size_cascade_child_precedence`, `test_p_first_justify_and_blockquote_precedence_with_style_link` | **PASS** |
| **P2-7** | Unify `BookIR::resolve_resource_key` with `ResourceKeyIndex::resolve_single`; reuse `format_size_bytes` and `derive_title_author_from_rel` in `scan_dir_recursive`; share `format_file_size` and `format_relative_time` via `src/util.rs` and `src/lib.rs`. | [`src/ir.rs`](../../src/ir.rs), [`src/sync/catalog.rs`](../../src/sync/catalog.rs), [`src/util.rs`](../../src/util.rs), [`src/lib.rs`](../../src/lib.rs), [`src/ui/state.rs`](../../src/ui/state.rs) | `ir::tests::test_resource_key_index_parity`, `ir::tests::test_resource_key_index_parity_on_case_and_basename_ties` (QA added), `util::tests::test_format_file_size_and_relative_time` | **PASS** |
| **P2-8** | Extract the five >1,100-line inline `#[cfg(test)] mod tests` blocks into sibling test files without changing module visibility or test behavior. | [`src/epub/tests.rs`](../../src/epub/tests.rs), [`src/enhancements/word_wise_tests.rs`](../../src/enhancements/word_wise_tests.rs), [`src/ir_tests.rs`](../../src/ir_tests.rs), [`src/ui/app/actions_tests.rs`](../../src/ui/app/actions_tests.rs), [`src/ui/state_tests.rs`](../../src/ui/state_tests.rs) | All 5 sibling test suites compile and pass across `--all-features`, `--lib --no-default-features`, `--features cli`, and `--features gui --bin kfx-studio` | **PASS** |
| **P2-9** | Plumb recoverable library warnings through `EpubReadOutcome`, `KfxPackager::take_warnings`, `ConversionReport::warnings`, `ConversionResult::warnings`, `conversion.log`, CLI `stderr`, and GUI `status_message`; remove double 200ms settle sleep in `sync::transfer` and skip settle on MTP/unmounted paths. | [`src/epub/archive.rs`](../../src/epub/archive.rs), [`src/epub/mod.rs`](../../src/epub/mod.rs), [`src/epub/xhtml/parser.rs`](../../src/epub/xhtml/parser.rs), [`src/packager/core.rs`](../../src/packager/core.rs), [`src/packager/resources.rs`](../../src/packager/resources.rs), [`src/pipeline.rs`](../../src/pipeline.rs), [`src/main.rs`](../../src/main.rs), [`src/ui/state.rs`](../../src/ui/state.rs), [`src/sync/transfer.rs`](../../src/sync/transfer.rs) | `epub::xhtml::tests::test_parse_xhtml_with_warnings_reports_malformed_xml_and_preserves_prefix`, `pipeline::tests::test_pipeline_p2_9_collects_epub_xhtml_packager_and_thumbnail_warnings`, `state::tests::test_apply_conversion_outcome_surfaces_warnings_with_error_precedence`, `cli_tests::test_cli_emits_recoverable_warnings_to_stderr` (QA added) | **PASS** |
| **P2-10** | Synchronize `docs/CLI_GUIDE.md`, `docs/FORMAT_SPEC.md`, `docs/YELLOWJACKET.md`, `docs/WORD_WISE.md`, and `docs/ARCHITECTURE.md` with `0.1.3`, `--inspect`, `$175` Symbol, UTF-16, 350 PIDs/location, `style_dropcap`, `$note_1`, `MAIN_DB`, shared Level-0/1 modules, and extracted sibling test paths. | [`docs/CLI_GUIDE.md`](../CLI_GUIDE.md), [`docs/FORMAT_SPEC.md`](../FORMAT_SPEC.md), [`docs/YELLOWJACKET.md`](../YELLOWJACKET.md), [`docs/WORD_WISE.md`](../WORD_WISE.md), [`docs/ARCHITECTURE.md`](../ARCHITECTURE.md) | Verified all referenced files and line ranges against extracted code (`metadata.rs#L334-L342`, `styles_and_metadata.rs#L1035-L1118`, `word_wise.rs#L786-L827`, `word_wise_tests.rs#L1115-L1325`, `locators.rs#L114-L151`) | **PASS** |

---

## 2. Regression Coverage Audit & Added Deterministic Tests

- **Hard Sleep Audit (`grep -rn "std::thread::sleep\|thread::sleep" src/ tests/`):**
  - Zero `sleep` calls exist in any unit test (`#[cfg(test)]`, `src/epub/tests.rs`, `src/enhancements/word_wise_tests.rs`, `src/ir_tests.rs`, `src/ui/app/actions_tests.rs`, `src/ui/state_tests.rs`) or integration suite (`tests/`).
  - The 4 remaining `std::thread::sleep` calls in production code (`src/storage.rs:327` timeout poll, `src/sync/transfer.rs:357,413` hardware eMMC settle gated by `!is_mtp_path && is_mounted_kindle_root` / `!is_mtp_path(dst)`, and `src/sync/device.rs:598` Windows volume retry) are non-test hardware/subprocess paths.
- **Test Isolation Audit:**
  - All new and extracted filesystem tests use `tempfile::tempdir()` or `tests/common/mod.rs::temp_dir()`, tolerating parallel test execution without shared mutable fixtures.
- **Deterministic Edge-Case Tests Added During QA:**
  1. `src/ir_tests.rs`: `test_resource_key_index_parity_on_case_and_basename_ties` — verifies `ResourceKeyIndex::resolve` and `BookIR::resolve_resource_key` agree across exact matches, case-insensitive full-path ties (`"OEBPS/Images/Cover.jpg"` vs `"OEBPS/Images/cover.jpg"`), multi-directory basename ties (`"OEBPS/A/logo.png"` vs `"OEBPS/B/Logo.png"` vs `"OEBPS/C/LOGO.PNG"`), and non-raster (`image/svg+xml`) vs raster (`image/png`) basename collisions.
  2. `tests/cli_tests.rs`: `test_cli_emits_recoverable_warnings_to_stderr` — verifies end-to-end `kfx-conv` CLI execution on an EPUB triggering Windows-1252 fallback, malformed XHTML, corrupt raster placeholder substitution, and cover thumbnail optimization warnings exits `0`, writes the `.kfx` output, and prints `Warning:` lines to `stderr`.

---

## 3. Full Verification Matrix (Observed Outputs & Exact Counts)

All commands below were executed on the final workspace state after all test edits and formatting.

### 3.1 Formatting & Static Lints

| Check Command | Exit Code | Observed Result |
|---|---|---|
| `cargo fmt -- --check` | `0` | Clean (zero formatting diffs) |
| `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | Clean (`Finished dev profile`; zero crate warnings; 1 upstream future-incompat notice on `proc-macro-error2 v2.0.1`) |
| `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | `0` | Clean (`Generated target/doc/kfx_converter/index.html and 2 other files`; zero rustdoc warnings) |

### 3.2 `cargo test --locked --all-features`

- **Exit Code:** `0`
- **Total:** **574 passed; 0 failed; 0 ignored**

| Test Target / Binary | Passed | Failed | Ignored | Duration |
|---|---:|---:|---:|---:|
| Unittests `src/lib.rs` (`kfx_converter`) | 439 | 0 | 0 | 11.41s |
| Unittests `src/main.rs` (`kfx-conv`) | 4 | 0 | 0 | 0.00s |
| Unittests `src/ui/main.rs` (`kfx-studio`) | 57 | 0 | 0 | 0.01s |
| Integration `tests/cli_tests.rs` | 25 | 0 | 0 | 0.12s |
| Integration `tests/container_boundary_tests.rs` | 19 | 0 | 0 | 0.00s |
| Integration `tests/pipeline_tests.rs` | 15 | 0 | 0 | 0.06s |
| Integration `tests/sync_sanitize_tests.rs` | 11 | 0 | 0 | 0.01s |
| Integration `tests/word_wise_quality_tests.rs` | 4 | 0 | 0 | 0.03s |
| Doc-tests `kfx_converter` | 0 | 0 | 0 | 0.00s |

### 3.3 `cargo test --locked --lib --no-default-features`

- **Exit Code:** `0`
- **Result:** `test result: ok. 439 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.08s`

### 3.4 `cargo test --locked --no-default-features --features cli`

- **Exit Code:** `0`
- **Total:** **517 passed; 0 failed; 0 ignored**

| Test Target / Binary | Passed | Failed | Ignored | Duration |
|---|---:|---:|---:|---:|
| Unittests `src/lib.rs` (`kfx_converter`) | 439 | 0 | 0 | 10.99s |
| Unittests `src/main.rs` (`kfx-conv`) | 4 | 0 | 0 | 0.00s |
| Integration `tests/cli_tests.rs` | 25 | 0 | 0 | 0.11s |
| Integration `tests/container_boundary_tests.rs` | 19 | 0 | 0 | 0.00s |
| Integration `tests/pipeline_tests.rs` | 15 | 0 | 0 | 0.06s |
| Integration `tests/sync_sanitize_tests.rs` | 11 | 0 | 0 | 0.01s |
| Integration `tests/word_wise_quality_tests.rs` | 4 | 0 | 0 | 0.03s |
| Doc-tests `kfx_converter` | 0 | 0 | 0 | 0.00s |

### 3.5 `cargo test --locked --no-default-features --features gui --bin kfx-studio`

- **Exit Code:** `0`
- **Result:** `test result: ok. 57 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s`

---

## 4. Boundary & Hygiene Checks

| Check | Command | Observed Output | Status |
|---|---|---|---|
| Baseline manifests & prior review docs untouched | `git diff -- Cargo.toml Cargo.lock docs/specs/spec-fix-p2-dec8-review.md docs/qa/qa-fix-p2-dec8-review.md` | Empty diff (0 bytes changed) | **PASS** |
| Library `eprintln!` routing (`P2-9`) | `grep -rn "eprintln!" src/packager/ src/epub/archive.rs src/epub/xhtml/parser.rs` | Only 2 fallback sites (`src/epub/archive.rs:302` and `src/epub/xhtml/parser.rs:2613`), both executed exclusively when `warnings` is `None`; 0 matches in `src/packager/` | **PASS** |
| Test hard-sleep absence | `grep -rn "std::thread::sleep\|thread::sleep" src/ tests/` | 0 occurrences in tests (`src/storage.rs:327`, `src/sync/transfer.rs:357,413`, `src/sync/device.rs:598` only) | **PASS** |

---

## 5. Platform Scope Note

- **Verified Locally (Linux Host):** All Rust compilation, formatting, Clippy, Rustdoc, library unit tests, CLI integration tests, and non-graphical GPUI state/action unit tests (`--bin kfx-studio`, 57 tests) ran and passed natively on Linux.
- **Deferred to GitHub Actions CI (Windows / macOS):** Platform-gated branches (`#[cfg(target_os = "macos")]` `open --` in `build_file_manager_command`, `#[cfg(windows)]` `explorer` / drive-letter / UNC path handling, and OS-specific CI runner checks in `.github/workflows/ci.yml`) are compiled/validated on Windows and macOS runners in GitHub Actions rather than locally on this Linux host.

---

## 6. Overall QA Verdict

**PASS** — All `P2-1` through `P2-10` specification requirements, regression coverage checks, boundary invariants, documentation references, and full Cargo verification matrices passed with zero failures or skipped tests.
