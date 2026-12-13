# Phase 2 QA Verification Report: Dec 8 Multi-Model Review — P1 High Remediation (`P1-1` through `P1-8`)

- **Date:** 2026-12-13
- **Specification:** [spec-fix-p1-dec8-multimodel-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p1-dec8-multimodel-review.md)
- **Host Platform:** Linux (`x86_64-unknown-linux-gnu`)
- **Overall QA Verdict:** **PASS**

---

## 1. Regression Coverage Audit Summary

All newly added and updated regression tests across [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs), [sdr_fs.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs), [sdr.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs), [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs), [transfer.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs), [archive.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs), [epub/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs), [css.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs), and [sync_sanitize_tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/tests/sync_sanitize_tests.rs) were audited:

- **Zero hard sleeps in tests:** `grep -rnE "std::thread::sleep|thread::sleep"` across all `#[cfg(test)]` modules and `tests/` returned **0 matches** (the 3 matches in `src/storage.rs:327`, `src/sync/transfer.rs:355`, `src/sync/transfer.rs:405` are in production command watchdog polling / FAT settle delay).
- **Tempdir isolation:** Every filesystem test owns its temporary root via `tempfile::tempdir()` or `common::temp_dir()` and tolerates parallel test execution (relative-path tests isolate CWD inside a spawned child process).
- **Additional Edge-Case Regression Tests Added During QA:**
  1. [src/storage.rs#L2144-L2153](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L2144-L2153) (`test_symlink_helpers_and_atomic_write_safe`): Added dangling symlink leaf rejection directly against `write_bytes_local_safe`.
  2. [src/sync/transfer.rs#L1150-L1208](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L1150-L1208) (`test_gio_uri_kfx_sdr_and_thumbnail_targets_percent_encode_hash_and_percent`): Added deterministic verification of `mtp://` and `gio://` KFX, `.sdr`, `.system/thumbnails/thumbnail_*.jpg`, and `plan_sidecar_targets` `.kll`/`cover.jpg` percent-encoding for `#`, `%`, spaces, and UTF-8 titles (`%23`, `%25`, `%20`, `%C3%A9`) with `starts_with` containment checks.
  3. [tests/sync_sanitize_tests.rs#L358-L407](file:///home/drew/github/hwanjongyu/kfx_converter/tests/sync_sanitize_tests.rs#L358-L407) (`test_sync_to_device_preserves_hash_and_percent_titles_and_rejects_symlink_leaf`): Added public-API integration coverage for `KindleSync::sync_to_device` with `#`/`%` filenames and `KindleSync::write_bytes` symlinked-leaf rejection.
  4. [src/epub/archive.rs#L797-L855](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L797-L855) (`test_counted_zip_archive_catches_sub_threshold_spoofed_header_and_meters_stored_stream`): Added coverage for a 256 KiB deflate bomb with header `compressed_size` spoofed to `3_000` (header ratio `87.4:1 <= 100:1`, proving `CountingReader` defeats sub-threshold header spoofing) plus exact `total_compressed` metering on a valid `Stored` > 64 KiB entry (`128 KiB`).

---

## 2. Verification Summary Table (`P1-1` through `P1-8`)

| ID | Spec Requirement | Verifying Test(s) & Evidence | Status |
| :--- | :--- | :--- | :--- |
| **P1-1** | Anchor `is_mtp_path` strictly to `is_gio_uri` or verified Linux GVFS mounts (`/run/user/<uid>/gvfs/mtp:` / `$XDG_RUNTIME_DIR/gvfs/mtp:`); never fall back to `gio mkdir` on symlink rejection, file collision, or non-GVFS paths | [src/storage.rs#L1821-L1936](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L1821-L1936) (`test_is_mtp_path_unified_schemes`, `test_is_gvfs_mtp_path_with_validation`, `test_ensure_dir_exists_safe_no_gio_fallback_on_collisions_or_local_paths`), [src/enhancements/sdr.rs#L319-L409](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L319-L409) (`test_plan_sidecar_targets_case_insensitive_deduplication`) | **PASS** |
| **P1-2** | Move shared GIO URI helpers to `src/storage.rs` (`join_path_or_gio_uri`, `join_path_or_gio_uri_segments`); percent-encode all GIO URI joins in `sync/transfer.rs`, `sdr_fs.rs`, and `sync/catalog.rs` | [src/storage.rs#L1939-L1982](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L1939-L1982) (`test_join_path_or_gio_uri_and_segments`), [src/sdr_fs.rs#L327-L373](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs#L327-L373) (`test_plan_sidecar_targets_percent_encodes_gio_uris`), [src/sync/catalog.rs#L1464-L1502](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1464-L1502) (`test_encode_gio_uri_segment_and_case_preserving_sdr_resolution`), [src/sync/transfer.rs#L1115-L1208](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L1115-L1208) (`test_expected_sync_sdr_dir_and_gio_uri_encoding`, `test_gio_uri_kfx_sdr_and_thumbnail_targets_percent_encode_hash_and_percent`), [tests/sync_sanitize_tests.rs#L358-L407](file:///home/drew/github/hwanjongyu/kfx_converter/tests/sync_sanitize_tests.rs#L358-L407) | **PASS** |
| **P1-3** | Wrap `ZipArchive` readers with `CountingReader<R>` via `open_counted_zip_archive` and meter actual compressed stream bytes consumed per chunk in `read_bounded_stream` | [src/epub/archive.rs#L759-L855](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L759-L855) (`test_counted_zip_archive_rejects_spoofed_compressed_size_deflate_bomb`, `test_counted_zip_archive_catches_sub_threshold_spoofed_header_and_meters_stored_stream`), [src/epub/mod.rs#L3315-L3377](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L3315-L3377) (`test_epub_reader_counted_archive_rejects_spoofed_compressed_size_bomb`) | **PASS** |
| **P1-4** | Descriptor-anchored Unix `write_bytes_local_safe`/`write_staged_local_safe`, handle-based Windows `set_readonly_non_symlink`, full ancestor check for `delete_book_file_safe(None, ...)`, and `remove_dir_all_non_symlink` | [src/storage.rs#L1985-L2224](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L1985-L2224) (`test_remove_dir_all_non_symlink_behavior`, `test_symlink_helpers_and_atomic_write_safe` incl. live & dangling symlink leaves, `test_ensure_non_symlink_dir_rejects_symlink_grandparent_with_existing_child`, `test_write_bytes_local_safe_rejects_symlink_grandparent`, `test_reject_symlink_ancestors_chain_rejects_non_dir_ancestor`), [src/sync/catalog.rs#L1183-L1426](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1183-L1426) (`test_delete_book_file_safe_symlink_and_jail_hardening`, `test_delete_book_file_safe_none_root_rejects_symlinked_parent_dir`, `test_delete_book_file_safe_none_root_rejects_symlinked_grandparent_and_sdr_symlink`), [src/sync/transfer.rs#L829-L1112](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L829-L1112) (plus static review of `#[cfg(windows)]` at [src/storage.rs#L699-L918](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L699-L918)) | **PASS** (Windows FFI statically verified; see §4) |
| **P1-5** | Move XML/HTML entity unescaping to `src/util.rs`; remove `css` -> `epub` cycle while preserving `epub` re-exports | `grep -n "crate::epub" src/css.rs` (0 matches); [src/css.rs#L1897-L1920](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L1897-L1920) (`test_p2_16_extract_linked_stylesheets_head_only_and_skips_comments` verifies `<LINK REL="stylesheet" HREF="../Styles/a&amp;b.css">` -> `../Styles/a&b.css`); [src/epub/mod.rs#L2431-L2452](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L2431-L2452) | **PASS** |
| **P1-6** | Extract `src/media.rs` & `src/sdr_fs.rs`; zero `crate::enhancements` imports in `packager`/`validator`/`sync` production code; `pipeline.rs` uses `KindleSync::expected_sync_sdr_dir` & `SdrDeployer` | `grep -rn "crate::enhancements" src/packager/ src/validator/ src/sync/` (0 production matches; only `#[cfg(test)]` backward-compat re-export checks in `packager/tests/` and `validator/tests.rs`); `grep -n "sync::transfer" src/pipeline.rs` (0 matches); [tests/pipeline_tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/tests/pipeline_tests.rs) (`test_pipeline_device_subfolder_output_deploys_sdr_once_without_duplicate_copy`); [src/enhancements/sdr.rs#L55-L450](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L55-L450) | **PASS** |
| **P1-7** | Split `.github/workflows/release.yml` into isolated CLI (`kfx-conv`) and GUI (`kfx-studio`) feature-gated builds with `Cargo.toml`/`Cargo.lock` untouched | [release.yml#L133-L137](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml#L133-L137); `git diff Cargo.toml Cargo.lock` empty; verified local split builds `cargo test --locked --no-default-features --features cli` and `cargo check --locked --no-default-features --features gui` | **PASS** (Windows/macOS targets await CI; see §4) |
| **P1-8** | Preserve `asin = content_id.clone()` in `packager/core.rs`; align `resolve_asin` docstring in `packager/symbols.rs` and `docs/WORD_WISE.md` §7.1 | [src/packager/core.rs#L52-L56](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L52-L56), [src/packager/symbols.rs#L42-L67](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/symbols.rs#L42-L67), [docs/WORD_WISE.md#L216-L220](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L216-L220), [src/packager/tests/mod.rs#L13-L36](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/mod.rs#L13-L36) (`test_id_generators`) | **PASS** |

---

## 3. Full Verification Matrix (Post-Final-Edit Observed Outputs)

All commands below were executed on `2026-12-13` **after** all test edits and `cargo fmt`.

### 3.1 Formatting Check
```text
$ cargo fmt -- --check
(exit code 0, empty output)
```

### 3.2 Strict Clippy Lint Check
```text
$ cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
    Checking kfx-converter v0.1.3 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.26s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
(exit code 0)
```

### 3.3 Full Test Suite (`--all-features`)
```text
$ cargo test --locked --all-features
```
- **Exit Code:** `0`
- **Per-Binary Observed Counts:**
  - `src/lib.rs` (`kfx_converter` unit tests): **430 passed; 0 failed; 0 ignored** (10.97s)
  - `src/main.rs` (`kfx-conv` unit tests): **4 passed; 0 failed; 0 ignored** (0.00s)
  - `src/ui/main.rs` (`kfx-studio` unit tests): **56 passed; 0 failed; 0 ignored** (0.01s)
  - `tests/cli_tests.rs`: **24 passed; 0 failed; 0 ignored** (0.11s)
  - `tests/container_boundary_tests.rs`: **19 passed; 0 failed; 0 ignored** (0.00s)
  - `tests/pipeline_tests.rs`: **15 passed; 0 failed; 0 ignored** (0.24s)
  - `tests/sync_sanitize_tests.rs`: **11 passed; 0 failed; 0 ignored** (0.41s)
  - `tests/word_wise_quality_tests.rs`: **4 passed; 0 failed; 0 ignored** (0.03s)
  - `Doc-tests kfx_converter`: **0 passed; 0 failed; 0 ignored** (0.00s)
- **Total (`--all-features`):** **563 passed; 0 failed; 0 ignored**

### 3.4 Library Core Feature-Minimal Test (`--lib --no-default-features`)
```text
$ cargo test --locked --lib --no-default-features
```
- **Exit Code:** `0`
- **Per-Binary Observed Counts:**
  - `src/lib.rs` (`kfx_converter` unit tests): **430 passed; 0 failed; 0 ignored** (10.96s)

### 3.5 CLI Feature-Isolated Test (`--no-default-features --features cli`)
```text
$ cargo test --locked --no-default-features --features cli
```
- **Exit Code:** `0`
- **Per-Binary Observed Counts:**
  - `src/lib.rs` (`kfx_converter` unit tests): **430 passed; 0 failed; 0 ignored** (11.76s)
  - `src/main.rs` (`kfx-conv` unit tests): **4 passed; 0 failed; 0 ignored** (0.00s)
  - `tests/cli_tests.rs`: **24 passed; 0 failed; 0 ignored** (0.10s)
  - `tests/container_boundary_tests.rs`: **19 passed; 0 failed; 0 ignored** (0.00s)
  - `tests/pipeline_tests.rs`: **15 passed; 0 failed; 0 ignored** (0.25s)
  - `tests/sync_sanitize_tests.rs`: **11 passed; 0 failed; 0 ignored** (0.41s)
  - `tests/word_wise_quality_tests.rs`: **4 passed; 0 failed; 0 ignored** (0.03s)
  - `Doc-tests kfx_converter`: **0 passed; 0 failed; 0 ignored** (0.00s)
- **Total (`--features cli`):** **507 passed; 0 failed; 0 ignored**

### 3.6 GUI Feature-Isolated Check (`--no-default-features --features gui`)
```text
$ cargo check --locked --no-default-features --features gui
    Checking kfx-converter v0.1.3 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.84s
(exit code 0)
```

### 3.7 Documentation Build (`RUSTDOCFLAGS="-D warnings"`)
```text
$ RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features
 Documenting kfx-converter v0.1.3 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.97s
   Generated /home/drew/github/hwanjongyu/kfx_converter/target/doc/kfx_converter/index.html and 2 other files
(exit code 0)
```

### 3.8 Boundary & Dependency Guard Checks
```text
$ grep -n "crate::epub" src/css.rs
(0 matches)

$ grep -rn "crate::enhancements" src/packager/ src/validator/ src/sync/
(0 production matches; only #[cfg(test)] compatibility assertions in src/packager/tests/resources.rs, src/packager/tests/links_and_navigation.rs, and src/validator/tests.rs)

$ grep -n "sync::transfer" src/pipeline.rs
(0 matches)

$ git diff Cargo.toml Cargo.lock
(empty diff)
```

---

## 4. Platform Scope Note

- **Windows `#[cfg(windows)]` handle FFI & macOS / Windows release builds:** This verification was executed on a Linux host (`x86_64-unknown-linux-gnu`). Accordingly, the Windows `#[cfg(windows)]` kernel32 handle FFI (`CreateFileW` with `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`, `GetFileInformationByHandleEx`, `SetFileInformationByHandle`, `CloseHandle`, and `WinHandleGuard` in [src/storage.rs#L699-L918](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L699-L918)) and the Windows/macOS release build matrix steps in [.github/workflows/release.yml#L133-L155](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml#L133-L155) were verified statically on this Linux host and await CI matrix execution on Windows and macOS runners.

---

## 5. Final Verdict

**PASS** — All 8 P1 items (`P1-1` through `P1-8`) have deterministic test coverage without hard sleeps, zero Clippy/rustdoc warnings, clean module boundaries, untouched `Cargo.toml`/`Cargo.lock`, and 100% passing test runs across `--all-features` (**563/563**), `--lib --no-default-features` (**430/430**), and `--no-default-features --features cli` (**507/507**).
