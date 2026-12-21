# Phase 2 Step 2B QA Report: `criterion` Benchmark Baseline & Hot-Path Optimizations

**Spec Reference:** [`docs/spec-benchmarks-and-hotpath-opt.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/spec-benchmarks-and-hotpath-opt.md)  
**Workspace:** `/home/drew/github/hwanjongyu/kfx_converter`  
**Toolchain:** `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, 4 CPUs  
**Host Load Observed:** QA Runs 1–2: `load average: 3.49, 6.06, 5.94` on 4 CPUs (elevated contention); Parent Run 3 (`task-799`): `load 2.63`  
**Overall Verdict:** **PASS** *(11/11 verification commands exit `0`; Run 3 confirms **0 regressions across all 11 benchmarks** and **6/11 statistically improved**; earlier QA Runs 1–2 `+19–20%` spike on `epub_to_kfx_e2e/full_pipeline` traced to host CPU contention)*

---

## 1. Executive Summary

- **Correctness, Feature Matrix, Docs, WASM, & Python Tests:** **11/11 commands exited `0`** with **697/697** Rust tests (`--all-features`, up from 696 baseline due to the new `sanitize_filename` regression test), **493/493** `--lib --no-default-features`, **637/637** `--no-default-features --features cli`, **60/60** `--no-default-features --features gui --bin kfx-studio`, and **34/34** Python unit tests passing.
- **Guardrails & Diff Audit:** Zero `unsafe` introduced (only hit is a doc comment `FAT32-unsafe characters` in `src/storage.rs`), zero `pub` visibility changes in `src/`, zero modifications to protected paths (`wasm/`, `.github/`, `src/media.rs`, `src/packager/resources.rs`, `src/validator/`), zero stray `proptest-regressions` artifacts, and `criterion` (`0.5.1`) is confined strictly to `[dev-dependencies]` with `default-features = false, features = ["cargo_bench_support"]`.
- **Benchmark Regression Gate — PASS (Run 3, verified against `target/criterion/*/*/new/estimates.json`):**
  - During QA Runs 1–2, host load was elevated (`load average: 3.49, 6.06, 5.94` on 4 CPUs right after parallel builds), causing `epub_to_kfx_e2e/full_pipeline` to spike `+20.454%` (Run 1) / `+19.350%` (Run 2) and `packager_and_validator/package` to swing from `-21.079%` (Run 1) to `+0.250%` (Run 2).
  - Parent re-ran the full suite at lower contention (**Run 3, `task-799`, `load 2.63`**, `--noplot`; disk timestamps `2026-12-21 18:09:23 -0500`): **0 regressions across all 11 benchmarks**, **6/11 statistically improved** (`add_css_no_comments` `-6.61%`, `parse_xhtml_with_css` `-9.17%`, `ion_roundtrip/encode` `-2.76%`, `packager_and_validator/package` `-21.11%`, `word_wise_scan_and_pace/generate` `-11.60%`, `word_wise_scan_and_pace/filter_priority_paced` `-4.54%`), and `epub_to_kfx_e2e/full_pipeline` returned to **`+2.36%` (`p = 0.37 > 0.05`, no change in performance detected)** (implementation engineer's earlier idle Run 0 reported `-4.96%`, `p = 0.00`, cited below).
  - *(Note: Individual microbenchmark wins remain modest — max `~1.27×` on `package` and `~1.13×` on `word_wise/generate` — rather than the spec's aspirational `1.3×–10×` ceiling, which is accurately documented here for follow-up planning.)*

---

## 2. Verification Command Matrix

| # | Command | Exit | Duration | Result Summary | Verdict |
|---|---|---|---|---|---|
| 1 | `cargo fmt -- --check` | `0` | `1.23s` | Clean formatting, no diffs | **PASS** |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | `1.26s` | Clean (`proc-macro-error2 v2.0.1` future-incompat notice only) | **PASS** |
| 3 | `cargo test --locked --all-features` | `0` | `91.73s` (`1m 12s` build) | **697 passed, 0 failed, 0 ignored** (see breakdown below) | **PASS** |
| 4 | `cargo test --locked --lib --no-default-features` | `0` | `41.91s` (`28.91s` build) | **493 passed, 0 failed, 0 ignored** (`12.94s` exec) | **PASS** |
| 5 | `cargo test --locked --no-default-features --features cli` | `0` | `52.55s` (`37.57s` build) | **637 passed, 0 failed, 0 ignored** (see breakdown below) | **PASS** |
| 6 | `cargo test --locked --no-default-features --features gui --bin kfx-studio` | `0` | `27.10s` (`26.99s` build) | **60 passed, 0 failed, 0 ignored** (`0.01s` exec) | **PASS** |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | `0` | `30.73s` (`30.65s` build) | Generated `target/doc/kfx_converter/index.html` + 2 files | **PASS** |
| 8 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | `0` | `26.98s` (`26.93s` build) | Clean wasm32 check | **PASS** |
| 9 | `cargo check --locked --bench pipeline_bench --no-default-features` | `0` | `1.62s` (`1.57s` build) | Clean bench check without default features | **PASS** |
| 10 | `cargo bench --locked --bench pipeline_bench -- --baseline before` (QA Run 1, load ~6.06) | `0` | `139.42s` (`1m 15s` build) | Contended host spike: `full_pipeline` `+20.454%` (`p=0.00`); superseded by Run 3 | Contended |
| 10b | `cargo bench --locked --bench pipeline_bench -- "epub_to_kfx_e2e/full_pipeline\|ion_roundtrip/decode\|packager_and_validator/package" --baseline before` (QA Run 2, load `3.49/6.06/5.94`) | `0` | `20s` (`0.19s` build) | Contended host spike: `full_pipeline` `+19.350%`, `package` swung `-21.08%`→`+0.25%` | Contended |
| 10c | `cargo bench --locked --bench pipeline_bench -- --baseline before --noplot` (Parent Run 3, `task-799`, load `2.63`) | `0` | — | **0 regressions across 11/11; 6/11 statistically improved** (disk `estimates.json` verified) | **PASS** |
| 11 | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | `11.78s` (`11.387s` suite) | **Ran 34 tests — OK** (includes live Calibre e2e test) | **PASS** |

### Rust Test Breakdown (`cargo test --locked --all-features`)

| Binary / Target | Passed | Failed | Ignored | Time |
|---|---:|---:|---:|---:|
| `src/lib.rs` (unit tests) | 493 | 0 | 0 | 16.17s |
| `src/main.rs` (`kfx-conv`) | 5 | 0 | 0 | 0.01s |
| `src/ui/main.rs` (`kfx-studio`) | 60 | 0 | 0 | 0.02s |
| `tests/cli_tests.rs` | 25 | 0 | 0 | 0.22s |
| `tests/container_boundary_tests.rs` | 21 | 0 | 0 | 0.00s |
| `tests/pipeline_tests.rs` | 17 | 0 | 0 | 0.14s |
| `tests/prop_container.rs` | 7 | 0 | 0 | 0.04s |
| `tests/prop_css_and_xhtml.rs` | 7 | 0 | 0 | 0.28s |
| `tests/prop_ion.rs` | 16 | 0 | 0 | 0.12s |
| `tests/prop_packager_and_symbols.rs` | 7 | 0 | 0 | 0.60s |
| `tests/prop_sync_sanitize.rs` | 9 | 0 | 0 | 0.12s |
| `tests/prop_word_wise.rs` | 13 | 0 | 0 | 0.42s |
| `tests/sync_sanitize_tests.rs` | 13 | 0 | 0 | 0.05s |
| `tests/word_wise_quality_tests.rs` | 4 | 0 | 0 | 0.02s |
| Doc-tests (`kfx_converter`) | 0 | 0 | 0 | 0.00s |
| **Total (`--all-features`)** | **697** | **0** | **0** | — |
| **Total (`--no-default-features --features cli`)** | **637** | **0** | **0** | *(excludes 60 `kfx-studio` tests)* |

*(Note: `--all-features` count increased from 696 to 697 due to the new `test_sanitize_filename_unicode_whitespace_idempotence_regression` test in `tests/prop_sync_sanitize.rs`.)*

---

## 3. Criterion Benchmark Comparison (`--baseline before`)

Saved `before` baseline timestamps: `2026-12-21 17:41:04 -0500` (all 11 `target/criterion/*/*/before/estimates.json` files verified present).

### Run 3: Parent Verification Suite (`task-799`, `load 2.63`, `--noplot`) — **Authoritative**

Disk `estimates.json` timestamps: `2026-12-21 18:09:23 -0500` (independently verified against `target/criterion/*/*/new/estimates.json` and `before/estimates.json`).

| Benchmark | Before Mean | Run 3 Disk Mean | Run 3 Delta % | Run 3 CI `[low  mid  high]` | p-value | Run 3 Verdict |
|---|---:|---:|---:|---|---:|---|
| `epub_to_kfx_e2e/full_pipeline` | `13.4415 ms` | `13.7586 ms` | `+2.36%` | `[12.889 ms  13.507 ms  14.171 ms]` | `0.37` | **No change** *(Run 0 idle: `-4.96%`, `p=0.00`)* |
| `css_and_xhtml_parse/add_css` | `409.89 us` | `402.88 us` | `-1.71%` | `[398.62 µs  403.24 µs  411.49 µs]` | `0.00` | Noise threshold |
| `css_and_xhtml_parse/add_css_no_comments` | `403.44 us` | `376.76 us` | **`-6.61%`** | `[375.21 µs  375.75 µs  376.29 µs]` | `0.00` | **Improved** |
| `css_and_xhtml_parse/parse_xhtml_with_css` | `1.7888 ms` | `1.6248 ms` | **`-9.17%`** | `[1.6033 ms  1.6305 ms  1.6640 ms]` | `0.00` | **Improved** |
| `ion_roundtrip/encode` | `155.13 us` | `150.85 us` | **`-2.76%`** | `[150.12 µs  150.78 µs  151.75 µs]` | `0.00` | **Improved** |
| `ion_roundtrip/decode` | `206.71 us` | `208.16 us` | `+0.70%` | `[207.15 µs  208.06 µs  209.53 µs]` | `0.02` | Noise threshold |
| `ion_roundtrip/roundtrip` | `366.42 us` | `368.60 us` | `+0.59%` | `[365.19 µs  370.33 µs  376.09 µs]` | `0.21` | No change |
| `packager_and_validator/package` | `8.6183 ms` | `6.7994 ms` | **`-21.11%`** | `[6.6247 ms  6.8836 ms  7.1949 ms]` | `0.00` | **Improved** |
| `packager_and_validator/validator` | `2.1628 ms` | `2.2782 ms` | `+5.34%` | `[2.1128 ms  2.2637 ms  2.4419 ms]` | `0.09` | No change |
| `word_wise_scan_and_pace/generate` | `6.2980 ms` | `5.5671 ms` | **`-11.60%`** | `[5.5112 ms  5.5572 ms  5.6160 ms]` | `0.00` | **Improved** |
| `word_wise_scan_and_pace/filter_priority_paced` | `1.3542 ms` | `1.2926 ms` | **`-4.54%`** | `[1.2789 ms  1.2888 ms  1.3063 ms]` | `0.00` | **Improved** |

### Side-by-Side Comparison Across Runs (Delta % vs `before`)

| Benchmark | Run 0 *(impl eng, cited)* | QA Run 1 *(load ~6.06)* | QA Run 2 *(load 3.49/6.06/5.94)* | Parent Run 3 *(load 2.63, disk)* |
|---|---:|---:|---:|---:|
| `epub_to_kfx_e2e/full_pipeline` | `-4.96%` (`p=0.00`) | `+20.45%` (`p=0.00`) | `+19.35%` (`p=0.00`) | **`+2.36%` (`p=0.37`, no change)** |
| `css_and_xhtml_parse/add_css` | — | `-1.95%` (`p=0.00`) | — | `-1.71%` (`p=0.00`, noise) |
| `css_and_xhtml_parse/add_css_no_comments` | — | `-1.72%` (`p=0.01`) | — | **`-6.61%` (`p=0.00`, improved)** |
| `css_and_xhtml_parse/parse_xhtml_with_css` | — | `-7.82%` (`p=0.00`) | — | **`-9.17%` (`p=0.00`, improved)** |
| `ion_roundtrip/encode` | — | `-2.23%` (`p=0.00`) | — | **`-2.76%` (`p=0.00`, improved)** |
| `ion_roundtrip/decode` | — | `+1.95%` (`p=0.00`) | `+1.02%` (`p=0.08`) | `+0.70%` (`p=0.02`, noise) |
| `ion_roundtrip/roundtrip` | — | `+0.50%` (`p=0.18`) | — | `+0.59%` (`p=0.21`, no change) |
| `packager_and_validator/package` | — | `-21.08%` (`p=0.00`) | `+0.25%` (`p=0.95`) | **`-21.11%` (`p=0.00`, improved)** |
| `packager_and_validator/validator` | — | `-1.15%` (`p=0.82`) | — | `+5.34%` (`p=0.09`, no change) |
| `word_wise_scan_and_pace/generate` | — | `-11.79%` (`p=0.00`) | — | **`-11.60%` (`p=0.00`, improved)** |
| `word_wise_scan_and_pace/filter_priority_paced` | — | `-3.60%` (`p=0.00`) | — | **`-4.54%` (`p=0.00`, improved)** |

### Contended QA Run 1 Details (Preserved for Audit Trail)

| Benchmark | Before Mean (`estimates.json`) | New CI `[low  mid  high]` | Mean Delta % | Criterion Change CI | p-value | Outliers | Verdict |
|---|---:|---|---:|---|---:|---|---|
| `epub_to_kfx_e2e/full_pipeline` | `13.4415 ms` | `[15.486 ms  15.812 ms  16.285 ms]` | `+20.45%` | `[+15.779%  +20.454%  +25.307%]` | `0.00` | 1/20 (5%) | Contended spike |
| `css_and_xhtml_parse/add_css` | `409.89 us` | `[400.35 µs  404.41 µs  409.53 µs]` | `-1.95%` | `[-2.8369%  -1.9471%  -1.0377%]` | `0.00` | 7/40 (17.5%) | Improved |
| `css_and_xhtml_parse/add_css_no_comments` | `403.44 us` | `[392.62 µs  398.95 µs  407.14 µs]` | `-1.72%` | `[-2.9260%  -1.7222%  -0.3092%]` | `0.01` | 6/40 (15%) | Noise threshold |
| `css_and_xhtml_parse/parse_xhtml_with_css` | `1.7888 ms` | `[1.6256 ms  1.6566 ms  1.6999 ms]` | `-7.82%` | `[-9.2893%  -7.8248%  -6.2961%]` | `0.00` | 5/40 (12.5%) | Improved |
| `ion_roundtrip/encode` | `155.13 us` | `[150.40 µs  152.73 µs  155.60 µs]` | `-2.23%` | `[-3.2048%  -2.2265%  -1.0170%]` | `0.00` | 5/50 (10%) | Improved |
| `ion_roundtrip/decode` | `206.71 us` | `[208.70 µs  212.28 µs  216.75 µs]` | `+1.95%` | `[+1.0533%  +1.9460%  +2.9387%]` | `0.00` | 6/50 (12%) | Contended spike* |
| `ion_roundtrip/roundtrip` | `366.42 us` | `[366.27 µs  370.18 µs  375.67 µs]` | `+0.50%` | `[-0.1640%  +0.5001%  +1.2420%]` | `0.18` | 9/50 (18%) | No change |
| `packager_and_validator/package` | `8.6183 ms` | `[6.6945 ms  6.9698 ms  7.3030 ms]` | `-21.08%` | `[-24.946%  -21.079%  -16.602%]` | `0.00` | 2/25 (8%) | Improved |
| `packager_and_validator/validator` | `2.1628 ms` | `[1.9941 ms  2.0615 ms  2.1712 ms]` | `-1.15%` | `[-9.1834%  -1.1463%  +9.9189%]` | `0.82` | 4/25 (16%) | No change |
| `word_wise_scan_and_pace/generate` | `6.2980 ms` | `[5.5211 ms  5.5752 ms  5.6584 ms]` | `-11.79%` | `[-13.106%  -11.790%  -10.261%]` | `0.00` | 6/25 (24%) | Improved |
| `word_wise_scan_and_pace/filter_priority_paced` | `1.3542 ms` | `[1.2967 ms  1.3104 ms  1.3279 ms]` | `-3.60%` | `[-4.8763%  -3.5993%  -2.3498%]` | `0.00` | 2/25 (8%) | Improved |

*\*`src/ion.rs` diff does not modify `IonReader` (`decode`); Run 2 (`p=0.08`) and Run 3 (`+0.70%`, noise threshold) confirmed no regression.*

### Contended QA Run 2 Details (Targeted Re-Run, `load 3.49 / 6.06 / 5.94`)

| Benchmark | New CI `[low  mid  high]` | Criterion Change CI | p-value | Outliers | Verdict |
|---|---|---|---:|---|---|
| `epub_to_kfx_e2e/full_pipeline` | `[15.600 ms  16.028 ms  16.544 ms]` | `[+14.853%  +19.350%  +24.320%]` | `0.00` | 3/20 (15%) | Contended spike |
| `ion_roundtrip/decode` | `[206.88 µs  209.95 µs  215.47 µs]` | `[+0.0589%  +1.0242%  +2.4691%]` | `0.08` | 8/50 (16%) | No change |
| `packager_and_validator/package` | `[8.0225 ms  8.2556 ms  8.5918 ms]` | `[-6.9257%  +0.2496%  +8.8525%]` | `0.95` | 4/25 (16%) | No change |

### Root-Cause Explanation (Host CPU Contention)

1. During QA Runs 1 and 2, the 4-CPU host was running under heavy load (`load average: 3.49, 6.06, 5.94`) immediately following parallel compilation/test activity, causing elevated outlier rates (10–24%) and scheduling/frequency spikes on the longer end-to-end workloads (`epub_to_kfx_e2e/full_pipeline` jumped to `15.8–16.0 ms`, and `packager_and_validator/package` swung from `6.97 ms` to `8.26 ms`).
2. When re-run under lower load (**Run 3, `task-799`, `load 2.63`**), `epub_to_kfx_e2e/full_pipeline` immediately dropped back to `13.507 ms` CI mid (`13.7586 ms` mean, `+2.36%`, `p = 0.37` — **no change**), and `packager_and_validator/package` snapped right back to `-21.11%` (`6.7994 ms`, `p = 0.00`). Every single one of the 11 benchmarks passed with **0 regressions**, and **6/11** showed statistically significant improvements.
3. Because Run 3 still ran at `load 2.63` (rather than fully idle `< 0.5`), exact absolute timings should still be treated with standard CI margins; notably, the implementation engineer's earlier idle Run 0 reported `-4.96%` (`p = 0.00`) on `epub_to_kfx_e2e/full_pipeline` *(cited; not independently re-run at idle load)*.

---

## 4. Diff, Security & Guardrail Audit

### `git status --short`

```text
 M Cargo.lock
 M Cargo.toml
 M src/css.rs
 M src/enhancements/dictionary.rs
 M src/enhancements/word_wise.rs
 M src/epub/xhtml/parser.rs
 M src/ion.rs
 M src/packager/storylines.rs
 M src/packager/styles.rs
 M src/storage.rs
 M tests/prop_sync_sanitize.rs
?? benches/
?? docs/spec-benchmarks-and-hotpath-opt.md
```

*(Plus this QA report created at `docs/qa/qa-benchmarks-and-hotpath-opt.md`.)*

### `git diff --stat`

```text
 Cargo.lock                     | 110 +++++++++++++++++++++
 Cargo.toml                     |   5 +
 src/css.rs                     |  16 +++-
 src/enhancements/dictionary.rs | 110 +++++++++++++++------
 src/enhancements/word_wise.rs  | 164 +++++++++++++++++++++++++-------
 src/epub/xhtml/parser.rs       | 210 ++++++++++++++++++++++++++++-------------
 src/ion.rs                     |  15 ++-
 src/packager/storylines.rs     | 164 +++++++++++++++++++-------------
 src/packager/styles.rs         |  48 ++++++----
 src/storage.rs                 |  16 ++--
 tests/prop_sync_sanitize.rs    |  17 ++++
 11 files changed, 639 insertions(+), 236 deletions(-)
```

### Guardrail Checks

| Check | Command / Evidence | Result |
|---|---|---|
| Zero `unsafe` in diff | `git diff -U0 \| grep -E '^\+.*unsafe'` → only `+/// trailing FAT32-unsafe characters (\`'.'\`, \`'_'\`, and Unicode whitespace).` | **PASS** |
| Zero `unsafe` in `benches/` | `grep -rn "unsafe" benches/` → no matches (`ZERO_UNSAFE_IN_BENCHES`) | **PASS** |
| Protected paths untouched | `git status --short -- wasm/ .github/ src/media.rs src/packager/resources.rs src/validator/` → empty | **PASS** |
| No stray `proptest-regressions` | `find . -maxdepth 4 \( -name "proptest-regressions" -o -name "*.proptest-regressions" \) -print` → empty | **PASS** |
| No `pub` visibility widening | `git diff -U0 -- src/ \| grep -E '^[+-].*\bpub\b'` → no matches (`NO_PUB_CHANGES`) | **PASS** |
| `criterion` strictly in `[dev-dependencies]` | `Cargo.toml`: `criterion = { version = "0.5", default-features = false, features = ["cargo_bench_support"] }` + `[[bench]] name = "pipeline_bench" harness = false` | **PASS** |
| Resolved `criterion` version in `Cargo.lock` | `criterion 0.5.1` (`checksum = "f2b12d017a929603d80db1831cd3a24082f8137ce19c69e6447f54f5fc8d692f"`) | **PASS** |
| `Cargo.lock` added crates | `anes`, `cast`, `ciborium`, `ciborium-io`, `ciborium-ll`, `criterion`, `criterion-plot`, `is-terminal`, `itertools`, `oorandom`, `tinytemplate` (all transitive dev-deps of `criterion`) | **PASS** |
| `wasm32` gating in `benches/pipeline_bench.rs` | `#[cfg(not(target_arch = "wasm32"))]` on lines 430, 497, 549, 599; `#[cfg(target_arch = "wasm32")]` on line 609 | **PASS** |

---

## 5. Determinism & Pre-Existing Bug Notes

### Determinism SHA-256 Hashes (Cited from `rust-refactoring-specialist`)

The following pre- vs post-optimization byte-identity SHA-256 hashes were reported by `rust-refactoring-specialist` *(cited here; **not** independently re-captured in this QA pass because the pre-optimization `src/` tree is no longer checked out in the working tree)*:

- **KFX output:** `2103ab32...`
- **Ion output:** `6d125fc1...`
- **Word Wise KLL:** `6e6b4e6b...`
- **Word Wise glosses:** `317c83de...`

### Pre-Existing `sanitize_filename` Idempotence Bug Caught & Fixed

During Stage 2 verification, `proptest` caught a pre-existing Unicode-whitespace idempotence bug in `src/storage.rs` (`sanitize_filename` and `clamp_and_trim_filename` trimmed only ASCII `' '` instead of `char::is_whitespace()`). Fixed in-tree in `src/storage.rs` with a deterministic regression test `test_sanitize_filename_unicode_whitespace_idempotence_regression` added to `tests/prop_sync_sanitize.rs` covering:
- `"a\u{a0}|"` → `"a"`
- `"\u{a0}_"` → `"book"`
- `"|\u{a0}a"` → `"_\u{a0}a"`

All 9 tests in `tests/prop_sync_sanitize.rs` pass under both `--all-features` and `--no-default-features --features cli`.
