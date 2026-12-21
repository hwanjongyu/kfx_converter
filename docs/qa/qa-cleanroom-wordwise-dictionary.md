# QA Report: Option A — 100% Clean-Room Word Wise Dictionary Decoupling

- **Date (UTC):** `2026-12-21T16:02:11Z`
- **Specification:** [`docs/specs/spec-cleanroom-wordwise-dictionary.md`](../specs/spec-cleanroom-wordwise-dictionary.md)
- **Guardrails:** [`.agents/rules/word-wise-guardrails.md`](../../.agents/rules/word-wise-guardrails.md)
- **Overall Verdict:** **PASS**
- **Hygiene Guarantee:** No source code, tests, docs, or workflows were modified. All temp directories (`mktemp -d`), synthetic `.klld`/EPUB fixtures, and isolated `XDG_DATA_HOME`/`HOME` paths were cleaned up via `trap 'rm -rf "$TMP"' EXIT`. All Python runs used `PYTHONDONTWRITEBYTECODE=1`. No `git commit` or `git push` executed.

---

## 1. Summary Matrix

| # | Check | Command / Method | Exit Code | Verdict |
| :-: | :--- | :--- | :-: | :-: |
| 1a | `wordwise_dict.bin` deleted | `test ! -e src/enhancements/wordwise_dict.bin` | `0` | **PASS** |
| 1b | Zero forbidden symbols/blobs | `grep -rnE "BUILTIN_VOCABULARY\|WORDWISE_DICT_BYTES\|wordwise_dict\.bin\|include_bytes!" src/ tests/` | `0` (0 matches) | **PASS** |
| 1c | Zero definition-column SQL queries | `grep -rnE "short_def\|full_def\|example_sentence" src/ tests/` + read `src/enhancements/klld_extractor.rs` L1–295 | `0` | **PASS** (all 9 matches strictly in `#[cfg(test)]`) |
| 2a | Rust formatting | `cargo fmt -- --check` | `0` | **PASS** |
| 2b | Strict Clippy lints | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | `0` | **PASS** |
| 2c | Word Wise quality & guardrail suite | `cargo test --test word_wise_quality_tests` | `0` | **PASS** (4/4) |
| 2d | Library tests (`--no-default-features`) | `cargo test --lib --no-default-features` | `0` | **PASS** (451/451) |
| 2e | Full Rust test suite (`--all-features`) | `cargo test --all-features` | `0` | **PASS** (596/596, 0 doc-tests) |
| 3 | Python & Calibre regression | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | `0` | **PASS** (30/30) |
| 4 | Live `kfx-conv` CLI E2E smoke tests (A–E2) | Fresh `cargo build --bin kfx-conv`, isolated `XDG_DATA_HOME`/`HOME`/`KINDLE_ROOT=""`, synthetic `.klld` with sentinels | `0` (expected `1`/`2` on D/E/E2) | **PASS** |
| 5 | Scope, `Cargo.toml`/`Cargo.lock` & doc polish | `git status --short --untracked-files=all`, `git diff Cargo.toml Cargo.lock`, doc/plugin diffs | `0` | **PASS** |

---

## 2. Detailed Verification Evidence

### 2.1 Clean-Room Audit

**Exit code:** `0`

```text
=== 1a. wordwise_dict.bin absence ===
PASS: src/enhancements/wordwise_dict.bin does not exist
=== 1b. Forbidden symbol/blob grep in src/ tests/ ===
PASS: zero matches
=== 1c. Definition-column grep in src/ tests/ ===
src/enhancements/klld_extractor.rs:290:                    short_def TEXT,
src/enhancements/klld_extractor.rs:291:                    full_def TEXT,
src/enhancements/klld_extractor.rs:292:                    example_sentence TEXT
src/enhancements/klld_extractor.rs:303:                    short_def TEXT,
src/enhancements/klld_extractor.rs:304:                    full_def TEXT,
src/enhancements/klld_extractor.rs:305:                    example_sentence TEXT
src/enhancements/klld_extractor.rs:351:                "INSERT INTO senses (id, term_lemma_id, corpus_count, sense_number, difficulty, short_def, full_def, example_sentence)
src/enhancements/klld_extractor.rs:366:                "INSERT INTO senses (id, term_lemma_id, corpus_count, sense_number, difficulty, short_def, full_def, example_sentence)
src/enhancements/klld_extractor.rs:397:                    "INSERT INTO senses (id, term_lemma_id, corpus_count, sense_number, difficulty, short_def, full_def, example_sentence)
=== 1d. Cargo.toml & Cargo.lock untouched check ===
Cargo.toml & Cargo.lock diff empty: OK
```

Code inspection of `src/enhancements/klld_extractor.rs` confirmed:
- All 9 matches of `short_def|full_def|example_sentence` lie strictly inside `#[cfg(test)] mod tests` (which starts at line 268).
- Production extraction opens `.klld` with `OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX` (L56–59).
- Production SQL query (L104–109) strictly selects `l.lemma, s.id, {corpus_expr}, {difficulty_expr}` (`s.corpus_count` / `s.difficulty` or `NULL`).
- Cache writes reuse `crate::storage::reject_symlink_ancestors_chain`, `ensure_dir_exists_safe`, and `write_bytes_local_safe` (L181–216).

---

### 2.2 Rust Full Lint & Test Matrix

**`cargo fmt -- --check && cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`** — Exit code: `0`

```text
cargo fmt: OK
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.33s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

**Test runs & binary build** — Exit code: `0`

```text
=== cargo test --test word_wise_quality_tests ===
     Running tests/word_wise_quality_tests.rs (target/debug/build/kfx-converter/bcd9002a97699f74/out/word_wise_quality_tests-bcd9002a97699f74)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
=== cargo test --lib --no-default-features ===
     Running unittests src/lib.rs (target/debug/build/kfx-converter/001754c221d26be2/out/kfx_converter-001754c221d26be2)
test result: ok. 451 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.46s
=== cargo test --all-features ===
     Running unittests src/lib.rs (target/debug/build/kfx-converter/74936437add7d0e0/out/kfx_converter-74936437add7d0e0)
test result: ok. 451 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 11.83s
     Running unittests src/main.rs (target/debug/build/kfx-converter/0272ccf090d2ee6d/out/kfx_conv-0272ccf090d2ee6d)
test result: ok. 5 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/ui/main.rs (target/debug/build/kfx-converter/b380cb98e2e4d20e/out/kfx_studio-b380cb98e2e4d20e)
test result: ok. 60 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.01s
     Running tests/cli_tests.rs (target/debug/build/kfx-converter/77ae5d77b65c4f69/out/cli_tests-77ae5d77b65c4f69)
test result: ok. 25 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.06s
     Running tests/container_boundary_tests.rs (target/debug/build/kfx-converter/a02d473161869c33/out/container_boundary_tests-a02d473161869c33)
test result: ok. 21 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/pipeline_tests.rs (target/debug/build/kfx-converter/52abdee173a3702d/out/pipeline_tests-52abdee173a3702d)
test result: ok. 17 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.04s
     Running tests/sync_sanitize_tests.rs (target/debug/build/kfx-converter/fcf110f94c50b0e5/out/sync_sanitize_tests-fcf110f94c50b0e5)
test result: ok. 13 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.03s
     Running tests/word_wise_quality_tests.rs (target/debug/build/kfx-converter/c173336afe07b625/out/word_wise_quality_tests-c173336afe07b625)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
=== cargo build --bin kfx-conv ===
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.15s
```

Total `--all-features` tests: **596 passed, 0 failed, 0 ignored** (plus 0 doc-tests).

---

### 2.3 Python & Calibre Regression Suite

**Command:** `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v`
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
... (all 15 test_package_manifests tests ok) ...

----------------------------------------------------------------------
Ran 30 tests in 7.679s

OK
```

Verified Stage 2 polish items in `calibre-plugin/`:
- `calibre-plugin/__init__.py`: `encoding="utf-8", errors="replace"` added to `subprocess.run(...)`, `kfx_word_wise_dict` option forwarded.
- `calibre-plugin/binary_manager.py`: `build_kfx_conv_command(..., word_wise_dict=None)` appends `--word-wise-dict <path>`.
- `calibre-plugin/config.py`: `word_wise_dict` pref + Browse dialog + `or "EBOK"` defensive fallback on `content_type`.
- `calibre-plugin/README.md` L39: updated to `**Preferences → Plugins → Conversion output → KFX Converter Output →`.

---

### 2.4 Live `kfx-conv` CLI E2E Smoke Test (Tests A–E2)

Executed with freshly built `target/debug/kfx-conv` (`kfx-conv 0.1.4`), isolated `XDG_DATA_HOME="$TMP/xdg"`, `HOME="$TMP/home"`, `KINDLE_ROOT=""`, synthetic 6-lemma `.klld` containing sentinel `short_def`/`full_def`/`example_sentence` strings (`SECRET_DEF_SHOULD_NEVER_BE_COPIED`, `SECRET_FULL_DEF_*`, `SECRET_SHORT_DEF_*`, `SECRET_EXAMPLE_*`), and a minimal valid English EPUB.

**Exit code:** `0` (overall script; inner negative assertions verified exact exit codes `1` and `2`).

```text
=== kfx-conv version ===
kfx-conv 0.1.4
Created sample.klld and book.epub
=== Test A: No dictionary cache ===
=== Rust KFX Converter v0.1.4 ===
Target: "/tmp/tmp.1LsWDLKPnT/book.epub"
-> Converting EPUB to KFX...
  [10%] Reading and validating EPUB archive...
  [30%] Serializing Yellowjacket KFX container...
  [60%] Normalizing baseline cover image...
  [75%] Generating Word Wise lemma sidecar database...
  [100%] Conversion completed successfully.
  [EPUB] Title: 'Clean Room QA Book', Author(s): 'QA Author', Sections: 1, Resources: 0
-> [SUCCESS] KFX Created: "/tmp/tmp.1LsWDLKPnT/no_dict.kfx" (3.51 KB in 3.94ms)
Warning: Word Wise skipped: no dictionary cache found. Connect your Kindle, run 'kfx-conv --import-klld <path/to/kll.en.en.klld>', or pass '--word-wise-dict <path>'.
no_dict.kfx magic: b'CONT'
Test A .kll count:
0
=== Test B: --import-klld ===
=== Rust KFX Converter v0.1.4 ===
-> [SUCCESS] Imported 6 lemma entries into /tmp/tmp.1LsWDLKPnT/xdg/kfx-converter/wordwise_dict.wwk1
Cache file: /tmp/tmp.1LsWDLKPnT/xdg/kfx-converter/wordwise_dict.wwk1 (mode=600)
Cache size=108 bytes, magic=b'WWK1'
Zero sentinel definition/example leakage; all 6 synthetic lemmas present: OK
=== Test C: Cached Word Wise conversion ===
=== Rust KFX Converter v0.1.4 ===
Target: "/tmp/tmp.1LsWDLKPnT/book.epub"
-> Converting EPUB to KFX...
  [10%] Reading and validating EPUB archive...
  [30%] Serializing Yellowjacket KFX container...
  [60%] Normalizing baseline cover image...
  [75%] Generating Word Wise lemma sidecar database...
  [100%] Conversion completed successfully.
  [EPUB] Title: 'Clean Room QA Book', Author(s): 'QA Author', Sections: 1, Resources: 0
-> [SUCCESS] KFX Created: "/tmp/tmp.1LsWDLKPnT/with_cache.kfx" (3.51 KB in 3.74ms)
  [ENHANCEMENT] Word Wise sidecar generated (5 glosses)
with_cache.kfx magic: b'CONT'
with_cache.sdr .kll files:
  2097860     16 -rw-------   1 drew     drew        16384 Dec 21 11:01 /tmp/tmp.1LsWDLKPnT/with_cache.sdr/LanguageLayer.en.B4F63E048D.kll
  2097861     16 -rw-------   1 drew     drew        16384 Dec 21 11:01 /tmp/tmp.1LsWDLKPnT/with_cache.sdr/LanguageLayer.EN.B4F63E048D.kll
  2097859     16 -rw-------   1 drew     drew        16384 Dec 21 11:01 /tmp/tmp.1LsWDLKPnT/with_cache.sdr/LanguageLayer.EN.4F63E048D6EC419EADC0AC04FAB5479F.kll
  2097858     16 -rw-------   1 drew     drew        16384 Dec 21 11:01 /tmp/tmp.1LsWDLKPnT/with_cache.sdr/LanguageLayer.en.4F63E048D6EC419EADC0AC04FAB5479F.kll
=== Test D: Explicit invalid --word-wise-dict ===
Test D exit code: 1
=== Rust KFX Converter v0.1.4 ===
Target: "/tmp/tmp.1LsWDLKPnT/book.epub"
-> Converting EPUB to KFX...
  [10%] Reading and validating EPUB archive...
  [30%] Serializing Yellowjacket KFX container...
  [60%] Normalizing baseline cover image...
  [75%] Generating Word Wise lemma sidecar database...
[ERROR] Conversion failed: Word Wise dictionary error: I/O error accessing dictionary '/tmp/tmp.1LsWDLKPnT/does_not_exist.klld': No such file or directory (os error 2)
=== Test E: --import-klld --inspect conflict ===
Test E exit code: 2
error: the argument '--import-klld <PATH>' cannot be used with '--inspect'

Usage: kfx-conv --import-klld <PATH> [INPUT]

For more information, try '--help'.
=== Test E2: --import-klld with positional input conflict ===
Test E2 exit code: 2
error: the argument '--import-klld' cannot be used with positional '<INPUT>'

Usage: kfx-conv [OPTIONS] [INPUT]

For more information, try '--help'.
```

---

### 2.5 Working Tree & Scope Hygiene

**Command:** `git status --short --untracked-files=all && git diff --stat Cargo.toml Cargo.lock`
**Exit code:** `0`

```text
 M README.md
 M calibre-plugin/README.md
 M calibre-plugin/__init__.py
 M calibre-plugin/binary_manager.py
 M calibre-plugin/config.py
 M docs/CLI_GUIDE.md
 M docs/WORD_WISE.md
 M src/enhancements/dictionary.rs
 M src/enhancements/mod.rs
 M src/enhancements/word_wise.rs
 M src/enhancements/word_wise_tests.rs
 D src/enhancements/wordwise_dict.bin
 M src/main.rs
 M src/packager/tests/links_and_navigation.rs
 M src/pipeline.rs
 M src/ui/state.rs
 M tests/pipeline_tests.rs
 M tests/test_calibre_plugin.py
 M tests/word_wise_quality_tests.rs
?? docs/specs/spec-cleanroom-wordwise-dictionary.md
?? src/enhancements/klld_extractor.rs
```

- `Cargo.toml` and `Cargo.lock` completely untouched.
- Zero untracked `__pycache__`/`*.pyc` or temporary files.
- Doc diff stats: `README.md` (+14/-4), `calibre-plugin/README.md` (+19/-3), `docs/CLI_GUIDE.md` (+25/-2), `docs/WORD_WISE.md` (+18/-12).

---

## 3. Non-Blocking Observations

1. **Cosmetic Clap usage string in Test E:** `--import-klld --inspect` correctly exits `2`, and Clap's generated usage line displays `Usage: kfx-conv --import-klld <PATH> [INPUT]` (even though runtime conflict validation cleanly rejects `<INPUT>` with exit code `2` in Test E2).
2. **Pre-existing Cargo future-incompat notice:** `proc-macro-error2 v2.0.1` emits a Cargo future-incompat notice during `clippy`; unrelated to Option A.

---

## 4. Final Verdict

**PASS** — Option A (100% Clean-Room Word Wise Dictionary Decoupling) satisfies all specification acceptance criteria (Section 12, items 1–7) and Word Wise guardrails with zero proprietary blobs/symbols/definitions remaining, full Rust/Python/Calibre test suites green, and verified end-to-end CLI behavior.
