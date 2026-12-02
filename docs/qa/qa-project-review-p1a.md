# Wave P1-A QA Verification Report (`kfx-converter`)

- **Report Path:** `docs/qa/qa-project-review-p1a.md`
- **Specification Reference:** `docs/specs/spec-project-review-remediation.md` (§2, §3 Wave P1-A `P1-A1` .. `P1-A7`, and §5 Verification Matrix)
- **Role:** `test-automation-engineer`
- **Host Target:** Linux (`x86_64-unknown-linux-gnu`)
- **Overall Wave P1-A Gate Status:** **PASS** (All 6 Verification Matrix commands exited `0` after final edit; 467 total tests passed with 0 failures, 0 ignored, and 0 crate warnings)

---

## 1. Per-Item Verification Status (`P1-A1` .. `P1-A7`)

| Item | Scope & Files | Deterministic Tests Verified / Added | Outcome | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **`P1-A1`** | Linux VFAT `EPERM` owner-write bit (`0o200`) & symlink-safe overwrite prep (`src/storage.rs`, `src/sync/transfer.rs`) | `storage::tests::test_set_readonly_false_only_sets_owner_write_bit_on_unix`<br>`storage::tests::test_prepare_writable_non_symlink_handles_missing_readonly_and_symlinks` *(added by QA)*<br>`storage::tests::test_symlink_helpers_and_atomic_write_safe` | **PASS** | `set_readonly_non_symlink` sets `mode \| 0o200` on Unix (`0o444` -> `0o644`, never `0o666`). `prepare_writable_non_symlink` returns `Ok(())` on `NotFound` and non-symlink regular files rejecting `open` with `PermissionDenied`, while rejecting symlinks (`ELOOP` -> `PermissionDenied`). |
| **`P1-A2`** | Write-probe replacing `docs_meta.permissions().readonly()` (`src/sync/transfer.rs`, `tests/sync_sanitize_tests.rs`) | `tests/sync_sanitize_tests.rs::test_sync_to_device_read_only_mount_detection` (`#[cfg(unix)]`)<br>`tests/sync_sanitize_tests.rs::test_sync_to_device_windows_readonly_dir_attr_does_not_block` (`#[cfg(windows)]`, statically verified) | **PASS** | `sync_to_device` skips local `statvfs`/tempfile probe for MTP paths (`is_mtp_path(&docs_dir)`), retains `ST_RDONLY` check on Unix, and probes writability via `tempfile::Builder::new().prefix(".kfx_probe.").tempfile_in(&docs_dir)` catching `PermissionDenied`, `ReadOnlyFilesystem`, and `EROFS`. |
| **`P1-A3`** | GVFS MTP USB-bus discovery, locked mount filtering, `mtp://`/`gio://` URIs, & lock-free `scan_device_files` (`src/storage.rs`, `src/sync/device.rs`, `src/sync/catalog.rs`, `src/sync/transfer.rs`) | `sync::device::tests::test_gvfs_mtp_usb_bus_name_matching_and_locked_mount_filtering`<br>`sync::catalog::tests::test_parse_gio_list_line`<br>`sync::catalog::tests::test_scan_device_files_does_not_block_on_device_sync_lock` *(added by QA)*<br>`storage::tests::test_is_mtp_path_unified_schemes` *(extended with `is_gio_uri` checks by QA)* | **PASS** | `detect_gvfs_mtp_kindle_in_dir` accepts `mtp:host=%5Busb...` when `Internal Storage/documents` exists with `usb_kindle_present` or `system/`, and skips locked mounts lacking `documents/`. `scan_device_files` no longer acquires `DEVICE_SYNC_LOCK` (proven by same-thread test holding `DEVICE_SYNC_LOCK`) and routes `is_gio_uri` via `run_gio_info_with_timeout` / `run_gio_list_long_with_timeout`. |
| **`P1-A4`** | Safe delete on read-only targets, Linux MTP `syncfs` `EIO`, non-UTF-8 MTP root slicing, Windows partial eject, & sidecar/filename sanitization (`src/sync/catalog.rs`, `src/sync/device.rs`, `src/storage.rs`, `src/sync/sanitize.rs`, `tests/sync_sanitize_tests.rs`) | `tests/sync_sanitize_tests.rs::test_delete_book_file_safe_removes_readonly_kfx_and_sdr_files` *(extended to mark `.sdr/sub` read-only on Unix by QA)*<br>`sync::device::tests::test_mtp_mount_root_extraction_non_utf8_safe`<br>`storage::tests::test_sanitize_sidecar_stem_byte_limit_and_dos_reserved` *(extended with `. .hidden` & `.CON` by QA)*<br>`sync::sanitize::tests::test_sanitize_asin_basic` | **PASS** | `delete_book_file_safe` clears read-only on `.kfx`/`.part` and recursively clears non-symlink entries & subdirs in `.sdr` while propagating `remove_dir_all` errors (except `NotFound`). `flush_device_root_syncfs` skips MTP paths and tolerates `EIO`/`EOPNOTSUPP`. `extract_mtp_mount_root` uses `Path::file_name()`/`parent()` safely on non-UTF-8 `OsStr`. `sanitize_sidecar_stem` caps `<= 64` chars and `<= 128` bytes + `id_` DOS guard; `sanitize_filename` strips leading `.` (`".hidden"` -> `"hidden"`, `".CON"` -> `"book_CON"`). |
| **`P1-A5`** | `TaskOrigin::Batch(u64) \| Drop` eliminating `cancel_batch_state` vs `spawn_drop_workers` race (`src/ui/state.rs`, `src/ui/app/actions.rs`) | `app::actions::tests::test_cancel_batch_does_not_cancel_popped_drop_task` | **PASS** | `ConversionTask.origin` tags `TaskOrigin::Batch(run_generation)` vs `TaskOrigin::Drop`. `cancel_batch_state` filters strictly on `t.status == TaskStatus::Queued && t.origin == TaskOrigin::Batch(active_gen)`, leaving popped `TaskOrigin::Drop` tasks untouched in `TaskStatus::Queued`. |
| **`P1-A6`** | RAII `Drop` guards, `active_conversion_paths` cross-queue deduplication, & `spawn_drop_workers` entity-dropped exit (`src/ui/app/actions.rs`, `src/ui/app/mod.rs`) | `app::actions::tests::test_duplicate_inflight_path_deduplicated_across_batch_and_drop` *(extended with `Failed` & `Finished` cleanup assertions by QA)* | **PASS** | `try_prepare_batch_run`, `try_prepare_single_convert`, and `enqueue_drop_jobs_state` deduplicate normalized paths via `active_conversion_paths`; `apply_conversion_outcome` removes paths on `Cancelled`, `Failed`, and `Finished`. `BatchWorkerGuard`, `DropWorkerGuard`, `ActiveTaskGuard`, `DropJobGuard`, and `DeleteGuard` disarm on normal path and clean counters/tasks on early drop; `spawn_drop_workers` breaks on `this.update(...).is_err()`. |
| **`P1-A7`** | Refresh/delete sync, `pending_manual_refresh` coalescing, `select_folder` guard, `spawn_file_manager` reaping, `\\?\UNC\` handling, & UI scrollbar/delete column polish (`src/ui/app/{actions,components,kindle_explorer,mod}.rs`, `src/ui/state.rs`) | `app::actions::tests::test_select_folder_guard_preserves_current_folder_during_batch`<br>`app::actions::tests::test_sync_bumps_device_refresh_generation_rejecting_stale_refresh`<br>`app::actions::tests::test_manual_refresh_coalescing_and_eject_clears_pending_refresh` *(added by QA)*<br>`app::actions::tests::test_delete_updates_folder_item_status_from_on_device`<br>`state::tests::test_strip_windows_extended_prefix_handles_unc_and_drive_paths` | **PASS** | `select_folder` checks `can_start_folder_rescan()` before mutating `current_folder`. Sync and delete bump `device_refresh_generation`, rejecting stale refreshes; `pending_manual_refresh` coalesces manual refreshes (`clear_status=true`) while ignoring tab-switch auto-refreshes (`clear_status=false`) and is cleared on eject. `apply_device_delete_success` updates `folder_state.items` (`OnDevice` -> `ConvertedLocal`/`Unconverted`) and `device`. `spawn_file_manager` reaps via `std::thread::spawn` + `child.wait()`. `components.rs` + `mod.rs` handle root-level scrollbar drag; `kindle_explorer.rs` widens delete cell to `px(68.0)`. |

---

## 2. QA Test Additions & `sanitize_asin` Audit

1. **`src/storage.rs` (`test_is_mtp_path_unified_schemes` & `test_prepare_writable_non_symlink_handles_missing_readonly_and_symlinks` & `test_sanitize_sidecar_stem_byte_limit_and_dos_reserved`):**
   - Verified `is_gio_uri` distinguishes `mtp://`/`gio://` URIs from `/gvfs/mtp:` mounts.
   - Added deterministic coverage for `prepare_writable_non_symlink` on missing destinations (`Ok(())`), read-only files (`0o444` -> `0o644`), `0o000` files rejecting `open` (`Ok(())` for non-symlink regular file), and symlinks (`PermissionDenied`).
   - Added edge-case assertions `sanitize_filename(". .hidden") == "hidden"` and `sanitize_filename(".CON") == "book_CON"`.
2. **`src/sync/catalog.rs` (`test_scan_device_files_does_not_block_on_device_sync_lock`):**
   - Acquires `DEVICE_SYNC_LOCK` on the test thread and invokes `scan_device_files(&docs_dir)` on the same thread (deterministic proof of lock-free read-only scan with `.part` filtering and zero hard sleeps).
3. **`tests/sync_sanitize_tests.rs` (`test_delete_book_file_safe_removes_readonly_kfx_and_sdr_files`):**
   - Extended under `#[cfg(unix)]` to mark `nested_sdr_dir` read-only (`0o555`) in addition to the `.kfx`, `.part`, `cover.jpg`, and `thumb.jpg` files, verifying `clear_readonly_recursive_non_symlink` clears directory read-only bits before `remove_dir_all`.
4. **`src/ui/app/actions.rs` (`test_duplicate_inflight_path_deduplicated_across_batch_and_drop` & `test_manual_refresh_coalescing_and_eject_clears_pending_refresh`):**
   - Extended deduplication test to verify `active_conversion_paths` is cleared on `ConversionOutcome::Failed` and `ConversionOutcome::Finished` (not only `Cancelled`), and added deterministic state-machine test verifying `pending_manual_refresh` coalescing and cleanup on `try_begin_eject()`.
5. **Audit of `src/sync/sanitize.rs::test_sanitize_asin_basic`:**
   - Verified that `test_sanitize_asin_basic` was updated solely because `"가".repeat(100)` consists of 3-byte UTF-8 characters: capping `sanitize_sidecar_stem` to `<= 128` bytes (`P1-A4`) yields 42 characters (`126` bytes) rather than 64 characters (`192` bytes). The test preserves `assert_eq!(KindleSync::sanitize_asin(&long_ascii).chars().count(), 64)`, traversal stripping (`"../../root/key"` -> `"rootkey"`), and empty fallback (`"UNKNOWN_ASIN"`), so ASIN validation was not relaxed.

---

## 3. Exact Verification Matrix Command Results (Post-Final-Edit)

All 6 Verification Matrix commands were executed **after** the final test edit, with zero edits thereafter.

### 3.1 `cargo fmt -- --check`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:** *(empty stdout/stderr)*

### 3.2 `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.40s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.3 `cargo test --locked --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Test Target Counts (Total: 467 passed; 0 failed; 0 ignored):**
  - `src/lib.rs` (`kfx_converter`): **350 passed; 0 failed; 0 ignored** (`26.98s`)
  - `src/main.rs` (`kfx-conv`): **2 passed; 0 failed; 0 ignored** (`0.00s`)
  - `src/ui/main.rs` (`kfx-studio`): **53 passed; 0 failed; 0 ignored** (`0.01s`)
  - `tests/cli_tests.rs`: **19 passed; 0 failed; 0 ignored** (`0.23s`)
  - `tests/container_boundary_tests.rs`: **19 passed; 0 failed; 0 ignored** (`0.00s`)
  - `tests/pipeline_tests.rs`: **14 passed; 0 failed; 0 ignored** (`0.31s`)
  - `tests/sync_sanitize_tests.rs`: **10 passed; 0 failed; 0 ignored** (`0.00s`)
  - `Doc-tests kfx_converter`: **0 passed; 0 failed; 0 ignored** (`0.00s`)

### 3.4 `cargo test --locked --lib --no-default-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output Summary:**
```text
   Compiling kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 5.51s
     Running unittests src/lib.rs (target/debug/deps/kfx_converter-d36cd9d9ab182ff7)
...
test result: ok. 350 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.04s
```

### 3.5 `cargo check --locked --no-default-features --features gui`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.90s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.6 `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
 Documenting kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.11s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
   Generated /home/drew/github/hwanjongyu/kfx_converter/target/doc/kfx_converter/index.html and 2 other files
```

### 3.7 Line-Ending Check
- **CRLF check across all 11 modified files:** `0` files contain `\r\n`.

---

## 4. Candid Platform & Runtime Scope Notes (For `reality-checker`)

1. **Windows-only paths (`P1-A2`, `P1-A4`):** `tests/sync_sanitize_tests.rs::test_sync_to_device_windows_readonly_dir_attr_does_not_block`, `src/sync/device.rs::windows_eject_volume` (`ERROR_INVALID_FUNCTION` / `ERROR_NOT_SUPPORTED`), and `#[cfg(not(unix))]` in `src/storage.rs::set_readonly_non_symlink` are `#[cfg(windows)]` / `#[cfg(not(unix))]`-gated and verified by static inspection on this Linux host (not executed natively on Windows).
2. **Live `gio` / MTP hardware (`P1-A3`):** `run_gio_info_with_timeout`, `run_gio_list_long_with_timeout`, and `scan_gio_uri_recursive` are verified via compilation, `is_gio_uri`, `parse_gio_list_line`, and `detect_gvfs_mtp_kindle_in_dir`; live `gio` subprocess execution requires an attached MTP device and GVFS daemon.
3. **GPUI async `Drop` guards (`P1-A6`):** State cleanup handlers (`apply_conversion_outcome`, `finish_batch_worker`, `finish_active_batch_task`, `finish_drop_worker`) and deduplication/guard invariants are verified by `kfx-studio` unit tests and static inspection; GPUI window/executor cancellation timing is not run in a live headless window harness.
