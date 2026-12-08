# Phase 2 QA Verification Report: Dec 8 Project Review — P1 High Remediation (`P1-1` through `P1-8`)

**Date:** 2026-12-08  
**Specification:** [spec-fix-p1-dec8-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p1-dec8-review.md)  
**Overall Verdict:** **PASS**

---

## 1. Executive Summary

All 8 P1 High fixes (`P1-1` through `P1-8`) were audited against `docs/specs/spec-fix-p1-dec8-review.md`, edge-case unit and end-to-end tests were expanded where gaps were identified, formatting was normalized, and the full verification matrix ran cleanly after final edits with zero failures and zero Clippy warnings.

### Key Findings & QA Test Additions
1. **P1-1 / P1-2 (`src/enhancements/dictionary.rs`, `src/enhancements/word_wise.rs`):**
   - Verified `-es` fallthrough on `StemOutcome::Miss` (preserving `CommonStop` short-circuiting) and `is_plural_all_upper` / `probe_stem` acronym plural gating.
   - **Important Spec Nuance Observed:** `"ides"` is itself a real lowercase English lemma in `wordwise_dict.bin` (`WWK1` `(3, 17738)`, as in *Ides of March*) and hits `VOCAB_MAP` directly before stemming, whereas `"ide"` / `"Ide"` (in `CASE_SENSITIVE_ACRONYMS`) is gated when not uppercase and `"IDEs"` resolves when uppercase. Added explicit assertions for `"ide"`, `"Ide"`, `"ides"`, `"usbs"`, `"Usbs"`, `"CD-ROMs"`, `"LED's"`, `"LEDs'"`, `"LEDS"`, `"APIs"`, `"axes"`, `-se` priority (`"roses"`, `"curses"`, `"cases"`, `"corpses"`, `"muses"`, `"loses"`, `"uses"`), and non-`s` non-sibilant stems (`"bites"`, `"mates"`, `"canes"`).
   - Added end-to-end Word Wise + SQLite KLL integration test (`test_word_wise_e2e_es_stemming_and_uppercase_plural_acronyms`) in `src/enhancements/word_wise.rs` verifying scanner offsets, pacing, and SQLite KLL output for `-ize`, single-`-s`, and mid-sentence uppercase plural acronyms vs suppressed lowercase/Title-Case forms.
2. **P1-3 (`src/packager/navigation.rs`, `src/packager/storylines.rs`):**
   - Verified `SectionTargetIndex` pre-build before orphan-endnote scan and reuse when `missing_endnotes.is_empty()`.
   - Added `test_build_storylines_and_sections_rebuilds_index_when_endnotes_appended` in `src/packager/storylines.rs` verifying the opposite branch (`!missing_endnotes.is_empty()`): Pass 1 appends `"endnotes"` (`name = "c_endnotes"`), causing `section_target_index.matches(&pass1_secs)` to return `false`, and `build_storylines_and_sections` rebuilds `section_target_index` before Pass 2 so `matches(&sec_data)` is `true` and `#fn_orphan` resolves.
3. **P1-5 / P1-6 (`src/storage.rs`, `src/sync/catalog.rs`):**
   - Extended `test_prepare_writable_non_symlink_handles_missing_readonly_and_symlinks` in `src/storage.rs` to also cover normal writable regular files and unreadable (`0o000`) directories (confirming directories never pass the regular-file chmod-fallback).
   - Extended `test_gio_delete_validation_rejects_unsafe_uris_without_spawning_gio` in `src/sync/catalog.rs` to cover `gio://` scheme validation, non-GIO `allowed_root` rejection (`PermissionDenied`), and `remove_gio_dir_recursive_safe` refusal of non-`.sdr` / non-`.pagination.cache` directories without spawning `gio`.
4. **P1-4 / P1-7 / P1-8:**
   - Static checks confirmed `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` is present at line 1 of `src/ui/main.rs` and absent from `src/main.rs`, and confirmed zero synchronous `canonicalize`, `.exists()`, `.is_file()`, `.is_dir()`, `.metadata()`, `symlink_metadata`, or `read_dir` calls on any GPUI UI-thread handler/render path in `src/ui/app/`.
   - **Windows Cross-Check Note:** `rustup target list --installed` showed no Windows target installed locally (`aarch64-linux-android`, `wasm32-unknown-unknown`, `x86_64-linux-android`, `x86_64-unknown-linux-gnu` only). Therefore, `#[cfg(windows)]`-only Win32 FFI blocks (`windows_eject_volume`, `GetDriveTypeW` call sites in `src/sync/device.rs`) and PE subsystem linking (`src/ui/main.rs`) were verified by static inspection and cross-platform helper unit tests, and **not** compiled with a Windows target toolchain locally.

---

## 2. Per-Requirement Audit Matrix (`P1-1` through `P1-8`)

| ID | Spec File(s) | Implementation & Test Evidence | Status |
|---|---|---|---|
| **P1-1** | [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1068-L1105) | `lookup_with_context` falls through from `probe_stem(stem)` to `probe_stem(&with_e)` on `StemOutcome::Miss` for `is_sibilant_or_o` and from `probe_stem(&with_e)` to `probe_stem(stem)` on `StemOutcome::Miss` when `stem.ends_with('s')`, preserving `CommonStop` short-circuiting. Verified by `test_es_stemming_sibilant_plus_e_and_single_s_recovery` and [word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2601-L2710). | **PASS** |
| **P1-2** | [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L869-L874) | `is_plural_all_upper`, `plural_upper` exemption in mid-sentence `title_case` guard (`!at_sentence_start && title_case && !plural_upper`), and `probe_stem` gating (`acronyms.contains(s) && !(is_upper || plural_upper)`). Verified by `test_is_plural_all_upper_and_acronym_plural_gating` (including `CD-ROMs`, `LED's`, `LEDs'`, `LEDS`, `APIs`, `"ide"`/`"Ide"`/`"ides"`/`"usbs"`) and E2E Word Wise test. | **PASS** |
| **P1-3** | [navigation.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/navigation.rs#L103-L133), [storylines.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L823-L891) | `SectionTargetIndex` exposes `pub(crate) matches`, `norm_raw_id`, and `sibling_indices_stripped`; `build_storylines_and_sections_pass1` builds `self.section_target_index` once before orphan scan; `has_concrete_anchor_target` queries indexed maps; `build_storylines_and_sections` reuses index when `matches(&section_data)` is `true` and rebuilds when `"endnotes"` is appended. Verified by `test_section_target_index_parity`, `test_indexed_concrete_anchor_target_and_pass1_index_reuse`, and `test_build_storylines_and_sections_rebuilds_index_when_endnotes_appended`. | **PASS** |
| **P1-4** | [src/ui/main.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/main.rs#L1), [src/main.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/main.rs#L1-L30) | `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` present at line 1 of `src/ui/main.rs` and absent in `src/main.rs`. `cargo check --bin kfx-conv` and `cargo check --bin kfx-studio --features gui` both pass with 0 warnings. | **PASS** (Windows PE link not cross-compiled locally) |
| **P1-5** | [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L205-L244), [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L529-L758) | `run_gio_remove_with_timeout` + `classify_gio_remove_error`; `is_chmod_unsupported` (`Unsupported`, Unix `EOPNOTSUPP`/`ENOSYS`/`EINVAL`) + symlink/regular-file verification in `prepare_writable_non_symlink`; `is_gio_uri` branches with `validate_gio_delete_target` and `remove_gio_dir_recursive_safe` in `delete_book_file_safe` and `clean_stale_sdr_files_unlocked`. Verified by `test_prepare_writable_non_symlink_handles_missing_readonly_and_symlinks`, `test_is_chmod_unsupported_and_gio_remove_error_classification`, and `test_gio_delete_validation_rejects_unsafe_uris_without_spawning_gio`. | **PASS** |
| **P1-6** | [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L69-L204) | `encode_gio_uri_segment` rejects traversal/empty/slash/backslash/NUL and percent-encodes non-RFC-3986-unreserved bytes; `scan_gio_uri_recursive` uses `dir_names_by_lower: HashMap<String, String>` + `resolve_gio_sdr_uri` and extracts stem/extension from raw `name`. Verified by `test_encode_gio_uri_segment_and_case_preserving_sdr_resolution`. | **PASS** |
| **P1-7** | [device.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L374-L641) | `windows_drive_root_for_api` used in `is_mounted_kindle_root` and `detect_device_info_with_override`; `is_transient_windows_lock_error` (`5`, `32`, `33`); `windows_eject_volume` includes `CreateFileW` `ERROR_ACCESS_DENIED` guidance, bounded `FSCTL_LOCK_VOLUME` 10×100ms retry loop, and `IOCTL_STORAGE_MEDIA_REMOVAL` (`PreventMediaRemoval = 0`). Verified by `test_windows_drive_root_for_api_and_transient_lock_errors` and static inspection. | **PASS** (`#[cfg(windows)]` FFI body not cross-compiled locally) |
| **P1-8** | [state.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L222-L230), [folder_browser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/folder_browser.rs#L812-L886), [mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/mod.rs), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L531-L959) | `canonical_path` precomputed off-thread in `LocalEpubItem` and `IncomingEpubPath`; `active_canonical_by_raw` tracks raw->canonical without UI syscalls; `delete_file` precomputes `existing_local_kfx` inside `cx.background_executor().spawn(...)` before `apply_device_delete_success`. Verified by static grep + `test_collect_incoming_epub_paths_and_scan_skip_symlinks`, `test_duplicate_inflight_path_deduplicated_across_batch_and_drop`, and `test_delete_updates_folder_item_status_from_on_device`. | **PASS** |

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
  - `src/lib.rs` unit tests: **396 passed, 0 failed, 0 ignored** (10.85s)
  - `src/main.rs` unit tests: **4 passed, 0 failed, 0 ignored** (0.00s)
  - `tests/cli_tests.rs`: **24 passed, 0 failed, 0 ignored** (0.10s)
  - `tests/container_boundary_tests.rs`: **19 passed, 0 failed, 0 ignored** (0.00s)
  - `tests/pipeline_tests.rs`: **15 passed, 0 failed, 0 ignored** (0.26s)
  - `tests/sync_sanitize_tests.rs`: **10 passed, 0 failed, 0 ignored** (0.00s)
  - Doc-tests `kfx_converter`: **0 passed, 0 failed** (0.00s)
- **Total:** **468 passed, 0 failed, 0 ignored**.

### 3.3 GUI Feature Test Suite (`cargo test --features gui`)
- **Command:** `cargo test --features gui`
- **Exit Code:** `0`
- **Observed Breakdown:**
  - `src/lib.rs` unit tests: **396 passed, 0 failed, 0 ignored** (10.66s)
  - `src/main.rs` unit tests: **4 passed, 0 failed, 0 ignored** (0.00s)
  - `src/ui/main.rs` (`kfx_studio`) unit tests: **53 passed, 0 failed, 0 ignored** (0.01s)
  - `tests/cli_tests.rs`: **24 passed, 0 failed, 0 ignored** (0.12s)
  - `tests/container_boundary_tests.rs`: **19 passed, 0 failed, 0 ignored** (0.00s)
  - `tests/pipeline_tests.rs`: **15 passed, 0 failed, 0 ignored** (0.25s)
  - `tests/sync_sanitize_tests.rs`: **10 passed, 0 failed, 0 ignored** (0.00s)
  - Doc-tests `kfx_converter`: **0 passed, 0 failed** (0.00s)
- **Total:** **521 passed, 0 failed, 0 ignored**.

### 3.4 Clippy (`cargo clippy --all-targets --all-features -- -D warnings`)
- **Command:** `cargo clippy --all-targets --all-features -- -D warnings`
- **Exit Code:** `0`
- **Observed Output:** `Finished dev profile [unoptimized + debuginfo] target(s) in 4.49s` — zero warnings in crate targets (only pre-existing upstream Cargo notice for `proc-macro-error2 v2.0.1` future-incompat).

### 3.5 Binary Target Checks
- **Commands:** `cargo check --bin kfx-conv && cargo check --bin kfx-studio --features gui`
- **Exit Code:** `0`
- **Observed Output:**
  - `kfx-conv`: `Finished dev profile [unoptimized + debuginfo] target(s) in 2.36s`
  - `kfx-studio --features gui`: `Finished dev profile [unoptimized + debuginfo] target(s) in 1.22s`

### 3.6 Static & Determinism Checks
1. **Windows Subsystem Attribute (`P1-4`):**
   - `grep -rn "windows_subsystem" src/main.rs src/ui/main.rs`:
     ```text
     src/ui/main.rs:1:#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
     ```
   - Confirmed present at line 1 of `src/ui/main.rs` and absent from `src/main.rs`.
2. **Zero UI-Thread Filesystem Syscalls (`P1-8`):**
   - `grep -rn -E "canonicalize|\.exists\(\)" src/ui/app/`:
     ```text
     src/ui/app/actions.rs:929:                            .filter(|kfx_path| kfx_path.exists())
     src/ui/app/actions.rs:2071:        TaskStatus, canonicalize_path_fallback, collect_incoming_epub_paths,
     src/ui/app/actions.rs:2079:        let canonical_path = canonicalize_path_fallback(&path);
     src/ui/app/actions.rs:2102:        let canonical_path = canonicalize_path_fallback(&path);
     src/ui/app/actions.rs:3478:            let link_canon = canonicalize_path_fallback(&link_a);
     src/ui/app/actions.rs:3479:            assert_eq!(link_canon, canonicalize_path_fallback(&epub_a));
     src/ui/app/actions.rs:3588:            let link_canon = canonicalize_path_fallback(&link_a);
     ```
   - Line 929 (`kfx_path.exists()`) executes exclusively inside `cx.background_executor().spawn(async move { ... })` in `delete_file`; lines 2071–3588 are inside `#[cfg(test)] mod tests`.
   - Additional check `grep -rn -E "\.is_file\(\)|\.is_dir\(\)|\.metadata\(\)|symlink_metadata|read_dir" src/ui/app/`:
     ```text
     src/ui/app/actions.rs:354:    if !dir.is_dir() {
     ```
   - Line 354 is inside `spawn_file_manager`, which is called exclusively inside `cx.background_executor().spawn(async move { ... })` in `open_output_folder` (`actions.rs:2006`) and unit tests (`actions.rs:3052`).
   - **Result:** Zero synchronous filesystem syscalls on any UI-thread handler or render path.
3. **Zero Hard Sleeps in Tests:**
   - `grep -rn "thread::sleep" src/ tests/` returned only production watchdog/retry loops (`src/storage.rs:122`, `src/sync/transfer.rs:317,400`, `src/sync/device.rs:598`). Zero `std::thread::sleep` calls in any test.
4. **Installed Rust Targets Check:**
   - `rustup target list --installed`:
     ```text
     aarch64-linux-android
     wasm32-unknown-unknown
     x86_64-linux-android
     x86_64-unknown-linux-gnu
     ```
   - Neither `x86_64-pc-windows-gnu` nor `x86_64-pc-windows-msvc` is installed locally; Windows `#[cfg(windows)]` blocks were not cross-compiled on this host.

---

## 4. Files Modified During Phase 2 QA

- [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs) — Added edge-case assertions (`axes`, `-se` priority, non-`s` stems, `CD-ROMs`, `LED's`, `LEDs'`, `LEDS`, `APIs`, `"ide"`/`"Ide"`/`"ides"`/`"usbs"`, mid-sentence proper nouns).
- [word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs) — Added `test_word_wise_e2e_es_stemming_and_uppercase_plural_acronyms` covering scanner, `generate_from_book`, and SQLite `.kll` output.
- [storylines.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs) — Added `test_build_storylines_and_sections_rebuilds_index_when_endnotes_appended`.
- [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs) — Extended `test_prepare_writable_non_symlink_handles_missing_readonly_and_symlinks` for writable files and `0o000` directories.
- [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs) — Extended `test_gio_delete_validation_rejects_unsafe_uris_without_spawning_gio` for `gio://` scheme, non-GIO `allowed_root`, and `remove_gio_dir_recursive_safe` non-sidecar refusal.
- [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs) — Formatted via `cargo fmt --all`.
- [qa-fix-p1-dec8-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/qa/qa-fix-p1-dec8-review.md) — Created this Phase 2 QA report.
