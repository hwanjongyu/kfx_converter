# QA Report: Stage 3 — Zero-Install Browser Demo (WASM + GitHub Pages)

- **Date (UTC):** `2026-12-21T16:30:03Z`
- **Specification:** [`docs/specs/spec-wasm-browser-demo.md`](../specs/spec-wasm-browser-demo.md)
- **Overall Verdict:** **PASS**
- **Environment:**
  - Node.js `v22.17.0`
  - Python `3.12.3` (`PYTHONDONTWRITEBYTECODE=1`)
  - PyYAML `6.0.1`
  - Rust target `wasm32-unknown-unknown`
- **Hygiene Guarantee:** No source code, web files, scripts, workflows, or tests were modified. All temp directories (`mktemp -d`) and the ephemeral HTTP server were cleaned up via `trap`. `dist/` does not exist in the workspace. No `git commit` or `git push` executed.

---

## 1. Summary Matrix

| # | Check | Command / Method | Exit Code | Verdict |
| :-: | :--- | :--- | :-: | :-: |
| 1a | Rust formatting | `cargo fmt -- --check` | `0` | **PASS** |
| 1b | Strict Clippy (`--locked`) | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | **PASS** |
| 1c | Library tests (`--locked --no-default-features`) | `cargo test --locked --lib --no-default-features` | `0` | **PASS** (452/452) |
| 1d | Full workspace tests (`--locked --all-features`) | `cargo test --locked --workspace --all-features` | `0` | **PASS** (600/600, 0 doc-tests) |
| 2a | WASM release build & validation | `PYTHONDONTWRITEBYTECODE=1 python3 scripts/build_wasm_demo.py --out-dir $TMP/web --validate` | `0` | **PASS** (`1,976,680` B raw / `645,655` B gzip) |
| 2b | Exact `WebAssembly.Module` imports/exports | Node.js v22 inspection vs `web/kfx-wasm.js` | `0` | **PASS** (3/3 imports satisfied, all 13 C-ABI exports present) |
| 2c | Node.js v22 E2E test suite | `WASM_PATH=$TMP/web/kfx_converter_wasm.wasm node --test tests/test_wasm_demo.mjs` | `0` | **PASS** (1/1) |
| 2d | WASM ↔ native `kfx-conv -i` parity | Node converts EPUB via `web/kfx-wasm.js` → `target/debug/kfx-conv -i` | `0` | **PASS** (`Version: 2`, `19` chunks match) |
| 2e | Local HTTP server smoke test | Ephemeral `python3 -m http.server`, `curl -sf` on all 6 assets + CSP check | `0` | **PASS** (6/6 HTTP `200`) |
| 3a | XSS/unsafe DOM sink scan (`web/`) | `grep -rnE "innerHTML\|outerHTML\|insertAdjacentHTML\|document\.write\|eval\(\|new Function" web/` | `0` (0 matches) | **PASS** |
| 3b | External URL & CDN audit (`web/`) | `grep -rnE "https?://" web/` + external tag/fetch grep + CSP check | `0` (0 matches) | **PASS** |
| 4 | Python regression suite | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | **PASS** (30/30) |
| 5 | Workflow validation (`ci.yml`, `pages.yml`, `release.yml`) | `yaml.safe_load`, 59 total `uses:` SHAs, `${{ ... }}` scan, `bash -n` | `0` | **PASS*** (6 pre-existing in untouched `build` job of `release.yml`) |
| 6 | Working tree & `docs/RELEASE_RUNBOOK.md` | `git status --short --untracked-files=all` | `0` | **PASS** |

---

## 2. Detailed Verification Evidence

### 2.1 Rust Lint & Locked Test Matrix

**Exit code:** `0`

```text
=== cargo fmt -- --check ===
cargo fmt: OK
=== cargo clippy --locked --workspace --all-targets --all-features -- -D warnings ===
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.10s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
=== cargo test --locked --lib --no-default-features ===
     Running unittests src/lib.rs (target/debug/build/kfx-converter/001754c221d26be2/out/kfx_converter-001754c221d26be2)
test result: ok. 452 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.79s
=== cargo test --locked --workspace --all-features ===
     Running unittests src/lib.rs (target/debug/build/kfx-converter/74936437add7d0e0/out/kfx_converter-74936437add7d0e0)
test result: ok. 452 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 14.40s
     Running unittests src/main.rs (target/debug/build/kfx-converter/0272ccf090d2ee6d/out/kfx_conv-0272ccf090d2ee6d)
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
     Running unittests src/ui/main.rs (target/debug/build/kfx-converter/b380cb98e2e4d20e/out/kfx_studio-b380cb98e2e4d20e)
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.02s
     Running tests/cli_tests.rs (target/debug/build/kfx-converter/77ae5d77b65c4f69/out/cli_tests-77ae5d77b65c4f69)
test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.10s
     Running tests/container_boundary_tests.rs (target/debug/build/kfx-converter/a02d473161869c33/out/container_boundary_tests-a02d473161869c33)
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/pipeline_tests.rs (target/debug/build/kfx-converter/52abdee173a3702d/out/pipeline_tests-52abdee173a3702d)
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.14s
     Running tests/sync_sanitize_tests.rs (target/debug/build/kfx-converter/fcf110f94c50b0e5/out/sync_sanitize_tests-fcf110f94c50b0e5)
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
     Running tests/word_wise_quality_tests.rs (target/debug/build/kfx-converter/c173336afe07b625/out/word_wise_quality_tests-c173336afe07b625)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/build/kfx-converter-wasm/55d3f61499dad2c0/out/kfx_converter_wasm-55d3f61499dad2c0)
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

Total `--workspace --all-features` tests: **600 passed, 0 failed, 0 ignored** (plus 0 doc-tests across both workspace crates).

---

### 2.2 WASM Build, Binary Size, Import/Export Audit, Node E2E, `kfx-conv -i` Parity & Local HTTP Server

**Exit code:** `0`

```text
=== 2a. Build & validate WASM demo ===
Running: cargo build --locked --release --target wasm32-unknown-unknown -p kfx-converter-wasm
   Compiling kfx-converter v0.1.4 (/home/drew/github/hwanjongyu/kfx_converter)
   Compiling kfx-converter-wasm v0.1.4 (/home/drew/github/hwanjongyu/kfx_converter/wasm)
    Finished `release` profile [optimized] target(s) in 27.85s
Validation OK: /tmp/tmp.bPflyxVelu/web staged (1,976,680 bytes / 1930.4 KiB wasm)
WASM raw bytes: 1976680 (1930 KiB)
WASM gzip bytes: 645655 (630 KiB)
Staged files:
-rw-r--r-- 1 drew drew   12670 Dec 21 11:21 app.js
-rw-r--r-- 1 drew drew    6020 Dec 21 11:21 index.html
-rwxrwxr-x 1 drew drew 1976680 Dec 21 11:29 kfx_converter_wasm.wasm
-rw-r--r-- 1 drew drew    5489 Dec 21 11:25 kfx-wasm.js
-rw-rw-r-- 1 drew drew       0 Dec 21 11:29 .nojekyll
-rw-r--r-- 1 drew drew    1649 Dec 21 11:21 README.md
-rw-r--r-- 1 drew drew    7436 Dec 21 11:21 style.css
=== 2b. Exact WebAssembly.Module.imports() & exports() ===
WASM magic header: 0x00 0x61 0x73 0x6d 0x01 0x00 0x00 0x00
Imports (3):
  __wbindgen_placeholder__.__wbindgen_describe (function)
  __wbindgen_externref_xform__.__wbindgen_externref_table_set_null (function)
  __wbindgen_externref_xform__.__wbindgen_externref_table_grow (function)
Exports (83):
  memory (memory)
  wasm_alloc (function)
  wasm_convert_epub (function)
  wasm_dealloc (function)
  wasm_error_len (function)
  wasm_error_ptr (function)
  wasm_inspect_kfx (function)
  wasm_meta_len (function)
  wasm_meta_ptr (function)
  wasm_result_len (function)
  wasm_result_ptr (function)
  wasm_version_len (function)
  wasm_version_ptr (function)
  ... (70 dead __wbindgen_*/__externref_* exports from zip 9.8.2 -> getrandom/wasm_js)
```

Every single one of the **3** module imports (`__wbindgen_placeholder__.__wbindgen_describe`, `__wbindgen_externref_xform__.__wbindgen_externref_table_set_null`, `__wbindgen_externref_xform__.__wbindgen_externref_table_grow`) is satisfied by fail-closed stubs in `web/kfx-wasm.js` (`createImports()`), ensuring zero `LinkError` risk in browsers or Node.js. All 13 custom C-ABI exports are present.

```text
=== 2c. Node.js v22 E2E test suite ===
✔ WASM demo E2E: version parity, EBOK/PDOC conversion, inspect round-trip, and errors (69.90384ms)
ℹ tests 1
ℹ suites 0
ℹ pass 1
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 205.727753
=== 2d. Cross-compatibility: WASM EPUB->KFX inspected by native kfx-conv -i ===
WASM produced 3496 bytes, chunk_count=19, inspect.total_chunks=19
WASM metadata: title=WASM Cross-Compat Book, content_type=EBOK, version=0.1.4
=== Rust KFX Converter v0.1.4 ===
Target: "/tmp/tmp.bPflyxVelu/from_wasm.kfx"
Valid KFX Container:
  Version: 2
  Header Length: 1498 bytes
  ContainerInfo Offset: 1416 bytes
  ContainerInfo Length: 80 bytes
  Total Chunks: 19
    [0] ID: 348, Type: content_features ($585), Offset: 1498, Length: 133 bytes
    [1] ID: 348, Type: book_metadata ($490), Offset: 1631, Length: 761 bytes
    [2] ID: 348, Type: metadata ($258), Offset: 2392, Length: 42 bytes
    [3] ID: 348, Type: document_data ($538), Offset: 2434, Length: 100 bytes
    [4] ID: 348, Type: book_navigation ($389), Offset: 2534, Length: 38 bytes
    [5] ID: 895, Type: section ($260), Offset: 2572, Length: 53 bytes
    [6] ID: 896, Type: storyline ($259), Offset: 2625, Length: 91 bytes
    [7] ID: 898, Type: content ($145), Offset: 2716, Length: 118 bytes
    [8] ID: 852, Type: style ($157), Offset: 2834, Length: 84 bytes
    [9] ID: 855, Type: style ($157), Offset: 2918, Length: 68 bytes
    ... and 9 more chunks
=== 2e. Local HTTP server smoke test ===
GET / -> 200 6020B
GET /style.css -> 200 7436B
GET /app.js -> 200 12670B
GET /kfx-wasm.js -> 200 5489B
GET /kfx_converter_wasm.wasm -> 200 1976680B
GET /.nojekyll -> 200 0B
Served index.html includes CSP meta tag: OK
```

---

### 2.3 Web Security & Static Audit (`web/`)

**Exit code:** `0`

```text
=== 3a. Unsafe DOM/XSS sinks in web/ ===
PASS: 0 matches
=== 3b. External URLs in web/ ===
(none)
=== 3c. CSP meta tag in web/index.html ===
6:  <meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none';">
=== 3d. Forbidden external asset refs in web/index.html ===
PASS: 0 matches
```

---

### 2.4 Python Regression Suite

**Command:** `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v`
**Exit code:** `0`

```text
Ran 30 tests in 11.183s

OK
```

---

### 2.5 Workflow Validation (`ci.yml`, `pages.yml`, `release.yml`)

**Exit code:** `0`

```text
--- .github/workflows/ci.yml ---
PyYAML safe_load: OK (jobs: ['lint-and-format', 'test', 'coverage', 'build-and-docs', 'security-audit', 'wasm-demo'])
uses: 24 total, unpinned: 0
${{ ... }} in run: blocks: 0
bash -n checks (pages.yml / ci.yml wasm-demo): 2 checked, 0 failed
  [wasm-demo] Build and validate WASM browser demo: rc=0 
  [wasm-demo] Run Node.js WASM E2E test: rc=0 
  job wasm-demo permissions: {'contents': 'read'}
    checkout persist-credentials: False

--- .github/workflows/pages.yml ---
PyYAML safe_load: OK (jobs: ['build', 'deploy'])
uses: 7 total, unpinned: 0
${{ ... }} in run: blocks: 0
bash -n checks (pages.yml / ci.yml wasm-demo): 2 checked, 0 failed
  [build] Build and validate WASM browser demo: rc=0 
  [build] Run Node.js WASM E2E test gate: rc=0 
  job build permissions: {'contents': 'read', 'pages': 'write', 'id-token': 'write'}
    checkout persist-credentials: False
  job deploy permissions: {'contents': 'read', 'pages': 'write', 'id-token': 'write'}

--- .github/workflows/release.yml ---
PyYAML safe_load: OK (jobs: ['lint-and-audit', 'test', 'build', 'package-manifests', 'release', 'publish-homebrew', 'publish-scoop', 'publish-winget'])
uses: 28 total, unpinned: 0
${{ ... }} in run: blocks: 6 (all pre-existing ${{ matrix.target }} in untouched build job)
```

---

### 2.6 Working Tree Hygiene

**Command:** `git status --short --untracked-files=all && ls -la dist/ 2>/dev/null || echo "dist/ absent (clean)"`
**Exit code:** `0`

```text
 M .github/workflows/ci.yml
 M Cargo.lock
 M Cargo.toml
 M README.md
 M src/container.rs
 M src/enhancements/mod.rs
 M src/epub/mod.rs
 M src/lib.rs
 M src/packager/core.rs
 M src/util.rs
?? .github/workflows/pages.yml
?? docs/RELEASE_RUNBOOK.md
?? docs/specs/spec-wasm-browser-demo.md
?? scripts/build_wasm_demo.py
?? tests/test_wasm_demo.mjs
?? wasm/Cargo.toml
?? wasm/src/lib.rs
?? web/README.md
?? web/app.js
?? web/index.html
?? web/kfx-wasm.js
?? web/style.css
dist/ absent (clean)
```

- `docs/RELEASE_RUNBOOK.md` remains untouched.
- Zero untracked `dist/`, `__pycache__/`, `*.pyc`, or temporary files.

---

## 3. Documented Spec Deviation & Non-Blocking Observations

1. **Upstream `zip 9.8.2` + `getrandom 0.4.3` deviation (documented & verified safe):**
   - The initial spec proposed passing `RUSTFLAGS='--cfg getrandom_backend="custom"'` and exporting `__getrandom_v03_custom` backed by `env.kfx_get_random_values`.
   - Because `zip 9.8.2` unconditionally enables `getrandom/wasm_js` on `wasm32`, passing `--cfg getrandom_backend="custom"` triggers an upstream compile error in `getrandom 0.4.3` (`error.rs` references `Error::WEB_CRYPTO`, omitted under the custom backend).
   - Accordingly, `scripts/build_wasm_demo.py` builds with default target flags, `__getrandom_v03_custom` is omitted, and `web/kfx-wasm.js` provides fail-closed stubs for the **exact 3** dead `wasm-bindgen` placeholder imports (`__wbindgen_placeholder__.__wbindgen_describe`, `__wbindgen_externref_xform__.__wbindgen_externref_table_set_null`, `__wbindgen_externref_xform__.__wbindgen_externref_table_grow`).
   - Verified empirically: read-only EPUB parsing and KFX inspection never invoke RNG or any stub at runtime; zero `LinkError`s; `kfx_converter_wasm.wasm` compresses to `630 KiB` gzipped.
2. **Pre-existing `${{ matrix.target }}` in `release.yml` `build` job:** All 6 occurrences are in the untouched `build` job; `ci.yml` and `pages.yml` have `0`.
3. **Pre-existing Cargo future-incompat notice:** `proc-macro-error2 v2.0.1` notice during `clippy`; unrelated to Stage 3.

---

## 4. Final Verdict

**PASS** — Stage 3 (Zero-Install Browser Demo: WASM + GitHub Pages) satisfies all acceptance criteria (Section 11, items 1–6) with deterministic build validation, exact import/export verification, Node.js v22 E2E pass, native `kfx-conv -i` container parity, local HTTP serving verification, clean security audit, and zero regressions.
