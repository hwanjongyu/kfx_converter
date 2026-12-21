# QA Report: Stage 2 — Calibre One-Click Output Plugin

- **Date (UTC):** `2026-12-21T15:34:09Z`
- **Specification:** [`docs/specs/spec-calibre-output-plugin.md`](../specs/spec-calibre-output-plugin.md)
- **Overall Verdict:** **PASS**
- **Environment:**
  - Python `3.12.3` (host test runner)
  - Calibre `9.21` (`calibre-customize (calibre 9.21)`, `ebook-convert (calibre 9.21.0)`)
  - Existing prebuilt binary: `target/debug/kfx-conv` (`kfx-conv 0.1.3`, mtime `Dec 13 20:19`)
- **Hygiene Guarantee:** No production code, scripts, workflows, or tests were modified. All temp directories (`mktemp -d`) and isolated `CALIBRE_CONFIG_DIRECTORY` instances were cleaned up via `trap 'rm -rf "$TMP"' EXIT`. All host Python runs used `PYTHONDONTWRITEBYTECODE=1`. No `git commit` or `git push` executed.

---

## 1. Summary Matrix

| # | Check | Command / Method | Exit Code | Verdict |
| :-: | :--- | :--- | :-: | :-: |
| 1a | Stage 2 unit & integration tests | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_calibre_plugin.py" -v` | `0` | **PASS** (15/15, incl. live Calibre test) |
| 1b | Stage 1 regression test suite | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_package_manifests.py" -v` | `0` | **PASS** (15/15) |
| 2 | Deterministic packaging double-build & ZIP hygiene | `scripts/build_calibre_plugin.py --out $TMP/{a,b}.zip --validate` + `cmp` + `sha256sum` + ZIP audit | `0` | **PASS** |
| 3a | Live Calibre `9.21` install & default conversion (`word_wise=False`) | `calibre-customize -a` + `ebook-convert` + `CONT` magic + no `.sdr` + `kfx-conv -i` | `0` | **PASS** |
| 3b | Live Calibre `9.21` Word Wise conversion (`--kfx-word-wise --kfx-content-type PDOC`) | `ebook-convert` + `CONT` magic + `out_ww.sdr/` with 4 `.kll` sidecars + `kfx-conv -i` | `0` | **PASS** |
| 3c | Headless Qt `ConfigWidget()` & `save_settings()` | `QT_QPA_PLATFORM=offscreen calibre-debug -c ...` via `plugin_for_output_format("kfx")` | `0` | **PASS** |
| 4a | Workflow YAML parsing, SHA pinning & `${{ ... }}` audit | `yaml.safe_load` on `release.yml` & `ci.yml`, 48 total `uses:` entries, 16 `bash -n` checks | `0` | **PASS*** (6 pre-existing in untouched `build` job) |
| 4b | Checksums append/re-sort & `release` download glob simulation | Simulated `package-manifests` + `release` `pattern: release-*-*-*` + `sha256sum -c checksums.txt` | `0` | **PASS** |
| 5 | Rust `fmt` & working tree scope audit | `cargo fmt -- --check`, `git status --short`, `git diff --stat`, `git diff --name-only` | `0` | **PASS** |
| 6 | AC #7: Doc links, command consistency & AST security audit | `README.md`, `calibre-plugin/README.md`, zero `shell=True`, LF, Python 3.8+ syntax | `0` | **PASS** |

---

## 2. Detailed Verification Evidence

### 2.1 Unit & Integration Test Suites (Stage 2 + Stage 1 Regression)

**Command:**
```bash
PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_calibre_plugin.py" -v && echo "=== Stage 1 regression ===" && PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_package_manifests.py" -v
```
**Exit code:** `0`

```text
test_archive_extraction_security_rejections (test_calibre_plugin.TestBinaryManager.test_archive_extraction_security_rejections) ... ok
test_build_kfx_conv_command (test_calibre_plugin.TestBinaryManager.test_build_kfx_conv_command) ... ok
test_mocked_download_tar_gz_and_cache_reuse (test_calibre_plugin.TestBinaryManager.test_mocked_download_tar_gz_and_cache_reuse) ... ok
test_mocked_download_zip_extraction (test_calibre_plugin.TestBinaryManager.test_mocked_download_zip_extraction) ... ok
test_platform_mapping (test_calibre_plugin.TestBinaryManager.test_platform_mapping) ... ok
test_resolution_precedence_and_strict_failures (test_calibre_plugin.TestBinaryManager.test_resolution_precedence_and_strict_failures) ... ok
test_sha256_mismatch_aborts_before_extraction (test_calibre_plugin.TestBinaryManager.test_sha256_mismatch_aborts_before_extraction) ... ok
test_url_and_redirect_security (test_calibre_plugin.TestBinaryManager.test_url_and_redirect_security) ... ok
test_zero_calibre_or_qt_imports (test_calibre_plugin.TestBinaryManager.test_zero_calibre_or_qt_imports) ... ok
test_deterministic_build_and_bytecode_exclusion (test_calibre_plugin.TestBuildCalibrePlugin.test_deterministic_build_and_bytecode_exclusion) ... ok
test_version_parity_rejects_mismatches (test_calibre_plugin.TestBuildCalibrePlugin.test_version_parity_rejects_mismatches) ... ok
test_live_calibre_ebook_convert_e2e (test_calibre_plugin.TestLiveCalibreIntegration.test_live_calibre_ebook_convert_e2e) ... ok
test_convert_filesystem_path_opts_cloning_and_safe_sdr_merge (test_calibre_plugin.TestPluginConvert.test_convert_filesystem_path_opts_cloning_and_safe_sdr_merge) ... ok
test_convert_nonzero_exit_raises_conversion_error (test_calibre_plugin.TestPluginConvert.test_convert_nonzero_exit_raises_conversion_error) ... ok
test_convert_stream_output_warns_for_word_wise (test_calibre_plugin.TestPluginConvert.test_convert_stream_output_warns_for_word_wise) ... ok

----------------------------------------------------------------------
Ran 15 tests in 4.804s

OK
=== Stage 1 regression ===
...
Ran 15 tests in 2.598s

OK
```

---

### 2.2 Deterministic Packaging Double-Build & ZIP Entry Audit

**Exit code:** `0`

```text
=== Calibre & kfx-conv versions ===
calibre-customize (calibre 9.21)
ebook-convert (calibre 9.21.0)
Created by: Kovid Goyal <kovid@kovidgoyal.net>
kfx-conv 0.1.3
=== 2. Deterministic packaging check ===
built /tmp/tmp.FfhBo6FUd8/a.zip
built /tmp/tmp.FfhBo6FUd8/b.zip
cmp: a.zip and b.zip are byte-for-byte identical
7f8eb3701195c9fb2335e5f2a029f1d3716569436fcfff741cc296b79d0f6556  /tmp/tmp.FfhBo6FUd8/a.zip
7f8eb3701195c9fb2335e5f2a029f1d3716569436fcfff741cc296b79d0f6556  /tmp/tmp.FfhBo6FUd8/b.zip
ZIP entries (5):
  'README.md' size=5090 compressed=2422 date_time=(1980, 1, 1, 0, 0, 0) create_system=3 mode=0o100644
  '__init__.py' size=13185 compressed=3665 date_time=(1980, 1, 1, 0, 0, 0) create_system=3 mode=0o100644
  'binary_manager.py' size=22669 compressed=5988 date_time=(1980, 1, 1, 0, 0, 0) create_system=3 mode=0o100644
  'config.py' size=4237 compressed=1428 date_time=(1980, 1, 1, 0, 0, 0) create_system=3 mode=0o100644
  'plugin-import-name-kfx_converter_output.txt' size=0 compressed=2 date_time=(1980, 1, 1, 0, 0, 0) create_system=3 mode=0o100644
ZIP hygiene check: OK
```

Zero `__pycache__`, `.pyc`, `.pyo`, `.DS_Store`, or `Thumbs.db` entries. All timestamps pinned to `(1980, 1, 1, 0, 0, 0)`, `create_system=3`, mode `0o100644`.

---

### 2.3 Standalone Live Calibre `9.21` E2E Test

Isolated `CALIBRE_CONFIG_DIRECTORY="$TMP/calibre-cfg"` using existing `target/debug/kfx-conv` and a minimal valid English EPUB fixture with rich English prose.

#### Installation & Default Conversion (`word_wise=False`)

```text
--- Install plugin ---
Plugin added: KFX Converter Output (0, 1, 4)
--- Verify in calibre-customize -l ---
Conversion output     KFX Converter Output                                  (0, 1, 4)      False          
	 Convert e-books directly to native Amazon KFX using kfx-converter (no Kindle Previewer required).
...
Running kfx-conv (content-type=EBOK, word-wise=false)...
=== Rust KFX Converter v0.1.3 ===
Target: "/tmp/calibre-rex7h427/kfx-converter-queiomb5/input.epub"
-> Converting EPUB to KFX...
  [10%] Reading and validating EPUB archive...
  [30%] Serializing Yellowjacket KFX container...
  [60%] Normalizing baseline cover image...
  [100%] Conversion completed successfully.
  [EPUB] Title: 'QA Calibre Plugin Test Book', Author(s): 'Test Author', Sections: 2, Resources: 1
-> [SUCCESS] KFX Created: "/tmp/calibre-rex7h427/kfx-converter-queiomb5/output.kfx" (108.23 KB in 3.03s)
  [ENHANCEMENT] Cover normalized to baseline JPEG
KFX output written to /tmp/tmp.FfhBo6FUd8/out_default.kfx
Output saved to   /tmp/tmp.FfhBo6FUd8/out_default.kfx
-rw------- 1 drew drew 110830 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_default.kfx
out_default.kfx magic: b'CONT'
out_default.sdr absent (expected when word_wise=False): OK
--- kfx-conv -i out_default.kfx ---
=== Rust KFX Converter v0.1.3 ===
Target: "/tmp/tmp.FfhBo6FUd8/out_default.kfx"
Valid KFX Container:
  Version: 2
  Header Length: 1797 bytes
  ContainerInfo Offset: 1715 bytes
  ContainerInfo Length: 80 bytes
  Total Chunks: 28
```

#### Word Wise Conversion (`--kfx-word-wise --kfx-content-type PDOC`)

```text
Conversion options changed from defaults:
  kfx_word_wise: True
  kfx_content_type: 'PDOC'
...
Running kfx-conv (content-type=PDOC, word-wise=true)...
=== Rust KFX Converter v0.1.3 ===
Target: "/tmp/calibre-u7755ne6/kfx-converter-pmuv6_ap/input.epub"
-> Converting EPUB to KFX...
  [10%] Reading and validating EPUB archive...
  [30%] Serializing Yellowjacket KFX container...
  [60%] Normalizing baseline cover image...
  [75%] Generating Word Wise lemma sidecar database...
  [100%] Conversion completed successfully.
  [EPUB] Title: 'QA Calibre Plugin Test Book', Author(s): 'Test Author', Sections: 2, Resources: 1
-> [SUCCESS] KFX Created: "/tmp/calibre-u7755ne6/kfx-converter-pmuv6_ap/output.kfx" (92.39 KB in 3.03s)
  [ENHANCEMENT] Cover normalized to baseline JPEG
  [ENHANCEMENT] Word Wise sidecar generated (14 glosses)
KFX output written to /tmp/tmp.FfhBo6FUd8/out_ww.kfx
Output saved to   /tmp/tmp.FfhBo6FUd8/out_ww.kfx
-rw------- 1 drew drew 94606 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.kfx
out_ww.kfx magic: b'CONT'
--- out_ww.sdr contents ---
  2097881      4 drwxrwxr-x   2 drew     drew         4096 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr
  2097882     20 -rw-------   1 drew     drew        16826 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/thumbnail_70AA5FCD68A6133F1922CA5A91C3A9B3_portrait.jpg
  2097883     16 -rw-------   1 drew     drew        16384 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/LanguageLayer.EN.B70AA5FCD6.kll
  2097884     20 -rw-------   1 drew     drew        16826 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/thumbnail_70AA5FCD68A6133F1922CA5A91C3A9B3_PDOC_portrait.jpg
  2097885     16 -rw-------   1 drew     drew        16384 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/LanguageLayer.en.B70AA5FCD6.kll
  2097886     20 -rw-------   1 drew     drew        16826 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/cover.jpg
  2097887     20 -rw-------   1 drew     drew        16826 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/thumbnail_70AA5FCD68A6133F1922CA5A91C3A9B3_EBOK_portrait.jpg
  2097888     16 -rw-------   1 drew     drew        16384 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/LanguageLayer.en.70AA5FCD68A6133F1922CA5A91C3A9B3.kll
  2097889     16 -rw-------   1 drew     drew        16384 Dec 21 10:33 /tmp/tmp.FfhBo6FUd8/out_ww.sdr/LanguageLayer.EN.70AA5FCD68A6133F1922CA5A91C3A9B3.kll
--- kfx-conv -i out_ww.kfx ---
Valid KFX Container:
  Version: 2
  Header Length: 1797 bytes
  ContainerInfo Offset: 1715 bytes
  ContainerInfo Length: 80 bytes
  Total Chunks: 28
```

#### Headless Qt `ConfigWidget()` & `save_settings()` Smoke Test

Initial probe tried importing `calibre_plugins.kfx_converter_output` before loading Calibre's plugin registry (expected `ModuleNotFoundError: No module named 'calibre_plugins'`) and called `findData("PDOC")` (combo uses text items via `addItems(["EBOK", "PDOC"])`, and `calibre-debug` runs Python with `-O` stripping `assert`). Re-run via `plugin_for_output_format("kfx")` and `findText("PDOC")` **exited `0`**:

```text
built /tmp/tmp.bKvVCCg6ma/a.zip
Plugin added: KFX Converter Output (0, 1, 4)
findData(PDOC): -1
findText(PDOC): 1
itemText(0): 'EBOK' itemData(0): None
itemText(1): 'PDOC' itemData(1): None
setting index to: 1
currentText: 'PDOC'
prefs[content_type]: 'PDOC'
dict(prefs): {'kfx_conv_path': '/tmp/qa-test-kfx-conv', 'content_type': 'PDOC', 'word_wise': True, 'auto_download': False}
```

---

### 2.4 Workflow Validation & Checksum/Glob Simulation

**Exit code:** `0`

```text
=== .github/workflows/release.yml ===
PyYAML safe_load: OK (jobs: ['lint-and-audit', 'test', 'build', 'package-manifests', 'release', 'publish-homebrew', 'publish-scoop', 'publish-winget'])
uses: 28 total, unpinned: 0
${{ ... }} inside run: blocks: 6
  ('build', 'Build CLI release binary (kfx-conv)', ['${{ matrix.target }}'])
  ('build', 'Build GUI release binary (kfx-studio)', ['${{ matrix.target }}'])
  ('build', 'Smoke-test native release binary (Unix)', ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}'])
  ('build', 'Smoke-test native release binary (Windows)', ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}'])
  ('build', 'Package release archive (Unix)', ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}'])
  ('build', 'Package release archive (Windows)', ['${{ matrix.target }}', '${{ matrix.target }}', '${{ matrix.target }}'])
bash -n checks: 16 checked, 0 failed

=== .github/workflows/ci.yml ===
PyYAML safe_load: OK (jobs: ['lint-and-format', 'test', 'coverage', 'build-and-docs', 'security-audit'])
uses: 20 total, unpinned: 0
${{ ... }} inside run: blocks: 0

=== Artifact Glob & Wiring Check ===
Build artifacts: ['release-x86_64-unknown-linux-gnu', 'release-aarch64-apple-darwin', 'release-x86_64-pc-windows-msvc']
package-manifests uploads: ['package-manifests', 'release-checksums', 'package-manifests-archive', 'calibre-plugin']
release pattern='release-*-*-*': matches build=['release-x86_64-unknown-linux-gnu', 'release-aarch64-apple-darwin', 'release-x86_64-pc-windows-msvc'], matches pm_uploads=[]
release explicit downloads: ['release-checksums', 'package-manifests-archive', 'calibre-plugin']

=== Simulating package-manifests checksums append/re-sort + release verification ===
built /tmp/tmp.6vVVf4KeUY/dist/kfx-converter-calibre-plugin.zip
kfx-converter-calibre-plugin.zip: OK
--- Simulated artifacts/checksums.txt ---
fb62d50e45cccd67641bec217b99d63cb515c1a4fdda872ffb0cb6a44bc0b4c5  kfx-converter-aarch64-apple-darwin.tar.gz
7f8eb3701195c9fb2335e5f2a029f1d3716569436fcfff741cc296b79d0f6556  kfx-converter-calibre-plugin.zip
0d8cececf0798c7d3ba9213e04a25ba00a587e15bb517b1ab40fddc7a36e46ba  kfx-converter-x86_64-pc-windows-msvc.zip
73a1fd2c7f9e529edfb07a0ecb40ac1f691af75b1d17d1d1a0ec29c0bcb44c04  kfx-converter-x86_64-unknown-linux-gnu.tar.gz
--- Simulated release verification ---
kfx-converter-aarch64-apple-darwin.tar.gz: OK
kfx-converter-calibre-plugin.zip: OK
kfx-converter-x86_64-pc-windows-msvc.zip: OK
kfx-converter-x86_64-unknown-linux-gnu.tar.gz: OK
```

Notice the SHA-256 of the plugin ZIP in the workflow simulation (`7f8eb3701195c9fb2335e5f2a029f1d3716569436fcfff741cc296b79d0f6556`) matches both double-build outputs (`$TMP/a.zip` and `$TMP/b.zip`) identically across independent invocations and temp dirs.

---

### 2.5 Rust `fmt`, Scope Audit & AC #7 Doc/AST Verification

**Exit code:** `0`

```text
cargo fmt: OK
 M .github/workflows/ci.yml
 M .github/workflows/release.yml
 M README.md
?? calibre-plugin/
?? docs/specs/spec-calibre-output-plugin.md
?? scripts/build_calibre_plugin.py
?? tests/test_calibre_plugin.py
 .github/workflows/ci.yml      |  3 +++
 .github/workflows/release.yml | 30 ++++++++++++++++++++++++++++++
 README.md                     | 19 +++++++++++++++++++
 3 files changed, 52 insertions(+)
```

```text
README.md: 9/9 refs OK, links OK
calibre-plugin/README.md: 11/11 refs OK, links OK
calibre-plugin/__init__.py: AST OK, LF OK, no shell=True
calibre-plugin/binary_manager.py: AST OK, LF OK, no shell=True
calibre-plugin/config.py: AST OK, LF OK, no shell=True
scripts/build_calibre_plugin.py: AST OK, LF OK, no shell=True
```

Zero edits to `src/`, `Cargo.toml`, `Cargo.lock`, or any Stage 1 file (`scripts/generate_package_manifests.py`, `tests/test_package_manifests.py`, `packaging/README.md`, `docs/CLI_GUIDE.md`).

---

## 3. Non-Blocking Observations

1. **Prebuilt `target/debug/kfx-conv` version string:** The existing binary on disk was built on `Dec 13 20:19` before the `Cargo.toml` bump to `0.1.4`, so it reports `kfx-conv 0.1.3`. Plugin version matches `Cargo.toml` (`(0, 1, 4)` / `"0.1.4"`).
2. **`calibre-plugin/config.py` line 110 (minor defensive note):** `save_settings()` stores `self.content_type_combo.currentText().strip().upper()`. Under normal GUI usage `currentText()` is always `"EBOK"` or `"PDOC"`, though an `or "EBOK"` fallback would guard against programmatic `setCurrentIndex(-1)` clearing it to `""`.
3. **Pre-existing `${{ matrix.target }}` in `release.yml` `build` job:** All 6 occurrences are in the untouched `build` job; zero exist in any Stage 1 or Stage 2 added/modified `run:` block.

---

## 4. Final Verdict

**PASS** — All Stage 2 acceptance criteria (Section 10, items 1–7) and security checklist controls pass deterministic verification, including live Calibre `9.21` end-to-end EPUB→KFX conversion with and without Word Wise `.sdr`/`.kll` sidecars and headless Qt preferences persistence.
