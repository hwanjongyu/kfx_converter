# Technical Specification: Comprehensive Project Review Remediation (`kfx-converter`)

- **Document ID:** `docs/specs/spec-project-review-remediation.md`
- **Target Crate / Workspace:** `kfx-converter` (`Cargo.toml` — Rust `edition = "2024"`, `[profile.release] panic = "abort"`, binaries `kfx-conv` [`cli`] and `kfx-studio` [`gui`])
- **Status:** Phase 1 Specification (Pending Approval)
- **Scope:** Full remediation of 23 verified findings across 4 independently verifiable waves (`P0-*`, `P1-A*`, `P1-B*`, `P2-*`), spanning filesystem/parser safety, Kindle sync & GPUI concurrency, EPUB/CSS/KFX/Word Wise fidelity, pre-flight validation, performance, CLI UX, CI/CD, and architecture documentation.

---

## 1. Executive Summary, Wave Breakdown & Open Decisions

### 1.1 Wave Breakdown

| Wave | Focus | Items | Primary Subsystems |
| :--- | :--- | :--- | :--- |
| **Wave P0** | Safety, Filesystem, DoS, Data Integrity & Release Checksums | `P0-1` .. `P0-7` | `storage.rs`, `container.rs`, `ion.rs`, `epub/archive.rs`, `epub/mod.rs`, `pipeline.rs`, `sync/device.rs`, `.github/workflows/release.yml` |
| **Wave P1-A** | Kindle Sync Cross-Platform Reliability & GPUI Concurrency/Lifecycle | `P1-A1` .. `P1-A7` | `storage.rs`, `sync/transfer.rs`, `sync/device.rs`, `sync/catalog.rs`, `ui/state.rs`, `ui/app/{mod,actions,components,kindle_explorer}.rs` |
| **Wave P1-B** | EPUB, CSS, KFX Packager & Word Wise Fidelity | `P1-B1` .. `P1-B5` | `enhancements/{dictionary,word_wise,sdr,cover}.rs`, `css.rs`, `epub/{mod,archive,nav,ruby,dropcap,xhtml/*}.rs`, `ir.rs`, `packager/{storylines,styles,navigation,resources}.rs`, `pipeline.rs`, `Cargo.toml` |
| **Wave P2** | Validator, Performance, CLI, CI/CD & Docs | `P2-1` .. `P2-4` | `validator/{mod,walk,tests}.rs`, `packager/*`, `epub/archive.rs`, `ir.rs`, `ion.rs`, `css.rs`, `main.rs`, `.github/workflows/{ci,release}.yml`, `docs/ARCHITECTURE.md` |

#### Summary of Items
- **Wave P0:**
  - `P0-1`: Symlink ancestor traversal bypass in `ensure_non_symlink_dir` and `write_bytes_local_safe` (`src/storage.rs:225-292, 417-436`).
  - `P0-2`: Unbounded `ENTY` Ion header allocation (`src/container.rs:337-378`) & `IonReader` OOM amplification / missing node budget (`src/ion.rs:639-650, 894-942`).
  - `P0-3`: Zip-bomb compression-ratio bypass on `<= 1 MiB` entries & unused `font/*` / `image/svg+xml` RAM retention (`src/epub/archive.rs:100-114`, `src/epub/mod.rs:476-490, 566-584`).
  - `P0-4`: Silent decimal corruption in `IonWriter::write_decimal` / `parse_decimal_exact` (`i8` exponent limit + lossy `f64` fallback, `src/ion.rs:130-314, 859-865`) + Ion 1.0 spec edge cases (empty annotations `L317-349`, negative zero `0x30`, Float `0x4E`, NOP pads inside `0xE` annotations).
  - `P0-5`: False Kindle root detection — `src/pipeline.rs:555-583` ancestor heuristic (`~/Documents` + `~/.system` hijacking `--sync`) & `src/sync/device.rs:900-969` treating plain local `~/Kindle` dirs as mounted hardware without mountpoint verification (`st_dev` / `/proc/mounts`).
  - `P0-6`: Release `checksums.txt` mixed CRLF endings breaking macOS `shasum -c` + Windows zip top-level directory layout divergence (`.github/workflows/release.yml:84-110, 134-140`).
  - `P0-7`: Flaky wall-clock timeout assertion in `storage::tests::test_run_command_with_timeout_kills_hung_child` (`src/storage.rs:646-650`) + `run_command_with_timeout` unbounded pipe drain & sub-second `"0 seconds"` message (`src/storage.rs:30-100`).
- **Wave P1-A:**
  - `P1-A1`: Linux VFAT re-sync `EPERM` (`SecurityViolation`) from `Permissions::set_readonly(false)` (`mode |= 0o222` rejected by `fmask=0022`) — use owner-write (`mode | 0o200` on Unix) / unlink-or-rename fallback (`src/storage.rs:334-365`, `src/sync/transfer.rs:235, 314-322, 414`).
  - `P1-A2`: False-positive `docs_meta.permissions().readonly()` block on Windows directories (`FILE_ATTRIBUTE_READONLY`) and Linux GVFS MTP (`0o555`) (`src/sync/transfer.rs:149-153`), preserving `test_sync_to_device_read_only_mount_detection` (`tests/sync_sanitize_tests.rs:165-209`) via real write-probe / platform-accurate check.
  - `P1-A3`: GVFS MTP USB-bus mount detection (`mtp:host=%5Busb%3A...`), unvalidated/locked GVFS mount filtering (`documents/` check), `mtp://`/`gio://` URI handling, and `DEVICE_SYNC_LOCK` contention (`src/sync/device.rs:529-537, 778-800`, `src/sync/catalog.rs:14`, `src/sync/transfer.rs:111-129`).
  - `P1-A4`: `delete_book_file_safe` failing on read-only `.kfx`/`.sdr` on Windows/FAT32 (`src/sync/catalog.rs:313, 333, 354`), Linux MTP `syncfs` `EIO` & non-UTF-8 `"/Internal Storage"` lossy path slicing & Windows partial eject reporting (`src/sync/device.rs:101-128, 479-485, 1001-1007`), and FAT32 `sanitize_sidecar_stem` byte-length / DOS-reserved / leading-dot gaps (`src/storage.rs:507, 532-546`).
  - `P1-A5`: GPUI `cancel_batch_state` vs `spawn_drop_workers` race — add `TaskOrigin::Batch(u64) | TaskOrigin::Drop` tagging (`src/ui/app/actions.rs:865-885, 1416-1438`, `src/ui/state.rs:441-449, 679-684`).
  - `P1-A6`: RAII `Drop` guards for worker & delete counters (`batch_active_workers`, `drop_active_workers`, `batch_progress.active_tasks`, `delete_in_progress`), duplicate in-flight EPUB path deduplication across batch/drop queues, and entity-dropped guard in `spawn_drop_workers` (`src/ui/app/actions.rs:585, 1011-1194, 1254-1349, 1411-1533`).
  - `P1-A7`: Device refresh/delete synchronization (`device_refresh_generation` bump on sync/delete, coalescing manual Refresh, updating `folder_state.items` & `used_gb` on delete), `select_folder` premature `current_folder` mutation, `spawn_file_manager` child reaping & `\\?\UNC\` handling, and UI polish (`components.rs` scrollbar drag, `kindle_explorer.rs` `"Confirm?"` 32px overflow) (`src/ui/app/{actions,components,kindle_explorer}.rs`, `src/ui/state.rs`).
- **Wave P1-B:**
  - `P1-B1`: Morphologically invalid `-e` stemming in `LemmaDictionary::lookup` (`src/enhancements/dictionary.rs:932-972`), `WordWiseBuilder` `enDictionaryId` `kll.{source}.{target}` + idempotent `populate_connection` (`src/enhancements/word_wise.rs:492-560`), and local `SdrDeployer` stale `.kll` cleanup (`src/enhancements/sdr.rs:258-287`).
  - `P1-B2`: Inline `<style><![CDATA[...]]></style>` stripping (`src/css.rs:1028-1081`), case-insensitive `::first-letter` & `@media` / `!important` cascade fixes (`src/css.rs:430-434, 837-857, 961`), percent-decoded CSS manifest keys (`src/epub/mod.rs:530-539`), backslash `opf_dir` normalization (`src/epub/mod.rs:508`), and non-UTF-8 (Windows-1252/ISO-8859-1) chapter fallback with warning (`src/epub/mod.rs:664-672`, `src/epub/archive.rs:131-134`).
  - `P1-B3`: Synthetic block IDs (`__kfx_auto_p_N` etc.) excluded from author `anchor_targets` / `global_anchor_targets` & monotonically incremented inside lists (`src/epub/xhtml/parser.rs`, `src/packager/storylines.rs`), unclosed `<li>` flushing & stray `<li>` handling (`src/epub/xhtml/parser.rs:1893-1926`), `<ruby>` outside block tags & pretty-printed `<ruby>` whitespace trimming (`src/epub/xhtml/parser.rs:1314-1331, 2188-2217`, `src/epub/ruby.rs`), `parse_image_block` `current_chapter_dir` resolution (`src/epub/xhtml/parser.rs:600-658`), `nav.xhtml` outside-`<nav>` & `lot`/`loi` filtering (`src/epub/nav.rs:508-555`), `<caption>` & `is_anchor_target_tag` expansion (`body`, `ul`, `ol`, `pre`, `sup`, `sub`, `caption`), and dropcap whitespace span borrowing (`src/epub/dropcap.rs`).
  - `P1-B4`: `text-align: justify` vs `p_first`/`indent_none`/`blockquote` precedence & block-level italic (`src/packager/storylines.rs:1191-1219`, `src/packager/styles.rs:230-247`), `ensure_cover_section` & `resolve_cover_resource_id` Tier 2 `resolve_resource_key` normalization (`src/ir.rs:1098-1110, 1178-1252`), orphan endnote `sec_part == story.raw_id` & sibling-part `_pN` normalization (`src/packager/storylines.rs:1586-1605`, `src/packager/navigation.rs:176-186`).
  - `P1-B5`: GIF cover/thumbnail policy & `optimize_content_image` JPEG marker-segment parser (`Cargo.toml:32`, `src/enhancements/cover.rs:104-180`, `src/pipeline.rs:468-479`, `src/packager/resources.rs:56-128`).
- **Wave P2:**
  - `P2-1`: Validator blind spots (`src/validator/walk.rs`, `src/validator/mod.rs`): strict Ion type checks instead of `_ => {}` fallthroughs, `$164` required fields & non-struct root rejection, bidirectional CEM `$254` dependency check, position-map EID/PID checks, duplicate internal `$155` EID rejection, multi-root entity check, `MAX_VALIDATOR_DEPTH` vs Ion `128`, and 32-bit `usize::try_from`.
  - `P2-2`: Performance bottlenecks: pre-indexed `navigation.rs` (`resolve_target_internal`), `HashSet` for `outbound_anchors` (`storylines.rs`), pre-indexed `archive.rs` (`resolve_zip_entry_index`), `ir.rs` `fragment_large_sections` skip-when-unfragmented & cached resource normalization map, `ion.rs` `write_container_in_place` shift elimination, and `css.rs` direct token resolution without serialize-reparse round-trip.
  - `P2-3`: CLI fixes (`src/main.rs`): omit `"Word Wise sidecar generated (0 glosses)"` when `.kll` skipped, `--word-wise=FALSE` & `-w false` parsing, `--inspect` conflicts, `--sync` exit code, and skipping unprompted `detect_kindle_root()` probe unless `--sync` is passed.
  - `P2-4`: CI/CD & Docs hardening: `.github/workflows/ci.yml`, `.github/workflows/release.yml`, and `docs/ARCHITECTURE.md` module path updates.

---

### 1.2 Open Decisions

#### Open Decision 1 — GIF Feature Policy (`P1-B5`)
Currently `Cargo.toml:32` specifies `image = { version = "0.25", default-features = false, features = ["jpeg", "png"] }` without `"gif"`. Consequently, `CoverOptimizer::decode_with_safety_limits` (`src/enhancements/cover.rs:104-127`) fails with `CoverError::Decode` on all GIF payloads. In `src/pipeline.rs:473-478`, `CoverOptimizer::optimize_thumbnail(&asset.data)` silently ignores `Err(_)` so books with GIF covers get no lockscreen thumbnail; in `src/packager/resources.rs:56-128`, `is_valid_safe_gif` passes GIF covers and oversized GIF content (`2561..=8192px`) through raw without JPEG transcoding or downscaling.

| Criterion | Option A: Enable `"gif"` in `image` (Recommended) | Option B: Keep `"gif"` disabled |
| :--- | :--- | :--- |
| **Behavior** | Enable `features = ["jpeg", "png", "gif"]` in `Cargo.toml:32`. GIF covers transcode to baseline JPEG in `optimize_cover_image` and `optimize_thumbnail`; content GIFs `> 2560px` resize cleanly (first frame / static raster) instead of bypassing `KINDLE_MAX_CONTENT_IMAGE_DIM`. | Preserve `is_valid_safe_gif` in `src/packager/resources.rs:29-42`; surface explicit `cover_error` / pipeline warnings when `optimize_thumbnail` fails on GIF covers instead of silent loss. |
| **Kindle Compatibility** | High — Kindle lockscreen requires baseline RGB JPEG (`JFIF`), and `pmond` crashes on oversized images `> 2560px`. | Partial — GIF covers remain `$286 gif` in `$164/$417` and lockscreen thumbnails remain missing. |
| **Spec Supersession** | **Explicitly supersedes `docs/specs/spec-fix-p1-nov26-review.md` Cross-Cutting Invariant 1** ("Valid Safe GIF Support Must Be Preserved" without `"gif"` feature). | Retains `docs/specs/spec-fix-p1-nov26-review.md` Invariant 1 verbatim. |
| **Trade-offs** | Adds `gif` pure-Rust decoder (`gif` + `weezl` crates, no C deps) to `Cargo.lock`; animated GIFs flatten to frame 0 when transcoded (`optimize_content_image` fast-path at `<= 2560px` can still preserve small `<= 2560px` content GIFs verbatim if desired, or transcode covers only). | Zero dependency delta; requires explicit user warning for unsupported GIF cover thumbnails. |
| **Impact on Tests** | `tests/pipeline_tests.rs:644-878` (`anim.gif` 64x48 content GIF) stays valid because `64x48 <= 2560` hits the `optimize_content_image` fast-path; any unit test asserting GIF cover stays `$286 gif` (from `spec-fix-p1-nov26-review.md` §4.1) updates to assert baseline JPEG transcoding (`$285 jpg`) while safe `<= 2560px` content GIFs still emit `$286 gif`. | Existing `is_valid_safe_gif` tests stay unchanged; add warning/error assertion tests for GIF thumbnails. |

**Recommendation:** **Option A.** It guarantees Kindle lockscreen cover compatibility, enforces the `2560px` `pmond` safety cap uniformly, and keeps `<= 2560px` content GIFs zero-copy on the fast path.

#### Open Decision 2 — CLI `--sync` Exit Code (`P2-3`)
Currently `src/main.rs:209-225` prints `-> [SYNC WARNING] ...` or `-> [SYNC NOTICE] ...` when the user explicitly passes `--sync` (`-s`) and sync fails or no Kindle is mounted, yet exits with code `0`.

| Criterion | Option A: Exit with code `1` on explicit `--sync` failure (Recommended) | Option B: Keep exit code `0` with warning |
| :--- | :--- | :--- |
| **Behavior** | When `args.sync == true` and `!report.synced_to_device` (either `report.sync_error.is_some()` or no Kindle mount was detected), emit diagnostic error to `stderr` and call `std::process::exit(1)`. | Keep exit code `0` even when `--sync` fails or finds no device. |
| **Automation / Scripts** | Standard UNIX CLI semantics: scripted `kfx-conv book.epub --sync` fails fast instead of silently succeeding when the book never reached the Kindle. | Scripts cannot distinguish a synced run from a failed/unmounted sync without parsing stdout/stderr. |
| **Trade-offs** | Breaks any caller that passes `--sync` optimistically without a device attached and expects `0`. | Violates principle of least astonishment for explicit `--sync` flag. |

**Recommendation:** **Option A.** Callers that want local-only conversion omit `--sync`; callers passing `--sync` explicitly asked for device delivery.

---

## 2. Cross-Cutting Non-Regression Invariants & Test Contract Updates

### 2.1 Non-Regression Invariants
1. **Public Library API Stability:** All `pub` types, traits, and function signatures in `src/lib.rs`, `src/ir.rs`, `src/ion.rs`, `src/container.rs`, `src/epub/`, `src/packager/`, `src/enhancements/`, `src/sync/`, `src/validator/`, and `src/pipeline.rs` retain backwards-compatible signatures. Any new fields on `ConversionReport` or `ConversionTask` must maintain existing field semantics and default constructors where exposed.
2. **Release Panic Safety (`panic = "abort"`):** `[profile.release]` configures `panic = "abort"` (`Cargo.toml:48`). No non-test code may introduce `unwrap()`, `expect()`, unchecked slice indexing, or integer overflow panics on untrusted input (EPUB, CSS, Ion, KFX, `/proc/mounts`, or non-UTF-8 OS paths).
3. **Zero-Warning & Feature Matrix Cleanliness:** Every wave must pass `cargo fmt -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, `cargo test --locked --all-features`, `cargo test --locked --lib --no-default-features`, and `cargo check --locked --no-default-features --features gui`.
4. **No Regressions on Existing Contracts:** Existing security invariants (no `fsync`/`fdatasync` per-file on Kindle UMS gadget mounts, symlink rejection, URL allowlist `http`/`https`/`mailto`, deterministic manifest ordering) must remain intact.

### 2.2 Required Updates to Existing Tests Where Buggy/Legacy Behavior Was Asserted

| File | Existing Test / Lines | Current Assertion | Required Update & Rationale |
| :--- | :--- | :--- | :--- |
| `src/storage.rs` | `test_run_command_with_timeout_kills_hung_child` (`L639-660`) | `assert!(start.elapsed() < Duration::from_millis(800))` against `sleep 2` | (`P0-7`) Increase child sleep to `sleep 10` and elapsed assertion to `< Duration::from_secs(5)` (proves watchdog killed the child before 10s without failing under CI CPU contention). Also assert sub-second timeout message does not say `"0 seconds"`. |
| `src/epub/archive.rs` | `test_p2_16_read_entry_bytes_rejects_zero_compressed_size_over_1mib` (`L320-359`) | Allows `64 * 1024` bytes with `compressed == 0` and tests `> 1 MiB` rejection | (`P0-3`) If threshold drops below `64 * 1024` (e.g., `16 KiB`), update the small fixture size to `<= threshold` (e.g. `4 KiB`); if threshold is set to `64 * 1024` (`> 64 KiB`), `64 * 1024` remains allowed while `64 KiB + 1`..`1 MiB` bombs are rejected. Document threshold consistently in both `archive.rs` and `mod.rs`. |
| `tests/sync_sanitize_tests.rs` | `test_sync_to_device_read_only_mount_detection` (`L165-209`) | Calls `perms.set_readonly(true)` on `docs_dir` across all OSes | (`P1-A2`) On Windows, `FILE_ATTRIBUTE_READONLY` on a directory does NOT prevent creating files inside it (and Windows Explorer/system dirs often carry it). Gate directory `chmod 0o555` test on `#[cfg(unix)]` (plus non-root UID check if applicable), and on Windows test actual read-only failure via a read-only target `.kfx` or `#[cfg(unix)]` write-probe test while adding a Windows-specific regression test verifying `FILE_ATTRIBUTE_READONLY` on `docs_dir` does NOT falsely block sync. |
| `src/enhancements/word_wise.rs` | `test_word_wise_kll_database` (`L568-629`) | Checks `acr`, `glosses`, `idx_glosses_diff_start` | (`P1-B1`) Extend to assert `enDictionaryId == "kll.en.en"` (and test distinct `(source, target)` e.g. `("es", "en") -> "kll.es.en"`), plus idempotent second `populate_connection` call produces no duplicate rows or PK errors. |
| `src/epub/xhtml/tests.rs` & `src/epub/mod.rs` | `Block.id` checks / `test_parse_nav_xhtml_separates_toc_and_page_list` (`mod.rs:1388`) | `mod.rs:1388` uses author anchor `#p_1` in `nav.xhtml`; `xhtml/tests.rs` checks explicit author IDs (`fig1`, `photo2`, `tbl1`, `a_img`) | (`P1-B3`) Because synthetic block IDs move from `p_N`/`h_N`/`img_N`/`table_N`/`list_N`/`li_N` to `__kfx_auto_*` (and are excluded from `anchor_targets`), verify no test in `xhtml/tests.rs` or `packager/tests/` asserts literal `"p_1"` as an auto-generated ID from `XhtmlParser` (verified: all `"p_1"`/`"img_1"`/`"h_1"` in `packager/tests/` are manually constructed IR fixtures, and `mod.rs:1388` is an author anchor `#p_1` which will now **stop** colliding with synthetic paragraph 1!). |
| `src/packager/tests/` | GIF cover test (if added from `spec-fix-p1-nov26-review.md` §4.1) | Asserts GIF89a cover stays `$286 gif` | (`P1-B5`, if Option A chosen) Update GIF cover assertion to expect baseline JPEG (`$285 jpg`, `image/jpeg`); keep `<= 2560px` content GIF (`anim.gif` in `tests/pipeline_tests.rs:737`) as `$286 gif`. |

---

## 3. Detailed Technical Design & Deterministic Tests

### Wave P0: Safety, Filesystem, DoS, Data Integrity & Release Checksums

#### `P0-1`: Symlink Ancestor Traversal Bypass (`src/storage.rs`, `src/sync/transfer.rs`, `src/packager/core.rs`)
- **Root Cause:**
  1. `ensure_non_symlink_dir` (`src/storage.rs:225-328`) returns `Ok(())` immediately at `L244` if `dir` already exists and is not itself a symlink, without checking whether any ancestor directory of `dir` is a symlink. When `dir` does not exist, the upward walk (`L253-292`) stops (`break` at `L275`) at the **first** existing ancestor `cur`, missing symlinks higher up (e.g., `/tmp/evil_link/existing_subdir/new_dir`).
  2. `write_bytes_local_safe` (`src/storage.rs:417-436`), `copy_file_unlocked` (`src/sync/transfer.rs:350`), `write_bytes_unlocked` (`src/sync/transfer.rs:407`), and `KfxPackager::package_to_file` (`src/packager/core.rs:127`) all call `reject_symlink_parent(parent)` (`src/storage.rs:186-191`), which only runs `reject_symlink_path(parent)` on the immediate parent directory, ignoring symlinked grandparents.
- **Design (`src/storage.rs`):**
  1. Add `pub(crate) fn reject_symlink_ancestors_chain(path: &Path) -> io::Result<()>` that walks `path.components()` from left to right:
     - For `Component::Prefix` / `Component::RootDir` / `Component::CurDir`: accumulate into `cur`.
     - For `Component::Normal(part)`: push `part` onto `cur`. Query `std::fs::symlink_metadata(&cur)`:
       - `Ok(meta)` if `meta.file_type().is_symlink()`: allow ONLY if `is_os_root_symlink(&cur)` AND `std::fs::metadata(&cur).is_ok_and(|m| m.is_dir())` (macOS `/tmp`, `/var`, `/etc`, `std::env::temp_dir()`); otherwise return `PermissionDenied`.
       - `Ok(meta)` if `!meta.file_type().is_dir()`: if `cur != path` (or if expecting directory), return `AlreadyExists`/`NotADirectory`-style error (`io::ErrorKind::AlreadyExists`).
       - `Err(e) if e.kind() == io::ErrorKind::NotFound`: return `Ok(())` (caller decides whether missing tail is allowed, e.g. `ensure_non_symlink_dir` creates missing tail).
       - Note on relative paths (`"sub/file"`): walk from `PathBuf::new()` or resolve relative to `.` without breaking `Path::new(".")`. Note on macOS `std::env::temp_dir()` when `dir` is inside `temp_dir()`: `cur` at `/var` matches `is_os_root_symlink`, `/var/folders/...` traverses normally because `/var/folders` is a real directory under `/private/var`.
  2. In `ensure_non_symlink_dir(dir)` (`L225`): call `reject_symlink_ancestors_chain(dir)?` **first** (before the `L230` fast-path!), AND keep the per-step `create_dir` + final `symlink_metadata(dir)` verification (`L294-327`).
  3. Update `reject_symlink_parent(parent)` (`L186-191`) to call `reject_symlink_ancestors_chain(parent)` when `parent != Path::new(".")`. This automatically hardens `write_bytes_local_safe`, `copy_file_unlocked`, `write_bytes_unlocked`, and `KfxPackager::package_to_file` with zero signature changes.
- **Edge Cases:** Windows verbatim `\\?\C:\...` prefixes (`Component::Prefix` must not be `symlink_metadata`-checked alone without root); macOS `/var/folders/...` where `/var` is a symlink to `private/var`; non-existent intermediate paths in `ensure_non_symlink_dir` vs `write_bytes_local_safe` (for `write_bytes_local_safe`, `parent` must exist and be a non-symlink directory).
- **Tests (`src/storage.rs`):**
  - `test_ensure_non_symlink_dir_rejects_symlink_grandparent_with_existing_child`: create `real_a/existing_b`, symlink `link_a -> real_a`, call `ensure_non_symlink_dir(&link_a.join("existing_b"))` and `ensure_non_symlink_dir(&link_a.join("existing_b/new_c"))` -> both return `PermissionDenied`.
  - `test_write_bytes_local_safe_rejects_symlink_grandparent`: `write_bytes_local_safe(&link_a.join("existing_b/out.kfx"), b"data")` -> returns `PermissionDenied`.

#### `P0-2`: Unbounded `ENTY` Ion Header Allocation & `IonReader` OOM Amplification (`src/container.rs`, `src/ion.rs`)
- **Root Cause:**
  1. `KfxContainer::read_chunk` (`src/container.rs:359-375`) bounds `header_len` only by `chunk_len <= 500 MiB`. A malformed `ENTY` chunk with `header_len = 500 MiB` triggers `vec![0u8; header_len - 10]` (`500 MiB` allocation) and feeds it into `IonReader::decode_value()`.
  2. `IonReader` (`src/ion.rs:575-1003`) has `MAX_RECURSION_DEPTH = 128`, but no total decoded-node / allocation budget. A `500 MiB` buffer (or even a `10 MiB` container) filled with `0x0F` (`Null`) or `0x20` (`Int(0)`) inside a list (`0xBE`) expands 1 byte -> `sizeof(IonValue)` (~32 bytes on 64-bit, `32x` amplification -> `16 GiB` OOM), and `0xE` wrapping `0xB` wrapping `0xE` bypasses the consecutive-`0xE` check (`L983`) up to depth `128`.
- **Design:**
  1. **`src/container.rs` (`L354-415`):**
     - Define `pub const MAX_ENTY_HEADER_LEN: usize = 64 * 1024;` (64 KiB; Yellowjacket `ENTY` headers contain only `$410` and `$411` and are typically `< 32` bytes).
     - Before `vec![0u8; header_len - 10]`, enforce `if header_len > MAX_ENTY_HEADER_LEN { return Err(ContainerError::CorruptedHeader(...)); }`.
     - Decode `hdr_buf` using `IonReader::with_max_nodes(&hdr_buf, 1024)` and reject trailing non-NOP bytes in `hdr_buf` (`reader.skip_nop_pads_to_end()?` / `!reader.is_empty()`).
  2. **`src/ion.rs` (`L575-1003`):**
     - Add `nodes_decoded: usize` and `max_nodes: usize` to `IonReader<'a>` (default `pub const DEFAULT_MAX_NODES: usize = 2_000_000;` — plenty for legitimate KFX chunks up to tens of MBs while bounding amplification to `~64 MiB`).
     - Add `pub fn with_max_nodes(buf: &'a [u8], max_nodes: usize) -> Self`.
     - Increment `self.nodes_decoded += 1` at the start of `decode_value_bounded`; if `self.nodes_decoded > self.max_nodes`, return `Err(IonError::MalformedIon(...))`.
     - In `0xB`/`0xC` (`L897`) and `0xD` (`L917`), also check `self.nodes_decoded` before each child and avoid `Vec::with_capacity` from untrusted `content_len` (already safe, keep capped).
     - In `0xD` struct loop (`L927-930`): verify that if `is_nop_pad` skips a NOP pad, `field_id` wasn't meant to be paired; note Ion 1.0 allows `{ field_id: nop }` to pad inside structs, and `self.nodes_decoded` should also be ticked per struct field (`L919`) so repeated `{ $0: nop }` fields cannot loop `payload_end` bytes without hitting the budget!
- **Tests:**
  - `src/container.rs`: `test_read_chunk_rejects_oversized_enty_header` (`header_len = MAX_ENTY_HEADER_LEN + 1` inside valid-sized chunk -> `ContainerError::CorruptedHeader` without large allocation).
  - `src/ion.rs`: `test_ion_reader_enforces_max_nodes_budget` (`IonReader::with_max_nodes(&buf, 100)` decoding a list of 101 `0x0F` nulls -> `Err(IonError::MalformedIon(_))`).

#### `P0-3`: Zip-Bomb Ratio Bypass on `<= 1 MiB` Entries & Unused Asset RAM Retention (`src/epub/archive.rs`, `src/epub/mod.rs`, `src/ir.rs`)
- **Root Cause:**
  1. Both `EpubReader::read_from_archive_with_limit` (`src/epub/mod.rs:476-490`) and `archive::read_bounded_stream` (`src/epub/archive.rs:100-114`) guard compression-ratio and `compressed == 0` checks behind `if size > MAX_ZERO_COMPRESSED_ENTRY_BYTES` (`1 MiB`). A crafted EPUB with 1,000 entries of `1 MiB` each (`1 GiB` total uncompressed, compressed to `< 1 MB` at `>1000:1`) passes both pre-scan and streaming reads.
  2. `src/epub/mod.rs:566-584` reads every `image/*` and `font/*` manifest entry into `BookIR.resources`, even though `KfxPackager` only consumes `ResourceAsset::is_supported_raster_image()` (excluding `image/svg+xml` and `font/*`), wasting RAM and decompression budget.
- **Design:**
  1. **`src/epub/archive.rs` & `src/epub/mod.rs`:**
     - Define `pub const MIN_COMPRESSION_RATIO_CHECK_BYTES: u64 = 64 * 1024;` (64 KiB). Lower `MAX_ZERO_COMPRESSED_ENTRY_BYTES` to `64 * 1024` (or introduce `MIN_COMPRESSION_RATIO_CHECK_BYTES = 64 * 1024` alongside `MAX_ZERO_COMPRESSED_ENTRY_BYTES = 64 * 1024` — note `entry_read > 64 * 1024` preserves the `64 * 1024` fixture in `archive.rs:322`!).
     - Add **aggregate archive ratio tracking**:
       - In `EpubReader::read_from_archive_with_limit` pre-scan (`src/epub/mod.rs:460-501`): accumulate `total_compressed += compressed` alongside `total_uncompressed`. When `total_uncompressed > 1024 * 1024`, reject if `total_compressed == 0` or `(total_uncompressed as f64) / (total_compressed as f64) > MAX_COMPRESSION_RATIO`.
       - In `DecompressionBudget` (`src/epub/archive.rs:21-49`): track `total_compressed: u64` (updated once per entry in `read_bounded_stream` or via `charge_entry_compressed(compressed)`) and enforce the same aggregate ratio when `total_decompressed > 1024 * 1024`.
       - Check per-entry ratio in both pre-scan and `read_bounded_stream` whenever `size > MIN_COMPRESSION_RATIO_CHECK_BYTES` (`64 KiB`).
  2. **`src/ir.rs:454-463` & `src/epub/mod.rs:566-584`:**
     - Extract `pub fn is_supported_raster_mime(mime_type: &str) -> bool` on `ResourceAsset` (`L454` delegates to it).
     - In `src/epub/mod.rs:566`, replace `if item.media_type.starts_with("image/") || item.media_type.starts_with("font/")` with `if crate::ir::ResourceAsset::is_supported_raster_mime(&item.media_type)` so `font/*` and `image/svg+xml` are skipped before calling `open_zip_entry` / `read_entry_bytes`. (Keep `href_to_id` mapping at `L556-564` so XHTML `<image xlink:href="vec.svg"/>` still records its `resource_id` cleanly as tested in `src/epub/xhtml/tests.rs:1096-1104` and `tests/pipeline_tests.rs:715, 872-875`!)
- **Tests:**
  - `src/epub/mod.rs`: `test_sub_1mib_multi_entry_zip_bomb_rejected` (e.g., 20 entries × `512 KiB` of `'A'` deflated -> rejected by both pre-scan and `skip_prescan=true` streaming ratio check).
  - `src/epub/mod.rs`: `test_unused_font_and_svg_not_loaded_into_resources` (EPUB with `font/ttf` and `image/svg+xml` alongside `image/jpeg` -> `book.resources` contains only the JPEG, while `BookIR` sections parse cleanly).

#### `P0-4`: Silent Decimal Corruption & Ion 1.0 Spec Edge Cases (`src/ion.rs`)
- **Root Cause:**
  1. `parse_decimal_exact` (`src/ion.rs:130-196`) stores exponent in `i8` (`-128..=127`) and mantissa in `i64` (`<= 19` digits). Any decimal outside those bounds (e.g., `"1e200"`, `"0.000...1"` with 130 zeros, or `> 19`-digit `"12345678901234567890.5"`) returns `None`, triggering `IonWriter::write_decimal`'s lossy `f64` fallback (`L255-274`) which multiplies by `1_000_000.0` and clamps to `i64::MAX` / `0`! Meanwhile `IonReader` (`L859`) allows `exp <= 1000`.
  2. `IonWriter::write_annotated_value` (`L317-349`) with `annotations = &[]` writes `annot_length = 0`, which `IonReader` rejects (`L953`).
  3. `IonReader::decode_value_bounded` accepts `0x30` (negative integer length 0) as `Int(0)` (`L737-763`), accepts `0x4E` (`Float` with VarUInt length, forbidden by Ion 1.0 spec, `L685, 764-783`), and rejects trailing NOP pads before `payload_end` inside `0xE` (`L988-993`) while not checking `0x00` inside annotation symbol sequences (`L964`).
- **Design (`src/ion.rs`):**
  1. **Exact Arbitrary-Precision / Wide-Range Decimal (`parse_decimal_exact` & `write_decimal`):**
     - Keep `pub fn parse_decimal_exact(s: &str) -> Option<(i64, i8)>` signature intact for backwards compatibility, and add an internal `parse_decimal_wide(s: &str) -> Option<(bool /*is_neg*/, Vec<u8> /*big-endian magnitude*/, i32 /*exp*/)>` (or `i128` + big-endian magnitude for arbitrary digit counts).
     - Support `-0` / `-0.0` preservation if desired, or sign-magnitude `coef_bytes`: encode exponent via `encode_varint_buf(exp as i64)` (already supports full `i64`!) and coefficient magnitude as big-endian sign-magnitude bytes (`u128` or arbitrary big-uint division/shift-free base-10 to base-256 conversion using a tiny `mul_add_u32(&mut limbs, 10, digit)` helper!). That handles **any** valid decimal string (100+ digits, exponents `e-1000..=e+1000`) with zero `f64` fallback!
     - If `s` is genuinely unparseable (e.g. `"NaN"` or `"abc"`), write Ion decimal zero `[0x80]` (or `debug_assert!` / warn) rather than corrupting valid numbers via `* 1_000_000.0`.
     - Align `IonReader` (`L839, L859`) negative shift bound (`shift <= 1000` or consistent `|exp| <= 1000` formatting) so writer/reader roundtrip symmetrically.
  2. **Ion 1.0 Spec Hardening:**
     - `write_annotated_value` (`L317`): if `annotations.is_empty()`, immediately delegate to `self.write_value(val); return;` (never emit invalid `annot_length = 0`).
     - `0x30` (`L737`): `if content_len == 0 { return Err(IonError::InvalidTypeDescriptor(td, start_offset)); }`.
     - `0x4E` (`L685` / `L764`): reject `type_code == 0x4 && !matches!(len_nibble, 0x0 | 0x4 | 0x8 | 0xF)` with `IonError::InvalidTypeDescriptor(td, start_offset)`.
     - `0xE` NOP pads (`L964-994`): inside `0xE`, NOP pads are NOT allowed inside the annotation SID sequence (`annot_start..annot_end`, already enforced since `decode_varuint_bounded` rejects them, wait: `0x00` is a 1-byte VarUInt `0`! In Ion 1.0, symbol ID `$0` is valid in symbol-zero contexts or rejected? Wait: `0x80` is VarUInt `0` with stop bit, whereas `0x00` has NO stop bit so it reads next byte. Check that `annot_end` rejects `0`-value SID if needed or keep VarUInt; more importantly, after `wrapped_val` at `L983`, `0xE` in Ion 1.0 wraps exactly one value with no trailing NOP pads, whereas `L664` already skips leading NOP pads between `annot_end` and `wrapped_val` — verify/test `0xE` with leading NOP pad `[0xE?, 0x81, 0x84, 0x00, 0x20]`!).
- **Tests (`src/ion.rs`):**
  - `test_write_decimal_high_precision_and_large_exponents_roundtrip`: test `"12345678901234567890123456789.012345"`, `"1e200"`, `"5e-200"`, `"-0.00000000000000000001"`, verifying exact round-trip without `f64` clamping.
  - `test_ion_spec_edge_cases_empty_ann_neg_zero_float_varuint_nop`:
    - `write_annotated_value(&[], &IonValue::Int(7))` decodes as `IonValue::Int(7)` without `MalformedIon`.
    - `0x30` returns `Err(InvalidTypeDescriptor(0x30, 0))`.
    - `0x4E 0x84 0 0 0 0` returns `Err(InvalidTypeDescriptor(0x4E, 0))`.
    - `0xE` with a NOP pad between `annot_end` and `wrapped_val` decodes cleanly.

#### `P0-5`: False Kindle Root Detection (`src/pipeline.rs`, `src/sync/device.rs`)
- **Root Cause:**
  1. `src/pipeline.rs:555-583`: When `options.auto_deploy == true` and `options.device_root.is_none()`, the ancestor walk checks `is_real_dir("documents") && (is_real_dir("system") || is_real_dir(".system"))`. On Linux/macOS desktops, `~/Documents` (or case-insensitive macOS `~/Documents` == `documents`) combined with `~/.system` matches `$HOME` as a Kindle root, causing `--sync` to treat `$HOME` as the Kindle device!
  2. `src/sync/device.rs:900-969`: Linux candidates include `~/kindle`, `~/Kindle`, `/media/Kindle`, `/mnt/Kindle` (`L914-924`) without verifying that the directory is an actual mounted filesystem (rather than an empty/plain folder on the root disk whose `statvfs` returns the host NVMe's `total_gb > 0.05`).
- **Design:**
  1. **Mountpoint & Hardware Verification Helper (`src/sync/device.rs`):**
     - Add `pub(crate) fn is_mounted_kindle_root(path: &Path) -> bool`:
       - On Linux: check `/proc/mounts` (matching canonical/raw path) OR `st_dev(path) != st_dev(parent)` via `std::os::unix::fs::MetadataExt::dev()` (for UMS/FUSE/bind mounts). Also allow `is_mtp_path(path)`.
       - On macOS: `st_dev(path) != st_dev(parent)` (or under `/Volumes/` with `st_dev` distinct from `/Volumes`).
       - On Windows: drive root (`X:\`) verified via `GetDriveTypeW == DRIVE_REMOVABLE` and `is_verified_windows_kindle_candidate`.
     - Require `is_mounted_kindle_root(&cand)` for all auto-discovered candidates in `detect_device_info_with_override(None)` (`L942-969`). Explicit `override_root` (`KINDLE_ROOT` / `KINDLE_MOUNT_PATH` / unit test mocks) still bypasses mountpoint check as documented (`L757-775`), except it should still require `documents` or Kindle markers when appropriate (keep `L758-775` compatible with tests).
  2. **Fix `src/pipeline.rs:555-583`:**
     - Replace the bare `documents` + `system`/`.system` heuristic with:
       `crate::sync::device::is_verified_kindle_ancestor(parent)` which requires **both** `is_mounted_kindle_root(parent)` (or explicit `KINDLE_ROOT` match) **and** Kindle layout (`documents` + Kindle marker `system/version.txt`, `.system/version.txt`, `system/dev_reg.log`, `.system/dev_reg.log`, or `.active_content_sandbox`, or case-exact `documents` + `system`/`.system` on a separate mountpoint).
- **Tests:**
  - `src/pipeline.rs`: `test_auto_deploy_ignores_home_documents_and_dot_system_on_same_filesystem` (temp dir containing `Documents/` and `.system/` on the host filesystem with `auto_deploy: true` does NOT trigger sync).
  - `src/sync/device.rs`: `test_unmounted_local_kindle_dir_not_detected_as_device` (verify `is_mounted_kindle_root` returns `false` for a plain subdirectory on the same `st_dev` as its parent).

#### `P0-6`: Release Checksums CRLF & Windows Zip Layout (`.github/workflows/release.yml`)
- **Root Cause:**
  1. `.github/workflows/release.yml:109`: PowerShell `Out-File -Encoding ascii` emits CRLF (`\r\n`), whereas Unix `sha256sum`/`shasum` emits LF (`\n`). `cat *.sha256 > checksums.txt` (`L138`) produces mixed line endings, breaking `shasum -a 256 -c checksums.txt` on macOS (`shasum` reads `\r` as part of the filename).
  2. `.github/workflows/release.yml:107`: `Compress-Archive -Path "$stageDir\*"` puts binaries at the archive root on Windows, unlike Unix `tar -czf "${STAGE_DIR}.tar.gz" "$STAGE_DIR"` (`L90`) which wraps them in `kfx-converter-<target>/`.
- **Design (`.github/workflows/release.yml`):**
  1. Windows packaging (`L107-109`):
     - Change `Compress-Archive -Path "$stageDir\*"` to `Compress-Archive -Path "$stageDir" -DestinationPath "$stageDir.zip" -Force` so Windows `.zip` contains top-level `kfx-converter-x86_64-pc-windows-msvc/` matching Unix `.tar.gz`.
     - Write LF-only ASCII/UTF-8 without BOM: `[System.IO.File]::WriteAllText("$PWD\$stageDir.zip.sha256", "$hash  $stageDir.zip`n", [System.Text.UTF8Encoding]::new($false))`.
  2. Release combine & verify step (`L134-141`):
     - Normalize and deterministically sort: `tr -d '\r' < <(cat *.sha256) | LC_ALL=C sort -k2 > checksums.txt` (or `for f in *.sha256; do tr -d '\r' < "$f"; done | LC_ALL=C sort -k2 > checksums.txt`), verify `sha256sum -c checksums.txt`, and verify `! grep -q $'\r' checksums.txt`.

#### `P0-7`: Flaky Timeout Test & Unbounded Command Pipe Drain (`src/storage.rs`)
- **Root Cause:**
  1. `test_run_command_with_timeout_kills_hung_child` (`src/storage.rs:646-650`) asserts `start.elapsed() < Duration::from_millis(800)` for a `100ms` timeout on `sh -c "sleep 2"`, which flakes under CI load spikes.
  2. `run_command_with_timeout` (`src/storage.rs:41-55`) calls `read_to_end(&mut buf)` without any size cap, allowing a noisy child/grandchild to cause unbounded memory growth.
  3. Line `82-86` formats `timeout.as_secs()`, printing `"timed out after 0 seconds"` for sub-second timeouts like `Duration::from_millis(100)`.
- **Design (`src/storage.rs`):**
  1. Define `const MAX_COMMAND_OUTPUT_BYTES: usize = 4 * 1024 * 1024;` (4 MiB). In the stdout/stderr drain threads, read in `16 KiB` chunks, storing up to `MAX_COMMAND_OUTPUT_BYTES` in `buf` and discarding any excess bytes (so the pipe never fills and deadlocks the child, while RAM stays bounded).
  2. Format timeout human-readably via `format_timeout(timeout)`: if `timeout.as_secs() > 0 && timeout.subsec_millis() == 0` -> `"{}s"` (or `"{} seconds"` if callers expect `"seconds"`, e.g. `"{:.2} seconds"` for sub-second, `"{} seconds"` for whole seconds >= 1).
  3. Update `test_run_command_with_timeout_kills_hung_child` (`L639-650`): spawn `sleep 10`, timeout `100ms`, assert `start.elapsed() < Duration::from_secs(5)` (still catches a hung 10s wait/grandchild pipe deadlock reliably with zero CI flakiness), assert `!err.contains("0 seconds")`, and add a test confirming output > `MAX_COMMAND_OUTPUT_BYTES` is capped without deadlock.

---

### Wave P1-A: Kindle Sync Cross-Platform Reliability & GPUI Concurrency/Lifecycle

#### `P1-A1`: Linux VFAT Re-Sync `EPERM` from `Permissions::set_readonly(false)` (`src/storage.rs`, `src/sync/transfer.rs`)
- **Root Cause:** `set_readonly_non_symlink(path, false)` (`src/storage.rs:361`) calls Rust's `Permissions::set_readonly(false)`, which on Unix sets `mode |= 0o222` (owner + group + other write bits). Linux `vfat` mounts use `fmask=0022` (or `umask=0022`), causing the kernel VFAT driver to reject setting group/other write bits (`0o022`) with `EPERM`, which `prepare_writable_sync` (`src/sync/transfer.rs:317`) turns into `SyncError::SecurityViolation`!
- **Design:**
  1. **`src/storage.rs:359-364` (`#[cfg(unix)]`):**
     - Replace `perms.set_readonly(readonly)` with explicit owner-write bit manipulation via `std::os::unix::fs::PermissionsExt`:
       - `let mode = perms.mode();`
       - `let next_mode = if readonly { mode & !0o222 } else { mode | 0o200 };`
       - Only call `file.set_permissions(Permissions::from_mode(next_mode))` if `next_mode != mode`.
     - If `prepare_writable_non_symlink(dst)` (`L388-394`) still receives `PermissionDenied` (`EPERM`) when preparing an existing regular non-symlink file for overwrite on a VFAT/exFAT/FUSE mount (e.g., mount ignores `chmod` altogether), note that on POSIX/VFAT `rename(tmp, dst)` (used by `tmp.persist(dst)`) only requires write permission on the **parent directory**, NOT on `dst`! Wait: check `src/storage.rs:718-729` (`test_symlink_helpers_and_atomic_write_safe`) — if `set_readonly_non_symlink` uses `mode | 0o200`, `fchmod` succeeds on both ext4 and VFAT (`fmask=0022`). And if a mount rejects all `fchmod` with `EPERM` (e.g. `FAT` with `quiet` off or `sys_immutable`), `prepare_writable_non_symlink` can check `symlink_metadata(dst)` confirms `!is_symlink() && is_file()` and allow `tmp.persist(dst)` (or fallback `remove_file(dst)` + `persist(dst)` if `persist` fails with `PermissionDenied` on Windows).
  2. **`src/sync/transfer.rs:235`:** Keep thumbnail `set_readonly_non_symlink(&path, true)` best-effort (`let _ = ...`).
- **Tests:**
  - `src/storage.rs`: `test_set_readonly_false_only_sets_owner_write_bit_on_unix` (verify `mode` transitions from `0o444` -> `0o644`, NOT `0o666`, so `fmask=0022` VFAT accepts it).

#### `P1-A2`: False-Positive `docs_meta.permissions().readonly()` on Windows & GVFS MTP (`src/sync/transfer.rs`, `tests/sync_sanitize_tests.rs`)
- **Root Cause:** `src/sync/transfer.rs:149-153` checks `if docs_meta.permissions().readonly()`. On Windows, directories frequently carry `FILE_ATTRIBUTE_READONLY` (a Shell folder-customization marker, NOT write protection), blocking sync to healthy Kindles. On Linux GVFS MTP (`gvfsd-fuse`), `docs_dir` can report `0o555` even when `gio copy` succeeds.
- **Design (`src/sync/transfer.rs:131-154`):**
  1. Skip local `statvfs` and local tempfile probe when `is_mtp_path(&docs_dir)` (on MTP, `gio` handles writeability, or run a bounded `gio info` check).
  2. Retain `libc::statvfs` `ST_RDONLY` check on Unix (`L132-148`).
  3. Replace `if docs_meta.permissions().readonly()` (`L149-153`) with an actual symlink-safe write probe inside `docs_dir` (for non-MTP paths):
     ```rust
     if !is_mtp_path(&docs_dir) {
         match tempfile::Builder::new().prefix(".kfx_probe.").tempfile_in(&docs_dir) {
             Ok(_probe) => {} // auto-deleted on drop
             Err(e) if matches!(e.kind(), std::io::ErrorKind::PermissionDenied | std::io::ErrorKind::ReadOnlyFilesystem) => {
                 return Err(SyncError::SecurityViolation(
                     "Kindle storage is mounted read-only (likely due to an unclean USB disconnect). Please reconnect the Kindle USB cable.".to_string(),
                 ));
             }
             Err(e) => return Err(SyncError::Io(e)),
         }
     }
     ```
     (Check MSRV / Rust edition 2024: `io::ErrorKind::ReadOnlyFilesystem` is stable since Rust 1.83 — wait: verify `Cargo.toml` / toolchain or check `e.raw_os_error() == Some(libc::EROFS)` on Unix so it compiles cleanly on all stable toolchains >= 1.85!).
- **Tests:**
  - `tests/sync_sanitize_tests.rs:165-209`: gate the `chmod 0o555` directory test under `#[cfg(unix)]` (since on Windows `FILE_ATTRIBUTE_READONLY` on a directory does not forbid file creation), and add a `#[cfg(windows)]` test verifying that `FILE_ATTRIBUTE_READONLY` on `docs_dir` does NOT falsely block `sync_to_device`.

#### `P1-A3`: GVFS MTP Detection, Unvalidated/Locked Mounts, URI Handling & `DEVICE_SYNC_LOCK` (`src/sync/device.rs`, `src/sync/catalog.rs`, `src/sync/transfer.rs`)
- **Root Cause:**
  1. `detect_device_info_with_override` (`src/sync/device.rs:786-798`) filters `/run/user/$UID/gvfs/*` with `is_kindle_name(&name)` (`L529-537`). Modern Linux GVFS mounts Kindles as `mtp:host=%5Busb%3A001%2C004%5D` or `mtp:host=Lab126_Kindle...` (USB bus/dev hex-encoded!), which fails `is_kindle_name`!
  2. Lines `789-796` return `Some(build_device_info(root, doc_path, &name))` without checking `doc_path.is_dir()`. When a Kindle is screen-locked, GVFS mounts an empty `mtp:host=.../` directory with no `Internal Storage/documents`, causing false `connected = true` and sync failure.
  3. `sync_to_device` (`src/sync/transfer.rs:114-129`) and `scan_device_files` (`src/sync/catalog.rs:16-21`) call `std::fs::symlink_metadata(&docs_dir)`, which always fails with `NotFound` for `mtp://` / `gio://` URIs.
  4. `scan_device_files` (`src/sync/catalog.rs:14`) holds `DEVICE_SYNC_LOCK` for the entire directory traversal, blocking concurrent sync/delete/eject operations.
- **Design:**
  1. **GVFS MTP Discovery (`src/sync/device.rs:778-800`):**
     - For every directory under `/run/user/{uid}/gvfs` whose name starts with `mtp:`:
       - Match if `is_kindle_name(&name)` OR (when `name.starts_with("mtp:host=")` with `%5Busb` / USB VID `1949` present via `probe_unmounted_usb_kindle()` or sysfs bus/dev match, or inspect `Internal Storage/documents` + `system`/`version.txt` Kindle layout).
       - **Validate** before returning: check `let doc_path = root.join("documents");` and require `doc_path.is_dir()` (or `(root.join("system").is_dir() || root.join(".system").is_dir())` with `doc_path` existing; if screen-locked and neither `Internal Storage` nor `documents` exists, skip it so `probe_unmounted_usb_kindle()` / UI notice can inform the user to unlock the Kindle!).
  2. **`mtp://` / `gio://` URI Handling:**
     - Add `pub(crate) fn is_gio_uri(path: &Path) -> bool` (`starts_with("mtp://") || starts_with("gio://")`) in `src/storage.rs`.
     - In `sync_to_device` (`src/sync/transfer.rs:114`) and `scan_device_files` (`src/sync/catalog.rs:16`): when `is_gio_uri(&docs_dir)`, use bounded `gio info -- <uri>` / `gio list -- <uri>` via `run_command_with_timeout` instead of `std::fs::symlink_metadata`, and skip local `reject_symlink_ancestors_under` (already skipped via `is_mtp_path`).
  3. **`DEVICE_SYNC_LOCK` Contention:**
     - `scan_device_files` is read-only; replace blocking `DEVICE_SYNC_LOCK.lock()` in `catalog.rs:14` with either lock-free read (skipping `.part` temp files already ignored by extension whitelist `["kfx", "azw3", "mobi", "pdf", "txt"]`) OR `try_lock()` fallback / per-operation read snapshot so a slow MTP scan never starves `sync_to_device` or `eject_device`, while keeping all mutating ops (`sync_to_device`, `copy_file`, `write_bytes`, `delete_book_file_safe`, `clean_stale_sdr_files`, `eject_device`) strictly serialized on `DEVICE_SYNC_LOCK`.
- **Tests:**
  - `src/sync/device.rs`: `test_gvfs_mtp_usb_bus_name_matching_and_locked_mount_filtering` (parameterized helper testing `mtp:host=%5Busb%3A001%2C004%5D` with `Internal Storage/documents` accepted, and locked empty `mtp:host=Amazon_Kindle` without `documents` rejected).

#### `P1-A4`: Safe Delete on Read-Only Targets, Linux MTP `syncfs` `EIO`, Non-UTF-8 Slice Safety, Windows Partial Eject & Sidecar Sanitization (`src/sync/catalog.rs`, `src/sync/device.rs`, `src/storage.rs`)
- **Root Cause:**
  1. `delete_book_file_safe` (`src/sync/catalog.rs:313, 333, 354`): on Windows and FAT32, `std::fs::remove_file` / `remove_dir_all` fails with `PermissionDenied` if the `.kfx`, `.part`, or files inside `.sdr` have the read-only attribute (which `transfer.rs:235` itself sets on thumbnails!). Also `.sdr` removal at `L354` uses `let _ = std::fs::remove_dir_all(&sdr_path)` which silently swallows errors.
  2. `flush_device_root_syncfs` (`src/sync/device.rs:101-128`): on Linux GVFS MTP (`gvfsd-fuse`), `libc::syncfs` can fail with `EIO` or `EOPNOTSUPP`, returning `Err(SyncError::Io(EIO))` and aborting `eject_device` before `gio mount -u`!
  3. `eject_device` (`src/sync/device.rs:1001-1007`): uses `let root_str = root.to_string_lossy(); ... &root_str[..idx]` which slices a lossy `Cow<str>` byte offset and assumes `root` is UTF-8; also if `root` is `"/run/user/1000/gvfs/mtp:host=..."` with non-UTF-8 bytes, `Path::new(&root_str[..idx])` corrupts the path.
  4. `windows_eject_volume` (`src/sync/device.rs:479-485`): if `FSCTL_DISMOUNT_VOLUME` succeeds (`L481`) and `IOCTL_STORAGE_EJECT_MEDIA` fails (`L482`), `VolumeGuard::drop` unlocks the handle and returns an opaque Win32 error without indicating the volume was already dismounted/flushed (so safe to unplug).
  5. `sanitize_sidecar_stem` (`src/storage.rs:532-546`) caps at `64` **characters** (which for 4-byte UTF-8 chars is `256` bytes, exceeding FAT32's 255-byte component limit when prefixed with `thumbnail_` + `_EBOK_portrait.jpg`), does not reject DOS-reserved names (`CON`, `NUL`, etc.), and `sanitize_filename` (`L507`) trims trailing `.` but does not strip leading `.` left after replacing `..` (`"..foo"` -> `"_foo"`, `".hidden"` stays `".hidden"`).
- **Design:**
  1. `src/sync/catalog.rs`: Before `remove_file(&target_path)` / `remove_file(&part_path)`, call `prepare_writable_non_symlink`; before `remove_dir_all(&sdr_path)`, recursively clear read-only on non-symlink entries inside `.sdr` (`clear_readonly_recursive_non_symlink`) and propagate errors from `remove_dir_all` (except `NotFound`).
  2. `src/sync/device.rs:113-124`: On `is_mtp_path(root)` (or `ENOTSUP | EINVAL | ENOSYS | EOPNOTSUPP | EIO` on FUSE/MTP), log warning and continue to `gio mount -u`.
  3. `src/sync/device.rs:1003-1007`: Replace `to_string_lossy` string slicing with `Path` inspection:
     ```rust
     let mtp_mount = if root.file_name() == Some(std::ffi::OsStr::new("Internal Storage")) {
         root.parent().unwrap_or(root)
     } else {
         root
     };
     ```
  4. `src/sync/device.rs:481-485`: If `FSCTL_DISMOUNT_VOLUME` succeeded and `IOCTL_STORAGE_EJECT_MEDIA` fails (common on virtual/USB hubs that don't support media eject), treat `ERROR_INVALID_FUNCTION` (`1`) / `ERROR_NOT_SUPPORTED` (`50`) after dismount as safe-to-remove `Ok(())` (with log warning), or annotate the error clearly as "Volume flushed & dismounted, hardware eject unsupported".
  5. `src/storage.rs`:
     - `sanitize_sidecar_stem`: cap to `<= 64` chars **and** `<= 128` UTF-8 bytes (`clamp_and_trim_filename`), guard `is_dos_reserved(&clean)` (prefix `id_`), and trim leading `.` / `_` if needed.
     - `sanitize_filename` (`L507`): also strip leading `'.'` (`trim_start_matches('.')`) so `".hidden"` never produces hidden dotfiles on Kindle FAT32 (keep existing `test_sync_to_device_traversal_rejection` `"..hidden.. .kfx"` -> `"_hidden"` passing because `..` becomes `_` at `L504` before trimming!).
- **Tests:**
  - `tests/sync_sanitize_tests.rs`: `test_delete_book_file_safe_removes_readonly_kfx_and_sdr_files` (mark `.kfx` and `.sdr/cover.jpg` read-only -> `delete_book_file_safe` succeeds and removes both).
  - `src/sync/device.rs`: `test_mtp_mount_root_extraction_non_utf8_safe` (pure `Path` extraction of parent of `Internal Storage`).
  - `src/storage.rs`: `test_sanitize_sidecar_stem_byte_limit_and_dos_reserved` (`"CON"` -> `"id_CON"`, 4-byte emoji × 40 -> `<= 128` bytes, leading dot stripped).

#### `P1-A5`: GPUI `cancel_batch_state` vs `spawn_drop_workers` Race (`src/ui/state.rs`, `src/ui/app/actions.rs`)
- **Root Cause:** `cancel_batch_state` (`src/ui/app/actions.rs:865-885`) attempts to identify non-drop queued tasks by collecting `task_id`s still sitting in `self.drop_queue` (`L865-871`). However, `spawn_drop_workers` (`L1421`) pops a `DropJob` from `drop_queue` **before** calling `this.update` (`L1430`) to transition `t.status` from `Queued` to `Converting`. Any `DropJob` in that window is still `TaskStatus::Queued` in `self.tasks` and absent from `self.drop_queue`, so `cancel_batch_state` cancels an active drag-and-drop conversion!
- **Design:**
  1. **`src/ui/state.rs:441-449`:** Add `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum TaskOrigin { Batch(u64), Drop }` and `pub origin: TaskOrigin` field on `ConversionTask`.
  2. **`src/ui/app/actions.rs`:**
     - `try_prepare_batch_run` (`L993`): set `origin: TaskOrigin::Batch(run_generation)`.
     - `enqueue_drop_jobs_state` (`L1321`): set `origin: TaskOrigin::Drop`.
     - `cancel_batch_state` (`L865-885`): replace the racy `drop_queue` scan with exact filtering:
       ```rust
       let remaining_queued_ids: Vec<u64> = self
           .tasks
           .iter()
           .filter(|t| t.status == TaskStatus::Queued && t.origin == TaskOrigin::Batch(active_gen))
           .map(|t| t.id)
           .collect();
       ```
- **Tests:**
  - `src/ui/app/actions.rs`: `test_cancel_batch_does_not_cancel_popped_drop_task` (create `TaskOrigin::Batch(1)` queued task and `TaskOrigin::Drop` queued task not in `drop_queue`; call `cancel_batch_state` -> only batch task is cancelled; drop task stays `TaskStatus::Queued`).

#### `P1-A6`: RAII `Drop` Guards, In-Flight Path Deduplication & Entity-Dropped Guard (`src/ui/app/actions.rs`, `src/ui/app/mod.rs`)
- **Root Cause:**
  1. `batch_active_workers` (`L1011, 1183`), `drop_active_workers` (`L1347, 1526`), `batch_progress.active_tasks` (`L1090, 1167`), and `delete_in_progress` (`L585, 615`) are decremented/reset manually at the end of `cx.spawn` futures. If an async task is cancelled early, a future exits early on `should_run == false` (`L1109`), or the `KindleStudio` entity is dropped mid-task, counters wedge permanently (`has_active_tasks()` stays `true`, blocking `eject_device` and future batches).
  2. There is no cross-queue deduplication: dropping the same EPUB twice or dropping an EPUB currently in `batch_queue` spawns concurrent workers writing to the same `.kfx` / `.sdr` path simultaneously.
  3. `spawn_drop_workers` (`L1430, 1499`) ignores `let _ = this.update(...)` errors, so if `KindleStudio` was dropped, the worker keeps dequeuing and converting every remaining item in `drop_queue`!
- **Design (`src/ui/app/actions.rs` & `mod.rs`):**
  1. **RAII Worker/Delete Guards:**
     - Create small `struct BatchWorkerGuard { entity: WeakEntity<KindleStudio>, generation: u64, cx: AsyncApp, armed: bool }`, `DropWorkerGuard`, `DeleteGuard`, and `ActiveTaskGuard` whose `Drop` impl dispatches cleanup (via `cx.spawn` / `entity.update` when `armed` is `true`, and `disarm()` on the happy-path explicit update so normal runs execute synchronously without extra hop). Note: GPUI `Drop` on async future drops runs when the task is cancelled or finished, guaranteeing `batch_active_workers`, `drop_active_workers`, `active_tasks`, and `delete_in_progress` never leak.
  2. **Entity-Dropped Early Exit in `spawn_drop_workers` (`L1430, 1499`):**
     - Check `if this.update(cx, ...).is_err() { break; }` at both `L1430` and `L1499` (and clear `drop_queue` on `KindleStudio::drop` or when `this.update` fails).
  3. **In-Flight Path Deduplication:**
     - Add `pub(super) active_conversion_paths: HashSet<PathBuf>` on `KindleStudio` (`src/ui/app/mod.rs`), keyed by normalized path (`canonicalize` fallback to `PathBuf`).
     - Insert paths in `try_prepare_batch_run`, `try_prepare_single_convert`, and `enqueue_drop_jobs_state` (skipping duplicates with an informative `status_message` warning instead of launching colliding writes); remove path in `apply_conversion_outcome` (when `Finished | Failed | Cancelled`).
- **Tests:**
  - `src/ui/app/actions.rs`: `test_duplicate_inflight_path_deduplicated_across_batch_and_drop` (attempting to enqueue already-active EPUB via `enqueue_drop_jobs_state` or `try_prepare_single_convert` rejects/skips the duplicate).

#### `P1-A7`: Device Refresh/Delete Sync, `select_folder` Guard, File Manager Reaping & UI Polish (`src/ui/app/{actions,components,kindle_explorer}.rs`, `src/ui/state.rs`)
- **Root Cause:**
  1. Sync/delete completions don't bump `device_refresh_generation`, so an older in-flight `refresh_device_internal` started before a sync/delete can overwrite fresh `self.files` / `self.device` with stale data! Also `delete_file` (`actions.rs:617-625`) removes from `this.files`, yet leaves `this.folder_state.items` stuck at `LocalEpubStatus::OnDevice` and fails to update `device.used_gb` if `detect_kindle_device()` returns the same/cached stats or fails, and manual `Refresh` (`clear_status=true`) spawns overlapping background `detect_kindle_device` + `scan_device_files` jobs without coalescing.
  2. `select_folder` (`actions.rs:650`) overwrites `this.folder_state.current_folder = Some(folder)` **before** `rescan_folder` checks `can_start_folder_rescan()`, leaving `current_folder` out of sync with `folder_state.items` if a batch is running.
  3. `spawn_file_manager` (`actions.rs:172`) drops `Child` without reaping (creating `<defunct>` zombies on Linux), and `strip_windows_extended_prefix` (`state.rs`) must handle `\\?\UNC\server\share` -> `\\server\share` cleanly.
  4. `components.rs:257-281`: scrollbar dragging stops as soon as the pointer moves horizontally outside the `14px` track (`on_mouse_move` only fires over the element!).
  5. `kindle_explorer.rs:404, 521, 545`: delete button cell is fixed `w(px(32.0))`, causing `"Confirm?"` (`~58px`) to clip or overlap adjacent columns when `is_confirming` is `true`.
- **Design:**
  1. **`actions.rs`:**
     - Bump `self.device_refresh_generation` inside `apply_conversion_outcome` when `Finished(r)` with `r.synced_to_device`, and inside `delete_file` upon `Ok(_)`.
     - In `delete_file` (`L617-625`): update matching `folder_state.items` whose sanitized `.kfx` stem matches `target_path.file_stem()` (transition `OnDevice` -> `ConvertedLocal` if local `.kfx` exists beside the EPUB, else `Unconverted`), and update `this.device` from `new_device`.
     - Coalesce manual `refresh_device`: track `pending_manual_refresh: bool` when `device_refresh_in_flight` is `true`, and trigger one follow-up refresh when the current one completes instead of piling up concurrent scans.
     - In `select_folder` (`L649-652`): check `if let Err(msg) = this.can_start_folder_rescan() { this.status_message = Some((msg, true)); cx.notify(); return; }` BEFORE mutating `this.folder_state.current_folder`.
     - In `spawn_file_manager` (`L172`): spawn a detached wait thread `std::thread::spawn(move || { let _ = child.wait(); });` (with `stdin/stdout/stderr` `Stdio::null()` on non-GUI) so child processes never become zombies.
  2. **`src/ui/state.rs`:** Check `strip_windows_extended_prefix`: strip `\\?\UNC\` -> `\\` first, then `\\?\` -> `""`.
  3. **`src/ui/app/components.rs`:** Track `dragging_scrollbar: Option<(&'static str, UniformListScrollHandle, usize, Pixels)>` on `KindleStudio`; handle `on_mouse_move` and `on_mouse_up` at the root window container in `dual_pane.rs`/`mod.rs` while dragging so vertical scrollbar dragging tracks smoothly anywhere in the window.
  4. **`src/ui/app/kindle_explorer.rs`:** Widen action column header (`L404`) and row container (`L521`) from `px(32.0)` to `px(68.0)` (or `min_w(px(32.0))` / `w(px(68.0))`) so `"Confirm?"` fits cleanly without truncation or overlap.
- **Tests:**
  - `src/ui/app/actions.rs`: `test_select_folder_guard_preserves_current_folder_during_batch`, `test_sync_bumps_device_refresh_generation_rejecting_stale_refresh`, `test_delete_updates_folder_item_status_from_on_device`.
  - `src/ui/state.rs`: `test_strip_windows_extended_prefix_handles_unc_and_drive_paths`.

---

### Wave P1-B: EPUB, CSS, KFX Packager & Word Wise Fidelity

#### `P1-B1`: Morphological Stemming, `WordWiseBuilder`, & Local Stale `.kll` Cleanup (`src/enhancements/{dictionary,word_wise,sdr}.rs`)
- **Root Cause:**
  1. `LemmaDictionary::lookup` (`src/enhancements/dictionary.rs:933-972`) runs the same `with_e` (`format!("{}e", stem)`), bare-stem, and doubled-consonant branches for **all** suffixes `["ed", "ing", "ly", "es", "s"]`! For `"s"`, stripping `"s"` from `"news"`/`"gas"`/`"lens"`/`"bias"` tries `"newe"`, `"gae"`, `"lene"`, `"biae"` — and e.g. `"curs"` -> `"cure"` (`"curs"` isn't plural of `"cure"`, `"cur"` + `"s"`), `"abuts"`? No, `"hats"` -> `"hate"`! `"hats"` is the plural of `"hat"`, NOT `"hate"`, yet `L947` checks `with_e` (`"hate"`) BEFORE `bare_stem` (`"hat"`)! Similarly `"bits"` -> `"bite"`, `"cars"` -> `"care"`, `"fins"` -> `"fine"`, `"wags"` -> `"wage"`! And for `"es"`, `"boxes"` -> `"boxe"` before `"box"`, or `"dances"` -> `"dance"` (valid `+e` for `-es` after sibilant/e-drop).
  2. `WordWiseBuilder::populate_connection` (`src/enhancements/word_wise.rs:528-530`) writes `enDictionaryId = format!("kll.{}.{}", self.target_language, self.target_language)` instead of `kll.{source_language}.{target_language}`, AND `populate_connection` (`L492-560`) uses plain `INSERT INTO` without clearing existing rows, so calling it twice on the same SQLite `Connection` duplicates `metadata` rows and fails with `UNIQUE constraint failed: glosses.start`.
  3. `SdrDeployer::deploy_inner` (`src/enhancements/sdr.rs:258-287`) writes new sidecars but never purges stale `.kll` files when `kll_bytes` is `None` (unlike `KindleSync::sync_to_device` at `transfer.rs:264-266` which calls `clean_stale_sdr_files_unlocked(..., purge_ww)`). Re-converting locally with `--word-wise false` leaves an old `.kll` inside the local `.sdr/` directory!
- **Design:**
  1. **`src/enhancements/dictionary.rs:933-972`:** Replace the uniform loop with suffix-specific rules:
     - `"s"`: check **only** `stem` (`stem.len() >= min_word_len`); NEVER try `+e` (`"hats"` != `"hate"`) and NEVER undouble consonants (`"glass"` != `"glas"`).
     - `"es"`: check `stem` (`"boxes"` -> `"box"`) and `format!("{}e", stem)` (handles `"aches"`/`"abates"`/`"caves"` if not directly in lexicon, with `stem.len() >= min_word_len`), plus `-ies` -> `-y` (`clean.strip_suffix("ies")` -> `format!("{}y", stem)` if `stem.len() >= 2`).
     - `"ed"` | `"ing"` | `"ly"`: keep `+e` (`with_e`), `allow_bare_stem` (`stem.len() >= 4`), and doubled-consonant undoubling (`"compelled"` -> `"compel"`, `"hopped"` -> `"hop"`).
  2. **`src/enhancements/word_wise.rs:492-560`:**
     - Fix `enDictionaryId` to `format!("kll.{}.{}", self.source_language, self.target_language)`.
     - Make `populate_connection` idempotent inside `tx`: `tx.execute("DELETE FROM metadata", [])?; tx.execute("DELETE FROM glosses", [])?;` before inserting.
  3. **`src/enhancements/sdr.rs:258-287`:**
     - When `kll_bytes.is_none()` on local (non-MTP) `.sdr` directories, remove existing `*.kll` regular non-symlink files inside `sdr_dir` (sharing/calling `crate::sync::catalog::clean_stale_sdr_files_unlocked(sdr_dir, Some(&safe_asin), safe_cid.as_deref(), true)` or a dedicated `purge_stale_kll_non_symlink(sdr_dir)` in `storage`/`sdr`).
- **Tests:**
  - `src/enhancements/dictionary.rs`: `test_s_suffix_never_tries_plus_e_stemming` (`"hats"`, `"bits"`, `"cars"`, `"fins"`, `"wags"`, `"pins"` do NOT match `"hate"`, `"bite"`, `"care"`, `"fine"`, `"wage"`, `"pine"` if absent/different sense; verify `"abstruse"`/`"compelled"`/`"hopped"`/`"ameliorating"` still match).
  - `src/enhancements/word_wise.rs`: verify `enDictionaryId` uses `source.target` (`"kll.es.en"`) and repeated `populate_connection` is idempotent.
  - `src/enhancements/sdr.rs`: `test_local_sdr_deploy_without_kll_purges_stale_kll` (deploy with `Some(kll)`, then re-deploy with `None` -> stale `.kll` removed).

#### `P1-B2`: CSS Parsing, `@media`, `!important`, Manifest Keys & Non-UTF-8 Chapter Fallback (`src/css.rs`, `src/epub/mod.rs`, `src/epub/archive.rs`)
- **Root Cause:**
  1. `extract_inline_style_blocks` (`src/css.rs:1028-1081`) returns `<![CDATA[ ... ]]>` wrappers verbatim, causing CSS rules at the start/end of `<style><![CDATA[ p { ... } ]]></style>` to fail selector parsing (`<![CDATA[` prepended to first selector!).
  2. `::first-letter` / `:first-letter` (`src/css.rs:430-434`) uses case-sensitive `strip_suffix`, unlike `:link`/`:visited` (`L435-441`).
  3. `is_supported_single_media_query` (`src/css.rs:837-857`) accepts `@media (prefers-color-scheme: dark)` or `@media (min-width: 9999px)` unconditionally (because `q.starts_with('(')` returns `true`), and accepts `screen and (prefers-color-scheme: dark)`! Also `strip_css_important` (`L961`) strips `!important` instead of giving `!important` declarations cascade priority over normal declarations!
  4. `src/epub/mod.rs:530-539` inserts `full_path` into `css_raw_by_path` and `css_lc_to_canonical` without also indexing `Self::decode_percent(&full_path)` (unlike `<link href>` lookup at `L694-699` which decodes `%20`), AND `L508-511` extracts `opf_dir` without normalizing `\` to `/`.
  5. `src/epub/mod.rs:664-672` uses `read_entry_string` (`String::from_utf8`) and silently drops (`Err(_) => continue`) any chapter encoded in Windows-1252 / ISO-8859-1!
- **Design:**
  1. **`src/css.rs`:**
     - In `extract_inline_style_blocks` (`L1065`): strip leading/trailing XML `<![CDATA[` and `]]>` markers (and multiple CDATA sections if present inside `<style>`) cleanly.
     - In `add_cleaned_css_with_depth` (`L430-434`): match `::first-letter` / `:first-letter` ASCII case-insensitively (`eq_ignore_ascii_case`).
     - In `is_supported_single_media_query` (`L837-857`): reject negated queries (`not ...`), reject `print`/`speech`/`aural`/`braille`, and reject known non-Kindle-active feature conditions such as `(prefers-color-scheme: dark)` or `(min-width: ...)` > Kindle viewport (`1200px`+) while keeping `all`, `screen`, `amzn-kf8`, `amzn-et`, `only screen`, and `(min-device-width: ...)` / standard Kindle queries working.
     - `!important` priority: represent each declaration in `CssRule.decls` as `(Cow<'static, str>, String, bool /*important*/)` (or split normal vs `!important` declarations at emit time in `resolve_layered`), emitting all normal declarations sorted by `(specificity, tier, order)` **followed by** all `!important` declarations sorted by `(specificity, tier, order)` so `!important` always wins in last-wins `sanitize_css_style`!
  2. **`src/epub/mod.rs` & `src/epub/archive.rs`:**
     - Normalize `opf_dir` (`L510`) with `.replace('\\', "/")`.
     - Index both `full_path` and `Self::decode_percent(&full_path)` in `css_raw_by_path` / `css_lc_to_canonical` (`L535-538`).
     - Add `archive::read_entry_string_lossy_fallback` (used ONLY for spine chapters at `mod.rs:664`, NOT for `read_entry_string` unit tests like `bad_utf8.bin` at `mod.rs:2338`!): read bytes via `read_entry_bytes`, try `String::from_utf8(bytes)`: on `Err(e)`, decode raw bytes as Windows-1252 (`0x80..=0x9F` mapped via standard CP1252 table, `0xA0..=0xFF` to Unicode `U+00A0..=U+00FF`) and emit an `eprintln!("Warning: Chapter '{}' is not valid UTF-8; decoded using Windows-1252 fallback.", full_path);`.
- **Tests:**
  - `src/css.rs`: tests for `<style><![CDATA[ p.a { font-style: italic; } ]]></style>`, `P::FIRST-LETTER`, `!important` beating higher-specificity normal rule, and `@media (prefers-color-scheme: dark)` exclusion.
  - `src/epub/mod.rs`: tests for percent-encoded CSS href (`Styles/My%20Style.css`), backslash `container.xml` `full-path="OEBPS\content.opf"`, and Windows-1252 chapter bytes (`0x93`/`0x94` smart quotes) preserved instead of dropped.

#### `P1-B3`: Synthetic Block IDs, Lists, Ruby, Image Paths, `nav.xhtml`, `<caption>`, Anchors & Dropcaps (`src/epub/`, `src/packager/storylines.rs`, `src/ir.rs`)
- **Root Cause:**
  1. `XhtmlParser` generates synthetic block IDs `"p_{}"`, `"h_{}"`, `"img_{}"`, `"table_{}"`, `"list_{}"`, `"li_{}"` using `self.blocks.len() + 1` (which doesn't increment inside `<li>`, causing duplicate `"li_1"` IDs!) AND `KfxPackager` (`storylines.rs:1164, 1233`, `stage_image_block`, `fragment_large_sections` `L876, 908, 943`) registers `Block.id` into `anchor_targets` and `global_anchor_targets`! Because real EPUBs commonly use author IDs like `id="p_1"` or `id="h_1"` (e.g. `src/epub/mod.rs:1388`), synthetic block IDs shadow or hijack real author anchors!
  2. `handle_start_list_tag` (`src/epub/xhtml/parser.rs:1893-1926`) clears `current_list_item_blocks` without flushing an unclosed prior `<li>` (`self.in_li == true`), dropping the previous `<li>`'s content; and stray `<li>` outside `<ul>`/`<ol>` (`list_stack.is_empty()`) drops `current_list_item_blocks` at `L2148-2152`!
  3. `<ruby>` directly inside `<div>`/`<body>` (`!self.in_p && !self.in_heading && !self.in_li && !inside_cell`, `L1314-1331, 2188-2217`) emits spans into `self.current_spans` with `self.in_p == false`, which are never flushed into a `Block::Paragraph` if followed by a block tag! Also pretty-printed `<ruby>\n  漢\n  <rt>かん</rt>\n</ruby>` preserves newlines/indentation in `current_base`/`current_rt` (`src/epub/ruby.rs`).
  4. `parse_image_block` (`src/epub/xhtml/parser.rs:620-645`) strips leading `../` and `./` instead of resolving `src` relative to `self.link_ctx.current_chapter_dir` via `resolve_zip_path` (causing colliding image filenames like `ch1/fig.jpg` vs `ch2/fig.jpg` to resolve wrongly when `src` is `../ch2/fig.jpg` or `./fig.jpg`).
  5. `parse_nav_xhtml` (`src/epub/nav.rs:554`) defaults `nav_stack.last().copied().unwrap_or(NavContext::Toc)`, turning `<a>`/`<li>` links outside `<nav>` (e.g. header/footer links in `nav.xhtml`) into TOC entries, and fails to recognize `epub:type="lot"` / `loi` (list of tables/illustrations) so an un-typed or `lot`/`loi` `<nav>` falls into `NavContext::Toc`.
  6. `is_anchor_target_tag` (`src/epub/xhtml/helpers.rs:147-173`) omits `body`, `ul`, `ol`, `pre`, `sup`, `sub`, `caption`; and `<table><caption>...</caption>...</table>` drops `<caption>` text & anchors.
  7. `src/epub/dropcap.rs:21-53`: in Case A, if `spans[dc_idx]` has whitespace before/after the quote or the next non-empty span starts with whitespace + punctuation, `trim_start()` / borrowing edge cases need clean handling; in Case B (`L86-108`), if `first_idx` has only `“` plus whitespace and the next non-empty span has leading whitespace, `spans[first_idx]` retains trailing spaces if not handled.
- **Design:**
  1. **Synthetic Block IDs (`src/ir.rs`, `src/epub/xhtml/parser.rs`, `src/packager/storylines.rs`):**
     - Add `pub(crate) const SYNTHETIC_BLOCK_ID_PREFIX: &str = "__kfx_auto_";` and `pub(crate) fn is_synthetic_block_id(id: &str) -> bool { id.starts_with(SYNTHETIC_BLOCK_ID_PREFIX) }` in `src/ir.rs`.
     - Add `next_block_seq: usize` to `XhtmlParser` (`alloc_synthetic_id(&mut self, kind: &str) -> String` -> `format!("__kfx_auto_{kind}_{seq}")`) so IDs inside `<li>` and top-level blocks are strictly unique and never collide with author IDs.
     - In `storylines.rs` (`L1164, 1233`, `stage_image_block`) and `ir.rs` (`collect_block_anchors` `L1390-1418`): skip registering `id` when `is_synthetic_block_id(id)`! Real author IDs (e.g. explicit `<img id="fig1">` or manual test fixtures `"p_1"`, `"img_fig"`) continue to register normally.
  2. **Lists (`src/epub/xhtml/parser.rs:1893-1926, 2127-2154`):**
     - Extract `flush_open_list_item(&mut self)` (used by `b"li"` end, unclosed `b"li"` start when `self.in_li` is already `true`, and `b"ul"`/`b"ol"` close). If `self.list_stack.is_empty()` when flushing a stray `<li>`, push `current_list_item_blocks` directly into `self.blocks` instead of discarding them.
  3. **Ruby (`src/epub/xhtml/parser.rs:1314-1331, 2188-2217` & `src/epub/ruby.rs`):**
     - When `b"ruby"` starts and `!inside_cell && !self.in_p && !self.in_heading && !self.in_li`, open an implicit paragraph (`self.in_p = true`, merge `blockquote_stack` + `center_stack` into `self.p_style`).
     - In `RubyState` (`src/epub/ruby.rs:45-100`): normalize internal ASCII newlines/indentation whitespace inside `current_base` / `current_rt` (`trim()` segments when pushing to `ruby_bases`/`ruby_rts` if `ruby_bases` only had whitespace-only formatting text, collapsing `\s+` around `<rt>`/`<rp>`).
  4. **`parse_image_block` (`src/epub/xhtml/parser.rs:620-645`):**
     - When `self.link_ctx` is `Some(ctx)`, resolve `decoded_raw_src` against `ctx.current_chapter_dir` via `crate::util::resolve_zip_path(ctx.current_chapter_dir, &decoded_raw_src)` and check `self.href_to_id` with that resolved archive path **first** before falling back to stripped/filename keys!
  5. **`nav.xhtml` (`src/epub/nav.rs:508-555`):**
     - Change `L554` default from `NavContext::Toc` to `NavContext::Other` so links outside `<nav>` are never captured as TOC items.
     - Recognize `lot` / `loi` / `page-list` / `landmarks` tokens (`split_whitespace().any(...)` rather than `contains("toc")` substring trap!) and map `lot`/`loi` to `NavContext::Other`.
  6. **`<caption>` & `is_anchor_target_tag` (`src/epub/xhtml/helpers.rs:147-173`, `parser.rs`):**
     - Add `b"body" | b"ul" | b"ol" | b"pre" | b"sup" | b"sub" | b"caption"` to `is_anchor_target_tag`.
     - Handle `b"caption"` inside `table_stack`: capture caption text/anchors as a paragraph emitted immediately before the `Block::Table` (or first row/caption block), preserving `<caption>` anchors and content.
  7. **`src/epub/dropcap.rs`:**
     - Ensure Case A trims whitespace-only spans between `dc_idx` and `n_idx` and preserves `anchor_id` when collapsing an empty/consumed `n_idx` span; in Case B (`L75-115`), strip leading whitespace cleanly when borrowing across spans so no stray whitespace span remains.
- **Tests:**
  - `src/epub/xhtml/tests.rs`: tests for unclosed `<li>`, stray `<li>` outside `<ul>`, `<ruby>` directly in `<div>`, pretty-printed `<ruby>` whitespace, `parse_image_block` resolving `../ch2/fig.jpg` vs `ch1/fig.jpg`, `<caption>` preservation, and `body`/`ul`/`ol`/`pre`/`sup`/`sub` `id` capture.
  - `src/epub/nav.rs`: test `nav.xhtml` ignoring `<a>` outside `<nav>` and ignoring `epub:type="lot"` / `"loi"`.
  - `src/packager/tests/links_and_navigation.rs`: test that a book with an author `<p id="p_1">` in chapter 2 and an unattributed first paragraph in chapter 1 resolves `#p_1` to chapter 2 (not hijacked by chapter 1's synthetic paragraph ID!).

#### `P1-B4`: Packager Style Precedence, Cover Section Normalization & Orphan Endnotes (`src/packager/{storylines,styles,navigation}.rs`, `src/ir.rs`)
- **Root Cause:**
  1. `src/packager/storylines.rs:1192-1219`: `match last_align` matches `Some("align_justify")` and returns `styles.align_justify` (`text_indent: 1.0em`) even when the paragraph also has `p_first`, `indent_none`, `hanging_indent`, or `blockquote`! Also `styles.rs:240-247` forces `sym_font_style: sym_italic` on `styles.blockquote`, and block-level `italic` on non-blockquote `<p class="italic">` is not applied if `inherited_text_tokens` / `base_style` doesn't honor `font_style_normal` vs `italic`.
  2. `src/ir.rs:1098-1110` (Tier 2 of `resolve_cover_resource_id`) uses `self.resources.get(resource_id)` directly instead of `self.resolve_resource_key(resource_id)`, and `sections_with_cover` (`L1185`) + `ensure_cover_section` (`L1230`) compare `resource_id == &cover_res_id` literally without normalizing via `self.resolve_resource_key(resource_id)`, inserting a duplicate cover section when `Block::Image.resource_id` is an un-normalized alias (e.g. `Images/cover.jpg` vs `cover_id`).
  3. `src/packager/storylines.rs:1586-1605`: orphan endnote synthesis checks `if !(sec_part.is_empty() || sec_part == "endnotes") { return; }`, missing self-links like `chapter1.xhtml#fn1` (`sec_part == story.raw_id` or `strip_part_suffix(&story.raw_id)`), and `navigation.rs:176-186` checks `self.anchor_targets.get(&(sec.raw_id.clone(), anchor.clone()))` without also checking `Self::normalize_ir_path(&sec.raw_id)` for fragmented sibling parts.
- **Design:**
  1. **`src/packager/styles.rs` & `storylines.rs`:**
     - Add `p_first_justify` (`text_alignment: justify`, `text_indent: 0.0`) and `blockquote_justify` (`margin_left/right: 1.5em`, `text_alignment: justify`, `font_style: italic`) to `StyleSymMap` (note: interned AFTER `style_link` SID `890`, or check `styles.rs` SID invariants — `test_cli` / `pipeline_tests.rs:601` asserts `style_link` is SID `890`, so any new styles MUST be interned AFTER `style_link` SID `890`!).
     - In `storylines.rs:1192-1219`: check `has_token(st, "hanging_indent")`, `blockquote`, `p_first || indent_none` BEFORE/WITH `last_align` (e.g. `(is_first, is_blockquote, last_align)` dispatch), and pass `font_style_normal` override in `inherited_text_tokens` when `blockquote` has `font-style: normal`.
  2. **`src/ir.rs:1098-1110, 1184-1188, 1229-1233`:**
     - Use `self.resolve_resource_key(resource_id)` in Tier 2 of `resolve_cover_resource_id` and compare `self.resolve_resource_key(resource_id).as_deref() == Some(cover_res_id.as_str())` in `sections_with_cover` and `ensure_cover_section`.
  3. **`src/packager/storylines.rs:1586-1605` & `navigation.rs:176-186`:**
     - In `storylines.rs:1587`, also treat `sec_part == story.raw_id` or `strip_part_suffix(sec_part) == strip_part_suffix(&story.raw_id)` or `Self::normalize_ir_path(sec_part) == Self::normalize_ir_path(&story.raw_id)` as eligible for orphan endnote synthesis.
     - In `navigation.rs:180-185`, also probe `self.anchor_targets.get(&(Self::normalize_ir_path(&sec.raw_id), anchor.clone()))` and `(sec.name.clone(), anchor.clone())`.
- **Tests:**
  - `src/packager/tests/styles_and_metadata.rs`: test `p_first align_justify` preserves `text_indent: 0.0` + `justify` AND `style_link` remains SID `890`.
  - `src/ir.rs`: test `ensure_cover_section` does not duplicate cover when section 0 `Block::Image` uses a relative/encoded alias of `cover_image_id`.
  - `src/packager/tests/links_and_navigation.rs`: test self-section `ch1.xhtml#fn1` orphan endnote synthesis and normalized sibling `_pN` part resolution.

#### `P1-B5`: GIF Cover/Thumbnail Policy & JPEG Marker-Segment Parser (`Cargo.toml`, `src/enhancements/cover.rs`, `src/pipeline.rs`, `src/packager/resources.rs`)
- **Root Cause:**
  1. (See **Open Decision 1**) `Cargo.toml:32` omits `"gif"`, leaving `optimize_thumbnail` unable to produce lockscreen JPEG thumbnails for GIF covers (`pipeline.rs:473-478` silently swallows errors) and leaving `resources.rs` unable to downscale `>2560px` GIFs.
  2. `CoverOptimizer::optimize_content_image` (`src/enhancements/cover.rs:138`) detects progressive JPEGs via `data.windows(2).any(|w| w == [0xff, 0xc2])`. Arbitrary `[0xFF, 0xC2]` bytes inside EXIF/APP/ICC/COM metadata or entropy-coded SOS scan data trigger false-positive re-encoding of valid baseline JPEGs!
- **Design:**
  1. **`src/enhancements/cover.rs`:**
     - Replace `data.windows(2).any(...)` with a proper bounded JPEG marker-segment walker `fn is_progressive_jpeg(data: &[u8]) -> bool`:
       - Verify `SOI` (`0xFF 0xD8`), walk markers `0xFF <marker>`:
         - Skip fill `0xFF` bytes (`0xFF 0xFF`).
         - Stop at `SOS` (`0xDA`) or `EOI` (`0xD9`) (do NOT scan entropy-coded payload!).
         - Return `true` only if marker is `SOF2` (`0xC2`) (or `0xC6`, `0xCA`, `0xCE` progressive variants).
         - For standalone markers (`0xD0..=0xD8`, `0x01`, `0x00`), advance 0 payload bytes; for sized segments, read 2-byte big-endian `seg_len >= 2` and skip `seg_len` bytes safely via `checked_add`.
  2. **GIF Handling (per Recommended Option A):**
     - Enable `features = ["jpeg", "png", "gif"]` in `Cargo.toml:32`.
     - In `optimize_content_image`: keep fast-path (`<= 2560px` non-progressive) returning `Ok(data.to_vec())` so `<= 2560px` content GIFs stay zero-copy `$286 gif`; for `> 2560px` content GIFs and all GIF covers (`optimize_cover_image`, `optimize_thumbnail`), `decode_with_safety_limits` now decodes and resizes/transcodes to baseline RGB JPEG!
     - In `src/pipeline.rs:473-478`: log `WARN` event when `optimize_thumbnail` fails so cover errors are never invisible.
- **Tests:**
  - `src/enhancements/cover.rs`: `test_baseline_jpeg_with_0xff_0xc2_in_com_or_scan_not_treated_as_progressive` (valid `1x1` baseline JPEG with `[0xFF, 0xFE, 0x00, 0x04, 0xFF, 0xC2]` COM segment -> `is_progressive_jpeg` returns `false`, `optimize_content_image` returns original bytes verbatim).
  - `src/enhancements/cover.rs`: `test_gif_cover_and_oversized_gif_transcoded_to_baseline_jpeg` (under Option A).

---

### Wave P2: Validator, Performance, CLI, CI/CD & Docs

#### `P2-1`: Validator Blind Spots (`src/validator/walk.rs`, `src/validator/mod.rs`)
- **Root Cause:**
  1. `walk.rs` silently falls through `_ => {}` on type mismatches in `validate_nav_containers_field` (`L233`), `validate_symbol_fragment_ref` (`L283`), `validate_target_position_field` (`L427, 430`), `validate_cem_entity_dependencies_field` (`L570, 574, 578`), `validate_cem_dep_list_field` (`L705`), and `validate_style_events_field` (`L810`).
  2. `validate_external_resource_entity` (`mod.rs:650-652`) returns `Ok(())` when `$164` is not a struct, and skips checking presence of required `$175 resource_name`, `$165 location`, `$161 format`, `$166 mime`.
  3. CEM `$253 entity_dependencies` (`walk.rs:560-692`) only checks `$254` items on sections that have `story_res_set`, and never verifies bidirectional completeness (that every `$164` referenced in a section's storyline is declared in `$254`, and every `$164` declares its `$417` in `$254`) or non-symbol entries inside `$254`/`$255`.
  4. Position maps (`$264 position_map`, `$265 position_id_map`, `$609 section_position_id_map`) are never checked for valid internal `$155` EIDs and monotonic PIDs.
  5. Duplicate internal `$155` EIDs across `$259` storylines / `$260` sections are silently deduplicated in `HashSet` (`mod.rs:216`) instead of rejected.
  6. Multi-root Ion streams (`root_values.len() > 1`) in non-raw entities are ignored (`mod.rs:393, 525`).
  7. `MAX_VALIDATOR_DEPTH` (`64`, `mod.rs:164`) < `IonReader::MAX_RECURSION_DEPTH` (`128`, `ion.rs:582`), and 32-bit platforms suffer `as usize` truncation (`walk.rs:342, 457`, `mod.rs:239, 909, 980, 999`).
- **Design (`src/validator/{mod,walk}.rs`):**
  1. Replace every silent `_ => {}` / `let ... else { return Ok(()); }` in `walk.rs` with explicit `Err(ValidationError::IllegalField { ... })`.
  2. In `validate_external_resource_entity` (`mod.rs:650`): reject non-struct `$164`, and require `$175 resource_name` (`Symbol == ent.entity_id`), `$165 location` (`String`), `$161 format` (`Symbol`), and `$166 mime` (`String`).
  3. Reject `root_values.len() != 1` for all Ion entities (`mod.rs:393`).
  4. Track duplicate internal `$155` EIDs in `collect_internal_eids` (`Result<(), ValidationError>`) and reject collisions.
  5. Add `validate_position_maps` for `$264`, `$265`, `$609` checking EID membership in `internal_eids` and non-negative monotonic PIDs (`usize::try_from`).
  6. Enforce bidirectional CEM `$254` dependency checks when `$253` is present (and reject non-symbol elements in `$254`/`$255`).
  7. Raise `MAX_VALIDATOR_DEPTH` to `128` (matching `IonReader::MAX_RECURSION_DEPTH`) and replace all `as usize` on Ion `Int`s with `usize::try_from`.
- **Tests (`src/validator/tests.rs`):**
  - Add targeted negative tests for: malformed field types in `$170`/`$174`/`$142`/`$253`/`$264`, missing `$165`/`$166` on `$164`, duplicate internal `$155` EID, multi-root Ion entity, dangling EID in `$265`/`$609`, and missing bidirectional `$254` dependency.

#### `P2-2`: Performance Bottlenecks (`navigation.rs`, `storylines.rs`, `archive.rs`, `ir.rs`, `ion.rs`, `css.rs`)
- **Design:**
  1. **`src/packager/navigation.rs`:** Build a `SectionTargetIndex` once per `package()` call (`HashMap<String, usize>` mapping `raw_id`, `name`, `normalize_ir_path(&raw_id)`, `strip_part_suffix`, and lowercase `file_name` -> `section_data` index; plus `HashMap<String, Vec<usize>>` for base_sec -> sibling parts). Reduces `resolve_target_internal` from $O(S)$ per link/TOC item to $O(1)$.
  2. **`src/packager/storylines.rs:1859-1950`:** Maintain a companion `HashSet<u32>` (`seen_outbound`) alongside `outbound_anchors: Vec<u32>` so deduplication is $O(1)$ instead of $O(K^2)$ `Vec::contains`.
  3. **`src/epub/archive.rs:136-215`:** Add a `ZipEntryIndex` (built once per `ZipArchive` from `archive.file_names()` mapping normalized/collapsed/lowercase keys -> `usize` index) passed into `open_zip_entry_indexed`, eliminating $O(N)$ archive scans on case-insensitive/percent-encoded lookups! Keep `open_zip_entry` signature intact as a thin wrapper.
  4. **`src/ir.rs:854-1060` (`fragment_large_sections`) & `resolve_resource_key` (`L1127-1173`):**
     - In `fragment_large_sections`: track `any_fragmented = false`; if `!any_fragmented` after scanning sections, skip building `anchor_part_map` and skip the full-book `toc`/`page_list`/`TextSpan.href` remapping pass!
     - Pre-build a normalized lookup index (e.g. `ResourceKeyIndex` inside `KfxPackager` / `BookIR` helper) instead of sorting and normalizing all `self.resources.keys()` on every `resolve_resource_key` call.
  5. **`src/ion.rs:391-412` (`write_container_in_place`):** Pre-reserve `2` bytes (or `1` byte for small known lists/structs) or use an `estimate_encoded_len(&IonValue)` pass / `write_container_with_hint` so nested structs/lists >= 14 bytes do not repeatedly shift all descendant bytes via `copy_within` ($O(D \times N)$ -> $O(N)$).
  6. **`src/css.rs` & `src/epub/xhtml/parser.rs`:** Add `CssCascade::resolve_decls_slice` / `ElementStyleCache` caching pre-tokenized `Vec<String>` directly from matched `Arc<[(Cow<'static, str>, String, bool)]>` declarations, eliminating the `"prop:val;..."` string serialization + `split_declarations_quote_aware` re-parse round-trip on every uncached/inline-styled element.
- **Tests:** Functional equivalence & determinism tests (`test_epub_and_kfx_packaging_deterministic_across_manifest_order` remains byte-identical; add benchmark/unit verification that `ZipEntryIndex` matches `resolve_zip_entry_index` across all normalization cases).

#### `P2-3`: CLI Fixes (`src/main.rs`)
- **Root Cause:**
  1. `src/main.rs:193-201` prints `"  [ENHANCEMENT] Word Wise sidecar generated (0 glosses)"` when `word_wise_glosses == Some(0)` even though `pipeline.rs:500, 522-530` skipped `.kll` emission!
  2. `normalize_cli_args` (`L94-105`) folds `-w FALSE` and `--word-wise FALSE`, but Clap's `bool` parser rejects `--word-wise=FALSE` (uppercase `=FALSE` passed directly) unless `BoolishValueParser` or normalization of `=`-joined flags is used.
  3. `--inspect` (`L38-39`) does not declare `conflicts_with_all = ["output", "sync", "word_wise", "content_type"]` (or ignores `--sync`/`-o` silently).
  4. `main.rs:225` calls `KindleSync::detect_kindle_root()` unconditionally on every non-`--sync` conversion, probing `/run/user/$UID/gvfs`, `/proc/mounts`, and `statvfs` even when `--sync` wasn't requested.
  5. `--sync` failure / missing device exits with `0` (see **Open Decision 2**).
- **Design (`src/main.rs`):**
  1. Add `pub word_wise_kll_emitted: bool` to `ConversionReport` (`src/pipeline.rs`, true iff `kll_bytes.is_some()` and `sdr_error.is_none()`), and gate `L195-201` on `report.word_wise_kll_emitted` (plus `gloss_count > 0`).
  2. In `normalize_cli_args`: also normalize `--word-wise=TRUE` / `--word-wise=FALSE` and `-w=TRUE` / `-w=FALSE` ASCII-case-insensitively before Clap (or use `value_parser = clap::builder::BoolishValueParser::new()`).
  3. Add `conflicts_with_all = ["output", "sync", "content_type"]` (and check `-w`) on `--inspect` (note: because `word_wise` has `default_value_t = true`, use `conflicts_with_all` carefully or check `matches.value_source("word_wise") == Some(ValueSource::CommandLine)` so `kfx-conv book.kfx -i` still works!).
  4. Remove the unprompted `else if let Some(root) = KindleSync::detect_kindle_root()` probe at `L225-230` (or gate behind an explicit env/flag).
  5. Per **Open Decision 2 (Option A)**: when `args.sync && !report.synced_to_device`, print diagnostic to `stderr` and `std::process::exit(1)`.
- **Tests (`src/main.rs` & `tests/cli_tests.rs`):**
  - `test_normalize_cli_args`: verify `--word-wise=FALSE`, `-w=FALSE`, `--word-wise=TRUE`.
  - `tests/cli_tests.rs`: verify non-English EPUB or 0-gloss English EPUB does NOT print `"Word Wise sidecar generated"`, `--inspect -o out.kfx` fails with exit code `2`, and `--sync` with no Kindle mounted exits with code `1`.

#### `P2-4`: CI/CD & Documentation Hardening (`.github/workflows/ci.yml`, `.github/workflows/release.yml`, `docs/ARCHITECTURE.md`)
- **Design:**
  1. **`.github/workflows/ci.yml`:**
     - Add `timeout-minutes: 20` (10 for lint/audit) on every job and `persist-credentials: false` on every `actions/checkout` step.
     - Add `gui`-only & `default` (`cli`-only) feature matrix checks (`cargo check --locked --no-default-features --features gui`, `cargo test --locked --no-default-features --features cli`).
     - Add `schedule: - cron: '0 6 * * 1'` trigger so `security-audit` (`cargo audit`) runs weekly even without pushes.
     - Sanitize `$GITHUB_STEP_SUMMARY` (`coverage` job `L117-120`) using a unique 4-backtick fence (` ```` `) so no summary line containing ```` ``` ```` can break out.
  2. **`.github/workflows/release.yml`:**
     - Add `concurrency: group: ${{ github.workflow }}-${{ github.ref }}`, `timeout-minutes` on all jobs, and `persist-credentials: false` on `actions/checkout`.
     - Add `lint` (`cargo fmt --check`, `cargo clippy ... -D warnings`) and `cargo audit` dependencies (`needs: [lint, test]`) on `build`.
     - Add tag-vs-`Cargo.toml` version parity check (`"${GITHUB_REF_NAME#v}" == "$(cargo metadata ...)"`) on tag triggers.
     - Run binary smoke tests (`kfx-conv --version`, `kfx-conv --help`) after `cargo build --release` on native runners before packaging.
  3. **`docs/ARCHITECTURE.md`:**
     - Update outdated module references:
       - `xhtml.rs` -> `xhtml/` (`mod.rs`, `parser.rs`, `helpers.rs`)
       - `css_style.rs` -> `src/css.rs` (CSS parser/cascade) + `src/epub/css_style.rs` (EPUB style sanitization)
       - `src/validator.rs` -> `src/validator/` (`mod.rs`, `walk.rs`)

---

## 4. File-by-File Implementation Matrix

| Wave | Files | Key Symbols / Regions |
| :--- | :--- | :--- |
| **P0** | `src/storage.rs`, `src/container.rs`, `src/ion.rs`, `src/epub/archive.rs`, `src/epub/mod.rs`, `src/ir.rs`, `src/pipeline.rs`, `src/sync/device.rs`, `.github/workflows/release.yml` | `reject_symlink_ancestors_chain`, `ensure_non_symlink_dir`, `MAX_ENTY_HEADER_LEN`, `IonReader::with_max_nodes`, `DecompressionBudget`, `ResourceAsset::is_supported_raster_mime`, `parse_decimal_wide`, `write_annotated_value`, `is_mounted_kindle_root`, `run_command_with_timeout`, `release.yml` checksums/zip |
| **P1-A** | `src/storage.rs`, `src/sync/{transfer,device,catalog}.rs`, `src/ui/state.rs`, `src/ui/app/{mod,actions,components,kindle_explorer}.rs`, `tests/sync_sanitize_tests.rs` | `set_readonly_non_symlink` (`0o200`), write-probe in `sync_to_device`, GVFS `mtp:host=` + `documents/` check, `is_gio_uri`, `clear_readonly_recursive_non_symlink`, `syncfs` `EIO` on MTP, `TaskOrigin`, RAII worker guards, `active_conversion_paths`, scrollbar drag capture, `px(68.0)` delete cell |
| **P1-B** | `src/enhancements/{dictionary,word_wise,sdr,cover}.rs`, `src/css.rs`, `src/epub/{mod,archive,nav,ruby,dropcap,xhtml/helpers.rs,xhtml/parser.rs}`, `src/ir.rs`, `src/packager/{storylines,styles,navigation,resources}.rs`, `src/pipeline.rs`, `Cargo.toml` | Suffix-specific `LemmaDictionary::lookup`, `enDictionaryId` & idempotent `populate_connection`, stale `.kll` purge, CDATA strip / `!important` / `@media` / CP1252 fallback, `__kfx_auto_*` + `is_synthetic_block_id`, unclosed `<li>`, `<ruby>` implicit `<p>`, `nav.xhtml` `NavContext::Other`, `<caption>`, `p_first_justify`, `is_progressive_jpeg` |
| **P2** | `src/validator/{mod,walk,tests}.rs`, `src/packager/{navigation,storylines,core}.rs`, `src/epub/archive.rs`, `src/ir.rs`, `src/ion.rs`, `src/css.rs`, `src/main.rs`, `src/pipeline.rs`, `.github/workflows/{ci,release}.yml`, `docs/ARCHITECTURE.md`, `tests/cli_tests.rs` | Strict validator checks, `SectionTargetIndex`, `ZipEntryIndex`, `write_container_in_place` optimization, direct CSS token cascade, `word_wise_kll_emitted`, `--inspect` conflicts, `--sync` exit code `1`, CI/release workflow hardening, `ARCHITECTURE.md` |

---

## 5. Verification Matrix

Every wave (`P0`, `P1-A`, `P1-B`, `P2`) MUST pass all six checks below with zero warnings and zero skipped/relaxed assertions after implementation:

1. `cargo fmt -- --check`
2. `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
3. `cargo test --locked --all-features`
4. `cargo test --locked --lib --no-default-features`
5. `cargo check --locked --no-default-features --features gui`
6. `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`
