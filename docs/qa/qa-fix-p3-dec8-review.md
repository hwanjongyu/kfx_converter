# QA Verification Report: Dec 8 Project Review — P3 Low Remediation (`P3-1` through `P3-7`)

**Status:** PASS  
**Date:** 2026-12-08  
**Specification:** [spec-fix-p3-dec8-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p3-dec8-review.md)  
**Scope:** Phase 2 QA audit and verification of all 7 P3 Low fixes (`P3-1` through `P3-7`), edge-case test additions, static hygiene checks, and full Rust build/lint/test matrix.

---

## 1. Acceptance Criteria Audit (`P3-1` through `P3-7`)

| ID | Target Files | Acceptance Criteria Verification | Test Coverage | Result |
|----|--------------|----------------------------------|---------------|--------|
| **P3-1** | [word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L234-L327) | `filter_raw_candidates_priority_paced` gates early-return on `max_glosses_per_window_by_tier` (`Some(tiers)` checks `tiers[..max_tier].iter().all(\|&q\| q == 0)`, `None` checks `max_glosses_per_window == 0`). `add_gloss_paced` uses `< window_size`, rejects `max_glosses_per_window == 0`, bypasses window throttling when `window_size == 0`, and documents legacy monotonic flat-window semantics. | `test_priority_paced_uses_tier_caps_when_flat_window_is_zero` ([L2932](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2932)), `test_priority_paced_early_returns_when_active_tier_caps_are_all_zero` ([L2978](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2978)), `test_add_gloss_paced_boundary_and_zero_edge_cases` ([L3020](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L3020)), `test_priority_paced_partial_zero_tier_caps_rejects_zero_tier_and_keeps_active_tiers` ([L3084](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L3084)), `test_word_wise_pacing` | **PASS** |
| **P3-2** | [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1183-L1204) | Step 4(d) `else` branch adds strict 3-letter ASCII `VCC` guard (`is_vcc_doubled`) and `is_3letter_wxy` (`bytes[1] != bytes[2]`), resolving `"erred"` (`(4, 11098)`), `"ebbed"` (`(5, 13129)`), `"effed"` (`(3, 79287)`), `"elled"` (`(4, 79913)`), while `"inning"` hits directly (`(3, 23983)`), `"inned"` undoubles to stopword `"in"` (`None`), absent `VCC` verbs (`added`/`adding`/`egged`/`egging`/`odded`) return `None`, acronyms (`cnned`/`wwwed`) and double-vowels (`booing`/`seeing`) are blocked, and `"abbed"` resolves to `"abbe"` (`(2, 79008)`). | `test_vcc_3letter_doubled_consonant_stemming_guard` ([L1891](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1891)), `test_lemma_dictionary_lookups`, `test_lookup_multibyte_utf8_doubled_trailing_bytes_no_panic` | **PASS** |
| **P3-3** | [ir.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L855-L1315) | `fragment_large_sections` pre-populates `used_ids` from all existing sections, deduplicates `_pN` part IDs via `allocate_unique_section_id` (`_2`, `_3`, ...), and records actual `first_part_id` via `.entry(orig_id).or_insert(first_id)`. `sections_with_cover` and `ensure_cover_section` share `build_synthetic_cover_section` / `allocate_cover_section_id` (`"cover"`, else `"cover_2"`, ...). | `test_fragment_large_sections_dedups_colliding_part_ids` ([L3334](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L3334)), `test_cover_section_dedups_existing_cover_id` ([L3454](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L3454)), `test_ensure_cover_section_idempotent` | **PASS** |
| **P3-4** | [walk.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L168-L194), [mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L569), [tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/tests.rs#L3444), [ruby.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/ruby.rs#L105-L153), [epub/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L428-L430) | `WalkContext.in_cem_entity_deps` skips redundant `$254`/`$255` re-validation during `$253` recursion while preserving top-level `$254`/`$255` validation and delegating list/symbol/singleton/`defined_eids` checks inside `validate_cem_entity_dependencies_field` to `validate_cem_dep_list_field`. `RubyState::emit_spans` uses `pending_anchor.take()` across all 4 span push sites. `EpubReader::read_from_file` doc comment states it returns an unnormalized `BookIR`. | `test_validator_p3_4_cem_entity_dependencies_malformed_nested_lists` ([L3444](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/tests.rs#L3444)), `test_ruby_emit_spans_attaches_anchor_only_to_first_non_empty_span` ([L167](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/ruby.rs#L167)), existing CEM tests | **PASS** |
| **P3-5** | [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1009-L1038) | Local `if meta.is_file()` branch in `clean_stale_sdr_files_unlocked` unifies `is_stale \|\| is_orphaned_sidecar` and gates `std::fs::remove_file(&path)` behind `crate::storage::prepare_writable_non_symlink(&path).is_ok()`. Symlinks are skipped by `symlink_metadata` and rejected by `O_NOFOLLOW` / `symlink_metadata`. | `test_clean_stale_sdr_files_removes_readonly_stale_and_preserves_symlinks` ([L1256](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1256)), `test_clean_stale_sdr_files`, `test_clean_stale_sdr_files_preserves_content_id_sidecars` | **PASS** |
| **P3-6** | [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L606-L674) | `apply_device_refresh_result` short-circuits with zero heap allocations when no device file has `author == "Unknown"`, otherwise builds `HashMap<String, usize>` with 3-tier precedence (`raw_stem_lower` -> `sanitized_stem_lower` -> `sanitized_title_lower` / `raw_title_lower`), skipping folder items with `author == "Unknown"`, and updates both `file.title` and `file.author` in $O(N + M)$. | `test_apply_device_refresh_result_enrichment_precedence_and_sanitization` ([L4046](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L4046)), existing `apply_device_refresh_result` GUI tests | **PASS** |
| **P3-7** | [Cargo.toml](file:///home/drew/github/hwanjongyu/kfx_converter/Cargo.toml#L40-L41) | `libc = "0.2"` removed from `[dependencies]` and placed exclusively under `[target.'cfg(unix)'.dependencies]`. Static grep confirms all `libc::` references in `src/` remain under Unix/Linux/macOS `#[cfg(...)]` gates. | `cargo check --locked --all-features --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings`, `Cargo.toml` inspection | **PASS** |

---

## 2. QA Edge-Case Test Additions (Deterministic, Zero Sleeps, Isolated Tempdirs)

During the Phase 2 audit, the following edge-case tests/assertions from `spec-fix-p3-dec8-review.md` were added:

1. **P3-1 ([word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L3075-L3140)):**
   - Added `test_priority_paced_partial_zero_tier_caps_rejects_zero_tier_and_keeps_active_tiers` (`max_difficulty_level: 5`, `max_glosses_per_window: 0`, `max_glosses_per_window_by_tier: Some([0, 3, 5, 9, 14])`), verifying tier 1 (`cap = 0`) is rejected while active tiers `2..=5` remain eligible (`vec![2, 3, 4, 5]`).
   - Added same-position (`start = 50`, `start = 50`) acceptance assertion in `test_add_gloss_paced_boundary_and_zero_edge_cases` (`window_size == 0`, `max_glosses_per_window == 1`).
2. **P3-2 ([dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1894-L1902)):**
   - Extended `test_vcc_3letter_doubled_consonant_stemming_guard` with `"effed"` -> `Some((3, 79287))`, `"elled"` -> `Some((4, 79913))`, `"inning"` -> `Some((3, 23983))`, and `"inned"` -> `None` (undoubles to stopword `"in"` in Step 4(c)).
3. **P3-3 ([ir.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L3343-L3450)):**
   - Extended `test_fragment_large_sections_dedups_colliding_part_ids` to cover same-section bare `#anchor` rewriting inside colliding `sec1_p1_2` (`href: Some("#p2_anchor")` -> `Some("sec1_p2_2#p2_anchor")`; same-part `href: Some("#p1_anchor")` -> `Some("#p1_anchor")`) and `page_list` target remapping (`"sec1"` -> `"sec1_p1_2"`, `"sec1#p2_anchor"` -> `"sec1_p2_2"`).
4. **P3-4 ([validator/tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/tests.rs#L3576-L3605)):**
   - Added Case 4 to `test_validator_p3_4_cem_entity_dependencies_malformed_nested_lists` verifying `MissingFragment` for an undefined EID in `SYM_OPTIONAL_DEPENDENCIES` (`$255`) nested inside `SYM_ENTITY_DEPENDENCIES` (`$253`).

---

## 3. Complete Verification Matrix (Post-Final-Edit Observed Outputs)

All commands below were executed **after** the final edits (`cargo fmt --all` and test additions):

### 3.1 Formatting Check
```text
$ cargo fmt --all -- --check
(exit code 0, no diff)
```

### 3.2 Default Test Suite (`cargo test`)
```text
$ cargo test
(exit code 0)
- unittests src/lib.rs:                    418 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- unittests src/main.rs:                     4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/cli_tests.rs:                       24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/container_boundary_tests.rs:        19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/pipeline_tests.rs:                  15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/sync_sanitize_tests.rs:             10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- Doc-tests kfx_converter:                   0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
Total: 490 passed, 0 failed.
```

### 3.3 GUI Feature Test Suite (`cargo test --features gui`)
```text
$ cargo test --features gui
(exit code 0)
- unittests src/lib.rs:                    418 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- unittests src/main.rs:                     4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- unittests src/ui/main.rs:                 56 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/cli_tests.rs:                       24 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/container_boundary_tests.rs:        19 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/pipeline_tests.rs:                  15 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- tests/sync_sanitize_tests.rs:             10 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
- Doc-tests kfx_converter:                   0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out
Total: 546 passed, 0 failed.
```

### 3.4 Clippy & Build Checks
```text
$ cargo clippy --all-targets --all-features -- -D warnings
Finished `dev` profile [unoptimized + debuginfo] target(s) in 6.21s (exit code 0)

$ cargo check --locked --all-features --all-targets
Finished `dev` profile [unoptimized + debuginfo] target(s) in 9.35s (exit code 0)

$ cargo check --bin kfx-conv
Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.21s (exit code 0)

$ cargo check --bin kfx-studio --features gui
Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.39s (exit code 0)
```
*(Note: Cargo printed the existing upstream dependency future-incompatibility notice for `proc-macro-error2 v2.0.1` brought in by `gpui`; zero crate warnings or clippy warnings were emitted.)*

### 3.5 Static Hygiene Checks
```text
$ grep -rn "thread::sleep" src/ tests/
src/storage.rs:122:                std::thread::sleep(Duration::from_millis(50).min(remaining));
src/sync/transfer.rs:331:    std::thread::sleep(std::time::Duration::from_millis(200));
src/sync/transfer.rs:414:        std::thread::sleep(Duration::from_millis(200));
src/sync/device.rs:598:            std::thread::sleep(std::time::Duration::from_millis(100));
```
- Verified `#[cfg(test)]` starts at `src/storage.rs:847`, `src/sync/transfer.rs:464`, and `src/sync/device.rs:1406`. **Zero** `thread::sleep` calls exist in any unit or integration test.
- Verified `Cargo.toml` line 40–41: `libc = "0.2"` appears solely under `[target.'cfg(unix)'.dependencies]`.

---

## 4. Final Verdict

**PASS** — All 7 P3 Low fixes (`P3-1` through `P3-7`) satisfy every acceptance criterion in [spec-fix-p3-dec8-review.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-fix-p3-dec8-review.md), edge-case test coverage is complete and deterministic, and the entire verification matrix passes cleanly after the final edit.
