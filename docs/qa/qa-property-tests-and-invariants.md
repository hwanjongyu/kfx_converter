# QA Report: Stage 1 — Historical-Bug Property Tests & Implicit Invariant Verification

> **Overall Verdict (Attempt 3/3):** **PASS** *(All §6.2 verification commands pass with zero failures and zero warnings; both test-code defects caught in Attempts 1/3 and 2/3 are fixed, regression files are removed, `wasm/` and `.github/` are untouched, and added property-test runtime stays well below the `< 5.0s` budget.)*
> **Spec:** [spec-property-tests-and-invariants.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/spec-property-tests-and-invariants.md)
> **Toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`
> **Date:** 2026-12-21
> **Mode:** Strict Read-Only QA (no `.rs`, `Cargo.toml`, `Cargo.lock`, or workflow files modified)

---

## 1. Final Verification Matrix (Spec §6.2 — Attempts 2/3 & 3/3)

| # | Command | Verified In | Exit Code | Result | Test Counts / Notes | Duration |
| --- | --- | --- | --- | --- | --- | --- |
| 1 | `cargo fmt -- --check` | Attempt 3/3 | `0` | **PASS** | Clean formatting across workspace | < 1s |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | Attempt 3/3 | `0` | **PASS** | Zero clippy warnings/errors (pre-existing `proc-macro-error2 v2.0.1` future-incompat notice only) | 0.37s |
| 3 | `cargo test --locked --no-default-features --features cli -- --format=terse` | Attempt 3/3 | `0` | **PASS** | **`636 passed; 0 failed; 0 ignored`** (13 binaries + 0 doctests; includes fixed `tests/prop_ion.rs` 16/16) | compile 0.93s / wall 16.76s |
| 4 | `cargo test --locked --all-features --test prop_ion -- --format=terse` | Attempt 3/3 | `0` | **PASS** | **`16 passed; 0 failed; 0 ignored`** (includes `test_decimal_negative_shift_trailing_zeros_canonical`) | compile 1.48s / test 0.11s / wall 1.64s |
| 5 | `cargo test --locked --all-features -- --format=terse` | Attempt 2/3* | `0` | **PASS** | **`695 passed; 0 failed; 0 ignored`** (14 binaries + 0 doctests; only `tests/prop_ion.rs` changed since, adding +1 test → **696** total tests) | compile 16.67s / wall 32.29s |
| 6 | `cargo test --locked --lib --no-default-features -- --format=terse` | Attempt 2/3* | `0` | **PASS** | **`493 passed; 0 failed; 0 ignored`** (`src/` untouched since Attempt 2/3) | compile 0.31s / test 12.12s |
| 7 | `cargo test --locked --no-default-features --features gui --bin kfx-studio -- --format=terse` | Attempt 2/3* | `0` | **PASS** | **`60 passed; 0 failed; 0 ignored`** (`src/ui/` untouched since Attempt 2/3) | compile 0.32s / test 0.01s |
| 8 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | Attempt 2/3* | `0` | **PASS** | Zero rustdoc warnings/errors | 7.01s |
| 9 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | Attempt 2/3* | `0` | **PASS** | `kfx-converter-wasm` clean (dev-dependencies not linked) | 0.28s |
| 10 | `cargo audit` | Attempt 1/3 | N/A | **SKIP** | `cargo-audit` not installed locally (`which cargo-audit` returned non-zero); runs in CI `security-audit` job | — |

\* Only `tests/prop_ion.rs` was edited between Attempt 2/3 and Attempt 3/3 (and `tests/prop_ion.proptest-regressions` removed). Note: `tests/prop_ion.rs` was re-verified under both `--no-default-features --features cli` and `--all-features` in Attempt 3/3 (16/16).

### 1.1 Attempt 3/3 `--no-default-features --features cli` Binary Breakdown

| Test Binary | Passed | Failed | Ignored | Time |
| --- | --- | --- | --- | --- |
| `unittests src/lib.rs` | 493 | 0 | 0 | 13.79s |
| `unittests src/main.rs` (`kfx-conv`) | 5 | 0 | 0 | 0.00s |
| `tests/cli_tests.rs` | 25 | 0 | 0 | 0.05s |
| `tests/container_boundary_tests.rs` | 21 | 0 | 0 | 0.00s |
| `tests/pipeline_tests.rs` | 17 | 0 | 0 | 0.07s |
| `tests/prop_container.rs` | 7 | 0 | 0 | 0.03s |
| `tests/prop_css_and_xhtml.rs` | 7 | 0 | 0 | 0.21s |
| `tests/prop_ion.rs` | 16 | 0 | 0 | 0.10s |
| `tests/prop_packager_and_symbols.rs` | 7 | 0 | 0 | 0.56s |
| `tests/prop_sync_sanitize.rs` | 8 | 0 | 0 | 0.09s |
| `tests/prop_word_wise.rs` | 13 | 0 | 0 | 0.37s |
| `tests/sync_sanitize_tests.rs` | 13 | 0 | 0 | 0.06s |
| `tests/word_wise_quality_tests.rs` | 4 | 0 | 0 | 0.02s |
| `Doc-tests kfx_converter` | 0 | 0 | 0 | 0.00s |
| **Total (`--features cli`)** | **636** | **0** | **0** | — |

### 1.2 Property-Test Runtime Breakdown vs `< 5.0s` Budget

| Suite | Tests | Test-Harness Time | Source Run |
| --- | --- | --- | --- |
| `tests/prop_container.rs` | 7 | `0.03s` | Attempt 3/3 (`--features cli`) |
| `tests/prop_css_and_xhtml.rs` | 7 | `0.21s` | Attempt 3/3 (`--features cli`) |
| `tests/prop_ion.rs` | 16 | `0.11s` | Attempt 3/3 (`--all-features`) |
| `tests/prop_packager_and_symbols.rs` | 7 | `0.56s` | Attempt 3/3 (`--features cli`) |
| `tests/prop_sync_sanitize.rs` | 8 | `0.09s` | Attempt 3/3 (`--features cli`) |
| `tests/prop_word_wise.rs` | 13 | `0.37s` | Attempt 3/3 (`--features cli`) |
| **Subtotal (`tests/prop_*.rs`)** | **58** | **`1.37s`** | — |
| Unit `prop_`/`probe_` (`src/lib.rs -- prop_`) | 37 | `0.64s` | Attempt 2/3 (`--all-features`) |
| `test_strip_part_suffix_edge_cases` | 1 | `0.00s` | Attempt 2/3 (`--all-features`) |
| `test_is_non_body_nav_exhaustive_matrix` | 1 | `0.00s` | Attempt 2/3 (`--all-features`) |
| **Total Added Property-Test Runtime** | **97** | **`2.01s`** | **PASS** (`< 5.0s` budget) |

---

## 2. QA Loop Resolution History (3/3 Attempts)

| Attempt | Verdict | Issue Caught | Resolution |
| --- | --- | --- | --- |
| **1/3** | FAIL | `packager::tests::prop_tests::prop_strip_part_suffix_prefix_and_semantics` (`base = "__p0", suffix = ""`): test checked `suffix` instead of full `input` when `base` already ended in `_p<digits>`. | Fixed in `src/packager/tests/prop_tests.rs:122-174` + added `test_strip_part_suffix_edge_cases`; deleted `proptest-regressions/packager/tests/prop_tests.txt`. Verified PASS in Attempts 2/3 & 3/3. |
| **2/3** | FAIL | `tests/prop_ion.rs::prop_decimal_i128_negative_shift_roundtrip` (`neg = false, mag = 1267458959020694766566012573145726700, shift = 1`): loop stopped stripping trailing zeros once `s == 0`, producing `...70.0` instead of canonical `...7e1`. | Fixed via `canonical_decimal_from_mag_shift` + added `test_decimal_negative_shift_trailing_zeros_canonical` in `tests/prop_ion.rs:198-209, 402-430`; deleted `tests/prop_ion.proptest-regressions`. Verified PASS in Attempt 3/3. |
| **3/3** | **PASS** | None. | Clean green across `fmt`, `clippy`, `--features cli`, `--all-features --test prop_ion`, and post-run hygiene checks. |

---

## 3. Diff, Cleanup & Hygiene Audit (Attempt 3/3)

| Check | Result |
| --- | --- |
| `proptest-regressions/` directory | **ABSENT** (**PASS**) |
| `tests/prop_ion.proptest-regressions` | **ABSENT** (**PASS**) |
| `wasm/` untouched | Empty `git status --short -- wasm/` (**PASS**) |
| `.github/` workflows untouched | Empty `git status --short -- .github/` (**PASS**) |
| `Cargo.toml` / `Cargo.lock` | `proptest = "1.12.0"` resolved under `[dev-dependencies]` only (`rand_xorshift 0.5.0`, `unarray 0.1.4` transitive dev-only deps) (**PASS**) |
| `src/enhancements/dictionary.rs` diff | Strictly `#[cfg(test)] mod prop_tests { ... }` only (**PASS**) |
| `#[ignore]` stubs | None (**PASS**) |
| `#[cfg(kani)]` / `unexpected_cfgs` | None (**PASS**) |
| Widened production visibility | None (**PASS**) |
| Unintended / stray files in `git status --short` | None (**PASS**) |

### Factual Note on Stemming Fixture (`"finessed"`)
- Documented in [tests/prop_word_wise.rs:373-375](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_word_wise.rs#L373-L375): when **both** `"finess"` and `"finesse"` exist in a dictionary, `-ed` strips before `-d`, so `"finessed"` resolves to `"finess"` rather than `"finesse"`. With only `"finesse"` present (matching commit `674f011`'s fixture), `"finessed"` resolves to `"finesse"` (`Some((2, 13))`).

---

## 4. Spec §4.6 Gap Triage Table (For Separate Follow-Up `fix:` Commits)

| Gap ID | Test Name | File:Line | Observed Behavior | Verdict |
| --- | --- | --- | --- | --- |
| `ION-GAP-1` | `probe_ion_gap_1_unparseable_decimal_coerces_to_zero` (plus `test_ion_extreme_boundaries`) | [prop_ion.rs](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_ion.rs) | `IonWriter::write_decimal` (`src/ion.rs:528-533`) silently encodes arbitrary unparseable strings (and `"-0d0"`) as `[0x51, 0x80]` → `"0.0"`. | **Real Bug Candidate** (low-severity silent coercion) |
| `WEB-GAP-1` | `probe_web_gap_1_resolve_zip_path_precondition` | [util.rs:546](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs#L546-L557) | `resolve_zip_path("OEBPS", "%2e%2e/{tail}")` leaves `%2e%2e` untouched so late `decode_percent` yields `"../"`; `resolve_zip_path(r"OEBPS\sub", &tail)` keeps `'\\'` in `base_dir`. 5 call sites call `resolve_zip_path` before `decode_percent` (`src/epub/mod.rs:302,343,424`, `src/epub/nav.rs:114,163`; `src/epub/opf.rs:88` only XML-unescapes `href`), while 6 decode first. Lookup uses in-memory `ZipEntryIndex::resolve` (`src/epub/archive.rs:426`). | **Real Bug Candidate** (inconsistent decode-before-resolve ordering + `base_dir` backslash normalization) |
| `WEB-GAP-2` | `probe_web_gap_2_nul_char_ref_asymmetry` | [util.rs:562](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs#L562-L583) | `quick-xml 0.42.0` `resolve_char_ref()` rejects code point `0` (`ParseCharRefError::IllegalCharacter(0)`), so `decode_general_ref` preserves `"&#0;"` and `"&#x0;"` verbatim — matching `decode_html_entities`. | **Benign** |
| `WW-GAP-1` | `probe_ww_gap_1_wwk1_case_collision_order` | [prop_word_wise.rs:189](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_word_wise.rs#L189-L206) | `to_wwk1_bytes` writes keys in raw byte order (`'A' < 'a'`), and `from_wwk1_bytes` uses `entry(lemma.to_lowercase()).or_insert(...)`, so `"A{tail}"` silently drops `"a{tail}"`. | **Real Bug Candidate** (silent data loss on mixed-case colliding keys) |
| `WW-GAP-2` | `probe_ww_gap_2_non_ascii_case_expansion_no_panic` | [prop_word_wise.rs:210](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_word_wise.rs#L210-L223) | `lookup_with_context` handles `"İstanbul"`, `"İSTANBUL"`, `"Straße"`, `"STRASSE"`, `"ẞ"` with suffixes without panicking. | **Benign** |
| `KFX-GAP-1` | `probe_kfx_gap_1_extract_isbn_checksum_and_separators` | [prop_tests.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/prop_tests.rs) | Accepts checksum-invalid `"0000000000"` and `"9780000000000"`; strips only ASCII `'-'` and `' '` (returns `None` for `\u{00A0}`, `\t`, `\u{2013}`). | **Intentional** (minor separator-stripping gap) |
| `SYS-GAP-1` | `probe_sys_gap_1_unicode_ws_and_dos_reserved`, `probe_sys_gap_1_clamp_and_dos_reserved_unicode_ws`, `probe_sys_gap_1_is_dos_reserved_ascii_vs_unicode_ws` | [prop_sync_sanitize.rs:130](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_sync_sanitize.rs#L130-L143), [storage.rs:2580](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L2580-L2600) | `clamp_and_trim_filename` and `sanitize_filename` hold UTF-8/byte/idempotence bounds. `is_dos_reserved` checks `is_ascii_whitespace()` only, so `"CON\u{00A0}.txt"` and `"CON\u{200B}"` return `false` and are not prefixed with `"book_"`. | **Real Bug Candidate** (minor ASCII vs Unicode whitespace mismatch) |

### Spec Alignment Note (`SYS-7`)
- `parse_gio_list_line` ([storage.rs:2569-2576](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L2569-L2576)) defaults non-numeric size to `0` and unknown kind to `GioEntryKind::Other` rather than rejecting them.

---

## 5. Final Sign-Off

Stage 1 is **READY FOR PHASE 3 FINAL REVIEW (`code-reviewer`)**. No production code, workflow files, or `wasm/` crates were modified for §4.6 gap candidates (kept strictly out of scope per Spec §6.3).
