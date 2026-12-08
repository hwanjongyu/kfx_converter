# QA Verification Report: Word Wise Selection Algorithm Overhaul

**Document:** `docs/qa/qa-word-wise-selection-algorithm.md`  
**Specification:** [`spec-word-wise-selection-algorithm.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-word-wise-selection-algorithm.md)  
**Target:** [`kfx-converter`](file:///home/drew/github/hwanjongyu/kfx_converter)  
**Date:** December 8, 2026  
**Auditor / QA Engineer:** Test Automation Engineer  
**Status:** PASS (459/459 Standard Tests Passed, 512/512 GUI-Feature Tests Passed, Clippy & Fmt Clean)

---

## 1. Overview & Verification Scope

Verified the end-to-end implementation of [`docs/specs/spec-word-wise-selection-algorithm.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-word-wise-selection-algorithm.md) across:
- [`src/enhancements/dictionary.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs): `COMMON_ENGLISH_LEMMAS`, `StemOutcome`, `CASE_SENSITIVE_ACRONYMS`, `lookup_with_context` proper-noun guard, corrected suffix stemming rules, and `BUILTIN_VOCABULARY` calibration/section alignment.
- [`src/enhancements/word_wise.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs): 5-tier `WordWisePacingConfig` defaults (`Some([2, 3, 5, 9, 14])`), `scan_text_for_glosses` sentence-start tracking, `--` hard separator & hyphenated compound fallback, `Block::Heading` skipping with exact UTF-16 PID parity, `min_word_gap`, `repeat_cooldown_chars`, `max_occurrences_per_sense`, `O(k)` cumulative tier window sweep, and book-wide fair boundary-tier pruning.
- [`src/packager/tests/links_and_navigation.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/links_and_navigation.rs), [`tests/cli_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/cli_tests.rs), [`tests/pipeline_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/pipeline_tests.rs), and [`docs/WORD_WISE.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md).

All tests are strictly deterministic and isolated with zero hard sleeps.

---

## 2. Spec Section 5 Acceptance Criteria Coverage

### 2.1 Dictionary Unit Tests (`src/enhancements/dictionary.rs`)

| Spec ID | Test Function | Location | Verified Behavior | Status |
| :--- | :--- | :--- | :--- | :--- |
| 5.1.1 | `test_stemming_false_positives_blocked_by_common_lemmas_and_rules` | [`dictionary.rs#L1513-L1528`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1513-L1528) | Blocks `married` (`marri`), `paying` (`paye`), `phones` (`phon`), `crossed` (`crosse`), `setting` (`sett`), `pointed` (`pointe`), `putting` (`putt`), `finally` (`finale`), `supply` (`sup`); resolves `poles` cleanly to `pole` instead of `pol`. | PASS |
| 5.1.2 | `test_new_inflection_rules_ied_ily_cked_cking_ier_iest` | [`dictionary.rs#L1531-L1560`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1531-L1560) | Verifies `-ied -> -y` (`embodied`, `envied`, `pitied`), `-ily -> -y` (`stealthily`, `warily`, `happily -> None`), `-cked/-cking -> -c` (`frolicked/ing`, `mimicked`, `picnicking`, while `rocked/lacked/packed/picked -> None`), `-ier/-iest -> -y` (`loftiest`, `pettiest`, `easier/happiest -> None`). | PASS |
| 5.1.3 | `test_vocab_map_not_masked_by_common_lemmas` | [`dictionary.rs#L1563-L1579`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1563-L1579) | Verifies `VOCAB_MAP` precedence over `COMMON_ENGLISH_LEMMAS` for `abstruse`, `ameliorate`, `compel`, `compelled`, `hop`/`hopped`, `rope`/`roped`, `pole`, `sack`, `scarcely`, `lying`. | PASS |
| 5.1.4 | `test_case_sensitive_acronyms` | [`dictionary.rs#L1582-L1607`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1582-L1607) | Suppresses lowercase/title-case `"led"`, `"Led"`, `"apr"`, `"atm"`, while allowing all-uppercase `"LED"`, `"LED's"`, `"APR"`, `"ATM"`. | PASS |
| 5.1.5 | `test_proper_noun_mid_sentence_guard` | [`dictionary.rs#L1610-L1635`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1610-L1635) | Suppresses mid-sentence Title-Case proper nouns (`Grace`, `Victor`, `Frank`, `Cliff`, `Wade`, `Grace's`), while evaluating lowercase (`grace`, `cliff`) and sentence-start (`Grace`). | PASS |
| 5.1.6 | `test_builtin_vocabulary_calibration_and_wwk1_parity` | [`dictionary.rs#L1638-L1666`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1638-L1666) | Confirms all 12 removed Diff-1 overrides (`clamber`..`unease`) are absent from `BUILTIN_VOCABULARY` and resolve naturally from `WWK1` with `diff > 1`; `test_builtin_vocabulary_sense_ids_match_wordwise_dict_bin` passes. | PASS |

### 2.2 Word Wise Tokenization, Pacing & Parity Tests (`src/enhancements/word_wise.rs`)

| Spec ID | Test Function | Location | Verified Behavior | Status |
| :--- | :--- | :--- | :--- | :--- |
| 5.2.7 | `test_pacing_defaults_support_all_five_kindle_tiers` | [`word_wise.rs#L2172-L2188`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2172-L2188) | Asserts all `WordWisePacingConfig::default()` fields (`max_difficulty_level: 5`, `min_distance: 20`, `min_word_gap: 6`, `max_glosses_per_window: 14`, `Some([2, 3, 5, 9, 14])`, `window_size: 800`, `max_total_glosses: 25_000`, `repeat_cooldown_chars: 15_000`, `max_occurrences_per_sense: Some(3)`, `skip_headings: true`). | PASS |
| 5.2.8 | `test_scan_text_double_hyphen_separator_and_compound_fallback` | [`word_wise.rs#L2191-L2264`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2191-L2264) | Verifies `"abstruse--elucidate"` splits at exact UTF-16 PIDs (`0` and `10`), `"semi-abstruse"` falls back to `"abstruse"` (`start: 5, word_len: 8`), `"deaf-mute"` matches whole first (`sense_id: 80418, word_len: 9`), and sentence-start tracking across `.`, quotes, `,`, `--` suppresses mid-sentence proper nouns. | PASS |
| 5.2.9 | `test_generate_from_book_skips_headings_with_exact_pid_parity` | [`word_wise.rs#L2267-L2356`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2267-L2356) | Confirms `Block::Heading` (`"An Abstruse Chapter"`) emits 0 glosses under `skip_headings: true` while paragraph gloss `"elucidate"` lands at PID `23`, matching `KfxPackager` `$265 position_id_map` 1:1. | PASS |
| 5.2.10 | `test_min_word_gap_and_min_distance_zero_escape` | [`word_wise.rs#L2359-L2425`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2359-L2425) | Verifies `min_word_gap: 6` enforces breathing room past an 18-char word even when `start` delta `>= min_distance`, and `min_distance: 0` disables `min_word_gap`. | PASS |
| 5.2.11 | `test_sense_id_cooldown_and_max_occurrences_cap_with_occ_idx_priority` | [`word_wise.rs#L2428-L2474`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2428-L2474) | Confirms `sense_id: 777` is capped at 3 occurrences across 100k chars (`[0, 40_000, 60_000]`), `5_000` is suppressed by `repeat_cooldown_chars: 15_000`, and `occ_idx == 0` of `sense_id: 888` at `20_005` outranks `occ_idx == 2` of `sense_id: 777` at `20_000`. | PASS |
| 5.2.12 | `test_cumulative_tier_window_quotas_and_zero_window_edge_cases` | [`word_wise.rs#L2477-L2542`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2477-L2542) | Confirms cumulative counts `(2, 3, 5, 9, 14)` across tiers `1..=5` in an 800-char window, and verifies `window_size: 0` with `quota: 0` rejects while `window_size: 0` with `quota >= 1` completes without panic or infinite loop. | PASS |
| 5.2.13 | `test_book_wide_fair_pruning_prevents_second_half_starvation` | [`word_wise.rs#L2545-L2598`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L2545-L2598) | With `max_total_glosses: 30`, retains all 10 Diff-1 glosses and uniformly samples 20 Diff-5 glosses across both halves of `0..100_000`. | PASS |

### 2.3 Additional QA Edge-Case & End-to-End Tests Added

1. **`test_cvc_orthography_and_min_word_len_boundaries`** ([`dictionary.rs#L1669-L1694`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1669-L1694)):
   - Directly exercises `ends_in_single_vowel_consonant` boundary cases (`"mat"`, `"it"`, `"rop"` -> `true`; `"wait"`, `"fast"`, `"fox"`, `"pay"`, `"a"` -> `false`).
   - Verifies `min_word_len = 3` boundary behavior (`"mat"` / `"mats"` / `"wry"` vs `"it"` / `"its"`).
2. **`test_pipeline_word_wise_five_tiers_sqlite_and_precision_guards`** ([`tests/pipeline_tests.rs#L1391-L1506`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/pipeline_tests.rs#L1391-L1506)):
   - End-to-end EPUB $\rightarrow$ `ConversionPipeline::run_with_log_path` $\rightarrow$ `.kll` SQLite verification.
   - Executes Kindle's client-side slider query `SELECT COUNT(*) FROM glosses WHERE difficulty <= ?1` for all 5 notches (`1..=5`) and asserts strict monotonic growth across all 5 tiers.
   - Verifies `<h1>An Abstruse Prologue</h1>` emits 0 glosses while maintaining exact PID offset parity, exercises `semi-elucidate` compound fallback, and confirms the precision-guard trap paragraph (`Grace`, `led`, `apr`, `married`, `paying`, `phones`, `crossed`, `setting`, `pointed`, `putting`, `finally`, `supply`) produces zero false-positive glosses.

### 2.4 Existing Integration, Packager, CLI & Documentation Parity

- [`src/packager/tests/links_and_navigation.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/links_and_navigation.rs): All 4 `WordWisePacingConfig` test overrides (lines `1802`, `1922`, `2807`, `3280`) preserve test isolation and pass UTF-16 PID parity checks.
- [`tests/cli_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/cli_tests.rs): All 24 CLI integration tests pass, including Word Wise flag toggles and zero-gloss/non-English `.kll` omission checks.
- [`docs/WORD_WISE.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L282-L303): Sections 8.2 and 8.3 accurately document `lookup_with_context`, `COMMON_ENGLISH_LEMMAS`, `CASE_SENSITIVE_ACRONYMS`, proper-noun guards, suffix rules, and 5-tier pacing defaults.
- `BUILTIN_VOCABULARY` alignment ([`dictionary.rs#L215-L835`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L215-L835)): Verified `ruinous` in `// Difficulty 4` and `wry`, `incapable`, `lever`, `mansion`, `shiver`, `splendid` in `// Difficulty 5`, with all 8 preserved baseline entries intact.

---

## 3. Full Verification Matrix Results

All commands were executed sequentially after the final test additions and observed with exit code `0`:

```bash
$ cargo fmt --all -- --check
# Exit code: 0 (0 formatting differences)

$ cargo test
# Exit code: 0
#   src/lib.rs:                      387 passed; 0 failed; 0 ignored (12.45s)
#   src/main.rs:                       4 passed; 0 failed; 0 ignored (0.00s)
#   tests/cli_tests.rs:               24 passed; 0 failed; 0 ignored (0.12s)
#   tests/container_boundary_tests.rs: 19 passed; 0 failed; 0 ignored (0.00s)
#   tests/pipeline_tests.rs:          15 passed; 0 failed; 0 ignored (0.26s)
#   tests/sync_sanitize_tests.rs:     10 passed; 0 failed; 0 ignored (0.00s)
#   Doc-tests kfx_converter:           0 passed; 0 failed; 0 ignored (0.00s)
# Total: 459 passed; 0 failed; 0 ignored

$ cargo test --features gui
# Exit code: 0
#   src/lib.rs:                      387 passed; 0 failed; 0 ignored (11.51s)
#   src/main.rs:                       4 passed; 0 failed; 0 ignored (0.00s)
#   src/ui/main.rs:                   53 passed; 0 failed; 0 ignored (0.01s)
#   tests/cli_tests.rs:               24 passed; 0 failed; 0 ignored (0.19s)
#   tests/container_boundary_tests.rs: 19 passed; 0 failed; 0 ignored (0.01s)
#   tests/pipeline_tests.rs:          15 passed; 0 failed; 0 ignored (0.26s)
#   tests/sync_sanitize_tests.rs:     10 passed; 0 failed; 0 ignored (0.00s)
#   Doc-tests kfx_converter:           0 passed; 0 failed; 0 ignored (0.00s)
# Total: 512 passed; 0 failed; 0 ignored

$ cargo clippy --all-targets --all-features -- -D warnings
# Exit code: 0 (Finished `dev` profile in 8.06s; 0 workspace warnings/errors)
```

*(Note: Cargo printed the upstream dependency notice `proc-macro-error2 v2.0.1` future-incompat warning under `--features gui` / `--all-features`, with 0 warnings in `kfx-converter` workspace targets.)*

---

## 4. QA Sign-Off

- [x] Every test case in `docs/specs/spec-word-wise-selection-algorithm.md` Section 5.1 & 5.2 exists, is deterministic, and passes.
- [x] Additional edge-case coverage added for `ends_in_single_vowel_consonant` / `min_word_len = 3` (`"mat"` vs `"it"`) and end-to-end 5-tier `.kll` SQLite `WHERE difficulty <= K` scaling.
- [x] `cargo fmt --all -- --check`, `cargo test` (459/459), `cargo test --features gui` (512/512), and `cargo clippy --all-targets --all-features -- -D warnings` all pass with exit code `0`.

**Result: APPROVED (PASS)**
