# Wave P0 QA Verification Report (`kfx-converter`)

- **Report Path:** `docs/qa/qa-project-review-p0.md`
- **Specification Reference:** `docs/specs/spec-project-review-remediation.md` (Wave P0: `P0-1` .. `P0-7` and §5 Verification Matrix)
- **Role:** `test-automation-engineer`
- **Overall Wave P0 Gate Status (Attempt 2):** **PASS** (All 6 Verification Matrix checks + `.github/workflows/release.yml` YAML & CRLF validation exited `0` with zero failures and zero crate warnings)

---

## 1. Per-Item Verification Status (`P0-1` .. `P0-7`) — Attempt 2

| Item | Scope & Files | Deterministic Tests Verified / Added | Outcome | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **`P0-1`** | Symlink ancestor traversal bypass (`src/storage.rs`, `src/pipeline.rs`) | `storage::tests::test_symlink_helpers_and_atomic_write_safe`<br>`storage::tests::test_ensure_non_symlink_dir_rejects_symlink_grandparent_with_existing_child`<br>`storage::tests::test_write_bytes_local_safe_rejects_symlink_grandparent`<br>`storage::tests::test_reject_symlink_ancestors_chain_rejects_non_dir_ancestor` *(added by QA)*<br>`pipeline::tests::test_conversion_log_rejects_symlinks_for_file_backup_and_parent` | **PASS** | Rejects symlinked grandparents with existing children, non-dir regular-file ancestors (`AlreadyExists`), and permits `Path::new(".")`. |
| **`P0-2`** | Bounded `ENTY` Ion header & `IonReader` node budget (`src/container.rs`, `src/ion.rs`) | `container::tests::test_read_chunk_rejects_oversized_enty_header`<br>`container::tests::test_read_chunk_rejects_enty_header_node_budget_and_trailing_bytes` *(added by QA)*<br>`ion::tests::test_ion_reader_enforces_max_nodes_budget`<br>`tests/container_boundary_tests.rs::test_container_read_chunk_enty_header_validated_before_payload_alloc` | **PASS** | `src/container.rs:367-379` checks `header_len > chunk_len` before `header_len > MAX_ENTY_HEADER_LEN` (both before allocation). All unit and integration boundary tests pass. |
| **`P0-3`** | Sub-1 MiB zip-bomb ratio checks & unused `font/*`/`svg` skipping (`src/epub/archive.rs`, `src/epub/mod.rs`, `src/ir.rs`) | `epub::archive::tests::test_p2_16_read_entry_bytes_rejects_zero_compressed_size_over_1mib`<br>`epub::archive::tests::test_read_bounded_stream_rejects_sub_1mib_high_ratio_and_aggregate_budget` *(added by QA)*<br>`epub::tests::test_sub_1mib_multi_entry_zip_bomb_rejected`<br>`epub::tests::test_unused_font_and_svg_not_loaded_into_resources`<br>`ir::tests::test_wave1_ir_helpers_utf16_raster_cover_and_uri_controls` | **PASS** | Covers `<= 64 KiB` vs `> 64 KiB` zero-compressed & >100:1 checks, aggregate >1 MiB ratio in both prescan and streaming (`skip_prescan=true`), and excluding `font/*` + `image/svg+xml` from `BookIR.resources`. |
| **`P0-4`** | Exact wide-range decimals & Ion 1.0 edge cases (`src/ion.rs`) | `ion::tests::test_write_decimal_high_precision_and_large_exponents_roundtrip`<br>`ion::tests::test_ion_spec_edge_cases_empty_ann_neg_zero_float_varuint_nop`<br>`ion::tests::test_ion_decimal_negative_exponent_clamp`<br>`ion::tests::test_ion_invalid_float_length_rejected` | **PASS** | Writer encodes arbitrary precision & `i32` exponents losslessly (`NaN` -> `[0x51, 0x80]`). Empty annotations delegate to inner value; `0x30`, `0x4E`, and NOP inside `0xE` annotation wrapper are rejected. |
| **`P0-5`** | False Kindle root detection (`src/pipeline.rs`, `src/sync/device.rs`) | `sync::device::tests::test_unmounted_local_kindle_dir_not_detected_as_device`<br>`pipeline::tests::test_auto_deploy_ignores_home_documents_and_dot_system_on_same_filesystem` *(added by QA)*<br>`pipeline::tests::test_pipeline_relative_output_path_discovers_ancestor_kindle_root` | **PASS** | `is_mounted_kindle_root` rejects plain local `Kindle/` on same filesystem. `pipeline.rs` ignores `Downloads/book.kfx` + `documents/` + `.system/` and capitalized `Documents/book.kfx` + `.system/`, while preserving unmounted `mock_kindle/documents/` test behavior. |
| **`P0-6`** | Release checksums CRLF & Windows `.zip` layout (`.github/workflows/release.yml`) | YAML `yaml.safe_load` validation; CRLF byte check (`b"\r\n"`) across all 9 modified files; static inspection of `release.yml` lines 107–144 | **PASS** | `Compress-Archive -Path "$stageDir"` wraps in top-level dir; `WriteAllText` writes LF-only UTF-8 without BOM; bash step strips `\r`, sorts deterministically (`LC_ALL=C sort -k2`), asserts `! grep -q $'\r' checksums.txt`, and runs `sha256sum -c checksums.txt`. |
| **`P0-7`** | Flaky timeout test & bounded command pipe drain (`src/storage.rs`) | `storage::tests::test_run_command_with_timeout_kills_hung_child` *(assertion fixed by QA)*<br>`storage::tests::test_run_command_with_timeout_caps_large_output_without_deadlock` | **PASS** | `sleep 10` with 100 ms timeout completes `< 5s` with `"0.10 seconds"`; >4 MiB `dd` output caps cleanly at `4194304` bytes without deadlock. |

---

## 2. QA Test Fixes & Additions (From Attempt 1)

1. **`src/storage.rs` (`test_run_command_with_timeout_kills_hung_child`, line 719):** Fixed assertion `!err.contains("0 seconds")` (which falsely matched `"0.10 seconds"`) to `!err.contains("after 0 seconds") && err.contains("0.10 seconds")`.
2. **`src/storage.rs` (`test_reject_symlink_ancestors_chain_rejects_non_dir_ancestor`):** Added coverage for non-directory regular-file ancestors (`io::ErrorKind::AlreadyExists`) and `Path::new(".")` (`Ok(())`).
3. **`src/pipeline.rs` (`test_auto_deploy_ignores_home_documents_and_dot_system_on_same_filesystem`):** Added missing `P0-5` test covering both `Downloads/book.kfx` alongside `documents/` + `.system/` and capitalized `Documents/book.kfx` alongside `.system/`.
4. **`src/container.rs` (`test_read_chunk_rejects_enty_header_node_budget_and_trailing_bytes`):** Added tests for `ENTY` headers `<= 64 KiB` (trailing non-NOP byte rejection, >1024-node Ion budget rejection, valid trailing NOP pad acceptance).
5. **`src/epub/archive.rs` (`test_read_bounded_stream_rejects_sub_1mib_high_ratio_and_aggregate_budget`):** Added tests for `read_bounded_stream` >100:1 rejection on `64 KiB < size <= 1 MiB` and `DecompressionBudget::charge` aggregate ratio enforcement above 1 MiB.

### Attempt 1 -> Attempt 2 Remediation Confirmed
- `backend-architect` reordered `src/container.rs:367-379` to check `header_len > chunk_len` prior to `header_len > MAX_ENTY_HEADER_LEN` (both prior to `hdr_buf` allocation) and ran `cargo fmt --all` to resolve the formatting diffs in `src/pipeline.rs` and `src/storage.rs`.

---

## 3. Exact Verification Matrix Command Results (Attempt 2 — Current State)

All commands below were executed **after** `backend-architect`'s Attempt 2 fixes.

### 3.1 `cargo fmt -- --check`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:** *(empty stdout/stderr)*

### 3.2 `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.15s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.3 `cargo test --locked --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Test Target Counts (Total: 453 passed; 0 failed; 0 ignored):**
  - `src/lib.rs` (unit tests): **343 passed; 0 failed; 0 ignored** (12.62s)
  - `src/main.rs` (`kfx_conv` unit tests): **2 passed; 0 failed; 0 ignored** (0.00s)
  - `src/ui/main.rs` (`kfx_studio` unit tests): **47 passed; 0 failed; 0 ignored** (0.01s)
  - `tests/cli_tests.rs`: **19 passed; 0 failed; 0 ignored** (0.09s)
  - `tests/container_boundary_tests.rs`: **19 passed; 0 failed; 0 ignored** (0.00s)
  - `tests/pipeline_tests.rs`: **14 passed; 0 failed; 0 ignored** (0.27s)
  - `tests/sync_sanitize_tests.rs`: **9 passed; 0 failed; 0 ignored** (0.00s)
  - `Doc-tests kfx_converter`: **0 passed; 0 failed; 0 ignored** (0.00s)

### 3.4 `cargo test --locked --lib --no-default-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output Summary:**
```text
   Compiling kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.60s
     Running unittests src/lib.rs (target/debug/deps/kfx_converter-d36cd9d9ab182ff7)
...
test result: ok. 343 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.05s
```

### 3.5 `cargo check --locked --no-default-features --features gui`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 7.88s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.6 `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
 Documenting kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.69s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
   Generated /home/drew/github/hwanjongyu/kfx_converter/target/doc/kfx_converter/index.html and 2 other files
```

### 3.7 Workflow YAML Validation & CRLF Check
- **Command:** `python3 -c 'import yaml; yaml.safe_load(open(".github/workflows/release.yml")); print("YAML OK")'` + CRLF byte check across all 9 modified files
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
YAML OK
CRLF check: 0 files with CRLF
```

---

## 4. Non-Blocking Spec-Alignment Notes (For `reality-checker`)

1. **`P0-4` (`src/ion.rs:877-945`):** `IonWriter::write_decimal` encodes arbitrary-precision decimals and `i32` exponents losslessly without `f64` fallback; `IonReader::decode_value_bounded` preserves `mantissa_bytes.len() <= 9` and `shift <= 64` bounds to remain compatible with existing `test_ion_decimal_negative_exponent_clamp` (`exp = -100`), and `0x4E` specifically returns `InvalidTypeDescriptor(0x4E, _)` while `0x43` preserves `MalformedIon("Invalid Ion float length")` per `test_ion_invalid_float_length_rejected`.
2. **`P0-5` (`src/pipeline.rs:576-594`):** `pipeline.rs` uses exact-case `"documents"` containment rather than `is_mounted_kindle_root(parent)` so `test_pipeline_relative_output_path_discovers_ancestor_kindle_root` passes on unmounted `mock_kindle` temp directories while blocking `Downloads/` and capitalized `Documents/` alongside `.system/`.
