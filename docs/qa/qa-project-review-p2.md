# Wave P2 QA Verification Report (`kfx-converter`)

- **Report Path:** `docs/qa/qa-project-review-p2.md`
- **Specification Reference:** `docs/specs/spec-project-review-remediation.md` (§1.2 Open Decision 2 = Option A, §2, §3 Wave P2 `P2-1` .. `P2-4`, and §5 Verification Matrix)
- **Role:** `test-automation-engineer`
- **Host Target:** Linux (`x86_64-unknown-linux-gnu`)
- **Overall Wave P2 Gate Status:** **PASS** (All Verification Matrix commands and YAML/CRLF/path checks exited `0` after the final edit; **497** total tests passed across all targets under `--all-features` with 0 failures, 0 ignored, and 0 crate warnings)

---

## 1. Per-Item Verification Status (`P2-1` .. `P2-4`)

| Item | Scope & Files | Deterministic Tests Verified / Added | Outcome | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **`P2-1`** | Strict validator schema & Ion type checks, `$164` required fields (`$175`, `$165`, `$161`, `$166`), duplicate `$155` EID rejection, single-root Ion entity enforcement, `$264`/`$265`/`$609` position map EID/PID checks, bidirectional CEM `$254` dependency completeness, `MAX_VALIDATOR_DEPTH = 128`, and `usize::try_from` integer safety (`src/validator/{mod,walk,tests}.rs`) | `validator::tests::test_validator_recursion_depth_limit`<br>`validator::tests::test_validator_p2_1_malformed_field_types_and_backdrop_style_name`<br>`validator::tests::test_validator_p2_1_external_resource_required_fields_multi_root_and_dup_eid` *(extended with missing `$175` & `$161` by QA)*<br>`validator::tests::test_validator_p2_1_position_maps_and_bidirectional_cem_254` *(extended with malformed `$264` non-List & non-List `contains` by QA)* | **PASS** | Inspected all 5 existing fixture updates in `src/validator/tests.rs`: only added real required `$164` (`$161`/`$166`) and `$264`/`$265` schema fields with zero weakened assertions. `test_validator_recursion_depth_limit` verifies 128 nested levels pass `validate()` cleanly and 129 levels are rejected by both `IonReader` in `validate()` and `walk_value` (`RecursionLimitExceeded { depth: 129, max: 128 }`). `src/validator/` contains zero `as usize` conversions on untrusted Ion `Int` values (`usize::try_from` used throughout). |
| **`P2-2`** | Pre-indexed lookups and single-pass optimizations: `SectionTargetIndex` (`src/packager/navigation.rs`), `HashSet<u32>` `seen_outbound` (`src/packager/storylines.rs`), `ZipEntryIndex` (`src/epub/archive.rs`, `src/epub/mod.rs`, `src/epub/nav.rs`), `fragment_large_sections` fast-path & `ResourceKeyIndex` (`src/ir.rs`, `src/packager/core.rs`), single-pass `IonWriter` preorder size precalculation (`src/ion.rs`), and direct `CssCascade::resolve_decls_layered` + `sanitize_css_decls` (`src/css.rs`, `src/epub/css_style.rs`, `src/epub/xhtml/parser.rs`) | `packager::navigation::tests::test_section_target_index_parity_and_tie_breaking`<br>`epub::archive::tests::test_zip_entry_index_parity`<br>`ir::tests::test_fragment_large_sections_fast_path_equivalence`<br>`ir::tests::test_resource_key_index_parity`<br>`ion::tests::test_ion_writer_single_pass_byte_exact_and_no_shift` *(extended with `n_items` = 0, 13, 14, 127, 128 & empty `Annotated` boundaries by QA)*<br>`epub::css_style::tests::test_sanitize_css_decls_parity_with_legacy_string_roundtrip` *(added by QA)*<br>`epub::tests::test_epub_and_kfx_packaging_deterministic_across_manifest_order`<br>`tests/pipeline_tests.rs` (all 14 E2E tests) | **PASS** | `SectionTargetIndex` and `ZipEntryIndex` preserve deterministic first-index tie-breaking and normalization parity. `fragment_large_sections` skips `anchor_part_map` and full-book link remapping when no section splits. `IonWriter` (`collect_container_sizes` / `write_value_with_sizes`) eliminates `copy_within` container shifts and matches exact byte length across small/14-byte/multi-byte containers and annotations. `CssCascade::resolve_decls_layered` + `sanitize_css_decls` / `sanitize_link_state_decls` matches legacy serialize-reparse token output identically. |
| **`P2-3`** | CLI UX & Open Decision 2 Option A: `ConversionReport.word_wise_kll_emitted`, `--word-wise=FALSE` / `-w=FALSE` / `-sw false` / `-o -w false` normalization, `--inspect` conflicts (`exit 2`), skipping unprompted `detect_kindle_root()` probe on non-`--sync`, `--sync` failure exit `1` (`src/main.rs`, `src/pipeline.rs`, `src/sync/device.rs`, `tests/cli_tests.rs`) | `main::tests::test_normalize_cli_args_equals_case_combined_short_and_value_skip`<br>`main::tests::test_cli_inspect_conflicts`<br>`sync::device::tests::test_detect_device_info_respects_override_without_hardware`<br>`tests/cli_tests.rs::test_cli_non_english_omits_word_wise_generated_line`<br>`tests/cli_tests.rs::test_cli_zero_gloss_english_omits_word_wise_generated_line` *(added by QA)*<br>`tests/cli_tests.rs::test_cli_word_wise_equals_uppercase_false_and_short_equals_false` *(added by QA)*<br>`tests/cli_tests.rs::test_cli_inspect_with_output_returns_code_2`<br>`tests/cli_tests.rs::test_cli_sync_with_missing_device_exits_code_1` | **PASS** | `word_wise_kll_emitted` is `true` iff `kll_bytes.is_some() && word_wise_error.is_none() && sdr_error.is_none()`; 0-gloss English and non-English books omit `"Word Wise sidecar generated"`. `normalize_cli_args` folds `--word-wise=FALSE`, `-w=FALSE`, `-sw false` while leaving `-o -w false` untouched. `--inspect` conflicts with `-o`, `--sync`, `-c`, `-w`/`--word-wise` with Clap exit code `2`. Non-`--sync` runs never invoke `detect_kindle_root()`. `detect_device_info_with_override` returns `None` immediately when an explicit `KINDLE_ROOT` directory does not exist, ensuring `--sync` exits `1` even if physical Kindle hardware is attached. |
| **`P2-4`** | CI/CD & Architecture docs hardening: `timeout-minutes`, `persist-credentials: false`, weekly `schedule` audit, CLI-only & GUI-only matrix jobs, 4-backtick `$GITHUB_STEP_SUMMARY` fencing, `release.yml` `concurrency`, `lint-and-audit`, Cargo.toml tag parity, native smoke tests, and `docs/ARCHITECTURE.md` module path updates (`.github/workflows/{ci,release}.yml`, `docs/ARCHITECTURE.md`) | Python YAML/SHA/pwsh/CRLF validator + disk path check against `docs/ARCHITECTURE.md` (49 referenced files verified) | **PASS** | `yaml.safe_load` succeeded on both workflows. All external `uses:` actions are pinned to 40-hex-char commit SHAs; all `actions/checkout` steps set `persist-credentials: false`; all jobs define `timeout-minutes`; Windows `pwsh` steps contain no bashisms; zero CRLF bytes (`\r\n`) exist across all 21 modified files; all updated paths in `docs/ARCHITECTURE.md` (`src/epub/xhtml/{mod,parser,helpers}.rs`, `src/css.rs`, `src/epub/css_style.rs`, `src/validator/{mod,walk}.rs`, etc.) exist on disk. |

---

## 2. Deterministic Test Additions & Audit Notes

1. **`src/validator/tests.rs`:**
   - Extended `test_validator_p2_1_external_resource_required_fields_multi_root_and_dup_eid` with explicit negative assertions for missing `$175 resource_name` and missing `$161 format` on `$164 external_resource`.
   - Extended `test_validator_p2_1_position_maps_and_bidirectional_cem_254` with explicit negative assertions for malformed `$264 position_map` (non-List root and non-List `contains` field).
2. **`src/ion.rs`:**
   - Extended `test_ion_writer_single_pass_byte_exact_and_no_shift` to verify exact length prediction and `IonReader` round-trip across container payload boundary counts (`0, 13, 14, 127, 128`) and empty `Annotated(vec![], ...)` wrappers.
3. **`src/epub/css_style.rs`:**
   - Added `test_sanitize_css_decls_parity_with_legacy_string_roundtrip` asserting token-for-token parity between `CssCascade::decls_for` / `first_letter_decls_for` / `link_unvisited_decls_for` / `link_visited_decls_for` + `sanitize_css_decls` / `sanitize_link_state_decls` and legacy string-roundtrip `declarations_for` + `sanitize_css_style` / `sanitize_link_state_css` (covering `!important`, quoted semicolons, overlay cascade, and inline `style="..."` override).
4. **`tests/cli_tests.rs`:**
   - Added `test_cli_zero_gloss_english_omits_word_wise_generated_line` verifying a 0-gloss English EPUB exits `0`, omits `"Word Wise sidecar generated"`, and prints no `[SYNC` probe output.
   - Added `test_cli_word_wise_equals_uppercase_false_and_short_equals_false` verifying `--word-wise=FALSE` and `-w=FALSE` at the CLI binary boundary.

---

## 3. Exact Verification Matrix Command Results (Post-Final-Edit)

All Verification Matrix commands and workflow/CRLF checks were executed **after** the final edit, with zero edits thereafter and zero hard sleeps or timing-dependent assertions.

### 3.1 `cargo fmt -- --check`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:** *(empty stdout/stderr)*

### 3.2 `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.84s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.3 `cargo test --locked --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Test Target Counts (Total: 497 passed; 0 failed; 0 ignored):**
  - `src/lib.rs` (`kfx_converter`): **373 passed; 0 failed; 0 ignored** (`20.60s`)
  - `src/main.rs` (`kfx-conv`): **4 passed; 0 failed; 0 ignored** (`0.01s`)
  - `src/ui/main.rs` (`kfx-studio`): **53 passed; 0 failed; 0 ignored** (`0.01s`)
  - `tests/cli_tests.rs`: **24 passed; 0 failed; 0 ignored** (`0.32s`)
  - `tests/container_boundary_tests.rs`: **19 passed; 0 failed; 0 ignored** (`0.00s`)
  - `tests/pipeline_tests.rs`: **14 passed; 0 failed; 0 ignored** (`0.37s`)
  - `tests/sync_sanitize_tests.rs`: **10 passed; 0 failed; 0 ignored** (`0.00s`)
  - `Doc-tests kfx_converter`: **0 passed; 0 failed; 0 ignored** (`0.00s`)

### 3.4 `cargo test --locked --lib --no-default-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output Summary:**
```text
   Compiling kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 6.30s
     Running unittests src/lib.rs (target/debug/deps/kfx_converter-481d07dc1d69ea1f)
...
test result: ok. 373 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.12s
```

### 3.5 `cargo test --locked --no-default-features --features cli`
- **Exit Code:** `0` (**PASS**)
- **Observed Test Target Counts (Total: 444 passed; 0 failed; 0 ignored):**
  - `src/lib.rs`: **373 passed; 0 failed; 0 ignored** (`16.21s`)
  - `src/main.rs` (`kfx-conv`): **4 passed; 0 failed; 0 ignored** (`0.00s`)
  - `tests/cli_tests.rs`: **24 passed; 0 failed; 0 ignored** (`0.11s`)
  - `tests/container_boundary_tests.rs`: **19 passed; 0 failed; 0 ignored** (`0.00s`)
  - `tests/pipeline_tests.rs`: **14 passed; 0 failed; 0 ignored** (`0.25s`)
  - `tests/sync_sanitize_tests.rs`: **10 passed; 0 failed; 0 ignored** (`0.00s`)
  - `Doc-tests kfx_converter`: **0 passed; 0 failed; 0 ignored** (`0.00s`)

### 3.6 `cargo check --locked --no-default-features --features gui`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.68s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.7 `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
 Documenting kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.68s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
   Generated /home/drew/github/hwanjongyu/kfx_converter/target/doc/kfx_converter/index.html and 2 other files
```

### 3.8 Workflow YAML, SHA Pinning, `pwsh` Hygiene, CRLF & Architecture Path Verification
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
YAML OK: .github/workflows/ci.yml, jobs=['lint-and-format', 'test', 'coverage', 'build-and-docs', 'security-audit']
YAML OK: .github/workflows/release.yml, jobs=['lint-and-audit', 'test', 'build', 'release']
CRLF OK across 21 modified files: ['.github/workflows/ci.yml', '.github/workflows/release.yml', 'docs/ARCHITECTURE.md', 'src/css.rs', 'src/epub/archive.rs', 'src/epub/css_style.rs', 'src/epub/mod.rs', 'src/epub/nav.rs', 'src/epub/xhtml/parser.rs', 'src/ion.rs', 'src/ir.rs', 'src/main.rs', 'src/packager/core.rs', 'src/packager/navigation.rs', 'src/packager/storylines.rs', 'src/pipeline.rs', 'src/sync/device.rs', 'src/validator/mod.rs', 'src/validator/tests.rs', 'src/validator/walk.rs', 'tests/cli_tests.rs']
ARCHITECTURE.md paths OK (49 files verified on disk)
```
