# QA Verification Report: Dec 8 Multi-Model Review — P3 Low Remediation & P2 Residual Polish (`P3-1` through `P3-8`)

**Status:** PASS  
**Date:** 2026-12-14  
**Specification:** [spec-fix-p3-dec8-multimodel-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p3-dec8-multimodel-review.md)  
**Scope:** Full regression coverage audit, deterministic edge-case test additions, static boundary/hygiene checks, and complete verification matrix for `P3-1` through `P3-8` on Linux host (`x86_64-unknown-linux-gnu`).

---

## 1. Per-Item Verification Matrix (`P3-1` through `P3-8`)

| ID | Target Files | Spec Requirement Verification | Test(s) / Checks | Status |
|----|--------------|-------------------------------|------------------|--------|
| **P3-1** | [container.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L143-L290) | `KfxContainer::open` uses `IonReader::with_max_nodes(&ci_bytes, 1024)`, calls `reader.skip_nop_pads_to_end()`, and rejects `!reader.is_empty()` (`"Trailing non-NOP bytes in ContainerInfo"`). When `explicit_index_tab_len` (`$414`) is `None`, `(info_offset as u64) < index_tab_offset` (including `info_length == 0` with `info_offset < 18`) returns `ContainerError::CorruptedHeader` via `usize::try_from`. | `container::tests::test_container_info_trailing_bytes_and_inverted_offsets` ([container.rs:1131](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L1131)); `test_container_info_trailing_bytes_and_inverted_offsets_boundary` ([container_boundary_tests.rs:670](file:///home/drew/github/hwanjongyu/kfx_converter/tests/container_boundary_tests.rs#L670)) | **PASS** |
| **P3-2** | [ion.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1014-L1077) | `IonReader::decode_value_bounded` (`0x5` Decimal) widens mantissa decoding from `i64` (9 bytes) to `i128` via `u128` magnitude + sign (up to 17 bytes when `(mantissa_bytes[0] & 0x7F) == 0`, exact `i128::MIN` = $-2^{127}$ accepted, $+2^{127}$ / $-(2^{127}+1)$ / 18-byte mantissas rejected), preserving `-0d0` formatting and `shift <= 64` / `exp <= 1000` bounds. `0x2`/`0x3` integer bounds remain untouched. | `ion::tests::test_ion_decimal_i64_min_roundtrip_and_9byte_bounds` ([ion.rs:1754](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1754)), `ion::tests::test_write_decimal_high_precision_and_large_exponents_roundtrip` ([ion.rs:1959](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1959)), `test_ion_decimal_i128_roundtrip_and_overflow_bounds` ([container_boundary_tests.rs:720](file:///home/drew/github/hwanjongyu/kfx_converter/tests/container_boundary_tests.rs#L720)), `ion::tests::test_ion_integer_and_decimal_overflow_no_clamping` | **PASS** |
| **P3-3** | [transfer.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L105-L180), [device.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1286-L1290) | `sync_to_device` auto-creates `documents/` via `run_gio_mkdir_with_timeout` (GIO), `ensure_dir_exists_safe` (GVFS MTP), or `ensure_non_symlink_dir` (local UMS) **only** when `has_verified_kindle_system_dir(device_root)` finds a non-symlink `system` or `.system` directory; bare directories and symlinked `system/` return `SyncError::DeviceNotFound`. `detect_device_info_with_override` uses `!total_gb.is_finite() \|\| total_gb <= 0.001`. | `test_sync_to_device_auto_creates_documents_when_system_dir_present` ([sync_sanitize_tests.rs:165](file:///home/drew/github/hwanjongyu/kfx_converter/tests/sync_sanitize_tests.rs#L165)), `test_sync_to_device_rejects_symlinked_system_dir_when_documents_missing` ([sync_sanitize_tests.rs:194](file:///home/drew/github/hwanjongyu/kfx_converter/tests/sync_sanitize_tests.rs#L194)), `test_sync_to_device_missing_documents_dir_returns_error`, `test_detect_device_info_env_var_override` | **PASS** |
| **P3-4** | [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L467-L493), [sdr_fs.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs#L243-L315), [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L10-L12) | `GioEntryKind` and `parse_gio_list_line` relocated to Level-0 `src/storage.rs` and imported into `src/sync/catalog.rs` and `src/sdr_fs.rs`. `purge_stale_kll_gio` validates GIO URI prefixes before spawning `gio`, respects `lock_mtp` (`DEVICE_SYNC_LOCK`) to prevent recursive deadlock, and removes `.kll` regular files. `deploy_sdr_inner` routes `is_gio_uri` to `purge_stale_kll_gio` and `is_mtp_path` (GVFS) / local UMS to `purge_stale_kll_non_symlink`. Zero `crate::sync` imports in `src/sdr_fs.rs`. | `sdr_fs::tests::test_purge_stale_kll_validation_and_local_cleanup` ([sdr_fs.rs:430](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs#L430)), `storage::tests::test_parse_gio_list_line_edge_cases` ([storage.rs:2383](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L2383)), `sync::catalog::tests::test_parse_gio_list_line` ([catalog.rs:1343](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1343)), `grep -rn "crate::sync" src/sdr_fs.rs` (0 matches) | **PASS** |
| **P3-5** | [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L285-L390), [state.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L148-L157), [state.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L553-L736) | `DeviceRefreshGuard` and `EjectGuard` provide RAII `Drop` + `disarm()` rollback across `refresh_device_internal` / `eject_device`. `apply_empty_incoming_path_feedback` surfaces non-error `status_message` for symlinks, empty folders, and non-EPUB files without clobbering active drop/batch work. `matching_folder_item_indices` & `apply_conversion_outcome_to_state` propagate `InQueue`, `Processing`, `OnDevice`, `ConvertedLocal`, `Error`, and `Cancelled` across all duplicate `canonical_path` siblings. `spawn_file_manager` strips `\\?\` via `strip_windows_extended_prefix` after `symlink_metadata(&canon)` on Windows. | `app::actions::tests::test_device_refresh_guard_and_eject_guard_raii_drop_semantics` ([actions_tests.rs:2184](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions_tests.rs#L2184)), `app::actions::tests::test_apply_empty_incoming_path_feedback_and_active_guard` ([actions_tests.rs:1997](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions_tests.rs#L1997)), `app::actions::tests::test_duplicate_canonical_folder_items_transition_together` ([actions_tests.rs:2046](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions_tests.rs#L2046)), `state::tests::test_strip_windows_extended_prefix_handles_unc_and_drive_paths` | **PASS** |
| **P3-6** | [word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L167-L212) | `WordWiseBuilder::normalize_lang` restricts the primary tag to `1..=16` ASCII-alphanumeric bytes (defaulting invalid/traversal/NUL/non-ASCII/oversized inputs to `"en"`). `WordWiseBuilder::get_kll_filename` sanitizes `asin` via `crate::storage::sanitize_asin`. | `enhancements::word_wise::tests::test_word_wise_normalize_lang_and_get_kll_filename_sanitization` ([word_wise_tests.rs:2242](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise_tests.rs#L2242)) | **PASS** |
| **P3-7** | [.github/workflows/release.yml](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml#L146-L206), [metadata.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/metadata.rs#L657-L659), [converter.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/converter.rs), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs), [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs), [packager/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/mod.rs), [epub/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs), [sync/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/mod.rs) | `release.yml` validates non-empty executable `kfx-studio` (Unix) and `"MZ"` PE header `kfx-studio.exe` (Windows) + archive contents (`tar -tzf` / `ZipFile::OpenRead`) without launching GUI headlessly. `$538 max_id` computes exact `max_sym.max(max_eid) as i64` without `+2` overshoot. Dead `p_class`, `process_epub_file`, and all 19 redundant `#[allow(dead_code)]` attributes in `src/storage.rs` removed (0 matches). Internal `packager`, `epub`, and `sync` submodules narrowed to `pub(crate) mod` with all public facades & docs intact. | `packager::tests::styles_and_metadata::test_document_data_max_id_matches_exact_highest_allocated_id` ([styles_and_metadata.rs:1291](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L1291)); `cargo clippy --locked --lib --no-default-features -- -D warnings`; `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`; `cargo test --locked --all-features`; `release.yml` static workflow inspection (see Platform Scope Note) | **PASS** |
| **P3-8** | [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1137-L2238), [YELLOWJACKET.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/YELLOWJACKET.md#L102) | `self.flush_open_ruby(...)` called before span flushes at all 4 parser sites (`ul`/`ol` at L2194, overflow `li` at L2238, `handle_start_inside_cell_non_inline` at L1902, `handle_void_img` cell/non-cell at L1137 & L1227). `YELLOWJACKET.md` L102 reads `350 PIDs / Amazon Location` and L253 reads `symbolic $ion_symbol_table entry, emitted iff links exist`. | `epub::xhtml::tests::test_unclosed_ruby_flushes_before_list_overflow_cell_and_img_boundaries` ([xhtml/tests.rs:2012](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/tests.rs#L2012)); direct inspection of [YELLOWJACKET.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/YELLOWJACKET.md#L102) & [L253](file:///home/drew/github/hwanjongyu/kfx_converter/docs/YELLOWJACKET.md#L253) | **PASS** |

---

## 2. QA Regression Coverage Audit & Edge-Case Additions

1. **RAII Guard Drop Coverage (`P3-5`):**
   - Updated `DeviceRefreshGuard` and `EjectGuard` in [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L279-L390) with `rollback_refresh_guard` / `rollback_eject_guard` and a `#[cfg(test)]` `GuardTarget::Test` constructor (`new_for_test`).
   - Added `test_device_refresh_guard_and_eject_guard_raii_drop_semantics` in [actions_tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions_tests.rs#L2184-L2244), verifying armed early drop rollback, stale-generation non-interference, `disarm()` no-op behavior for `DeviceRefreshGuard`, and armed/disarmed `EjectGuard` drop behavior.
2. **Integration Parity for `P3-1` & `P3-2`:**
   - Added `test_container_info_trailing_bytes_and_inverted_offsets_boundary` and `test_ion_decimal_i128_roundtrip_and_overflow_bounds` in [container_boundary_tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/tests/container_boundary_tests.rs#L670-L748) using `common::temp_dir()`.
3. **`parse_gio_list_line` Direct Coverage in Level-0 `storage.rs` (`P3-4`):**
   - Added `test_parse_gio_list_line_edge_cases` in [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L2383-L2405), testing `(regular)`, `(directory)`, `(symlink)` -> `Other`, CRLF/LF trimming, tab-containing names (`rsplitn(3, '\t')`), invalid numeric size fallback to `0`, and empty/malformed lines.
4. **Deadlock-Free `deploy_sdr_unlocked` Assertion (`P3-4`):**
   - Extended `test_purge_stale_kll_validation_and_local_cleanup` in [sdr_fs.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs#L462-L475) to hold `DEVICE_SYNC_LOCK` on the calling thread while invoking `deploy_sdr_unlocked(..., None, ...)` and asserting stale `.kll` removal.
5. **Static Sleep & Tempdir Isolation Audit:**
   - `grep -rn "thread::sleep" src/ tests/` returned 4 matches, all in production retry/settle loops strictly before `#[cfg(test)]`:
     - `src/storage.rs:324` (`#[cfg(test)]` starts at line `1827`)
     - `src/sync/transfer.rs:399, 455` (`#[cfg(test)]` starts at line `491`)
     - `src/sync/device.rs:598` (`#[cfg(test)]` starts at line `1406`)
   - **Zero** `std::thread::sleep` calls exist in any unit or integration test (`src/` test modules or `tests/`).
   - **Zero** hardcoded `"/tmp"` paths exist in `tests/`; all filesystem tests own isolated `tempfile::tempdir()`, `tempfile::NamedTempFile`, or `common::temp_dir()` sandboxes.

---

## 3. Full Verification Matrix (Post-Final-Edit Observed Outputs)

All commands below were executed **after** all test additions:

### 3.1 Formatting, Clippy, and Rustdoc
```text
$ cargo fmt -- --check
(exit code 0, no diff)

$ cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    Checking kfx-converter v0.1.3 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.65s
(exit code 0; zero crate/clippy warnings; only upstream proc-macro-error2 v2.0.1 future-incompat notice from gpui)

$ cargo clippy --locked --lib --no-default-features -- -D warnings
    Checking kfx-converter v0.1.3 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.09s
(exit code 0)

$ RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features
 Documenting kfx-converter v0.1.3 (/home/drew/github/hwanjongyu/kfx_converter)
    Checking kfx-converter v0.1.3 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.38s
   Generated /home/drew/github/hwanjongyu/kfx_converter/target/doc/kfx_converter/index.html and 2 other files
(exit code 0)
```

### 3.2 `cargo test --locked --all-features`
```text
$ cargo test --locked --all-features
(exit code 0)
- unittests src/lib.rs:                    445 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.95s
- unittests src/main.rs (kfx-conv):         4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
- unittests src/ui/main.rs (kfx-studio):   60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
- tests/cli_tests.rs:                      25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.26s
- tests/container_boundary_tests.rs:       21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
- tests/pipeline_tests.rs:                 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.07s
- tests/sync_sanitize_tests.rs:            13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
- tests/word_wise_quality_tests.rs:         4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
- Doc-tests kfx_converter:                  0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
Total: 587 passed, 0 failed, 0 ignored.
```

### 3.3 Feature-Matrix Tests (`--no-default-features`, `--features cli`, `--features gui`)
```text
$ cargo test --locked --lib --no-default-features
(exit code 0)
- unittests src/lib.rs:                    445 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.23s

$ cargo test --locked --no-default-features --features cli
(exit code 0)
- unittests src/lib.rs:                    445 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.20s
- unittests src/main.rs (kfx-conv):         4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
- tests/cli_tests.rs:                      25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
- tests/container_boundary_tests.rs:       21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
- tests/pipeline_tests.rs:                 15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
- tests/sync_sanitize_tests.rs:            13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
- tests/word_wise_quality_tests.rs:         4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
- Doc-tests kfx_converter:                  0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
Total: 527 passed, 0 failed, 0 ignored.

$ cargo test --locked --no-default-features --features gui --bin kfx-studio
(exit code 0)
- unittests src/ui/main.rs (kfx-studio):   60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
```

### 3.4 Boundary & Dependency Hygiene Checks
```text
$ git diff -- Cargo.toml Cargo.lock
(exit code 0, empty output — zero manifest or lockfile modifications)

$ grep -rn "crate::sync" src/sdr_fs.rs
(exit code 1, no matches — Level-1 isolation preserved)

$ grep -rn "p_class\|process_epub_file" src/ tests/
(exit code 1, no matches)

$ grep -rn "allow(dead_code)" src/storage.rs
(exit code 1, no matches)
```

---

## 4. Platform Scope Note

- All build, lint, doc, and unit/integration test runs above were executed on the **Linux host** (`x86_64-unknown-linux-gnu`).
- Windows-specific `#[cfg(windows)]` code paths (such as `strip_windows_extended_prefix` inside `spawn_file_manager` in `P3-5`; note that `strip_windows_extended_prefix` itself is `#[cfg(any(windows, test))]` and directly unit-tested on Linux) and **GitHub Actions** CI steps in [.github/workflows/release.yml](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml) (macOS and Windows runner builds, PowerShell PE header check on `kfx-studio.exe`, and `.zip`/`.tar.gz` artifact verification) were verified by static code/workflow inspection locally and remain pending live runner execution on GitHub Actions Windows/macOS runners.

---

## 5. Overall QA Verdict

**PASS** — All 8 remediation items (`P3-1` through `P3-8`) meet every requirement in [spec-fix-p3-dec8-multimodel-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p3-dec8-multimodel-review.md), zero `std::thread::sleep` calls or unsanitized tempdir leaks exist in tests, and the full verification matrix (`fmt`, `clippy`, `doc`, `--all-features`, `--lib --no-default-features`, `--features cli`, `--features gui --bin kfx-studio`, and boundary checks) passed cleanly after the final edit.
