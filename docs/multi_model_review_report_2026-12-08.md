# Multi-Model Consensus Review & Codebase Audit Report (`2026-12-08`)

**Target Codebase:** [`kfx_converter`](file:///home/drew/github/hwanjongyu/kfx_converter)  
**Audited Commit:** `e6539b8` (`main`)  
**Date:** 2026-12-08  
**Audit Framework:** Antigravity Multi-Model Consensus (`Gemini Pro`, `Claude Sonnet`, `Claude Opus` reviewer personas)  
**Domain:** Software Engineering (Rust 2024 Edition — Native EPUB-to-KFX Converter, Word Wise `.kll`, Kindle Sync & GPUI Desktop Studio)

> [!NOTE]
> **Comparison to Nov 24 Baseline ([`docs/multi_model_review_report.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/multi_model_review_report.md)):**
> Overall codebase health improved from **B (`79 / 100`)** at `e560d12` (with 2 `P0` and 8+ `P1` defects) to **B+ (`88 / 100`)** at `e6539b8` with **0 `P0 Critical`** findings and **551/551 tests passing**. The historical Nov 24 snapshot is preserved untouched at [`docs/multi_model_review_report.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/multi_model_review_report.md).

---

## 1. Executive Summary

| Category | Grade | Score | Highlights |
| :--- | :---: | :---: | :--- |
| **Overall Codebase Health** | **B+** | **88 / 100** | Zero `P0 Critical` issues; **551 / 551** unit & integration tests pass under `--all-features` with **0 Clippy warnings** (`-D warnings`) and clean `cargo fmt`. |
| **Architecture & Modularity** (*Gemini Pro*) | **B** | **84 / 100** | Clean `BookIR` decoupling, `$0..=851` vs `$852+` Yellowjacket symbol segregation, and Level-0 `storage`/`util` sharing; held back by `css`↔`epub` cycle, `enhancements` coupling, ASIN split-brain, and doc drift. |
| **Rust Logic, Binary Format & GPUI** (*Claude Sonnet*) | **A** | **93 / 100** | Zero `P0`/`P1` logic defects; bounded Ion/Container parsing, iterative $O(1)$-stack IR `Clone`/`Drop`, 5-tier Word Wise pacing, deadlock-free `DEVICE_SYNC_LOCK`, and bounded GPUI worker pools. |
| **Security, Verification & Design** (*Claude Opus*) | **B+** | **87 / 100** | Strong `IonReader`/XHTML bounds, hardened `0o700` log dir creation, and `gio --` flag-injection defenses; flagged `is_mtp_path` heuristic, unencoded `mtp://` URIs, ZIP header `compressed_size` trust, local TOCTOU windows, and validator edge gaps. |

### Verified Build, Test & Lint Telemetry (`HEAD e6539b8`)

- **`cargo fmt -- --check`**: Passed (`exit 0`).
- **`cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`**: Passed (`0` workspace warnings; 1 transitive future-incompatibility notice from `proc-macro-error2 v2.0.1`).
- **`cargo test --locked --all-features`**: **551 passed, 0 failed, 0 ignored**:
  - `src/lib.rs` (unit tests): **419 passed**, 0 failed, 0 ignored
  - `src/main.rs` (`kfx-conv`): **4 passed**, 0 failed, 0 ignored
  - `src/ui/main.rs` (`kfx-studio`): **56 passed**, 0 failed, 0 ignored
  - [`tests/cli_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/cli_tests.rs): **24 passed**, 0 failed, 0 ignored
  - [`tests/container_boundary_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/container_boundary_tests.rs): **19 passed**, 0 failed, 0 ignored
  - [`tests/pipeline_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/pipeline_tests.rs): **15 passed**, 0 failed, 0 ignored
  - [`tests/sync_sanitize_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/sync_sanitize_tests.rs): **10 passed**, 0 failed, 0 ignored
  - [`tests/word_wise_quality_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/word_wise_quality_tests.rs): **4 passed**, 0 failed, 0 ignored

---

## 2. Multi-Model Consensus & Divergence Matrix

### Reviewer Summary

| Reviewer Perspective | Specialty | Consensus Strengths | High-Impact Unique / Convergent Findings |
| :--- | :--- | :--- | :--- |
| **Gemini Pro (Flagship)**<br/>*Architecture Specialist* | Modularity, Feature Flags, Symbol Invariants, Docs & CI | • `BookIR` format-neutral pipeline & iterative `Clone`/`Drop`<br/>• Level-0 `storage.rs` / `util.rs` consolidation<br/>• Strict `$0..=851` vs `$852+` symbol partitioning | • Bidirectional `css`↔`epub` cycle via `unescape_attr_value`<br/>• `packager` / `validator` / `sync` coupling to `enhancements`<br/>• Non-minimal `--no-default-features` & Windows PE `FileDescription` mislabeling under `--all-features`<br/>• ASIN split-brain (`resolve_asin` vs 32-char `content_id`) & doc drift |
| **Claude Sonnet (Extended Thinking)**<br/>*Rust Logic & GPUI Engineer* | Ion/Container I/O, EPUB/CSS, Word Wise, Sync & GPUI | • Zero-alloc VarUInt/VarInt & single-pass `collect_container_sizes`<br/>• Bounded `DecompressionBudget` & `IonReader::with_max_nodes`<br/>• Bounded GPUI worker pools, RAII guards & epoch-cached virtualization | • Unclosed/nested `<ruby>` tags leak `in_ruby` across paragraphs until EOF<br/>• `CoverOptimizer::optimize_content_image` fast-path skips pixel validation on corrupt rasters<br/>• `KfxContainer::open` trailing-byte & inverted-offset gaps; `IonReader` decimal limits; minor GPUI UX gaps |
| **Claude Opus (Ultra-Reasoning)**<br/>*Security & Verification Architect* | Attack Surface, FS/MTP Safety, Validator & Test Quality | • Bounded `IonReader` / `KfxContainer` & `BoundedTagStack` depth limits<br/>• Hardened `0o700` log dir (`ensure_safe_log_dir`) & `gio --` timeout guards<br/>• Strong `KfxPreflightValidator` & Word Wise UTF-16 PID parity | • Substring `is_mtp_path` (`/gvfs/mtp:`) bypasses symlink & `.kll` purge checks<br/>• Unencoded `mtp://` URIs joined via `Path::join` break on `#` / `%` titles<br/>• Zip-bomb ratio & budget trust header `compressed_size()`<br/>• Local/Windows path-based TOCTOU & unjailed `catalog.rs` fallback<br/>• Validator blind spots on non-`$145` offsets, PID continuity, orphan `$609`, style `$173`, & non-raster `$417` |

### High-Confidence Cross-Reviewer Consensus Areas (2+ Reviewers)

| Finding Theme | Flagged By | Core Locations |
| :--- | :---: | :--- |
| **`CoverOptimizer::optimize_content_image` header-only fast-path bypasses pixel decoding** | Sonnet (`P2`), Opus (`P2`) | [`src/enhancements/cover.rs#L207-L235`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L207-L235), [`src/packager/resources.rs#L57-L129`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L57-L129) |
| **MTP path heuristic (`is_mtp_path`), `#[allow(dead_code)]`, and `.kll` purge skips** | Opus (`P1`), Sonnet (`P3`), Gemini (`P3`) | [`src/storage.rs#L20-L31`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L20-L31), [`src/enhancements/sdr.rs#L309-L311`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L309-L311), [`src/sync/transfer.rs#L213-L216`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L213-L216) |
| **CI / Release verification gaps for isolated `gui` target and `kfx-studio` packaging** | Gemini (`P1`/`P3`), Opus (`P2`) | [`.github/workflows/ci.yml#L98-L99`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L98-L99), [`.github/workflows/release.yml#L134-L200`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml#L134-L200) |
| **UI action edge cases (silent empty drop & stranded duplicate `InQueue` items)** | Sonnet (`P3`), Opus (`P3`) | [`src/ui/app/actions.rs#L559-L560`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L559-L560), [`src/ui/app/actions.rs#L1449-L1461`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1449-L1461), [`src/ui/app/actions.rs#L1752-L1782`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1752-L1782) |

### Notable Divergence Across Perspectives

- **Overall Health Calibration (`84` vs `87` vs `93`)**: Sonnet scored local Rust/GPUI runtime correctness highest (`93`, `0 P0/P1`), noting that prior November P0/P1 bugs are thoroughly remediated. Opus (`87`) and Gemini (`84`) scored more conservatively due to filesystem/MTP/ZIP security boundaries (`P1`) and structural module coupling / ASIN & doc drift (`P1`).

---

## 3. Consolidated Action Items & Priority Roadmap

### P0 Critical

None.

---

### P1 High

1. **Tighten `is_mtp_path` Heuristic Beyond Substring Match** (*Opus*)
   - **Location:** [`src/storage.rs#L27-L31`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L27-L31), [`src/storage.rs#L599-L606`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L599-L606), [`src/sync/transfer.rs#L213-L214`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L213-L214), [`src/enhancements/sdr.rs#L309`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L309)
   - **Issue:** `is_mtp_path` checks `is_gio_uri(path) || path.to_string_lossy().contains("/gvfs/mtp:")`, causing any local path containing `"/gvfs/mtp:"` to bypass symlink-ancestor checks, skip `.kll` purging, and fall back to `gio mkdir` when `ensure_non_symlink_dir` fails.
   - **Action:** Restrict GIO fallback strictly to explicit `gio://`/`mtp://` URIs or verified GVFS mount roots; never fall back to `gio` after symlink rejection.

2. **Percent-Encode `mtp://` / `gio://` URI Segments Instead of Raw `Path::join`** (*Opus*)
   - **Location:** [`src/sync/transfer.rs#L199-L203`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L199-L203), [`src/enhancements/sdr.rs#L226-L250`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L226-L250), [`src/sync/catalog.rs#L69-L92`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L69-L92)
   - **Issue:** `transfer.rs` and `sdr.rs` construct `mtp://` destinations with `Path::join`, leaving `#` and `%` unencoded in book titles and causing fragment truncation or failed `gio` transfers.
   - **Action:** Reuse `encode_gio_uri_segment` and `validate_gio_uri_prefix` when building `gio` target URIs in `transfer.rs` and `sdr.rs`.

3. **Measure Actual Compressed Stream Bytes in ZIP Decompression Accounting** (*Opus*)
   - **Location:** [`src/epub/archive.rs#L82-L138`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L82-L138)
   - **Issue:** While hard total-decompressed and per-entry byte caps still protect memory, `read_bounded_stream` trusts header `entry.compressed_size()` for `MAX_COMPRESSION_RATIO` (100:1) and `budget.charge_compressed`, allowing spoofed headers to defeat ratio detection or prematurely trip compressed budgets.
   - **Action:** Track actual compressed bytes consumed from the archive stream for ratio and compressed-budget accounting.

4. **Eliminate Local/Windows Path-Based TOCTOU Windows & Unjailed Catalog Fallback** (*Opus*)
   - **Location:** [`src/storage.rs#L537-L552`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L537-L552), [`src/storage.rs#L616-L633`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L616-L633), [`src/sync/catalog.rs#L832-L835`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L832-L835), [`src/sync/catalog.rs#L900-L901`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L900-L901)
   - **Issue:** Path-based `symlink_metadata` + `set_permissions`/`persist`/`remove_dir_all` sequences and the unjailed `else` branch in `catalog.rs` expose TOCTOU race windows on local/Windows targets.
   - **Action:** Anchor descriptor/handle operations (`openat`+`O_NOFOLLOW`, Windows `FILE_FLAG_OPEN_REPARSE_POINT`) and require `device_root` confinement for deletions.

5. **Break `css` ↔ `epub` Bidirectional Module Cycle** (*Gemini*)
   - **Location:** [`src/css.rs#L1381-L1389`](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L1381-L1389), [`src/epub/mod.rs#L13`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L13), [`src/epub/xhtml/parser.rs#L16`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L16)
   - **Issue:** `css.rs` calls upward into `crate::epub::unescape_attr_value`, creating a cyclic module dependency.
   - **Action:** Move XML attribute unescaping into Level-0 [`src/util.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs).

6. **Decouple Core `packager`/`validator`/`sync` from `enhancements` & Respect Facades in `pipeline`** (*Gemini*)
   - **Location:** [`src/packager/resources.rs#L34-L110`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L34-L110), [`src/packager/storylines.rs#L1087`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L1087), [`src/validator/mod.rs#L1741`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1741), [`src/sync/transfer.rs#L283`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L283), [`src/pipeline.rs#L618-L634`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L618-L634)
   - **Issue:** Core packaging/validation imports `CoverOptimizer` from `enhancements`, `sync::transfer` imports `SdrDeployer`, and `pipeline.rs` bypasses public facades.
   - **Action:** Extract pure raster inspection/optimization into a lower-layer `media` utility module and stage `.sdr` deployment via orchestration boundaries.

7. **Split CLI/GUI Windows Release Builds & Tighten `--no-default-features` Scope** (*Gemini*)
   - **Location:** [`Cargo.toml#L23-L39`](file:///home/drew/github/hwanjongyu/kfx_converter/Cargo.toml#L23-L39), [`build.rs#L122-L144`](file:///home/drew/github/hwanjongyu/kfx_converter/build.rs#L122-L144), [`.github/workflows/release.yml#L134`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml#L134)
   - **Issue:** Building `--all-features --bins` stamps `kfx-conv.exe` with `kfx-studio`'s GUI `FileDescription`, and `--no-default-features` still pulls in bundled `rusqlite` C compilation and Unix `libc`.
   - **Action:** Build CLI and GUI release binaries separately in `release.yml`, and consider gating `word-wise` (`rusqlite`) / `sync` behind Cargo features.

8. **Unify ASIN Policy (`resolve_asin` vs 32-char `content_id`) & Avoid `.kll` Duplication** (*Gemini*)
   - **Location:** [`src/packager/core.rs#L52-L56`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L52-L56), [`src/packager/symbols.rs#L42-L61`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/symbols.rs#L42-L61), [`src/enhancements/sdr.rs#L220-L231`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L220-L231), [`docs/WORD_WISE.md#L216-L222`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L216-L222)
   - **Issue:** `resolve_asin` is unused in production packaging while `SdrDeployer` writes duplicate `.kll` aliases to compensate for 32-char hex ASINs.
   - **Action:** Adopt one authoritative ASIN policy across code, `.sdr` sidecars, and `docs/WORD_WISE.md`.

---

### P2 Medium

1. **Flush Open `<ruby>` State on Paragraph/Heading End, Nested `<ruby>`, and EOF** (*Sonnet*) — [`src/epub/xhtml/parser.rs#L387-L439`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L387-L439), [`src/epub/xhtml/parser.rs#L2177-L2187`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2177-L2187), [`src/epub/xhtml/parser.rs#L2537-L2626`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2537-L2626), [`src/epub/ruby.rs#L23-L31`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/ruby.rs#L23-L31): Unclosed `<ruby>` leaks `in_ruby = true` across subsequent elements and silently discards remaining text at EOF.
2. **Validate Pixel Integrity in `CoverOptimizer::optimize_content_image` Fast-Path** (*Sonnet + Opus Consensus*) — [`src/enhancements/cover.rs#L207-L235`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L207-L235), [`src/packager/resources.rs#L57-L129`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L57-L129): Header-only dimension check passes truncated/corrupt payloads verbatim instead of decoding/triggering placeholder fallback.
3. **Close `KfxPreflightValidator` Blind Spots (Non-`$145` Offsets, Position Maps, Orphan `$609`, Style `$173`, Non-Raster `$417`)** (*Opus*) — [`src/validator/mod.rs#L288-L294`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L288-L294), [`src/validator/mod.rs#L721-L1108`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L721-L1108), [`src/validator/walk.rs#L43-L58`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L43-L58), [`src/validator/walk.rs#L487-L555`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L487-L555).
4. **Sanitize Pipeline Logs & Gate Ancestor Kindle Root Discovery** (*Opus*) — [`src/pipeline.rs#L483-L609`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L483-L609): Strip control/ANSI bytes in `log_pipeline_event` and avoid treating unrelated local `documents` + `.system` ancestors as Kindle roots.
5. **Harden Linux `xdg-open` Invocation & Add CI GUI Test Compilation/Runtime Coverage** (*Opus*) — [`src/ui/app/actions.rs#L341-L370`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L341-L370), [`.github/workflows/ci.yml#L99`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L99), [`.github/workflows/ci.yml#L138`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L138).
6. **Replace Positional Style SID Assertions (`852..=890`) in Tests with Symbol Lookup** (*Gemini*) — [`src/packager/tests/styles_and_metadata.rs#L148-L150`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L148-L150), [`src/packager/styles.rs#L126-L171`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/styles.rs#L126-L171).
7. **Consolidate Duplicated Resource Lookup, Catalog & Display Formatting Helpers** (*Gemini*) — [`src/ir.rs#L1176-L1236`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1176-L1236) vs [`L1505-L1575`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1505-L1575), [`src/sync/catalog.rs#L14-L39`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L14-L39) vs [`L274-L341`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L274-L341), [`src/ui/state.rs#L531-L537`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L531-L537).
8. **Split Large God-Files & Extract Inline `#[cfg(test)]` Modules** (*Gemini*) — [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs), [`src/ir.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs), [`src/epub/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs), [`src/enhancements/word_wise.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs), [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs).
9. **Route Library `eprintln!` Warnings Through Pipeline Diagnostics & Review Sync Sleeps** (*Gemini*) — [`src/packager/resources.rs#L90-L109`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L90-L109), [`src/epub/archive.rs#L191`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L191), [`src/sync/transfer.rs#L331`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L331), [`src/sync/transfer.rs#L414`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L414).
10. **Synchronize Technical Specs & Guides with Current Implementation** (*Gemini*) — [`docs/CLI_GUIDE.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/CLI_GUIDE.md), [`docs/FORMAT_SPEC.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/FORMAT_SPEC.md), [`docs/YELLOWJACKET.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/YELLOWJACKET.md), [`docs/WORD_WISE.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md).

---

### P3 Low

1. Enforce `ContainerInfo` trailing non-NOP validation and reject `info_offset < index_tab_offset` in [`src/container.rs#L143-L162`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L143-L162) & [`L264-L273`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L264-L273) (*Sonnet*).
2. Align `IonReader` decimal precision/exponent bounds with `IonWriter` in [`src/ion.rs#L1015-L1082`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1015-L1082) (*Sonnet*).
3. Reconcile `documents/` creation vs detection & `<~52 MB` threshold in [`src/sync/device.rs#L1283-L1306`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1283-L1306) (*Sonnet*).
4. Harmonize direct MTP `.kll` purging in [`src/enhancements/sdr.rs#L309-L311`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L309-L311) (*Sonnet*).
5. Add RAII guards for `device_refresh_in_flight`/`eject_in_progress`, surface empty drop feedback, and clear all duplicate `InQueue` items in [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs) (*Sonnet + Opus*).
6. Allowlist BCP-47 primary tags in `WordWiseBuilder::normalize_lang` and sanitize `asin` in `get_kll_filename` in [`src/enhancements/word_wise.rs#L167-L210`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L167-L210) (*Opus*).
7. Smoke-test `kfx-studio` in `release.yml`, narrow `pub mod` visibility (`src/lib.rs`, `src/packager/mod.rs`), fix `$538 max_id` `+2` overshoot (`src/packager/metadata.rs#L657-L658`), and remove dead wrappers (`converter.rs#L28-L29`, `actions.rs#L1784-L1786`, redundant `#[allow(dead_code)]` in `storage.rs`) (*Gemini*).

---

## 4. Appendix: Individual Reviewer Reports

### Appendix A — Gemini Pro (Architecture & Modularity Specialist)

```markdown
# Architecture & Modularity Audit — `kfx_converter` (`e6539b8`)

**Grade:** **B (84 / 100)**

---

## Top Architectural Strengths

- **Format-Neutral `BookIR` Pipeline Decoupling & Resource/Memory Safety**: Ingestion ([`src/epub/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs)) produces a self-contained `BookIR` ([`src/ir.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs)) that decouples EPUB 2/3 XML/CSS parsing from Yellowjacket Ion packaging ([`src/packager/core.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs)), coordinated through [`ConversionPipeline::run`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs). `BookIR` guards against stack overflow and Kindle `pmond` memory limits via iterative `Drop`/`Clone` and `fragment_large_sections`, while [`BoundedTagStack`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/helpers.rs#L82-L137) bounds XHTML parser recursion.
- **Clean Level-0 Shared Foundations & Domain Decomposition**: Shared filesystem/device primitives (`DEVICE_SYNC_LOCK`, MTP/GVFS checks, symlink-safe atomic writes, FAT32/sidecar stem sanitizers) are isolated inside `pub(crate)` [`src/storage.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L1-L18) and [`src/util.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs), preventing lower-layer duplication across `sync`, `enhancements`, `packager`, and `epub`. Major subsystems (`packager/`, `epub/`, `validator/`, `sync/`, `ui/app/`) are cleanly decomposed into focused files.
- **Strict Yellowjacket Symbol Partitioning & Mandatory Preflight Validation**: Standard Yellowjacket symbols `$0..=851` (`KFX_SYMBOL_TABLE: [&str; 852]`, `SINGLETON_ID = 348`, `AMAZON_YJ_SYMBOLS_MAX_ID = 851`) and document-local symbols `$852+` (`FIRST_LOCAL_SYMBOL_ID = 852`) are strictly partitioned in [`src/symbols.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/symbols.rs#L1) ([`L1819-L1875`](file:///home/drew/github/hwanjongyu/kfx_converter/src/symbols.rs#L1819-L1875)). `alloc_eid()` explicitly skips `SINGLETON_ID` ([`src/packager/core.rs:113-123`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L113-L123)), [`is_reserved_packager_symbol`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L9-L25) prevents author asset IDs from colliding with packager namespaces, and [`KfxPreflightValidator`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs) validates `$419`, `$266`, `$179`, `$617`, `$164`/`$417`, and UTF-16 `style_events` ranges before emission ([`src/packager/core.rs:201-203`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L201-L203)).
- **Clean Frontend Boundary & Hardened CI Matrix**: Both [`kfx-conv`](file:///home/drew/github/hwanjongyu/kfx_converter/src/main.rs#L231-L279) and the GPUI [`kfx-studio`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L527) frontend ([`L778-L842`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L778-L842), [`L1012`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L1012)) interact exclusively through `kfx_converter`'s public facades (`ConversionPipeline`, `KindleSync`, `EpubReader`, `KfxContainer`, `symbol_name`). CI ([`.github/workflows/ci.yml:92-100`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L92-L100)) pins actions by commit SHA, tests `--no-default-features`, `--features cli`, `--features gui` checks, and `--all-features`, and enforces `-D warnings`, `rustdoc`, `cargo audit`, and coverage.

---

## Findings

### P0 Critical

None

---

### P1 High

#### 1. Cyclic Bidirectional Dependency Between `css` and `epub`
- **Location:** [`src/css.rs:1381`](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L1381), [`src/css.rs:1389`](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L1389) <-> [`src/epub/mod.rs:13`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L13), [`src/epub/xhtml/parser.rs:16`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L16)
- **Concrete Evidence:**
  - `epub` depends downward on `css` (`use crate::css::CssStylesheet;` in `src/epub/mod.rs:13` and `use crate::css::{CssCascade, ElementStyleCache};` in `src/epub/xhtml/parser.rs:16`).
  - Conversely, `extract_stylesheet_link_href` inside `src/css.rs:1381,1389` calls upward into `crate::epub::unescape_attr_value(&attr)`.
- **Impact:** Creates a direct bidirectional dependency cycle in the crate's internal module graph (`css` <-> `epub`), preventing `css` from being an independent lower-layer parsing primitive or split into a separate core crate without detangling `epub`.
- **Remediation:** Move XML attribute/entity unescaping (`unescape_attr_value` and its helper routines) down into Level-0 [`src/util.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs) (re-exporting in `epub` if needed for backwards compatibility) so `css` only depends on `std`, `quick_xml`, and `crate::util`.

#### 2. Horizontal Cross-Domain Coupling Around `enhancements`, `packager`, `validator`, and `sync` (+ Facade Bypass in `pipeline`)
- **Location:** [`src/packager/resources.rs:34-110`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L34-L110), [`src/packager/storylines.rs:1087`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L1087), [`src/validator/mod.rs:1741`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1741), [`src/sync/transfer.rs:283`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L283), [`src/pipeline.rs:618-634`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L618-L634)
- **Concrete Evidence:**
  - Core packaging and preflight validation depend on `crate::enhancements`: `packager::resources` calls `CoverOptimizer::optimize_cover_image`, `CoverOptimizer::optimize_content_image`, `CoverOptimizer::get_image_dimensions`, `detect_image_format`, `CoverError`, `KINDLE_MAX_CONTENT_IMAGE_DIM`, and `FALLBACK_PLACEHOLDER_JPEG` (`src/packager/resources.rs:34-110`), `packager::storylines:1087` calls `CoverOptimizer::get_image_dimensions`, and `validator/mod.rs:1741` calls `CoverOptimizer::get_image_dimensions`.
  - Meanwhile, `sync::transfer::transfer_book_to_kindle` (`src/sync/transfer.rs:283`) calls directly into `crate::enhancements::SdrDeployer::deploy_unlocked(...)`.
  - In [`src/pipeline.rs:618,634`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L618-L634), orchestration bypasses the [`KindleSync`](file:///home/drew/github/hwanjongyu/kfx_converter/src/lib.rs#L33) and [`enhancements`](file:///home/drew/github/hwanjongyu/kfx_converter/src/lib.rs#L19-L21) re-exported facades to call private-module functions `crate::sync::transfer::expected_sync_sdr_dir` and `crate::enhancements::SdrDeployer::deploy`.
- **Impact:** Ties core Yellowjacket container assembly and validation to `enhancements` (which also owns `rusqlite` Word Wise generation and `.sdr` deployment) and couples USB/MTP transfer directly to `enhancements`, making optional feature gating (`word-wise`, `sync`) or subsystem extraction brittle.
- **Remediation:** Extract pure raster inspection/optimization primitives (`get_image_dimensions`, JPEG/PNG normalization, dimension caps) into a dedicated lower-layer `media` module (or into `ir`/`packager` utilities) so `packager` and `validator` never import `enhancements`; move `.sdr` sidecar staging behind `KindleSync` / `pipeline` orchestration rather than `sync::transfer -> enhancements`.

#### 3. Non-Minimal `--no-default-features` Surface & Windows PE Metadata Mislabeling Under `--all-features`
- **Location:** [`Cargo.toml:23-39`](file:///home/drew/github/hwanjongyu/kfx_converter/Cargo.toml#L23-L39), [`src/lib.rs:4-16`](file:///home/drew/github/hwanjongyu/kfx_converter/src/lib.rs#L4-L16), [`build.rs:122-144`](file:///home/drew/github/hwanjongyu/kfx_converter/build.rs#L122-L144), [`.github/workflows/release.yml:134`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml#L134)
- **Concrete Evidence:**
  - `Cargo.toml:23-39` only puts `clap` (`cli`) and `gpui` (`gui`) behind optional features; `rusqlite = { version = "0.43", features = ["bundled", "serialize"] }`, `image`, `tempfile`, and Unix `libc` remain unconditional, and `src/lib.rs:4-16` unconditionally compiles `enhancements`, `sync`, `pipeline`, and `epub`.
  - `build.rs:123-127` switches Windows PE `FileDescription` solely on `CARGO_FEATURE_GUI` (`"Native EPUB to Amazon KFX Converter & Kindle Studio"` if `gui` is enabled), while `.github/workflows/release.yml:134` builds both binaries simultaneously via `cargo build --locked --release --all-features --bins --target ${{ matrix.target }}`. (`build.rs:137` itself warns about binary conflation for `OriginalFilename`.)
- **Impact:** `--no-default-features` cannot produce a lightweight pure-Rust Ion/KFX core library without compiling bundled SQLite C sources and host USB/MTP `libc` code, and Windows release archives ship `kfx-conv.exe` stamped with `kfx-studio`'s GUI `FileDescription`.
- **Remediation:** Gate optional subsystems behind Cargo features (e.g., `word-wise = ["dep:rusqlite"]`, `sync`, `epub`, or split a `kfx-core` workspace crate), and split CLI/GUI release builds in `.github/workflows/release.yml` (`--no-default-features --features cli --bin kfx-conv` and `--no-default-features --features gui --bin kfx-studio`) so `build.rs` stamps accurate per-binary PE metadata.

#### 4. ASIN Invariant Split-Brain (`packager/core.rs` vs `packager/symbols.rs` vs `docs/WORD_WISE.md`) & `.kll` Sidecar Multiplication
- **Location:** [`src/packager/core.rs:52-56`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L52-L56), [`src/packager/metadata.rs:420-425`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/metadata.rs#L420-L425), [`src/packager/symbols.rs:42-61`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/symbols.rs#L42-L61), [`src/enhancements/sdr.rs:220-231`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L220-L231), [`src/storage.rs:816-830`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L816-L830), [`docs/WORD_WISE.md:216-222`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L216-L222)
- **Concrete Evidence:**
  - `src/packager/symbols.rs:42-61` exports `pub fn resolve_asin(...)` (re-exported via [`src/packager/mod.rs:25`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/mod.rs#L25)) specifically documented to generate `^B[0-9A-Z]{9}$` (`"B" + content_id[0..9]`), matching `docs/WORD_WISE.md:216-222` which warns that a 32-char hex ASIN causes Kindle firmware to ignore `.kll` sidecars.
  - However, `KfxPackager::new_with_content_type` (`src/packager/core.rs:52-56`) never calls `resolve_asin` (leaving it used only in [`src/packager/tests/mod.rs:26-35`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/mod.rs#L26-L35)) and instead forces `let asin = content_id.clone();` (32-char uppercase hex) into `$490 book_metadata` (`src/packager/metadata.rs:420-421`).
  - To compensate, `SdrDeployer::build_sidecar_plan` (`src/enhancements/sdr.rs:220-231`) + `collect_sidecar_stems` (`src/storage.rs:816-830`) emit duplicate `.kll` files for the 32-char `asin`, its synthesized `B`+9 `normalize_asin_10` alias, and `content_id` across every language tag.
- **Impact:** Contradictory ASIN invariants across code and documentation, dead public API (`resolve_asin`), and redundant `.kll` copies written onto slow VFAT/MTP Kindle storage.
- **Remediation:** Establish a single authoritative ASIN policy: either adopt `resolve_asin` for `$490 "ASIN"` (keeping `content_id` on `$490 "content_id"` for thumbnail lookup) or formally retire `resolve_asin`, eliminate the `B`+9 alias duplication if real firmware accepts 32-char `content_id`, and align `docs/WORD_WISE.md` accordingly.

---

### P2 Medium

#### 1. Fragile Positional Symbol-ID Freeze (`852..=890`) Across Packager Ordering, Tests, and Docs
- **Location:** [`src/packager/core.rs:158`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L158), [`src/packager/styles.rs:126-171`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/styles.rs#L126-L171), [`src/packager/tests/styles_and_metadata.rs:148-150`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L148-L150), [`src/packager/tests/styles_and_metadata.rs:349`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L349), [`src/packager/tests/styles_and_metadata.rs:466-480`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L466-L480), [`src/packager/tests/styles_and_metadata.rs:539-540`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L539-L540), [`src/packager/tests/styles_and_metadata.rs:1154`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L1154)
- **Concrete Evidence:** `KfxPackager::package()` (`core.rs:158`) mandates `build_styles` be the very first symbol-interning step (`SIDs 852..=890`), and `styles.rs:165-166` constrains all future block styles to be interned strictly after `style_link` (`890`) so hardcoded SIDs remain frozen. While production emitters consume `StyleSymMap` symbolically, tests and docs (`YELLOWJACKET.md:253`, `ARCHITECTURE.md:72`) assert exact raw integers (`852 + 5`, `852 + 20`, `852 + 37`, `890`).
- **Impact:** Reordering packager phases or inserting a style token before line `164` breaks downstream test invariants via an implicit positional contract.
- **Remediation:** Update `src/packager/tests/styles_and_metadata.rs` to look up style SIDs by name from the decoded `$ion_symbol_table` (`syms.get_id("style_...")`, as already done at lines `1159-1162`), removing positional SID pinning.

#### 2. Duplicated Path, Resource Lookup, and Formatting Helpers Across Subsystems
- **Location:** [`src/ir.rs:1176-1236`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1176-L1236) vs [`src/ir.rs:1505-1575`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1505-L1575), [`src/epub/mod.rs:585-651`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L585-L651), [`src/sync/catalog.rs:14-39`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L14-L39) vs [`src/sync/catalog.rs:274-341`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L274-L341), [`src/ui/state.rs:531-537`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L531-L537), [`src/ui/state.rs:990-1010`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L990-L1010)
- **Concrete Evidence:**
  - `BookIR::resolve_resource_key` (`src/ir.rs:1183-1236`) performs an O(N) scan with exact/normalized/case-folded/filename tie-breaking rules duplicated by `ResourceKeyIndex::build`/`resolve` (`src/ir.rs:1505-1575`), while `EpubReader` (`src/epub/mod.rs:585-651`) constructs another parallel multi-key normalized/lowercased/basename map.
  - `src/sync/catalog.rs:14-39` defines `format_size_bytes` and `derive_title_author_from_rel`, yet `scan_dir_recursive` (`src/sync/catalog.rs:274-279,302-341`) duplicates both inline instead of calling them.
  - `src/ui/state.rs:531-537` (`format_file_size`) and `990-1010` duplicate byte-size and relative-timestamp (`"Just now"`, `"Xm ago"`, `"Xh ago"`, `"Xd ago"`) formatting already implemented in `src/sync/catalog.rs:14-20,281-300`.
- **Impact:** Increases maintenance cost and risks subtle tie-breaking or formatting drift across EPUB ingestion vs KFX packaging, UMS vs MTP scans, and device vs local UI views.
- **Remediation:** Unify `BookIR` resource resolution on a single canonical algorithm shared with `ResourceKeyIndex`, invoke `format_size_bytes` and `derive_title_author_from_rel` in `scan_dir_recursive`, and share compact display formatters via a common utility or `KindleSync` helper.

#### 3. Monolithic God-Files & Massive Inline Test Blocks Hindering Maintainability
- **Location:** [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs) (4,138 lines: 2,148 prod / 1,989 tests), [`src/ir.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs) (3,656 lines: 1,575 prod / 2,080 tests), [`src/epub/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs) (3,612 lines: 937 prod / 2,673 tests), [`src/enhancements/word_wise.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs) (3,142 lines: 900 prod / 2,241 tests), [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs) (2,660 prod lines), [`src/packager/storylines.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs) (2,426 lines), [`src/validator/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs) (2,179 prod lines), [`src/sync/device.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs) (2,232 lines), [`src/css.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs) (2,217 lines), [`src/ui/state.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs) (2,273 lines)
- **Concrete Evidence:** While `packager/`, `epub/xhtml/`, and `validator/` extracted external test files (`packager/tests/`, `xhtml/tests.rs`, `validator/tests.rs`), nine core modules still embed 1,500–2,670+ lines of inline unit tests alongside production logic, and both `ui/app/actions.rs` (2,148 prod lines) and `epub/xhtml/parser.rs` (2,660 prod lines) concentrate complex state machines into single files.
- **Impact:** Slows code navigation, obscures production surface area (e.g., ~74% of `src/epub/mod.rs` and ~71% of `word_wise.rs` are inline tests), and mixes GPUI controller handlers with background worker pool orchestration in `ui/app/actions.rs`.
- **Remediation:** Extract `#[cfg(test)] mod tests;` blocks into sibling `tests.rs` modules consistently across `ir.rs`, `epub/mod.rs`, `word_wise.rs`, `ui/app/actions.rs`, `ui/state.rs`, `sync/device.rs`, `css.rs`, `ion.rs`, and `dictionary.rs`, and split `ui/app/actions.rs` worker pools (`workers.rs`) and `xhtml/parser.rs` element handlers (tables/lists/footnotes).

#### 4. Side-Channel `eprintln!` Logging in Library Crates & Blocking Sleep Under Global Device Lock
- **Location:** [`src/packager/resources.rs:90,97,104`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L90-L109), [`src/epub/archive.rs:191`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L191), [`src/epub/xhtml/parser.rs:2534`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2534), [`src/sync/device.rs:108,126,636,662`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L108-L129), [`src/sync/transfer.rs:331`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L331), [`src/sync/transfer.rs:414`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L414)
- **Concrete Evidence:** Multiple library functions emit diagnostics via bare `eprintln!` rather than returning warnings to [`ConversionPipeline`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs), whereas `src/ui/main.rs:1` sets `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` (detaching stdout/stderr on Windows GUI builds). Additionally, `sync::transfer` executes blocking `std::thread::sleep(Duration::from_millis(200))` calls while holding `DEVICE_SYNC_LOCK`.
- **Impact:** Image fallback, Windows-1252 decode, and hardware eject/syncfs warnings are invisible in GUI logs and `conversion.log`, and fixed 200ms sleeps serialize batch device sync throughput unnecessarily.
- **Remediation:** Plumb recoverable warnings through `ConversionReport` / structured logger hooks (matching `XhtmlParser.warnings` at `src/epub/xhtml/parser.rs:28,2531`) and replace hard-coded sleeps on non-FAT paths or make settle delays configurable.

#### 5. Technical Documentation Drift Across Specs and Guides
- **Location:** [`docs/CLI_GUIDE.md:108,116-119`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/CLI_GUIDE.md#L108-L119), [`docs/FORMAT_SPEC.md:163,184,370`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/FORMAT_SPEC.md#L163-L184), [`docs/YELLOWJACKET.md:150-151,179,195,250,294`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/YELLOWJACKET.md#L150-L196), [`docs/WORD_WISE.md:216-222,252,256,260`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L216-L260)
- **Concrete Evidence:**
  - `CLI_GUIDE.md:108` displays `v0.1.1` (package is `0.1.2` in `Cargo.toml:3`), and lines `116-119` show impossible `--inspect` output `[0] ID: 852, Type: bcContId ($409)` / `[1] ID: 853, Type: book_metadata ($490)` — `bcContId` is a `ContainerInfo` field (not a chunk), and `$490 book_metadata` uses `SINGLETON_ID` (`348`).
  - `FORMAT_SPEC.md:163` and `YELLOWJACKET.md:179,195` describe `$175 resource_name` in storylines as a String (`"img_chapter1"` / `'res_id'`) whereas [`src/packager/storylines.rs:1101`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L1101) emits `IonValue::Symbol(res_sym_id)` and [`src/validator/walk.rs:105-114,324`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L105-L114) rejects non-`Symbol` values; `FORMAT_SPEC.md:184` assumes unconditional `resource/<res_id>` despite `res_N` collision remapping in [`src/packager/resources.rs:160-174`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L160-L174).
  - `FORMAT_SPEC.md:370` claims `$143 offset` is `(UTF-8 / Unicode scalar)`, whereas [`src/ir.rs:8-13`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L8-L13), [`src/packager/storylines.rs:291,306`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L291-L306), and [`src/validator/mod.rs:2066`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L2066) use **UTF-16 code units**.
  - `YELLOWJACKET.md:150-151` describes `$550` / `$621` as "350 raw characters per location", whereas [`src/packager/locators.rs:115-150`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/locators.rs#L115-L150) counts **PIDs** (including section root `+1` and image `+1`).
  - `YELLOWJACKET.md:250` lists `$13: $361 (bold)` on `style_dropcap`, whereas `styles.rs` & [`src/packager/tests/styles_and_metadata.rs:492-496`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L492-L496) verify regular dropcap styles omit `bold` (bold dropcaps use dedicated `style_dropcap_*_bold` styles). Also `YELLOWJACKET.md:294` writes `$note-fn1` while [`src/packager/storylines.rs:2137-2139`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L2137-L2139) emits `$note_1` (`note_{idx}`).
  - `WORD_WISE.md:252,256,260` still links to removed `src/packager/tests.rs#L4927-L5009` (split into `src/packager/tests/styles_and_metadata.rs:999-1082`), cites deprecated `rusqlite::DatabaseName::Main` ([`src/enhancements/word_wise.rs:778`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L778) uses `rusqlite::MAIN_DB`), cites stale line numbers in `word_wise.rs` (`L448-L489`), and contradicts `packager/core.rs:56` on ASIN length (`L216-L222`).
- **Impact:** Misleads contributors working on Ion schemas, UTF-16 offset math, locator PIDs, or Word Wise sidecar naming.
- **Remediation:** Update all four specs/guides to match current HEAD implementation and split-module file paths.

---

### P3 Low

#### 1. Release Workflow Only Smoke-Tests `kfx-conv` & CI Skips Isolated `gui` Test Target Compilation
- **Location:** [`.github/workflows/release.yml:133-200`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml), [`.github/workflows/ci.yml:98-99`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L98-L99)
- **Concrete Evidence:** `release.yml` packages `kfx-studio` alongside `kfx-conv` (`L160-L161`) but runs post-build smoke tests only against `kfx-conv`; similarly, `ci.yml:98-99` runs `cargo check --locked --no-default-features --features gui` instead of `cargo test --no-run` (relying on `--all-features` to compile `kfx-studio` tests).
- **Impact:** Regressions under `--no-default-features --features gui` test targets or broken `kfx-studio` artifact staging could go unnoticed until manual verification.
- **Remediation:** Verify `kfx-studio` staging/version metadata during release packaging and optionally add `--no-run` test compilation for `--no-default-features --features gui`.

#### 2. Over-Exposed Internal `pub mod` Surface & Minor `document_data` `$538 max_id` Over-Count
- **Location:** [`src/lib.rs:4-16`](file:///home/drew/github/hwanjongyu/kfx_converter/src/lib.rs#L4-L16), [`src/packager/mod.rs:6-16`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/mod.rs#L6-L16), [`src/packager/metadata.rs:657-658`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/metadata.rs#L657-L658), [`src/symbols.rs:1864`](file:///home/drew/github/hwanjongyu/kfx_converter/src/symbols.rs#L1864)
- **Concrete Evidence:** All 12 domain modules in `src/lib.rs` (excluding `storage` and `util`) and all 11 packager submodules in `src/packager/mod.rs` are `pub mod`, exposing low-level helpers (`packager::accumulator`, `packager::storylines`, `packager::locators`, `packager::types`, `epub::xhtml`) alongside the curated `pub use` facade (`src/lib.rs:18-34`). Separately, `metadata.rs:657-658` computes `max_id = (FIRST_LOCAL_SYMBOL_ID + len).max(self.next_eid) + 1`, overshooting actual highest IDs (`851 + len` in `symbols.rs:1864` and `next_eid - 1`) by `2`.
- **Impact:** Widens the public semver surface unnecessarily; the `max_id` `+2` bound is harmless in Kindle OS but inconsistent with `$ion_symbol_table`'s exact `$8` calculation.
- **Remediation:** Narrow purely internal submodules (`packager::{accumulator, locators, metadata, navigation, resources, storylines, types}`, `epub::{css_style, dropcap, ruby}`) to `pub(crate)`, and compute `$538 max_id` consistently from the true max allocated symbol/entity ID.

#### 3. Minor Dead-Code Remnants & Unused Wrappers
- **Location:** [`src/ui/app/converter.rs:28-29`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/converter.rs#L28-L29), [`src/ui/app/actions.rs:1784-1786`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1784-L1786), [`src/storage.rs:21,28`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L21-L28)
- **Concrete Evidence:** Unused CSS remnant `let p_class = if in_split { "p_4" } else { "p_6" }; let _ = p_class;` (`converter.rs:28-29`), unused `#[allow(dead_code)] pub fn process_epub_file` alias (`actions.rs:1784-1786`), and `#[allow(dead_code)]` on `storage::is_mtp_path` despite active callers in `enhancements/sdr.rs:309` and `sync/transfer.rs:278,300`.
- **Impact:** Minor clutter in UI and storage modules.
- **Remediation:** Remove the dead `p_class` remnant and unused alias, and clean up redundant `#[allow(dead_code)]` attributes.
```

---

### Appendix B — Claude Sonnet (Rust Logic, Binary Format & GPUI Platform Engineer)

```markdown
# Rust Logic, Binary Format & GPUI Platform Audit — `kfx_converter` (`HEAD e6539b8`)

**Grade: A (`93 / 100`)**

The `kfx_converter` codebase demonstrates strong defensive systems engineering across binary Ion/KFX serialization, untrusted EPUB/CSS ingestion, Word Wise sidecar generation, cross-platform Kindle storage synchronization, and GPUI desktop state coordination. There are **no `P0 Critical` or `P1 High`** issues found at `HEAD`. The remaining issues are localized edge cases (`2 P2 Medium`, `5 P3 Low`).

---

## Top Logic & Platform Strengths

- **Zero-Allocation, Bounded Ion & KFX Container I/O**:
  - `src/ion.rs:28-85` implements zero-allocation stack-array VarUInt/VarInt encoding (`encode_varuint_buf`, `encode_varint_buf`), while `src/ion.rs:565-580` performs single-pass structural size pre-computation (`collect_container_sizes`) before reserving output buffer capacity.
  - `src/container.rs:365-413` enforces pre-allocation header and chunk length limits (`MAX_ENTY_HEADER_LEN`), decodes ENTY Ion headers with a strict 1024-node cap (`IonReader::with_max_nodes`), and rejects trailing non-NOP bytes.
  - `src/validator/mod.rs:337-782` & `src/validator/walk.rs:18-450` enforce pre-flight container integrity across all 9 required singletons, internal element ID uniqueness, `$145` content segment UTF-16 bounds, `$265`/`$609`/`$550`/`$621` parity, and style field prohibitions (`$4 name` in `$157`).
- **Hardened EPUB & CSS Ingestion + Iterative Tree Management**:
  - `src/epub/archive.rs:22-90` enforces cumulative decompression budgets (`DecompressionBudget`), per-entry caps, 100:1 compression ratio checks, and zero-compressed entry limits against zip bombs.
  - `src/ir.rs:710-790` uses iterative `Clone` and `Drop` traversals on `Block` and `TocItem` trees to guarantee $O(1)$ call-stack usage on deeply nested EPUB structures.
  - `src/epub/xhtml/parser.rs:1663-1698` & `src/packager/storylines.rs:439-457` wire `:link`/`:visited` pseudo-classes, ruby/furigana annotations, and UTF-16 aligned style events cleanly through to KFX storylines.
- **Orthography-Aware Word Wise & Flash-Safe SQLite Serialization**:
  - `src/enhancements/dictionary.rs:1033-1261` combines direct lemma precedence with orthography-guarded stemming (`-ies`, sibilant `-es`, `+e`, acronym/proper-noun/stopword gating).
  - `src/enhancements/word_wise.rs:19-64, 445-483, 775-849` implements 5-tier cumulative per-window pacing (`WordWisePacingConfig`), fair boundary-tier pruning, and in-memory SQLite serialization with SQLite 3 header normalization (`normalize_sqlite_header`).
- **Symlink-Safe, Deadlock-Free Cross-Platform Kindle Sync**:
  - `src/storage.rs:18-90` serializes device mutations with `DEVICE_SYNC_LOCK` and drains subprocess stdout/stderr pipes concurrently with explicit timeouts (`run_command_with_timeout`) to prevent >64 KiB pipe deadlocks.
  - `src/sync/transfer.rs:112-216` checks read-only `ST_RDONLY` / `EROFS` mounts before transfer, rejects symlinks (`O_NOFOLLOW` + ancestor checks), avoids per-file SCSI `SYNCHRONIZE CACHE` stalls, and flushes via OS-level `syncfs`.
  - `src/sync/device.rs:15-54` decodes octal escapes in Linux `/proc/mounts` (`unescape_proc_mounts_field`) alongside macOS `diskutil` and Windows Win32 volume lock/dismount support.
- **High-Throughput GPUI State & Concurrency Coordination**:
  - `src/ui/app/mod.rs:186-277, 331-396` uses epoch-based index caching (`folder_view_cache`, `explorer_view_cache`), `uniform_list` virtualization, root-level scrollbar drag tracking, and `Drop` scan cancellation.
  - `src/ui/app/actions.rs:92-277, 1346-1684` enforces bounded worker pools (`MAX_BATCH_WORKERS`, `MAX_DROP_WORKERS`, `MAX_TOTAL_CONVERSION_WORKERS`), generation-stamped refreshes/scans, and RAII cleanup guards (`BatchWorkerGuard`, `DropWorkerGuard`, `ActiveTaskGuard`, `DropJobGuard`, `DeleteGuard`).

---

## Findings

### `P0 Critical`
None.

---

### `P1 High`
None.

---

### `P2 Medium`

#### 1. Unclosed or nested `<ruby>` tags leak `in_ruby` across paragraphs and silently drop remaining chapter text
- **Location**:
  - [`src/epub/xhtml/parser.rs:387-439`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L387-L439) (`flush_open_paragraph`, `flush_open_heading`)
  - [`src/epub/xhtml/parser.rs:2177-2187`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2177-L2187) (`handle_text_chunk`)
  - [`src/epub/xhtml/parser.rs:2425-2449`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2425-L2449) (`handle_end_inline_or_block` for `b"ruby"`)
  - [`src/epub/xhtml/parser.rs:2537-2626`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2537-L2626) (`finish_eof`)
  - [`src/epub/ruby.rs:23-31`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/ruby.rs#L23-L31) (`RubyState::start_ruby`)
- **Concrete Evidence**:
  - `handle_text_chunk` (`parser.rs:2178-2186`) routes all text exclusively into `self.ruby.handle_text(text)` whenever `self.ruby.in_ruby` is `true`.
  - The only code path that emits accumulated ruby spans and clears `self.ruby.in_ruby` is `b"ruby"` end-tag handling (`parser.rs:2425-2449`).
  - Neither `flush_open_paragraph` (`parser.rs:387-415`), `flush_open_heading` (`parser.rs:417-439`), nor `finish_eof` (`parser.rs:2537-2626`) drains or resets `self.ruby`. Similarly, `RubyState::start_ruby` (`ruby.rs:23-31`) clears `ruby_bases`/`ruby_rts`/`current_base`/`current_rt` without emitting prior spans if nested/unclosed `<ruby>` appears.
- **Impact**: In real-world or HTML5-derived EPUBs where a `<ruby>` element omits `</ruby>` before `</p>` or `</body>` (e.g., `<p><ruby>漢<rt>かん</p><p>Next paragraph...</p>`), all text from that point until EOF is captured in `RubyState` and silently discarded at `finish_eof`, causing silent chapter truncation without an error or warning.
- **Remediation**: Extract a `flush_open_ruby(&mut self, inside_cell: bool)` helper on `XhtmlParser` (invoking `on_end_tag(b"ruby")` + `emit_spans(...)`) and call it inside `flush_open_paragraph`, `flush_open_heading`, `start_ruby` (before starting a new `<ruby>`), and `finish_eof`.

#### 2. `CoverOptimizer::optimize_content_image` header-only fast-path bypasses pixel validation for corrupt/truncated images
- **Location**:
  - [`src/enhancements/cover.rs:207-235`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L207-L235) (`CoverOptimizer::optimize_content_image`)
  - [`src/packager/resources.rs:57-129`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L57-L129) (`resolve_raster_payload`)
- **Concrete Evidence**:
  - `optimize_content_image` (`cover.rs:217-227`) checks `Self::get_image_dimensions(data)`. When header dimensions are `<= max_dim`, `has_known_raster_magic(data)` is `true`, and `!needs_jpeg_reencode` (e.g., baseline SOF0 RGB JPEG or PNG/GIF/WebP/BMP header), it immediately returns `Ok(data.to_vec())` before calling `Self::decode_with_safety_limits(data)` (`cover.rs:229`).
  - Meanwhile, `resolve_raster_payload` (`resources.rs:73-128`) assumes `CoverOptimizer::optimize_content_image` rejects corrupt non-GIF rasters with `CoverError::Decode(_)` so it can fall back to the 1x1 `FALLBACK_PLACEHOLDER_JPEG` (`resources.rs:110-127`).
- **Impact**: Corrupt or truncated non-cover images (e.g., valid JPEG/PNG header followed by truncated bitstream or corrupt deflate stream) pass header checks and are embedded verbatim into `$417 bcRawMedia`, leading to broken images on Kindle hardware instead of clean placeholder substitution. (Covers are unaffected because `optimize_cover_image` transcodes unconditionally.)
- **Remediation**: Either validate full pixel decodability inside `decode_with_safety_limits` (or stream-validate bitstream integrity) before accepting the fast-path byte copy, or document/gate strict validation via an explicit option when packaging untrusted EPUB images.

---

### `P3 Low`

#### 1. `KfxContainer::open` skips trailing non-NOP validation on `ContainerInfo` and silently zeroes `index_tab_len` on inverted offsets
- **Location**:
  - [`src/container.rs:143-162`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L143-L162) (`ContainerInfo` Ion decode)
  - [`src/container.rs:264-273`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L264-L273) (`index_tab_len` calculation)
- **Concrete Evidence**:
  - Unlike `read_chunk` (`src/container.rs:383-397`), which decodes ENTY headers via `IonReader::with_max_nodes(&hdr_buf, 1024)` and enforces `skip_nop_pads_to_end()` + `is_empty()`, `KfxContainer::open` (`container.rs:143-146`) only calls `reader.decode_value()`, ignoring any trailing non-NOP bytes inside `ci_bytes`.
  - At `container.rs:264-273`, when `explicit_index_tab_len` (`$414`) is `None` and `info_offset < index_tab_offset`, `index_tab_len` silently evaluates to `0` (`chunk_count = 0`) rather than returning `ContainerError::CorruptedHeader`.
- **Impact**: Malformed KFX headers with trailing garbage in `ContainerInfo` or inverted `info_offset < index_tab_offset` are accepted silently as empty-index containers instead of surfacing a corruption error.
- **Remediation**: Enforce `reader.skip_nop_pads_to_end()` + `!reader.is_empty()` after decoding `ContainerInfo`, and return `ContainerError::CorruptedHeader` when `explicit_index_tab_len` is `None` and `(info_offset as u64) < index_tab_offset`.

#### 2. `IonReader` decimal bounds & canonicalization are asymmetric with `IonWriter`
- **Location**:
  - [`src/ion.rs:1015-1082`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1015-L1082) (`IonReader::decode_value_bounded` decimal arm)
- **Concrete Evidence**:
  - `IonWriter::write_decimal` (`parse_decimal_wide`) supports arbitrary-precision mantissas (>64 bits) and `i32` exponents, whereas `IonReader` rejects mantissas exceeding 9 bytes / `i64` (`L1015-1021`), negative shifts >64 (`L1056-1060`), and positive exponents >1000 (`L1076-1080`). Additionally, `exp == 0` formats as `"{mantissa}.0"` (`L1048`) while `exp > 0` formats as `"{mantissa}e{exp}"` (`L1081`).
- **Impact**: High-precision or extreme-exponent Ion decimals written by `IonWriter` (or external KFX producers) cannot be decoded by `IonReader`, and string roundtrips normalize `exp == 0` / `exp > 0` representations.
- **Remediation**: Support `i128` / `BigInt`-style decimal decoding (or document the strict KFX subset limits) so `IonReader` covers the full precision domain emitted by `IonWriter`.

#### 3. `detect_device_info` accepts a root with `system/`/`.system/` even when `documents/` does not exist yet, and rejects <~52 MB images
- **Location**:
  - [`src/sync/device.rs:1283-1306`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1283-L1306) (`detect_device_info_with_override`)
  - [`src/sync/transfer.rs:114-140`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L114-L140) (`sync_to_device`)
- **Concrete Evidence**:
  - `detect_device_info_with_override` (`device.rs:1285`) matches `if doc_path.is_dir() || cand.join("system").is_dir() || cand.join(".system").is_dir()` and returns `KindleDeviceInfo { documents_dir: doc_path, ... }` even when `cand.join("documents")` does not exist, which subsequently causes `sync_to_device` (`transfer.rs:118, 127`) to fail with `SyncError::DeviceNotFound(docs_dir)`. Also `total_gb <= 0.05` (`device.rs:1287`) drops small (<~52 MB) loopback/test mounts.
- **Impact**: Freshly formatted/reset Kindle roots lacking a `documents/` folder yet (or small test images) either appear connected then fail on sync, or fail detection altogether.
- **Remediation**: Either create `documents` when deploying if `cand` is a valid mounted Kindle root (`system`/`.system` exists), or require `doc_path.is_dir()` consistently across detection.

#### 4. `SdrDeployer::deploy` skips stale `.kll` purging when called directly on an MTP path
- **Location**:
  - [`src/enhancements/sdr.rs:309-311`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L309-L311) (`SdrDeployer::deploy_inner`)
- **Concrete Evidence**:
  - `deploy_inner` checks `if kll_bytes.is_none() && !crate::storage::is_mtp_path(sdr_dir) { Self::purge_stale_kll_non_symlink(sdr_dir)?; }`. While `KindleSync::sync_to_device` (`src/sync/transfer.rs:293-295`) handles MTP cleanup afterwards via `clean_stale_sdr_files_unlocked`, direct callers of `SdrDeployer::deploy` on an MTP path with `kll_bytes: None` leave stale `.kll` Word Wise databases behind.
- **Impact**: Minor API inconsistency for direct `SdrDeployer::deploy` callers targeting MTP URIs/mounts (not triggered by `ConversionPipeline` / `KindleSync::sync_to_device`).
- **Remediation**: Delegate MTP `.kll` cleanup cleanly or document that direct MTP callers must invoke `clean_stale_sdr_files_unlocked`.

#### 5. Minor GPUI desktop UX & debug-build guard asymmetries (`handle_incoming_path` & refresh/eject guards)
- **Location**:
  - [`src/ui/app/actions.rs:1752-1782`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1752-L1782) (`handle_incoming_path`)
  - [`src/ui/app/actions.rs:741-836`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L741-L836) (`refresh_device_internal`, `eject_device`)
- **Concrete Evidence**:
  - In `handle_incoming_path` (`actions.rs:1768-1770`), `if discovered.is_empty() { return; }` returns without setting `status_message` or calling `cx.notify()`, so dropping a non-EPUB file or an empty folder provides no UI feedback.
  - Unlike conversion and delete operations (`BatchWorkerGuard`, `DropWorkerGuard`, `ActiveTaskGuard`, `DropJobGuard`, `DeleteGuard`), `refresh_device_internal` and `eject_device` reset `device_refresh_in_flight` and `eject_in_progress` manually after `.await` without RAII `Drop` guards (meaning in non-abort debug/test builds, an unwind or dropped async task before `.update()` would leave those flags stuck `true`).
- **Impact**: Silent no-op on non-EPUB drops; theoretical stuck `device_refresh_in_flight`/`eject_in_progress` flag on debug-mode task unwind (release builds compile with `panic = "abort"`).
- **Remediation**: Surface an informational `status_message` when `discovered.is_empty()` in `handle_incoming_path` (at least for single dropped files/folders), and wrap `device_refresh_in_flight` / `eject_in_progress` in small RAII guards matching `DeleteGuard`.
```

---

### Appendix C — Claude Opus (Security, Verification & Design Architecture Reviewer)

```markdown
# Security, Verification & Design Architecture Review — `kfx_converter` (`HEAD e6539b8`)

**Scope & Verification Basis:** Static read-only audit of source, packaging, validation, sync, UI, and CI configuration in `/home/drew/github/hwanjongyu/kfx_converter` at `e6539b8` (note: no shell execution tool was available to this subagent, so findings are grounded strictly in source inspection).

---

## Overall Grade: **B+ (`87 / 100`)**

The codebase exhibits strong defensive engineering across binary parsing (`IonReader`, `KfxContainer`), XHTML nesting bounds, local log directory hardening, and KFX referential integrity validation. Remaining defects are concentrated in MTP path heuristics and unencoded `mtp://` URI assembly, zip header trust in decompression accounting, path-based local/Windows filesystem TOCTOU windows, cover-image fast-path bypasses, preflight bounds-check gaps on non-`$145` elements, and GUI runtime test coverage in CI.

---

## Top Security & Verification Strengths

- **Bounded Binary Ion & Container Header Parsing** ([src/ion.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L24), [src/ion.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1111-L1199), [src/container.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L15-L16), [src/container.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L79-L100)): `IonReader` caps total decoded nodes via `DEFAULT_MAX_NODES: usize = 2_000_000`, tracks container/struct recursion depth (`self.depth += 1`), enforces `checked_add` and `try_from` bounds checks, and rejects child length mismatches. `KfxContainer::open` caps container info and `ENTY` headers via `MAX_CONTAINER_INFO_BYTES` and `MAX_ENTY_HEADER_LEN` (`64 * 1024`), detects DRM containers (`\xeaDRM` / `\xa8DRM`), and validates `header_length >= 18` and `info_offset` against `file_len`.
- **Depth-Bounded XHTML Parser Stacks** ([src/epub/xhtml/parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L12-L15), [src/epub/xhtml/parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L33-L75)): `XhtmlParser` limits element, blockquote, center, footnote, style, table, and list nesting via `BoundedTagStack` (`MAX_TAG_STACK_DEPTH`) and explicit overflow depth counters (`MAX_LIST_DEPTH`, `MAX_TABLE_DEPTH`), preventing stack exhaustion on adversarial EPUB markup.
- **Hardened Log Directory Creation** ([src/pipeline.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L72-L146)): `ensure_safe_log_dir` enforces symlink-free ancestor verification, owner UID verification against `geteuid`, strict `0o700` directory permissions, and `O_NOFOLLOW | O_DIRECTORY` descriptor validation.
- **Subprocess Flag-Injection & Hang Defenses for `gio`** ([src/storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L137-L169)): `execute_gio_copy_with_timeout` and `run_gio_mkdir_with_timeout` pass `"--"` before path/URI arguments and enforce explicit execution timeouts.
- **Substantial Referential Integrity & Word Wise UTF-16 Alignment** ([src/validator/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L177), [src/validator/walk.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L401-L539), [src/enhancements/word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L657-L662), [src/enhancements/word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L670-L725), [src/packager/storylines.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L697-L715), [src/packager/storylines.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L1557-L1575)): `KfxPreflightValidator` bounds traversal at `MAX_VALIDATOR_DEPTH = 128`, rejects duplicate entities and phantom/missing `$419` entries, bounds `$403` storyline content indices, checks `$165` `external_resource` paths against `$417` `bcrawmedia` chunks, and verifies navigation `$246` `target_position` IDs. Word Wise generation matches `storylines.rs` empty non-cover section padding (`max(1)`) and empty-text image list skipping (`extract_list_segments`).

---

## Findings

### P0 Critical

None.

---

### P1 High

#### 1. Substring-Based `is_mtp_path` Heuristic Bypasses Symlink Ancestor Checks and Stale-File Cleanup
- **Locations:** [src/storage.rs:29-31](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L29-L31), [src/storage.rs:599-606](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L599-L606), [src/sync/transfer.rs:213-214](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L213-L214), [src/enhancements/sdr.rs:309](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L309)
- **Concrete Evidence:**
  - `is_mtp_path(path)` returns `is_gio_uri(path) || path.to_string_lossy().contains("/gvfs/mtp:")`.
  - `src/sync/transfer.rs:213-214` skips `reject_symlink_ancestors_under(device_root, &dest_kfx_path)` whenever `is_mtp_path(&dest_kfx_path)` is true.
  - `src/storage.rs:599-606` (`ensure_dir_exists_safe`) falls back to `run_gio_mkdir_with_timeout` whenever `is_mtp_path(dir)` is true and `ensure_non_symlink_dir(dir)` fails with any `ErrorKind` other than `PermissionDenied` (including symlink-rejection errors).
  - `src/enhancements/sdr.rs:309` skips `purge_stale_kll_non_symlink` when `is_mtp_path(sdr_dir)` is true.
- **Impact:** Any local directory containing the substring `"/gvfs/mtp:"` in its path (as well as GVFS FUSE paths) silently bypasses symlink-ancestor checks, skips stale `.kll` purging, and routes local non-permission `ensure_non_symlink_dir` failures into `gio mkdir -p --`.
- **Remediation:** Treat only explicit GIO URIs (`is_gio_uri(path)`) as GIO targets, or strictly verify GVFS mount status (`statfs`/mount-info + current UID `/run/user/<uid>/gvfs/mtp:` prefix) rather than `contains("/gvfs/mtp:")`. Never bypass symlink checks for local filesystem paths or fall back to `gio` when `ensure_non_symlink_dir` rejects a symlink.

#### 2. Unencoded GIO (`mtp://`) URIs Built via `Path::join` Allow `#` / `%` URI Misinterpretation
- **Locations:** [src/sync/transfer.rs:199-203](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L199-L203), [src/enhancements/sdr.rs:226](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L226), [src/enhancements/sdr.rs:235](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L235), [src/enhancements/sdr.rs:243](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L243), [src/enhancements/sdr.rs:250](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L250), [src/storage.rs:687-689](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L687-L689) (cf. [src/sync/catalog.rs:69-92](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L69-L92), [src/sync/catalog.rs:470-488](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L470-L488))
- **Concrete Evidence:**
  - `sanitize_filename` (`src/storage.rs:687-689`) strips `['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\0']`, leaving `#`, `%`, spaces, and non-ASCII bytes intact.
  - While `src/sync/catalog.rs` implements `encode_gio_uri_segment` (`69-92`) and `validate_gio_uri_prefix` (`470-488`, explicitly rejecting `\0`, control chars, `?`, `#`, `\`), `src/sync/transfer.rs:199-203` joins `kfx_filename` and `format!("{}.sdr", safe_title)` via raw `docs_dir.join(...)`, and `src/enhancements/sdr.rs` (`226, 235, 243, 250`) similarly calls raw `sdr_dir.join(...)` before passing destinations to `gio copy --` / `gio mkdir -p --` (`src/storage.rs:143, 166`).
- **Impact:** Book titles containing `#` (e.g., `C# Guide`, `Book #1`) or `%` (`100%`) produce malformed or fragment-truncated `mtp://` URIs when passed to `gio`, causing failed transfers, truncated filenames, or `.kfx` / `.sdr` stem divergence.
- **Remediation:** Route all `is_gio_uri` segment appends in `transfer.rs` and `sdr.rs` through a shared GIO-URI helper using `validate_gio_uri_prefix` and `encode_gio_uri_segment`.

#### 3. Zip-Bomb Budget and Compression Ratio Rely on Untrusted Entry Header `compressed_size()`
- **Locations:** [src/epub/archive.rs:82-138](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L82-L138)
- **Concrete Evidence:**
  - Lines `82-83` read `declared_size = entry.size()` and `compressed = entry.compressed_size()` from ZIP header metadata.
  - Line `102` executes `budget.charge_compressed(compressed)`, and lines `131-132` compute `ratio = (entry_read as f64) / (compressed as f64)` against `MAX_COMPRESSION_RATIO` (using `MAX_ZERO_COMPRESSED_ENTRY_BYTES` at `124` only when `compressed == 0`).
- **Impact:** Because ZIP entry header `compressed_size()` is attacker-controlled metadata rather than actual compressed bytes consumed by the decompressor, a crafted EPUB can advertise an artificially large `compressed_size` to depress `ratio` below `MAX_COMPRESSION_RATIO` on a deflate-bomb stream, or advertise inflated `compressed_size` values on benign files to exhaust the compressed budget prematurely.
- **Remediation:** Count actual compressed stream bytes read from the underlying archive stream during decompression, and use that measured count for both `budget.charge_compressed(...)` and compression-ratio calculation.

#### 4. Path-Based TOCTOU Windows in Local Safe Writes, Non-Unix Readonly Clearing, and Unjailed Catalog Deletion
- **Locations:** [src/storage.rs:537-552](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L537-L552), [src/storage.rs:616-633](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L616-L633), [src/sync/catalog.rs:832-835](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L832-L835), [src/sync/catalog.rs:900-901](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L900-L901)
- **Concrete Evidence:**
  - On `#[cfg(not(unix))]` (`src/storage.rs:537-552`), `std::fs::symlink_metadata(path)` is followed by path-based `std::fs::set_permissions(path, perms)`.
  - `write_bytes_local_safe` (`src/storage.rs:616-633`) runs sequential path-based checks (`reject_symlink_path`, `reject_symlink_parent`, `prepare_writable_non_symlink`, `reject_symlink_path`) before `tmp.persist(dst)`.
  - In `src/sync/catalog.rs:832-835`, the fallback `else` branch only verifies `verify_non_symlink_parent(raw_parent)` without full `device_root` confinement, and lines `900-901` run `clear_readonly_recursive_non_symlink(&sdr_path, 8)` followed by path-based `std::fs::remove_dir_all(&sdr_path)`.
- **Impact:** Swapping an ancestor directory or leaf target between validation and `set_permissions`, `persist`, or `remove_dir_all` creates classic local/Windows symlink-race windows, compounded in `catalog.rs` when `device_root` confinement is skipped via the `else` branch.
- **Remediation:** Use directory-descriptor-anchored operations on Unix (`openat` with `O_NOFOLLOW`, `fchmod`, `unlinkat`) and handle-anchored Win32 operations (`FILE_FLAG_OPEN_REPARSE_POINT` + `SetFileInformationByHandle`) on Windows. Eliminate the unjailed fallback at `src/sync/catalog.rs:832-835` so deletion always enforces containment under a verified `device_root`.

---

### P2 Medium

#### 1. Cover Optimization Fast-Path Forwards Undecoded Image Payloads Based on Magic/Dimensions Only
- **Locations:** [src/enhancements/cover.rs:212-227](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L212-L227)
- **Concrete Evidence:** When `Self::get_image_dimensions(data)` returns `Some((w, h))` with `w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode`, line `225` returns `Ok(data.to_vec())` verbatim without performing a full decode/re-encode.
- **Impact:** Corrupt or truncated image payloads, polyglot files carrying valid magic bytes and SOF/IHDR dimensions, or malformed metadata chunks bypass raster decoding and are written unchanged into the KFX container and `.sdr` cover cache.
- **Remediation:** Fully decode (or transcode/strip metadata via the `image` pipeline) untrusted cover inputs rather than fast-pathing raw bytes based solely on header parsing.

#### 2. Preflight Validator Silently Skips Offset/Length Bounds Checks When `eid_text_utf16_lens` Has No Entry
- **Locations:** [src/validator/mod.rs:288-294](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L288-L294), [src/validator/mod.rs:1431](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1431), [src/validator/mod.rs:1930](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1930), [src/validator/walk.rs:487-539](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L487-L539), [src/validator/walk.rs:555](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L555), [src/validator/walk.rs:1004-1017](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L1004-L1017)
- **Concrete Evidence:** `collect_storyline_metadata` (`mod.rs:288-294`) only inserts an EID into `eid_text_utf16_lens` if `resolve_content_ref_utf16_len` returns `Some(seg_len)`. All downstream lookups at `mod.rs:1431`, `mod.rs:1930`, `walk.rs:555` (`validate_target_position_field`), and `walk.rs:1004-1017` leave bounds checks unexecuted when `eid_text_utf16_lens.get(&eid)` returns `None` (e.g., `$271` images, `$260` section EIDs, or text items without `$145`).
- **Impact:** Out-of-bounds UTF-16 `offset` / `length` fields on style events, anchors, or navigation `target_position` structs targeting non-`$145` elements pass preflight validation undetected.
- **Remediation:** Model expected zero-length non-text EIDs explicitly (`0` UTF-16 units) and fail validation on any nonzero offset/length targeting them or on missing `$145` text spans referenced by offsets.

#### 3. Preflight Validator Structural Gaps in Position Maps, Orphan `$609`, Style `$173`, and Non-Raster `$417` Entities
- **Locations:** [src/validator/mod.rs:721-779](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L721-L779), [src/validator/mod.rs:980-994](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L980-L994), [src/validator/mod.rs:1091-1108](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1091-L1108), [src/validator/mod.rs:1717](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1717), [src/validator/walk.rs:43-58](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L43-L58)
- **Concrete Evidence:**
  - `validate_position_maps` (`mod.rs:980-994`) checks only `if let Some(prev) = prev_pid && pid_u < prev` (allowing duplicate/overlapping PIDs and gaps) and does not require `$174`/`$144` on `$265` entries in `validate()`.
  - `validate_container` (`mod.rs:721-779`) does not reject orphan `$609` entities lacking a matching `$260 section`, and `mod.rs:1091-1108` validates `$609`'s `$174 section_name` only inside `if let Some(...)`.
  - `walk.rs:43-58` forbids `$4 name` on `$157 style` without verifying `$173 style_name == ent.entity_id`.
  - `validate_external_resource_entity` (`mod.rs:1717`) checks `$417` magic and dimensions only when `matches!(fmt_sym, SYM_JPG | SYM_PNG | SYM_GIF)`.
- **Impact:** Containers with broken PID spans, unanchored section maps, mismatched style IDs, or corrupted non-JPG/PNG/GIF media chunks pass preflight.
- **Remediation:** Enforce strict PID uniqueness/continuity and required `$174`/`$144` fields on `$265`/`$609`; enforce `$609` ↔ `$260` pairing; check `$173 style_name == ent.entity_id`; and validate or reject unverified `$162` format blobs in `validate_external_resource_entity`.

#### 4. Pipeline Log Injection & Unverified Ancestor Kindle Root Auto-Discovery
- **Locations:** [src/pipeline.rs:483-521](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L483-L521), [src/pipeline.rs:537-543](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L537-L543), [src/pipeline.rs:569-609](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L569-L609), [src/pipeline.rs:644](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L644)
- **Concrete Evidence:**
  - `log_pipeline_event` formats `target_id`, `input_path`, `output_path`, and `ir.metadata.language` verbatim without stripping `\n`, `\r`, or C0/C1/ANSI control bytes.
  - Ancestor auto-discovery (`569-609`) walks ancestors of `output_path` via `read_dir` looking for `documents` + `system`/`.system`, without checking whether the path resides on an actual mounted Kindle (`is_mounted_kindle_root`).
- **Impact:** Crafted EPUB `dc:language` values or filenames can forge log entries or inject ANSI terminal sequences; writing output anywhere beneath an unrelated local `documents` + `.system` ancestor directory triggers unintended `.sdr` sidecar creation on the host disk.
- **Remediation:** Sanitize/escape all control characters (`\n`, `\r`, ESC, C0/C1) in `log_pipeline_event`, and gate Kindle root auto-discovery on verified mounted-device / removable-volume checks or explicit user configuration.

#### 5. Linux UI `xdg-open` Lacks `--` & Non-Symlink Re-Check; CI Only Compile-Checks GUI
- **Locations:** [src/ui/app/actions.rs:341-370](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L341-L370), [.github/workflows/ci.yml:99](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L99), [.github/workflows/ci.yml:138](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L138)
- **Concrete Evidence:**
  - `src/ui/app/actions.rs:341-370` invokes Linux `xdg-open` without `--` argument termination or fresh non-symlink re-verification, and reaps the process via an unbounded detached `std::thread::spawn(move || { let _ = child.wait(); })`.
  - `.github/workflows/ci.yml:99` runs `cargo check --locked --no-default-features --features gui` (compile check only — no runtime GPUI UI/state/action tests), and line `138` permits `--fail-under-lines 60`.
- **Impact:** Leading-`-` arguments or swapped symlinks are not guarded at launch time, detached wait threads accumulate if failures block, and UI interaction/action regressions are untested in CI.
- **Remediation:** Canonicalize/verify non-symlink local targets, terminate options with `--` (or use `gio open --` / explicit URL allowlisting), avoid unbounded per-launch reaper threads, add deterministic non-graphical unit tests for UI state/actions in CI, and raise the CI coverage floor.

---

### P3 Low

#### 1. `WordWiseBuilder::normalize_lang` & `get_kll_filename` Lack Output/Path Character Allowlisting
- **Locations:** [src/enhancements/word_wise.rs:167-175](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L167-L175), [src/enhancements/word_wise.rs:204-210](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L204-L210)
- **Concrete Evidence:** `normalize_lang` only trims, lowercases, and splits on `['-', '_']`, without stripping `/`, `\`, `..`, `\0`, or non-alphanumeric bytes; `get_kll_filename` accepts `asin` and `target_language` without path-character sanitization.
- **Impact:** Callers invoking `WordWiseBuilder::new` / `get_kll_filename` directly with untrusted metadata/ASIN strings and joining the result onto a path receive unsanitized path characters.
- **Remediation:** Restrict `normalize_lang` to ASCII-alphanumeric BCP-47 primary tags (defaulting invalid input to `"en"`), and sanitize `asin` in `get_kll_filename`.

#### 2. UI Duplicate Canonical Paths Remain Stranded in `InQueue` State
- **Locations:** [src/ui/app/actions.rs:559-560](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L559-L560), [src/ui/app/actions.rs:1449-1461](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1449-L1461)
- **Concrete Evidence:** Enqueuing marks duplicate canonical paths as `InQueue` (`1449-1461`), while `find_folder_item_index` (`559-560`) resolves and clears only the first matching item on completion.
- **Impact:** Duplicate entries in the folder browser remain stuck in `InQueue` status after conversion finishes.
- **Remediation:** Update/clear all matching canonical entries on completion, failure, or cancellation.
```
