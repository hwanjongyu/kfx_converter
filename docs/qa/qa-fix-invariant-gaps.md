# QA Report: Phase 2 — Invariant-Gap Bug Fixes (`ION-GAP-1`, `WEB-GAP-1`, `WW-GAP-1`, `SYS-GAP-1`)

> **Overall Verdict:** **PASS** *(All 8 verification commands exited `0` with zero failures and zero warnings; scope is strictly confined to the 4 fixes and matching property/unit tests; `wasm/` and `.github/` are untouched; zero stray `proptest-regressions` files exist.)*
> **Spec:** [spec-property-tests-and-invariants.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/spec-property-tests-and-invariants.md)
> **Related Stage 1 QA:** [qa-property-tests-and-invariants.md](file:///home/drew/github/hwanjongyu/kfx_converter/docs/qa/qa-property-tests-and-invariants.md)
> **Toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`
> **Date:** 2026-12-21
> **Mode:** Strict Read-Only QA (no `.rs`, `Cargo.toml`, `Cargo.lock`, or workflow files modified; only this QA report written)

---

## 1. Command Verification Matrix

| # | Command | Exit Code | Verdict | Test Counts / Notes | Wall Time |
| --- | --- | --- | --- | --- | --- |
| 1 | `cargo fmt -- --check` | `0` | **PASS** | Zero formatting diffs across workspace (0 stdout / 0 stderr lines) | `1.32s` |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | **PASS** | Zero clippy warnings/errors (compile `1.88s`; pre-existing `proc-macro-error2 v2.0.1` future-incompat notice only) | `1.96s` |
| 3 | `cargo test --locked --all-features` | `0` | **PASS** | **`696 passed; 0 failed; 0 ignored`** across 14 test binaries + 0 doctests (compile `0.89s`) | `15.21s` |
| 4 | `cargo test --locked --lib --no-default-features` | `0` | **PASS** | **`493 passed; 0 failed; 0 ignored`** (compile `8.76s`, test `13.56s`) | `22.37s` |
| 5 | `cargo test --locked --no-default-features --features cli` | `0` | **PASS** | **`636 passed; 0 failed; 0 ignored`** across 13 test binaries + 0 doctests (compile `31.99s`) | `50.34s` |
| 6 | `cargo test --locked --no-default-features --features gui --bin kfx-studio` | `0` | **PASS** | **`60 passed; 0 failed; 0 ignored`** (compile `31.13s`, test `0.02s`) | `31.26s` |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | `0` | **PASS** | Zero rustdoc warnings/errors (compile `7.67s`; pre-existing `proc-macro-error2 v2.0.1` future-incompat notice only) | `7.80s` |
| 8 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | `0` | **PASS** | `kfx-converter` + `kfx-converter-wasm` checked cleanly (`1.93s`) | `1.97s` |

*Total matrix execution time:* `132.23s` (`2m12s`). No failures, no ignored tests, no panics, no new compiler/clippy/rustdoc warnings.

### 1.1 `cargo test --locked --all-features` Binary Breakdown

| Test Binary | Passed | Failed | Ignored | Duration |
| --- | --- | --- | --- | --- |
| `unittests src/lib.rs` | 493 | 0 | 0 | `12.14s` |
| `unittests src/main.rs` (`kfx-conv`) | 5 | 0 | 0 | `0.00s` |
| `unittests src/ui/main.rs` (`kfx-studio`) | 60 | 0 | 0 | `0.01s` |
| `tests/cli_tests.rs` | 25 | 0 | 0 | `0.08s` |
| `tests/container_boundary_tests.rs` | 21 | 0 | 0 | `0.00s` |
| `tests/pipeline_tests.rs` | 17 | 0 | 0 | `0.12s` |
| `tests/prop_container.rs` | 7 | 0 | 0 | `0.03s` |
| `tests/prop_css_and_xhtml.rs` | 7 | 0 | 0 | `0.29s` |
| `tests/prop_ion.rs` | 16 | 0 | 0 | `0.10s` |
| `tests/prop_packager_and_symbols.rs` | 7 | 0 | 0 | `0.53s` |
| `tests/prop_sync_sanitize.rs` | 8 | 0 | 0 | `0.10s` |
| `tests/prop_word_wise.rs` | 13 | 0 | 0 | `0.42s` |
| `tests/sync_sanitize_tests.rs` | 13 | 0 | 0 | `0.03s` |
| `tests/word_wise_quality_tests.rs` | 4 | 0 | 0 | `0.00s` |
| `Doc-tests kfx_converter` | 0 | 0 | 0 | `0.00s` |
| **Total (`--all-features`)** | **696** | **0** | **0** | — |

### 1.2 `cargo test --locked --no-default-features --features cli` Binary Breakdown

| Test Binary | Passed | Failed | Ignored | Duration |
| --- | --- | --- | --- | --- |
| `unittests src/lib.rs` | 493 | 0 | 0 | `16.18s` |
| `unittests src/main.rs` (`kfx-conv`) | 5 | 0 | 0 | `0.00s` |
| `tests/cli_tests.rs` | 25 | 0 | 0 | `0.08s` |
| `tests/container_boundary_tests.rs` | 21 | 0 | 0 | `0.00s` |
| `tests/pipeline_tests.rs` | 17 | 0 | 0 | `0.11s` |
| `tests/prop_container.rs` | 7 | 0 | 0 | `0.03s` |
| `tests/prop_css_and_xhtml.rs` | 7 | 0 | 0 | `0.26s` |
| `tests/prop_ion.rs` | 16 | 0 | 0 | `0.10s` |
| `tests/prop_packager_and_symbols.rs` | 7 | 0 | 0 | `0.54s` |
| `tests/prop_sync_sanitize.rs` | 8 | 0 | 0 | `0.09s` |
| `tests/prop_word_wise.rs` | 13 | 0 | 0 | `0.40s` |
| `tests/sync_sanitize_tests.rs` | 13 | 0 | 0 | `0.03s` |
| `tests/word_wise_quality_tests.rs` | 4 | 0 | 0 | `0.00s` |
| `Doc-tests kfx_converter` | 0 | 0 | 0 | `0.00s` |
| **Total (`--features cli`)** | **636** | **0** | **0** | — |

### 1.3 Targeted Gap-Probe & Boundary Test Results (Observed in Both `--all-features` and `--features cli`)

- `util::prop_tests::probe_web_gap_1_resolve_zip_path_precondition` ... `ok`
- `storage::prop_tests::probe_sys_gap_1_is_dos_reserved_ascii_vs_unicode_ws` ... `ok`
- `storage::prop_tests::probe_sys_gap_1_clamp_and_dos_reserved_unicode_ws` ... `ok`
- `probe_ion_gap_1_unparseable_decimal_coerces_to_zero` (`tests/prop_ion.rs`) ... `ok`
- `test_ion_extreme_boundaries` (`tests/prop_ion.rs`) ... `ok`
- `probe_sys_gap_1_unicode_ws_and_dos_reserved` (`tests/prop_sync_sanitize.rs`) ... `ok`
- `probe_ww_gap_1_wwk1_case_collision_order` (`tests/prop_word_wise.rs`) ... `ok`

*(Pre-existing unrelated probes `probe_kfx_gap_1_extract_isbn_checksum_and_separators`, `probe_web_gap_2_nul_char_ref_asymmetry`, `probe_ww_gap_2_non_ascii_case_expansion_no_panic`, and `test_probe_unmounted_usb_kindle_mock_sysfs` also passed.)*

---

## 2. Scope & Working-Tree Hygiene Audit

| Check | Command | Output / Result | Verdict |
| --- | --- | --- | --- |
| Modified files list | `git status --short` | 6 source files (`src/enhancements/dictionary.rs`, `src/epub/mod.rs`, `src/epub/nav.rs`, `src/ion.rs`, `src/storage.rs`, `src/util.rs`) + 3 Stage-1 property test files (`tests/prop_ion.rs`, `tests/prop_sync_sanitize.rs`, `tests/prop_word_wise.rs`). Total diff: `9 files changed, 109 insertions(+), 55 deletions(-)`. | **PASS** |
| Zero changes to `wasm/` or `.github/` | `git diff --stat -- wasm/ .github/` | Empty output (0 bytes changed). | **PASS** |
| Zero stray `proptest-regressions` files | `find . -maxdepth 4 \( -name 'proptest-regressions' -o -name '*.proptest-regressions' \) -print` | Empty output (none found). | **PASS** |
| `Cargo.toml` / `Cargo.lock` untouched | `git status --short` | Not modified. | **PASS** |

---

## 3. Per-Fix Invariant Verification Summary

### 3.1 `ION-GAP-1` — [src/ion.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs) & [tests/prop_ion.rs](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_ion.rs) — **PASS**
- **Fallible API (`try_write_decimal`)**: `pub fn try_write_decimal(&mut self, s: &str) -> Result<(), IonError>` (line 530) calls `parse_decimal_wide(s).ok_or_else(|| IonError::MalformedIon(...))?` **before** any mutation of `self.buf`, so unparseable inputs return `Err(IonError::MalformedIon(_))` and emit zero bytes (`prop_assert!(w_try.into_bytes().is_empty())` passes).
- **Infallible API preserved (`write_decimal`)**: `pub fn write_decimal(&mut self, s: &str)` (line 568) stays infallible returning `()`, delegates to `Self::try_write_decimal`, and falls back to `self.write_typed_bytes(0x50, &[0x80])` on error for backwards compatibility (verified to round-trip as `IonValue::Decimal("0.0")`).
- **Ion 1.0 `'d'`/`'D'` exponent marker**: `parse_decimal_wide` (line 216) splits on `['e', 'E', 'd', 'D']`. Verified by `test_ion_extreme_boundaries` for `"-0d0"`, `"123d-2"`, `"123D-2"`, `"-5d1"`, `"-0.0"`, `"0"`.
- **Reader behavior note (`mag == 0`)**: In `IonReader::decode_value_bounded` ([src/ion.rs:1049-1052](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1049-L1052)), `sign` is computed as `if is_neg && mag > 0 { "-" } else { "" }` and when `exp == 0` the value is formatted as `format!("{}{}.0", sign, mag)`. Therefore, both positive and negative decimal zero (`[0x80]`) decode as `"0.0"` (stripping the negative sign on zero; `content_len == 0` returns `"0"`).

### 3.2 `WEB-GAP-1` — [src/util.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs), [src/epub/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs), [src/epub/nav.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/nav.rs) — **PASS**
- **`base_dir` backslash normalization**: `resolve_zip_path` ([src/util.rs:45-54](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs#L45-L54)) now computes `let normalized_base = base_dir.replace('\\', "/");` and uses it for both the emptiness check and `normalized_base.trim_matches('/')`. Verified by `probe_web_gap_1_resolve_zip_path_precondition` (`resolve_zip_path(r"OEBPS\sub", &tail) == format!("OEBPS/sub/{tail}")`).
- **All 5 OPF manifest call sites percent-decode before `resolve_zip_path`**:
  1. [src/epub/mod.rs:302](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L302) (manifest CSS loading): `Self::resolve_zip_path(&opf_dir, &Self::decode_percent(&item.href))`
  2. [src/epub/mod.rs:344](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L344) (manifest resources / `href_to_id`): `decoded_href = Self::decode_percent(&item.href)` → `Self::resolve_zip_path(&opf_dir, &decoded_href)`
  3. [src/epub/mod.rs:425](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L425) (spine manifest lookup / `href_to_section`): `decoded_href = Self::decode_percent(&item.href)` → `Self::resolve_zip_path(&opf_dir, &decoded_href)`
  4. [src/epub/nav.rs:114](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/nav.rs#L114) (EPUB 3 `nav.xhtml`): `resolve_zip_path(opf_dir, &decode_percent(&item.href))`
  5. [src/epub/nav.rs:163](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/nav.rs#L163) (EPUB 2 `.ncx`): `resolve_zip_path(opf_dir, &decode_percent(&item.href))`
- *(Verified via `git grep -n "resolve_zip_path" -- src/` that all other non-test call sites — `src/epub/mod.rs:513`, `src/epub/nav.rs:842`, `src/epub/xhtml/mod.rs:126`, `src/epub/xhtml/parser.rs:820`, `src/ir.rs:1178`, `src/packager/core.rs:103` — also decode before calling `resolve_zip_path`.)*

### 3.3 `WW-GAP-1` — [src/enhancements/dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs) & [tests/prop_word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_word_wise.rs) — **PASS**
- **Case-collision rejection in `from_wwk1_bytes`**: Lines [472-478](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L472-L478) compute `let lower = lemma.to_lowercase();` and return `Err(DictionaryError::InvalidFormat(...))` if `map.contains_key(&lower)`, replacing the silent `map.entry(...).or_insert(...)` drop.
- Verified by `probe_ww_gap_1_wwk1_case_collision_order` constructing raw WWK1 bytes with `"A{tail}"` and `"a{tail}"` and asserting `matches!(res, Err(DictionaryError::InvalidFormat(_)))`.

### 3.4 `SYS-GAP-1` — [src/storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs) & [tests/prop_sync_sanitize.rs](file:///home/drew/github/hwanjongyu/kfx_converter/tests/prop_sync_sanitize.rs) — **PASS**
- **Unicode whitespace & zero-width format trimming in `is_dos_reserved`**: Lines [1728-1730](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L1728-L1730) trim `c.is_whitespace() || matches!(c, '\u{200B}'..='\u{200D}' | '\u{FEFF}') || c == '.'` before checking the 22 DOS device stems case-insensitively.
- Verified by `probe_sys_gap_1_is_dos_reserved_ascii_vs_unicode_ws` (including idempotency of `"book_CON\u{00A0}.txt"`, `"book_CON\u{200B}"`, and `sanitize_sidecar_stem("CON\u{200B}") == Some("id_CON\u{200B}")`) and `probe_sys_gap_1_unicode_ws_and_dos_reserved` (all 22 DOS devices × Unicode whitespace/zero-width chars receive `"book_"` prefix and stay idempotent and `<= 128` bytes).

---

## 4. Verbatim Diagnostics Summary

- **Only non-zero-noise stderr line across Cargo runs:** pre-existing future-incompatibility notice on transitive dependency `proc-macro-error2 v2.0.1` (`clippy`, `test --all-features`, `test --features gui`, `doc`).
- **No modifications made to source, tests, `Cargo.toml`, `Cargo.lock`, `wasm/`, or `.github/`.**
- **No `git commit` or `git push` executed.**
