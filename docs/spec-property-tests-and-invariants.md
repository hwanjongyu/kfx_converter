# Specification: Historical-Bug Property Tests & Implicit Invariant Verification

> **Status:** Approved (Phase 2 In Progress)
> **Scope:** Stage 1 implementation — `[dev-dependencies]` `proptest`, property tests, exhaustive finite-domain proofs, and §4.6 gap probes (`wasm/` and `.github/workflows/release.yml` untouched).
> **Toolchain Ground Truth:** `rustc 1.100.1 (20ddd0171 2026-11-25)`, `cargo 1.100.1 (3acc79c0c 2026-11-05)`, `edition = "2024"`, workspace members `[".", "wasm"]`.
> **Missing Optional Tools:** `cargo-kani` and `cargo-fuzz` are **not** installed in the current environment.

---

## 1. Context, Goals & Non-Goals

### 1.1 Context

`kfx-converter` (`v0.1.5`) has accumulated a rich history of bug fixes across five pure-Rust computational kernels:

1. **Ion 1.0 Binary Codec** (`src/ion.rs`)
2. **KFX Container / Symbols / Packager / Validator / Media** (`src/container.rs`, `src/symbols.rs`, `src/packager/*.rs`, `src/validator/mod.rs`, `src/media.rs`)
3. **XHTML / EPUB Archive / CSS / Dropcap** (`src/epub/xhtml/*.rs`, `src/epub/archive.rs`, `src/epub/dropcap.rs`, `src/epub/css_style.rs`, `src/css.rs`, `src/util.rs`)
4. **Word Wise / Dictionary / KLLD** (`src/enhancements/dictionary.rs`, `src/enhancements/klld_extractor.rs`, `src/enhancements/word_wise.rs`)
5. **Storage / Sync / Path Normalization** (`src/storage.rs`, `src/sync/sanitize.rs`, `src/sync/device.rs`, `src/sync/transfer.rs`)

Existing example-based unit and integration tests (`tests/container_boundary_tests.rs`, `tests/sync_sanitize_tests.rs`, `tests/word_wise_quality_tests.rs`, `tests/cli_tests.rs`, `tests/pipeline_tests.rs`, plus sibling `#[cfg(test)]` modules) cover known concrete cases. However, example-based tests rarely catch boundary combinations (multibyte UTF-8 truncation, percent-encoded traversal, sign-magnitude `i128` decimals, stem-ordering collisions, nested container offsets, or malformed byte framing).

### 1.2 Goals

1. **Bug-to-Property Conversion:** Translate every testable historical `fix:` commit class into a deterministic, shrinking property-based test (`proptest`) or exhaustive finite-domain test that catches the whole class of failure rather than a single sample input.
2. **Implicit Invariant Formalization:** Enumerate the implicit invariants across all five pure-Rust kernels as explicit mathematical statements, and assign each to the strongest practical verification method available locally (**Exhaustive Proof**, **Property Test (`proptest`)**, or optional **Bounded Model Check (`#[cfg(kani)]`)**).
3. **Zero Production Regression & Zero WASM/CI Breakage:** Keep `wasm/` untouched, keep `--no-default-features` and `wasm32-unknown-unknown` builds free of test dependencies, keep `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` clean, and fit comfortably inside existing GitHub Actions budgets (`ci.yml` and `release.yml`).
4. **Surface Counterexample Candidates Early:** Document concrete subtle invariant gaps already visible in the current source so Phase 2 tests can explicitly probe them (and either prove them benign or produce minimal shrinking counterexamples for follow-up fixes).

### 1.3 Non-Goals

- **Unconditional Kani execution in CI or local default builds.** `cargo-kani` is not installed locally and requires downloading CBMC/Kani toolchains in CI. Any `#[cfg(kani)]` harnesses are strictly optional and opt-in (see `ADR-003`).
- **Continuous fuzzing infrastructure (`cargo-fuzz` / OSS-Fuzz).** `cargo-fuzz` requires nightly `rustc` + `libFuzzer` and is not installed here. Property-based tests provide bounded, reproducible falsification on stable Rust 1.100.1.
- **Property-testing OS/hardware/GUI-only behaviors.** GPUI rendering/events, Win32/macOS/Linux mount-point ioctls, live `gio`/MTP USB transfers, Kindle firmware rendering, and CI shell scripts are explicitly out of scope for property tests (mockable pure builders like `build_linux_udisks_unmount_command`, `build_macos_eject_command`, `windows_drive_root_for_api`, and `parse_gio_list_line` *are* in scope).
- **Fixing discovered subtle gaps in this spec or silently weakening assertions.** If Phase 2 property tests uncover a real defect (counterexample), Phase 2 must record the failing seed in `proptest-regressions/` (or a QA report) and fix/approve separately rather than weakening the invariant.

### 1.4 Reality Check on Formal Verification Without `cargo-kani`

> **What we can mathematically *prove* today (100% soundness on stable `rustc`):**
> - **Total exhaustive proofs** inside `cargo test` for small/finite domains (e.g., all 22 DOS device stems, all `difficulty_from_corpus_count` interval boundaries and equivalence classes, all `u8` Ion type nibbles/high-tag combinations for single-byte validation, all `u8` ASCII bytes for `is_opening_quote` / entity lookahead delimiters, all 2-byte `WWK1` difficulty values `0..=255`, all `sanitize_cde_content_type` cases over canonical + perturbation grids).
> - **Exhaustive algebraic checks** on fixed lookup tables (`KFX_SYMBOL_TABLE` ID uniqueness, monotonicity, reserved ID bounds, `SINGLETON_ID = 348 < FIRST_LOCAL_SYMBOL_ID = 852`, `COMMON_ENGLISH_LEMMAS` / `ENGLISH_STOPWORDS` disjointness or consistency).
>
> **What we can *falsify* today (high-confidence counterexample search):**
> - **`proptest` randomized + structured generators with shrinking** over unbounded domains (`String`, `Vec<u8>`, `i64`, `u64`, AST trees, CSS rules, archive paths, SQLite headers, candidate lists). Passing $N$ cases is *not* a mathematical proof of absence of bugs; it provides probabilistic coverage plus deterministic regression replay.
>
> **What remains deferred until `cargo-kani` is installed:**
> - Symbolic bounded model checking (BMC) over arbitrary 64-bit/128-bit bitvectors (`encode_varuint_buf`/`decode_varuint` over all `u64`, `encode_varint_buf`/`decode_varint_slice` over all `i64`, `compute_storage_gb` over all `(u64, u64, u64)`, `DecompressionBudget::charge` over all `u64` sequences of bounded length, `clamp_and_trim_filename` termination & UTF-8 invariants).

---

## 2. Architecture Decisions (ADRs)

### ADR-001: Property-Testing Tooling & Determinism Policy

- **Decision:** Add **`proptest = "1"`** (exact resolved version locked in `Cargo.lock`, with `default-features = false, features = ["std"]` if minimal dependency footprint is desired, or default `proptest` features if `bit-set`/`fork`/`tempfile` helpers are needed — recommend `proptest = { version = "1.6", default-features = false, features = ["std"] }` as the minimal stable baseline; verify latest compatible version and zero `cargo audit` advisories in Phase 2) strictly under `[dev-dependencies]` in root `Cargo.toml`.
- **Options Considered:**
  1. **`proptest` (Chosen):** First-class value shrinking integrated with strategy composition (no need to fight `Arbitrary` trait bounds on external types), built-in deterministic failure persistence (`proptest-regressions/*.txt`), `PROPTEST_CASES` env override, zero nightly requirement, and broad Rust ecosystem maturity.
  2. **`quickcheck`:** Smaller dependency footprint, but type-driven `Arbitrary` shrinking breaks easily for constrained inputs (e.g., valid UTF-8 decimals, balanced XHTML, well-formed `WWK1` buffers, nested `IonValue` with depth bounds) and lacks automatic regression-file persistence.
  3. **`bolero` (with `libfuzzer` / `kani` backends):** Unified harness syntax across testing, fuzzing, and Kani, but introduces a heavier harness abstraction and encourages installing nightly/`libfuzzer`/`kani` backends that are absent in this environment. Over-engineering for Phase 2.
  4. **Hand-rolled PRNG loops:** Zero extra crates, but loses shrinking (critical for readable bug reports) and regression persistence.
- **Consequences & Policy:**
  - **Regression files:** Commit `proptest-regressions/` files whenever a real failure seed is found and fixed so deterministic replay runs automatically in CI forever.
  - **Case counts & runtime budget:**
    - Default local & CI case count: **`PROPTEST_CASES=256`** per property (default `proptest` is 256; override expensive tree/roundtrip/integration tests such as `IonWriter`/`IonReader` deep trees, `filter_candidates_priority_paced`, `KFX-5`, `KFX-12`, and `WEB-2` to `32..=128` via `ProptestConfig::with_cases(...)` to stay well inside the `< 5s` local runtime budget).
    - Optional scheduled deep-check (weekly `cron: '0 6 * * 1'` already exists in `ci.yml`!): allow `PROPTEST_CASES=2048` on Linux when `github.event_name == 'schedule'` (or keep opt-in in Phase 2 to avoid disturbing existing matrix jobs — see Section 5.3).
  - **No `fork()` sandbox dependency:** Disabling default `fork` feature (via `default-features = false, features = ["std"]`) ensures clean cross-platform behavior on Linux, macOS, Windows (and faster compile times + smaller `Cargo.lock` diff). Verify `cargo audit` stays clean after updating `Cargo.lock`.
  - **Wait — `tempfile` & `wasm32`:** `tempfile` is already under `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]` in root `Cargo.toml`. Root `[dev-dependencies]` are **never** linked when building `wasm/Cargo.toml` (`cargo build --target wasm32-unknown-unknown -p kfx-converter-wasm`) or when running `cargo build --locked --lib --no-default-features`! Even for `cargo test --locked --lib --no-default-features`, Cargo *does* compile `[dev-dependencies]`, so `proptest` must work cleanly on native hosts with `--no-default-features`.
  - **CI `--locked` implication:** Updating `Cargo.toml` in Phase 2 **requires** regenerating `Cargo.lock` (`cargo generate-lockfile` or `cargo test`) and committing both together, otherwise every CI job using `--locked` (`ci.yml` lines 53, 93, 96, 99, 102, 105, 141, 186, 191; `release.yml` lines 57, 104, 107, 110, 113) will fail immediately.

### ADR-002: Test Placement & Visibility Preservation

- **Decision:** Split property tests by **visibility boundary** — never widen production item visibility (`private` → `pub(crate)` or `pub(crate)` → `pub`) solely to test internals:
  - **Integration tests under `tests/prop_*.rs`** for **`pub` APIs** exported by `kfx_converter` (`ion::*`, `container::*`, `symbols::*`, `css::*`, `epub::dropcap::finish_paragraph_dropcaps`, `packager::symbols::*`, `validator::*`, `enhancements::{dictionary, klld_extractor, word_wise}`, `sync::sanitize::*`). Note: `media` and `epub::css_style` are `pub(crate)`, so `has_known_raster_magic` and `parse_dark_mode_safe_rgb` must be tested inside `src/media.rs` / `src/epub/css_style.rs` `#[cfg(test)]` modules!
  - **Inline or sibling `#[cfg(test)]` modules** (matching the repo's established pattern from commit `17d4bf7` P2-8: `src/epub/tests.rs`, `src/enhancements/word_wise_tests.rs`, `src/ir_tests.rs`, `src/ui/app/actions_tests.rs`, `src/ui/state_tests.rs`) for **`pub(crate)`, `pub(super)`, and private** helpers.
- **Concrete Placement Justification (No Widened Visibility):**
  | Target Symbol | Current Visibility | Source Location | Chosen Test Location |
  | --- | --- | --- | --- |
  | `is_non_body_nav` | `pub(super)` | `src/epub/xhtml/helpers.rs:549` | `src/epub/xhtml/tests.rs` (child of `src/epub/xhtml/mod.rs`) |
  | `ZipEntryIndex::resolve` | `pub(crate)` | `src/epub/archive.rs:426` | `src/epub/archive.rs` (`#[cfg(test)] mod tests`) or sibling `src/epub/archive_tests.rs` |
  | `DecompressionBudget::charge`, `read_bounded_stream` | `pub(crate)` | `src/epub/archive.rs` | Same `src/epub/archive.rs` test module |
  | `parse_gio_list_line`, `is_gio_uri`, `is_gvfs_mtp_path_with`, `validate_gio_uri_prefix`, `validate_gio_uri_segment_raw`, `encode_gio_uri_segment`, `join_path_or_gio_uri*` | `pub(crate)` | `src/storage.rs:22-476` | `src/storage_prop_tests.rs` (declared `#[cfg(test)] mod storage_prop_tests;` in `src/storage.rs` or `#[cfg(test)] mod prop_tests;` inside `src/storage.rs`) |
  | `is_dos_reserved`, `clamp_and_trim_filename` | private | `src/storage.rs:1719, 1734` | Same `src/storage.rs` test module |
  | `unescape_proc_mounts_field`, `find_mount_source_in_mounts`, `windows_drive_root_for_api`, `windows_volume_device_path` | `pub(crate)` | `src/sync/device.rs:15,40,374,419` | `src/sync/device.rs` `#[cfg(test)] mod prop_tests` |
  | `build_linux_udisks_unmount_command`, `build_macos_eject_command`, `compute_storage_gb` | private | `src/sync/device.rs:159,214,255` | Same `src/sync/device.rs` test module |
  | `normalize_sqlite_header` | private | `src/enhancements/word_wise.rs:800` | `src/enhancements/word_wise_tests.rs` (child of `word_wise.rs` via `#[path]`) |
  | `ends_in_single_vowel_consonant` | private | `src/enhancements/dictionary.rs:314` | `src/enhancements/dictionary.rs` `#[cfg(test)] mod prop_tests` |
  | `inspect_jpeg_sof` | private | `src/media.rs:97` | `src/media.rs` `#[cfg(test)] mod prop_tests` |
  | `resolve_raster_payload` | private | `src/packager/resources.rs:38` | `src/packager/resources.rs` (`#[cfg(test)] mod prop_tests`) |
  | `is_reserved_packager_symbol` | `pub(crate)` | `src/packager/resources.rs:9` | `src/packager/tests/prop_tests.rs` |
  | `parse_dark_mode_safe_rgb` | `pub(crate)` | `src/epub/css_style.rs:319` | `src/epub/css_style.rs` (`#[cfg(test)] mod prop_tests`) |
  | `normalize_bcp47_tag`, `kindle_metadata_language`, `extract_isbn` | `pub(crate)` | `src/packager/metadata.rs:286,334,344` | `src/packager/tests/prop_tests.rs` |
  | `strip_part_suffix` | `pub(crate)` | `src/packager/navigation.rs:146` | `src/packager/tests/prop_tests.rs` |
  | `decode_percent`, `collapse_zip_path`, `resolve_zip_path`, `decode_html_entities`, `decode_general_ref` | `pub` re-export / `pub(crate)` | `src/util.rs:4-414` | `src/util.rs` `#[cfg(test)] mod prop_tests` (covers private/internal `decode_general_ref` too!) |
  | `encode_varuint*`, `encode_varint*`, `decode_varuint`, `decode_varint_slice`, `IonWriter`/`IonReader`, `KfxContainer`, `LocalSymbols`, `KfxPreflightValidator`, `LemmaDictionary`, `difficulty_from_corpus_count`, `filter_candidates_priority_paced`, `sanitize_filename`, `sanitize_sidecar_stem`, `sanitize_asin`, `sanitize_cde_content_type`, `normalize_asin_10`, `finish_paragraph_dropcaps` | `pub` | respective modules | `tests/prop_*.rs` (black-box public contract tests!) |
- **Options Considered:**
  1. **Split by visibility (Chosen):** Respects least-privilege encapsulation (preserving the visibility narrowing from commit `164f441` P3-7) and ensures `wasm32` / external crates do not gain unintended API surface.
  2. **Widen everything to `pub`:** Violates encapsulation, expands semver/API surface, and breaks `164f441`'s cleanup.
  3. **Put everything inside `src/`:** Misses testing `kfx_converter` as an external consumer and slows incremental lib recompilation when iterating on integration properties.
- **Note on `#[cfg(not(target_arch = "wasm32"))]`:** Integration tests targeting `enhancements::{dictionary, klld_extractor, word_wise}` or `sync::*` must guard with `#![cfg(not(target_arch = "wasm32"))]` (matching `src/lib.rs:12-20`). All tests must also compile cleanly with `--no-default-features` (no `clap`/`gpui` imports).

### ADR-003: Formal Proof Strategy & Zero-Warning `cfg(kani)` Policy

- **Decision:** Use a **three-tier verification ladder**:
  1. **Tier 1 — Exhaustive Finite-Domain Proofs (always run in `cargo test`):** Prove total properties over finite/small domains directly using ordinary deterministic unit tests (no external tool required).
  2. **Tier 2 — Property-Based Falsification via `proptest` (always run in `cargo test`):** Cover infinite/large structured domains with shrinking and deterministic regression files.
  3. **Tier 3 — Optional `#[cfg(kani)]` Bounded Model-Checking Harnesses (deferred, strictly opt-in):** Write Kani harnesses only for the highest-value bit-level/arithmetic kernels (`encode_varuint_buf`/`decode_varuint`, `encode_varint_buf`/`decode_varint_slice`, `compute_storage_gb`, `DecompressionBudget::charge`, `difficulty_from_corpus_count`) **if and when** `cargo-kani` is installed, OR place them in a standalone reference document/gated module so `src/` stays warning-free.
- **Critical `rustc` 1.100+ `unexpected_cfgs` Check:**
  In Rust edition 2024, any `#[cfg(kani)]` attribute in `Cargo.toml`-managed crates triggers the `unexpected_cfgs` warning — which **fails CI** under `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`.
  - **Recommended Phase 2 choice (minimal & clean):** Do **not** add `#[cfg(kani)]` attributes to `src/` or `tests/` until `cargo-kani` is actually installed in the environment/CI. Instead, document the exact harness blueprints in this spec (Section 4.7) and keep `Cargo.toml` free of `[lints.rust] unexpected_cfgs` boilerplate.
  - **Alternative (if user explicitly opts in to keeping `#[cfg(kani)]` harnesses in-tree now):** Add strictly:
    ```toml
    [lints.rust]
    unexpected_cfgs = { level = "warn", check-cfg = ['cfg(kani)'] }
    ```
    in root `Cargo.toml`, and place harnesses in `#[cfg(kani)] mod kani_proofs { ... }` inside the relevant module so normal `cargo test`, `cargo clippy -- -D warnings`, `cargo doc`, and `wasm32` builds see zero warnings and zero dead code.
  - Note: Check `#[warn(clippy::all)]` and `RUSTDOCFLAGS="-D warnings"` (`ci.yml:190`) — `#[cfg(kani)]` code is excluded from `rustdoc` as well, so zero doc-link warnings.
- **Options Considered:**
  1. **Tier 1 + Tier 2 now, Tier 3 blueprints deferred (Chosen):** Zero unexecuted dead proof code in `src/` (no illusion of verification for code that can never be compiled/run locally today!), zero `Cargo.toml` lint hacks, 100% of checked-in tests actually run and pass in CI.
  2. **Check in `#[cfg(kani)]` harnesses unexecuted:** High risk of bitrot and silent syntax errors since neither local nor CI compiles them.
  3. **Install Kani in CI right now:** Heavy CI image footprint (CBMC/Kani install + multi-minute solver times), outside scope of a minimal Phase 2 PR.

---

## 3. 1:1 Historical Bug Traceability Matrix

All 24 specified `fix:` commits from `git log` are mapped below. Every commit hash and subject is grounded verbatim in repository history.

### 3.1 Testable Pure-Rust Bug Classes (In Scope for Property / Exhaustive Tests)

| Commit | Short Summary (from `git log`) | Core Defect Class | Verification File | Generator / Strategy | Shrinking Notes | Exact Property Assertion | Target Budget |
| --- | --- | --- | --- | --- | --- | --- | --- |
| `0f5617c` | `fix(epub): skip non-body <nav> subtrees (landmarks, page-list, hidden) in XHTML parser` | `<nav>` subtree filtering vs preserving `<div hidden>` footnotes & `pagebreak` anchors | `src/epub/xhtml/tests.rs` | Combinatorial tag name (`nav`, `div`, `section`, `aside`), `epub:type`/`role` tokens (case/whitespace variants: `landmarks`, `page-list`, `pagelist`, `doc-pagelist`, `toc`, `doc-toc`, `footnote`, `doc-pagebreak`), `hidden` attr presence, inline `style` (`display:none`, `display: none;`, `color:red`) | Enum/bool tuple shrinking finds minimal attr combo | `is_non_body_nav(tag, attrs)` is `true` **iff** `tag == b"nav"` AND (type/role matches non-body nav OR (`hidden`/`display:none` AND NOT `toc`/`doc-toc`)). Non-`<nav>` tags always return `false`. | < 50 ms (exhaustive grid + proptest) |
| `025a7d0` | `fix(storage): recognize rooted GVFS MTP paths on Windows` | Component-anchored GVFS MTP path recognition across POSIX & Windows path roots | `src/storage.rs` (`mod prop_tests`) | Arbitrary prefix segments, `/run/user/{uid}/gvfs/mtp:{host}`, validated `XDG_RUNTIME_DIR`, Windows drive/rooted variants, plus spoofing segments (`my/gvfs/mtp:foo`, `.../gvfs/mtp:../x`) | String shrinking reduces spoofed prefix/suffix | `is_gvfs_mtp_path_with(path, euid, xdg)` matches strictly when anchored at expected runtime dir + exact `gvfs` component + `mtp:`-prefixed segment; never matches arbitrary substring `gvfs/mtp:` or traversal components. | < 50 ms |
| `674f011` | `fix(word-wise): prevent morning->morn, doubled-consonant +e, and -ies/-ie stemming false positives` | `-ies` precedence (`-ie` before `-y`), common-lemma stop guards (`lot`, `morning`, `pen`, `shop`) | `tests/prop_word_wise.rs` | Fixed regression blacklist (`morning`, `mornings`, `shopping`, `shopped`, `penning`, `penned`, `lotting`, `lotted`, `cookies`, `reveries`, `overlies`, `collies`, `finessed`) + arbitrary `"{base}{s,es,ed,ing,ies}"` built from `COMMON_ENGLISH_LEMMAS` & synthetic dict containing both `-ie` and `-y` lemmas | Shrink synthetic word pair | For any dict containing both `{stem}ie` and `{stem}y`, `lookup_with_context("{stem}ies", ...)` resolves to `{stem}ie` (not `{stem}y`). Common base lemmas never strip to shorter unrelated stems via doubled-consonant `+e`. | < 100 ms |
| `6b0d36c` | `fix(enhancements): prevent doubled-consonant, -ss, and common-lemma stemming false positives` | Bare `-s` strip on `-ss`, doubled-consonant undoubling order (`-ll/-ss/-ff/-zz`), non-CVC `+e` guard | `tests/prop_word_wise.rs` | Random ASCII lowercase stems ending in `ss`/`ll`/`ff`/`zz` + `{s,ed,ing}` paired with dicts containing truncated (`discus`, `cul`, `tel`) vs full stems (`discuss`, `cull`, `tell`) | Shrink stem characters | No word ending in `"ss"` ever strips a trailing `'s'` to match `stem[..len-1]`. Full double-consonant lemma in dict/common/stopword takes precedence over undoubled truncation. | < 100 ms |
| `6fae29d` | `fix(packager,word_wise,docs): normalize KFX $490 English language tag and .kll SQLite header` | BCP-47 English tag collapse in `$490` & `.kll` SQLite header byte normalization | `src/packager/tests/prop_tests.rs` & `src/enhancements/word_wise_tests.rs` | Arbitrary English tags (`en`, `EN`, `eng`, `en-{A-Z}{2}`, `en_{a-z}{2}-{A-Z}{2}`), non-English tags (`zh-Hans-CN`, `pt-BR`, `fr-CA`), arbitrary `Vec<u8>` of len `0..=200` + valid SQLite DB bytes | Shrink tag subtags / byte buffer | `kindle_metadata_language` collapses all English primary subtags to `"en"` while preserving non-English canonical BCP-47; `normalize_bcp47_tag` is idempotent. `normalize_sqlite_header` leaves bytes outside `24..28`, `92..96`, `96..100` unchanged, sets deterministic values inside those offsets, and preserves SQLite readability. | < 150 ms |
| `40af9c8` | `fix(packager,sync): resolve 2 P0 ISBN UTF-8 slice panic and macOS diskutil eject bugs` | `extract_isbn` UTF-8 safety on multi-byte inputs; `build_macos_eject_command` mount path validation | `src/packager/tests/prop_tests.rs` & `src/sync/device.rs` (`mod prop_tests`) | Arbitrary Unicode `String` (`\PC*`, multibyte prefixes like `"isbn:한글..."`, `urn:isbn:` variants, valid 10/13-digit ISBNs with `-`/` ` noise) and arbitrary path strings (`..`, `\0`, flags starting with `-`, valid `/Volumes/...`) | Shrink string chars | `extract_isbn` never panics on any UTF-8 string; returns `Some((s, false))` only for 10 ASCII digits (last may be `'X'`); returns `Some((s, true))` only for 13 ASCII digits starting with `978`/`979`. `build_macos_eject_command` never accepts relative/traversal/option-injecting paths. | < 100 ms |
| `34fc9f6` | `fix(packager,validator,ui): harden corrupt raster fallback and update GPUI explorer on re-sync` | Corrupt/truncated raster fallback & `$164`/`$417` validation *(UI explorer update out of scope — see §3.2)* | `src/packager/tests/prop_tests.rs` & `src/media.rs` (`mod prop_tests`) | Arbitrary `Vec<u8>` (0..=4096 bytes), truncated JPEG/PNG/GIF headers, random `0xFF 0xC0..=0xCF` SOF markers | Shrink byte slice length/content | `inspect_jpeg_sof` never panics on any byte slice and marks non-`0xC0` SOF markers `non_baseline = true`. `resolve_raster_payload` always returns valid raster bytes (falling back to placeholder on empty/corrupt/oversized/unknown-magic input) and never panics. | < 150 ms |
| `992b0cb` | `fix(packager,sync,ir,pipeline,ui,ci): harden symlink/readonly writes, cover resolution, scanner symlinks, and cross-OS clippy` | Cover resource key exact path-boundary matching (no `ends_with` substring false match) *(symlink/readonly OS writes & GPUI scanner in §3.2 / existing integration tests)* | `tests/prop_packager_and_symbols.rs` | Sets of resource keys sharing suffix substrings (e.g., `cover.jpg` vs `mycover.jpg`, `dir/cover.jpg`), whitespace/empty cover IDs, shuffled insertion orders | Shrink key list / permutation | Empty or whitespace-only cover IDs resolve to `None`. Resolution is invariant to insertion order and never matches a key where the suffix is not bounded at start-of-string or `'/'`. | < 100 ms |
| `be7ab6b` | `fix(security,epub,sync,ui): resolve 6 P0 crash, DoS, and filesystem safety issues` | Multi-byte stemming panic (`P0-1`), XHTML `MAX_LIST_DEPTH = 32` stack bound (`P0-3`), `DecompressionBudget` & `MAX_CSS_RULES` DoS bounds (`P0-4`) *(UI scrollbar `P0-2`, Win32 FFI `P0-5`, FS delete `P0-6` in §3.2)* | `tests/prop_word_wise.rs`, `src/epub/archive.rs`, `tests/prop_css_and_xhtml.rs` | Arbitrary Unicode words (incl. non-ASCII multibyte endings), deeply nested `<ul><li>` XHTML (`0..=80` levels), random `(compressed, uncompressed)` charge sequences (`0..=u64::MAX`), CSS with comma-selector amplification & >256 declarations | Shrink depth / sequence / CSS rule count | `lookup` never panics on any Unicode `&str`. Nested list XHTML never overflows stack and preserves bounded depth. `DecompressionBudget::charge` never wraps/overflows and rejects once total > `MAX_EPUB_UNCOMPRESSED_TOTAL`, entry > `MAX_EPUB_FILE_SIZE`, or ratio > `MAX_COMPRESSION_RATIO` (above `MAX_ZERO_COMPRESSED_ENTRY_BYTES`). `CssStylesheet` never exceeds `MAX_CSS_RULES` or `MAX_DECLARATIONS_PER_RULE`. | < 250 ms |
| `3691f9e` | `fix(storage,core,epub,sync,pipeline,ci): resolve 7 P0 safety, DoS, Ion, and release issues` | `MAX_ENTY_HEADER_LEN = 64 KiB` pre-alloc rejection & `DEFAULT_MAX_NODES` (`P0-2`), aggregate archive compression ratio (`P0-3`), `parse_decimal_wide`, empty `write_annotated_value(&[], _)`, invalid Ion `0x30`/`0x4E`/NOP-in-`0xE` (`P0-4`) *(symlink chain `P0-1`, mountpoint `P0-5`, release.yml `P0-6`, cmd pipe `P0-7` in §3.2)* | `tests/prop_ion.rs`, `tests/prop_container.rs`, `src/epub/archive.rs` | Arbitrary Ion byte streams (targeted `0x30`, `0x4E`, `0xEE` containing `0x0F`/NOP), valid decimals with wide exponents/coefficients, container headers with `header_len` around `64 KiB ± 16`, trailing non-NOP bytes | Shrink byte vec to minimal rejected frame | `IonReader` rejects `0x30`, `0x4E`, NOP inside annotation wrapper, and trailing non-NOP bytes in bounded contexts without panicking or allocating unboundedly. `write_annotated_value(&[], v)` produces identical bytes to `write_value(v)`. Container reader rejects `header_len > MAX_ENTY_HEADER_LEN` before allocation. | < 300 ms |
| `b1b2cd2` | `fix(core,packager,sync,ui,build): resolve 12 P1 security, KFX fidelity, concurrency, and architecture issues` | `is_mtp_path`, `compute_storage_stats` (`u128`), `build_linux_udisks_unmount_command`, `i64::MIN` decimal roundtrip, `resolve_raster_payload`, `inspect_jpeg_sof`, collision-free `LocalSymbols`, UTF-16 offset alignment *(FS TOCTOU, GPUI workers, build.rs in §3.2)* | `tests/prop_ion.rs`, `tests/prop_packager_and_symbols.rs`, `src/sync/device.rs`, `src/media.rs` | All boundary `i64` values + random decimals, arbitrary `u64` `(block_size, total_blocks, avail_blocks)`, `/dev/...` & hostile device strings, arbitrary identifier strings for `LocalSymbols::intern` | Shrink numeric triple / string | `compute_storage_gb` never overflows/panics and yields finite non-negative `(total, avail)` with `avail <= total` whenever `avail_blocks <= total_blocks`. `build_linux_udisks_unmount_command` rejects anything not a safe `/dev/` block device path. `i64::MIN` decimal round-trips losslessly. `LocalSymbols::intern` is injective & deterministic. | < 200 ms |
| `f8c57ca` | `fix(core): resolve P1 container parsing, SDR deduplication, and decompression limits` | Structured `ContainerInfo` Ion parsing ignoring embedded markers; `decode_value_bounded` container boundary enforcement | `tests/prop_container.rs`, `tests/prop_ion.rs` | Valid `ContainerInfo` containers mutated with embedded `bcIndexTabLength`/magic byte sequences inside payloads; nested Ion lists/structs/annotations with truncated or oversized declared lengths | Shrink mutation offset & length field | Embedded marker bytes in container data payloads do not corrupt header parsing. `IonReader` rejects any nested container whose child length exceeds its parent boundary. | < 250 ms |
| `58fd439` | `fix(packager): resolve libYJSDK navigation crash, style symbol collisions, and add pre-flight validator` | `IonWriter`/`IonReader` round-trip, style symbol `$173` (not `$4`), `$391` nav_container ref, `KfxPreflightValidator` rejects broken references | `tests/prop_ion.rs`, `tests/prop_packager_and_symbols.rs` | Recursive `IonValue` trees bounded to depth `<= 16`; minimal valid KFX entity graphs with randomly perturbed/deleted target IDs (storylines, styles, sections, `$419` CEM, `$391`) | Shrink tree nodes / drop mutation | Valid `IonValue` trees round-trip cleanly through `IonWriter` → `IonReader`. Mutating any mandatory cross-reference in a valid entity graph causes `KfxPreflightValidator` to return `Err`/errors rather than silently passing. | < 400 ms |
| `746e6bd` | `fix(core): resolve P0 critical issues in symbol offset, navigation fragmentation, and storage flush` | Shared symbol `max_id = 851` keeping local symbols `>= 852`; TOC fragmentation target rewriting (`strip_part_suffix`) *(UMS fsync in §3.2)* | `tests/prop_packager_and_symbols.rs`, `src/packager/tests/prop_tests.rs` | Arbitrary section base IDs + part numbers (`_p1.._p999`, non-part suffixes like `_part`, `_p0`, `_px`, `_p`), symbol interning sequences of len `0..=500` | Shrink suffix / intern list | `SINGLETON_ID == 348`, `FIRST_LOCAL_SYMBOL_ID == 852`, `AMAZON_YJ_SYMBOLS_MAX_ID == 851`. `strip_part_suffix` only strips valid `_p<digits>` suffix and is idempotent on non-stacked suffixes. | < 100 ms |
| `5d79461` | `fix(enhancements,packager,storage,sync,ui): resolve 8 P1 stemming, index, MTP/GIO, Windows, and GPUI defects` | `-es` fallthrough (`P1-1`), plural acronym Title-Case/lowercase gating (`P1-2`), `encode_gio_uri_segment` (`P1-6`), `windows_drive_root_for_api` (`P1-7`) *(SectionTargetIndex perf, GIO remove IO, GPUI main-thread/subsystem in §3.2)* | `tests/prop_word_wise.rs`, `src/storage.rs` (`mod prop_tests`), `src/sync/device.rs` (`mod prop_tests`) | Arbitrary ASCII/UTF-8 URI segments (incl. `%`, `#`, `/`, `\`, `..`, control chars, spaces), arbitrary Windows drive/path strings (`C:`, `C:\`, `C:/foo`, `\\?\C:\`), lowercase vs uppercase+`s` acronyms (`LEDs` vs `leds`) | Shrink segment / drive string | `encode_gio_uri_segment` rejects empty, `.`, `..`, `/`, `\`, and control chars; accepted output contains no raw whitespace/`#`/`?` and round-trips through `decode_percent`. `windows_drive_root_for_api` always yields a trailing backslash for drive roots. Lowercase plural acronyms do not bypass acronym suppression. | < 150 ms |
| `6c12ee3` | `fix(enhancements,epub,css,validator,pipeline,sync,ui,build): resolve 14 P2 correctness, validation, cache, GPUI, and platform defects` | `inspect_jpeg_sof` non-`0xC0` (`P2-2`), `MAX_STYLE_CACHE_ENTRIES` (`P2-9`), validator `$550`/`$621`/`$609` parity (`P2-7`), XHTML list overflow & EOF flush (`P2-6`) *(honors/UI/build.rs/F_FULLFSYNC in §3.2)* | `src/media.rs`, `tests/prop_css_and_xhtml.rs`, `tests/prop_packager_and_symbols.rs` | Random SOF marker bytes `0xC0..=0xCF`, CSS rule streams exceeding cache thresholds, perturbed `$550`/`$621` PID arrays, arbitrary nested `<ul>/<ol>/<li>/<table>` tag streams truncated at random EOF | Shrink tag stream / PID vec | All non-`0xC0` SOF markers set `non_baseline = true`. `ElementStyleCache` stays bounded `<= 16_384`. Truncated nested list/table XHTML never panics or drops buffered text. Validator rejects non-strictly-increasing `$621` PIDs or `$550`/`$621` length mismatch. | < 300 ms |
| `55507b4` | `fix(storage,sync,epub,css,packager,validator,ci,docs): resolve all 8 P1 findings from Dec 8 multi-model review` | `is_gvfs_mtp_path_with` (`P1-1`), `validate_gio_uri_prefix`, `validate_gio_uri_segment_raw`, `join_path_or_gio_uri*` (`P1-2`), `CountingReader` ratio metering (`P1-3`), `unescape_attr_value` (`P1-5`), `resolve_asin` policy (`P1-8`) *(Win32 handle/fd, release.yml split in §3.2)* | `src/storage.rs` (`mod prop_tests`), `src/epub/archive.rs`, `tests/prop_packager_and_symbols.rs` | Random GIO URIs (`mtp://`, `gio://`, `http://`, `file://`, empty, control chars, traversal), random path segment slices, random identifier strings for `resolve_asin`, small synthetic deflated ZIP streams | Shrink URI / segment slice | `validate_gio_uri_prefix` accepts only valid allowlisted schemes without control chars or traversal. `join_path_or_gio_uri` preserves scheme prefix and percent-encodes reserved chars safely. `resolve_asin` is deterministic and preserves valid 10-char `B`+9 format when provided. | < 150 ms |
| `17d4bf7` | `fix(epub,media,validator,pipeline,ui,packager,sync,ci,docs): resolve all 10 P2 findings from Dec 8 multi-model review` | `<ruby>` flushing across boundaries (`P2-1`), raster decodability (`P2-2`), validator `$265` strict PID monotonicity / `$609` orphan / `$173 == entity_id` (`P2-3`) *(control-char log escape, file manager, CI, refactor in §3.2)* | `tests/prop_css_and_xhtml.rs`, `tests/prop_packager_and_symbols.rs`, `src/media.rs` | Random interleaved `<ruby>`, `<rt>`, `<rp>`, `</ruby>`, `<p>`, `<li>`, `<td>`, text tokens; mutated `$265`/`$609`/`$157` KFX entities | Shrink token stream | Arbitrary `<ruby>`/`<rt>`/`<rp>` nesting & unclosed tags never panic and never lose plain text across block boundaries or EOF. Validator rejects overlapping/non-monotonic `$265` PIDs, orphan `$609`, and `$157` entities where `$173 != entity_id`. | < 250 ms |
| `164f441` | `fix(container,ion,sync,storage,ui,enhancements,packager,epub,ci,docs): resolve all P3 findings and P2 review follow-ups` | `ContainerInfo` max_nodes=1024 & `info_offset < index_tab_offset` (`P3-1`), `i128` Decimal decoding incl. `i128::MIN`/`-0d0` (`P3-2`), `parse_gio_list_line` (`P3-4`), `normalize_lang` / `get_kll_filename` (`P3-6`), `$538 max_id` (`P3-7`) *(auto-create dir, RAII guards, release.yml in §3.2)* | `tests/prop_container.rs`, `tests/prop_ion.rs`, `src/storage.rs` (`mod prop_tests`), `tests/prop_word_wise.rs` | Boundary `i128` values (`i128::MIN`, `i128::MAX`, `±1`, `0`, `-0`), tab-separated `gio list` lines with arbitrary UTF-8 filenames/tabs/sizes/types, arbitrary `lang` and `asin` strings | Shrink line / decimal / string | `i128` decimals round-trip exactly for `shift <= 64`, `exp <= 1000` (incl. `i128::MIN`). `ContainerInfo` rejects `info_offset < index_tab_offset` when `$414` absent. `parse_gio_list_line` never panics and rejects malformed lines (missing fields, unparseable size, unknown kind). `normalize_lang` outputs strictly allowlisted 1–16 ASCII-alphanumeric primary tag or fallback. | < 250 ms |
| `67248ee` | `fix(core): harden USB sync durability, validator style check, and PID alignment` | Validator `$157`/`$429` style fragment refs; `BookIR::normalize()` idempotence *(syncfs, delete_book_file_safe FS, GPUI in §3.2)* | `tests/prop_packager_and_symbols.rs`, `src/ir_tests.rs` | Randomly generated `BookIR` (blocks, images, styles, anchors, whitespace, resources) + mutated `$157`/`$429` references | Shrink `BookIR` blocks | `ir.normalize()` is idempotent: `normalize(normalize(ir)) == normalize(ir)` and preserves deterministic resource ordering. Validator catches missing `$157` or `$429` style fragments. | < 250 ms |
| `7bc2283` | `fix(word_wise): resolve silent .kll drop and deploy dual ASIN sidecars` | `normalize_asin_10`, `collect_sidecar_stems` dual ASIN deduplication *(tempfile reopen IO bug in §3.2)* | `tests/prop_sync_sanitize.rs` | Random pairs of `(Option<String>, Option<String>)` for `(content_id, asin)`, including 32-hex IDs and `B`+9 case variants | Shrink pair strings | `collect_sidecar_stems` returns deduplicated (case-insensitive) stems, all passing `sanitize_sidecar_stem` invariants (`<= 64` chars, `<= 128` bytes, no separators/control chars/DOS reserved). `normalize_asin_10` returns `None` if already a canonical `B`+9 ASCII alnum ID or empty after sanitization. | < 100 ms |

### 3.2 Commits Intentionally Out of Scope for Property Tests (With Rationale)

| Commit | Short Summary | Reason Out of Scope for Property Tests |
| --- | --- | --- |
| `6b501cb` | `fix(word-wise): make test_find_kindle_klld_case_insensitive pass on APFS and NTFS` | Case-insensitive host filesystem test fixture issue (OS FS semantics). Already covered by deterministic platform-aware integration test; no pure function bug to fuzz. |
| `954e97b` | `fix(sync,ci): gate GVFS test to Unix and add apt mirror timeouts` | Platform test gating (`#[cfg(unix)]`) and `.github/actions/setup-linux-gui-deps/action.yml` apt network timeout config. Pure CI/runner concern. |
| `8e89a1f` | `fix(epub): prevent subtitle tags from overwriting main title in OPF parser` | Note: XML OPF title-hierarchy precedence (`main` refine vs `id` marker vs document order) *can* optionally have a small combinatorial generator in Phase 2 (`src/epub/tests.rs`), **or** remain covered by focused unit tests. Listed here conservatively as low-priority/borderline because generating valid multi-namespace OPF XML yields low bug-per-LOC ROI relative to the 5 core kernels; a concise combinatorial test over 1–4 `<dc:title>` elements with randomized `id`/`refines` is optional in Phase 2.5. |
| *UI/OS/CI sub-items inside mixed commits* (`34fc9f6`, `992b0cb`, `be7ab6b`, `3691f9e`, `b1b2cd2`, `5d79461`, `6c12ee3`, `55507b4`, `17d4bf7`, `164f441`, `746e6bd`, `67248ee`, `7bc2283`) | GPUI state/layout/scrollbar/workers, `spawn_file_manager`, `O_NOFOLLOW`/`fchmod`/`syncfs`/`F_FULLFSYNC`, Win32 `kernel32` FFI, `gio` subprocess execution, `release.yml` packaging, `build.rs` host probing, `tempfile::reopen` | Require real OS kernel/windowing/USB hardware/CI runners; tested via existing targeted unit/integration tests and CI matrix, not `proptest`. |

---

## 4. Implicit Invariant Catalog

Notation:
- `|s|_B` = UTF-8 byte length (`s.len()`), `|s|_C` = Unicode scalar value count (`s.chars().count()`), `|s|_16` = UTF-16 code unit count (`s.encode_utf16().count()`).
- Method tags:
  - **[EXHAUSTIVE]** — Total mathematical proof inside `cargo test` over the finite domain.
  - **[PROPTEST]** — Randomized + structured counterexample search with shrinking.
  - **[KANI-OPT]** — High-value symbolic BMC candidate (blueprint documented in §4.7; deferred until `cargo-kani` is installed).

### 4.1 Kernel 1: Ion Binary Codec (`src/ion.rs`)

| ID | Invariant (Formal Statement) | Method | Test Target |
| --- | --- | --- | --- |
| `ION-1` | $\forall v \in [0, 2^{64}-1]$: `decode_varuint(encode_varuint_buf(v), &mut 0) == Ok(v)` and offset equals encoded length $\in [1, 10]$. | **[PROPTEST]** + **[KANI-OPT]** | `tests/prop_ion.rs` |
| `ION-2` | $\forall v \in [i64::\text{MIN}, i64::\text{MAX}]$: `decode_varint_slice(encode_varint_buf(v), &mut 0) == Ok(v)` (including `i64::MIN` sign-magnitude edge) and offset equals encoded length $\in [1, 10]$. | **[PROPTEST]** + **[KANI-OPT]** | `tests/prop_ion.rs` |
| `ION-3` | $\forall b \in \text{Vec}\langle u8\rangle$: `decode_varuint(&b, &mut o)` and `decode_varint_slice(&b, &mut o)` never panic; on `Ok(_)`, $o \le |b|$. Truncated streams (missing terminator bit `0x80`) return `Err`. | **[PROPTEST]** | `tests/prop_ion.rs` |
| `ION-4` | **Typed value round-trip:** For any `IonValue` tree $T$ with depth $\le 16$ and canonical decimals (see `ION-GAP-1`), `IonReader::new(encode(T)).decode_value() == Ok(T)`. | **[PROPTEST]** | `tests/prop_ion.rs` |
| `ION-5` | **Depth cap soundness:** For any nested list/struct/annotation stream of depth $> \text{MAX\_RECURSION\_DEPTH} (= 128)$, `IonReader` returns `Err(IonError::...)` without stack overflow. | **[PROPTEST]** | `tests/prop_ion.rs` |
| `ION-6` | **Node budget soundness:** For any Ion stream whose decoded node count exceeds `max_nodes` (`DEFAULT_MAX_NODES = 2_000_000`; test with small custom `with_max_nodes(buf, N)` for $N \in [1, 64]$), `IonReader` rejects before decoding $> N$ nodes. | **[PROPTEST]** | `tests/prop_ion.rs` |
| `ION-7` | **Decimal bounds:** `Decimal` encoding/decoding preserves exact value for signed $\le 128$-bit coefficients, negative shift $\le 64$, positive exponent $\le 1000$, including `i128::MIN` and `-0d0` (no `f64` precision loss). | **[PROPTEST]** | `tests/prop_ion.rs` |
| `ION-8` | **Ion 1.0 structural rejections:** `write_annotated_value(&[], v)` produces byte-identical output to `write_value(v)`. `IonReader` rejects reserved/illegal descriptors `0x30`, `0x4E`, nested annotation wrappers (`0xEE` inside `0xEE`), and NOP padding (`0x0F`) inside annotation wrappers. | **[EXHAUSTIVE]** (all 256 header bytes for invalid single-byte forms) + **[PROPTEST]** | `tests/prop_ion.rs` |
| `ION-9` | **Parent-bound confinement:** For any arbitrary `b: &[u8]`, `IonReader::new(b)` never panics and never reads past the enclosing container length (`decode_value_bounded`). | **[PROPTEST]** | `tests/prop_ion.rs` |

### 4.2 Kernel 2: KFX Container / Symbols / Packager / Validator / Media

| ID | Invariant (Formal Statement) | Method | Test Target |
| --- | --- | --- | --- |
| `KFX-1` | **Symbol table integrity:** In `KFX_SYMBOL_TABLE`, all IDs are strictly unique, `SINGLETON_ID == 348`, `AMAZON_YJ_SYMBOLS_MAX_ID == 851`, `FIRST_LOCAL_SYMBOL_ID == 852`, and `symbol_id(symbol_name(id)) == Some(id)` for every table entry. | **[EXHAUSTIVE]** | `tests/prop_packager_and_symbols.rs` |
| `KFX-2` | **`LocalSymbols::intern` injectivity & determinism:** For any sequence of distinct names $n_1, \dots, n_k$, IDs equal $852 + 0, 852 + 1, \dots, 852 + k - 1$; re-interning an existing name returns the exact same ID without growing the table. | **[PROPTEST]** | `tests/prop_packager_and_symbols.rs` |
| `KFX-3` | **Container bounds & overflow safety:** `KfxContainer::open` / `from_bytes` rejects `bytes.len() > MAX_MEMORY_CONTAINER_BYTES` (256 MiB), `info_length > MAX_CONTAINER_INFO_BYTES` (64 KiB), `chunk_count > 50_000`, `chunk.length > 500 MiB`, `header_len > MAX_ENTY_HEADER_LEN` (64 KiB), DRM headers (`\xeaDRM`, `\xa8DRM`), and `info_offset < index_tab_offset` when `$414` is absent — all without integer overflow (`checked_add`) or panic. | **[PROPTEST]** + **[KANI-OPT]** | `tests/prop_container.rs` |
| `KFX-4` | **Container entity ID invariant:** Every non-singleton entity written/validated satisfies $\text{entity\_id} = 348 \lor \text{entity\_id} \ge 852$. | **[PROPTEST]** | `tests/prop_container.rs` |
| `KFX-5` | **Container round-trip & marker immunity:** Any valid entity slice round-trips through `KfxContainer::write_to` → `KfxContainer::open` even when chunk payloads contain literal `CONT`, `ENTY`, or `bcIndexTabLength` bytes. | **[PROPTEST]** | `tests/prop_container.rs` |
| `KFX-6` | **Reserved packager symbol remap collision-freedom:** For any set of resource IDs (including strings colliding with `is_reserved_packager_symbol`), assigned packager symbols are pairwise distinct and disjoint from reserved names. | **[PROPTEST]** | `src/packager/tests/prop_tests.rs` |
| `KFX-7` | **BCP-47 & Kindle language normalization:** `normalize_bcp47_tag` is idempotent ($f(f(x)) = f(x)$); `kindle_metadata_language(x) == "en"` for all English primary subtags (`en`, `en-*`, `eng`), and equals `normalize_bcp47_tag(x)` otherwise. | **[PROPTEST]** | `src/packager/tests/prop_tests.rs` |
| `KFX-8` | **`extract_isbn` safety & format soundness:** Never panics on any UTF-8 string. `Some((d, false))` $\implies |d|_B = 10 \land d[0..9] \in [0\text{-}9]^9 \land d[9] \in [0\text{-}9X]$. `Some((d, true))` $\implies |d|_B = 13 \land (d \text{ starts with } 978 \lor 979) \land d \in [0\text{-}9]^{13}$. | **[PROPTEST]** | `src/packager/tests/prop_tests.rs` |
| `KFX-9` | **Deterministic ID helpers:** `generate_container_id`, `generate_content_id`, `generate_book_id`, `resolve_asin` are pure/deterministic, ASCII-safe, and non-empty for any UTF-8 seed. | **[PROPTEST]** | `tests/prop_packager_and_symbols.rs` |
| `KFX-10` | **`strip_part_suffix` safety:** Never panics, always returns a prefix slice of the input, strips only valid `_p<digits>` suffixes. | **[PROPTEST]** | `src/packager/tests/prop_tests.rs` |
| `KFX-11` | **Raster payload fallback & JPEG SOF:** `inspect_jpeg_sof(b)` never panics on any `b: &[u8]` and marks every SOF marker $\ne \text{0xC0}$ as `non_baseline = true`. `resolve_raster_payload` always returns non-empty valid raster bytes (placeholder fallback on corrupt/empty/unknown-magic input). | **[PROPTEST]** | `src/media.rs`, `src/packager/resources.rs` |
| `KFX-12` | **`KfxPreflightValidator` soundness:** Starting from a valid packaged container, deleting any required singleton/referenced style (`$157`/`$429`), duplicating/reordering `$265` PIDs to non-monotonic values, mismatching `$550`/`$621` lengths, creating orphan `$609`, setting `$173 != entity_id` on `$157`, or corrupting `$164`/`$417` fails validation. Deeply nested validator inputs (`> MAX_VALIDATOR_DEPTH = 128`) fail cleanly without stack overflow. | **[PROPTEST]** | `tests/prop_packager_and_symbols.rs` |

### 4.3 Kernel 3: XHTML / EPUB Archive / CSS / Dropcap (`src/epub/`, `src/css.rs`, `src/util.rs`)

| ID | Invariant (Formal Statement) | Method | Test Target |
| --- | --- | --- | --- |
| `WEB-1` | **`is_non_body_nav` scoping:** Returns `true` iff element local name is `nav` AND (matches `landmarks`/`page-list`/`pagelist`/`doc-pagelist` OR (`hidden`/`display:none` AND NOT `toc`/`doc-toc`)). Never suppresses `<div hidden>` footnotes or `pagebreak` anchors. | **[EXHAUSTIVE]** (combinatorial attribute matrix) | `src/epub/xhtml/tests.rs` |
| `WEB-2` | **XHTML bounded stacks:** `BoundedTagStack` never exceeds `MAX_TAG_STACK_DEPTH = 256`; list nesting caps at `MAX_LIST_DEPTH = 32`; table nesting caps at `MAX_TABLE_DEPTH = 32`; arbitrary unclosed/mismatched XHTML never panics (with `check_end_names = false`). | **[PROPTEST]** | `tests/prop_css_and_xhtml.rs` |
| `WEB-3` | **`decode_percent` total safety:** Never panics on any UTF-8 string (including trailing `%`, `%2`, invalid hex `%ZZ`, invalid UTF-8 byte escapes `%FF%FE`). Pure ASCII unreserved strings are fixed points. | **[PROPTEST]** | `src/util.rs` |
| `WEB-4` | **`collapse_zip_path` / `resolve_zip_path` confinement:** Output contains no `.` segment, no `..` segment, no empty `//` segment, and no leading `/`. *(Caveat: see `WEB-GAP-1` on percent-encoded `%2e%2e` and `base_dir` backslashes!)* | **[PROPTEST]** | `src/util.rs` |
| `WEB-5` | **`decode_html_entities` safety & bounds:** Never panics on any UTF-8 string; never expands lookahead past `MAX_ENTITY_LOOKAHEAD = 16`; strips `&#0;` / `&#x0;` (no `\0` produced from numeric refs). | **[PROPTEST]** | `src/util.rs` |
| `WEB-6` | **`DecompressionBudget::charge` monotonicity & no-overflow:** For any sequence of `(comp, uncomp)` pairs, accepted total bytes $\le \text{MAX\_EPUB\_UNCOMPRESSED\_TOTAL}$, per-entry bytes $\le \text{MAX\_EPUB\_FILE\_SIZE}$, zero-compressed entry $\le \text{MAX\_ZERO\_COMPRESSED\_ENTRY\_BYTES}$, ratio $\le \text{MAX\_COMPRESSION\_RATIO}$ (once above thresholds); saturating/checked arithmetic never wraps. | **[PROPTEST]** + **[KANI-OPT]** | `src/epub/archive.rs` |
| `WEB-7` | **`ZipEntryIndex::resolve` parity:** Matches exact path before case-insensitive/decoded fallback; never returns an out-of-bounds index; deterministic across insertion orders when keys are distinct. | **[PROPTEST]** | `src/epub/archive.rs` |
| `WEB-8` | **CSS limits & cascade invariants:** `CssStylesheet::add_css` never panics on arbitrary bytes/UTF-8, respects `MAX_CSS_RULES = 50_000`, `MAX_DECLARATIONS_PER_RULE = 256`, `MAX_CSS_TOTAL_DECLARATIONS = 200_000`, `MAX_CSS_NESTING_DEPTH = 32`, and cache size $\le \text{MAX\_STYLE\_CACHE\_ENTRIES} = 16\_384$. In `CssCascade::resolve_layered`, higher specificity beats lower specificity, and `!important` beats normal declarations. | **[PROPTEST]** | `tests/prop_css_and_xhtml.rs` |
| `WEB-9` | **`parse_dark_mode_safe_rgb` luma range:** Whenever `Some((r, g, b))` is returned, BT.601 relative luma $Y = (0.299 r + 0.587 g + 0.114 b) / 255.0$ lies in $[0.05, 0.90]$ (within floating-point tolerance $\epsilon = 10^{-6}$). | **[PROPTEST]** | `src/epub/css_style.rs` |
| `WEB-10` | **`finish_paragraph_dropcaps` UTF-8 boundary & text preservation:** Never panics on arbitrary multi-byte UTF-8 spans (CJK, emoji, combining marks, opening quotes `“‘"'«‹「『`). Total non-whitespace characters across spans are preserved (Case A borrows 1 char without losing it; Case B splits cleanly on char boundaries). | **[PROPTEST]** | `tests/prop_css_and_xhtml.rs` |

### 4.4 Kernel 4: Word Wise / Dictionary / KLLD (`src/enhancements/`)

| ID | Invariant (Formal Statement) | Method | Test Target |
| --- | --- | --- | --- |
| `WW-1` | **`WWK1` deterministic serialization & round-trip:** `to_wwk1_bytes()` is deterministic (independent of `HashMap` iteration order). For any dictionary of unique **lowercase** non-empty keys with $|k|_B \le 255$ and difficulty $\in [1, 5]$, `from_wwk1_bytes(to_wwk1_bytes(d))` equals `d`. *(Caveat: see `WW-GAP-1` for uppercase/case-colliding keys!)* | **[PROPTEST]** | `tests/prop_word_wise.rs` |
| `WW-2` | **`WWK1` malformed-byte rejection:** For any `bytes: &[u8]`, `from_wwk1_bytes` never panics; rejects len $< 8$, bad magic $\ne \text{b"WWK1"}$, declared count $> (\text{len}-8)/6$, zero lemma length, invalid UTF-8, difficulty $\notin 1..=5$, and trailing bytes (`offset != len`). | **[PROPTEST]** | `tests/prop_word_wise.rs` |
| `WW-3` | **`lookup_with_context` panic freedom & stem invariants:** Never panics on any UTF-8 word (ASCII, multi-byte, emoji, Turkish `İ`, sharp-s `ß`). Respects `-ss` guard, `-ie` before `-y` precedence for `-ies`, common-lemma/stopword protection, and acronym gating. | **[PROPTEST]** | `tests/prop_word_wise.rs` |
| `WW-4` | **`difficulty_from_corpus_count` total domain proof:** Maps `None` / exact intervals: $\le 20 \mapsto 1$, $21..=80 \mapsto 2$, $81..=250 \mapsto 3$, $251..=800 \mapsto 4$, $> 800 \mapsto 5$. Monotonically non-decreasing over `i64`. Output strictly in `1..=5`. | **[EXHAUSTIVE]** (all boundary points `{i64::MIN, -1, 0, 19, 20, 21, 79, 80, 81, 249, 250, 251, 799, 800, 801, i64::MAX}` + `None`) + **[KANI-OPT]** | `tests/prop_word_wise.rs` |
| `WW-5` | **`filter_candidates_priority_paced` structural invariants:** Output candidates are strictly sorted by PID/offset, respect minimum spacing, window/density cap, tier filtering, and never exceed the requested candidate cap (nor panic on empty input or extreme config values). | **[PROPTEST]** | `tests/prop_word_wise.rs` |
| `WW-6` | **UTF-16 PID length parity:** For any paragraph text (including BMP, astral emoji, CJK), computed UTF-16 byte/code-unit offsets match `str::encode_utf16().count()` and never fall mid-surrogate-pair. | **[PROPTEST]** | `tests/prop_word_wise.rs` |
| `WW-7` | **`normalize_sqlite_header` exact byte scoping:** For any `bytes` slice (len `0..=256`), never panics; for len $\ge 100$, only offsets `24..28`, `92..96`, and `96..100` may change — every byte outside those ranges is bit-for-bit preserved. Calling it twice is idempotent ($f(f(b)) = f(b)$). | **[PROPTEST]** | `src/enhancements/word_wise_tests.rs` |

### 4.5 Kernel 5: Storage / Sync / Path Normalization (`src/storage.rs`, `src/sync/sanitize.rs`, `src/sync/device.rs`)

| ID | Invariant (Formal Statement) | Method | Test Target |
| --- | --- | --- | --- |
| `SYS-1` | **`sanitize_filename` FAT32 safety & idempotence:** For any `s: &str`, let $r = \text{sanitize\_filename}(s)$: (a) $1 \le |r|_B \le 128$, (b) valid UTF-8, (c) contains no forbidden chars `\\/:*?"<>|\0` and no `char::is_control()`, (d) contains no `".."`, (e) does not match a DOS reserved stem (checked against an independent 22-name reference list in `tests/prop_sync_sanitize.rs`, avoiding tautology with private `is_dos_reserved`), (f) does not start with `.`/` ` or end with `.`/`_`/` `, (g) idempotent: `sanitize_filename(&r) == r`. *(Caveat: see `SYS-GAP-1` on Unicode whitespace!)* | **[PROPTEST]** | `tests/prop_sync_sanitize.rs` |
| `SYS-2` | **`sanitize_sidecar_stem` bounds & idempotence:** Whenever `Some(r) = sanitize_sidecar_stem(s)`: $1 \le |r|_C \le 64$, $1 \le |r|_B \le 128$, contains no forbidden chars (`\\/:*?"<>|\0 .`) or control chars, does not match the independent 22-name DOS reserved stem list, and `sanitize_sidecar_stem(&r) == Some(r)`. | **[PROPTEST]** | `tests/prop_sync_sanitize.rs` |
| `SYS-3` | **`sanitize_asin`:** Non-empty, inherits `SYS-2` bounds (`<= 64` chars, `<= 128` bytes), returns `"UNKNOWN_ASIN"` iff `sanitize_sidecar_stem` returns `None`. | **[PROPTEST]** | `tests/prop_sync_sanitize.rs` |
| `SYS-4` | **`sanitize_cde_content_type`:** Output $\in \{\text{"EBOK"}, \text{"PDOC"}\}$; equals `"PDOC"` iff `s.trim().eq_ignore_ascii_case("PDOC")`, else `"EBOK"`. | **[EXHAUSTIVE]** (all case/whitespace variants of `"PDOC"`/`"EBOK"` + adversarial strings) + **[PROPTEST]** | `tests/prop_sync_sanitize.rs` |
| `SYS-5` | **`is_gvfs_mtp_path_with` component anchoring:** Matches only component-anchored `/run/user/{euid}/gvfs/mtp:...` or validated `$XDG_RUNTIME_DIR/gvfs/mtp:...`; never matches arbitrary substrings or `..` escapes. | **[PROPTEST]** | `src/storage.rs` (`mod prop_tests`) |
| `SYS-6` | **GIO URI validation & encoding:** `validate_gio_uri_prefix`, `validate_gio_uri_segment_raw`, and `encode_gio_uri_segment` never panic, reject control chars/traversal/disallowed schemes; `encode_gio_uri_segment` outputs RFC 3986-safe segment that decodes back via `decode_percent`. `join_path_or_gio_uri` preserves scheme prefix for GIO URIs. | **[PROPTEST]** | `src/storage.rs` (`mod prop_tests`) |
| `SYS-7` | **`parse_gio_list_line` tab safety:** Never panics on any UTF-8 line; rejects lines with missing/malformed tab fields, invalid size integers, or unknown entry kinds; never returns empty filename or path-traversal filename (verify actual contract in Phase 2!). | **[PROPTEST]** | `src/storage.rs` (`mod prop_tests`) |
| `SYS-8` | **`unescape_proc_mounts_field` & `find_mount_source_in_mounts`:** Never panics on any UTF-8 input (incl. truncated `\0`, non-octal `\999`, out-of-range octal escapes). Valid octal sequences (`\040`, `\011`, `\012`, `\134`) decode to `' '`, `'\t'`, `'\n'`, `'\\'`. | **[PROPTEST]** | `src/sync/device.rs` (`mod prop_tests`) |
| `SYS-9` | **`compute_storage_gb` overflow-freedom:** For all `(block_size, total_blocks, avail_blocks): (u64, u64, u64)`, never panics or wraps; returns finite non-negative `(total_gb, avail_gb)`; when `avail_blocks <= total_blocks`, `avail_gb <= total_gb` (within f32 rounding). | **[PROPTEST]** + **[KANI-OPT]** | `src/sync/device.rs` (`mod prop_tests`) |
| `SYS-10` | **Platform eject command builders & Windows path helpers:** `build_linux_udisks_unmount_command` accepts only safe `/dev/...` block paths (no `..`, spaces, option flags). `build_macos_eject_command` rejects traversal/control/relative paths. `windows_drive_root_for_api` and `windows_volume_device_path` never panic on arbitrary strings. | **[PROPTEST]** | `src/sync/device.rs` (`mod prop_tests`) |

### 4.6 Potential Subtle Invariant Gaps & Counterexample Candidates

The following concrete candidates were observed directly in the current repository source and **must** be explicitly probed by Phase 2 tests (documenting whether each is an intentional contract or a bug needing a follow-up fix PR):

1. **`ION-GAP-1` — Silent `"0"` coercion in `IonWriter::write_decimal` (`src/ion.rs:528-533`):**
   Unparseable strings passed to `IonValue::Decimal(s)` silently serialize as `[0x80]` (decimal zero) instead of returning an error. Therefore `ION-4` must restrict its round-trip generator to valid Ion decimals, and a separate test should explicitly document this current coercion behavior.
2. **`WEB-GAP-1` — `resolve_zip_path` does not decode percent-escapes or normalize `base_dir` backslashes (`src/util.rs:45-53`):**
   `resolve_zip_path` replaces `'\\'` only in `relative_path` (not `base_dir`), and does **not** call `decode_percent`. If any caller invokes `resolve_zip_path("OEBPS", "%2e%2e/secret")` and calls `decode_percent` *afterward*, traversal sequences survive `collapse_zip_path`. Phase 2 should verify all call sites enforce decode-before-resolve ordering and add a test documenting the exact precondition.
3. **`WEB-GAP-2` — Asymmetric NUL-char stripping between `decode_html_entities` and `decode_general_ref` (`src/util.rs:81-89` vs `374-387`):**
   `decode_html_entities` explicitly filters `.filter(|&cp| cp != 0)` for numeric refs (`&#0;`, `&#x0;`), whereas `decode_general_ref` forwards `e.resolve_char_ref()` directly without filtering `'\0'`. Verify whether `quick-xml` 0.42's `resolve_char_ref` rejects code point `0` or returns `Ok(Some('\0'))`!
4. **`WW-GAP-1` — `WWK1` case-collision silent drop (`src/enhancements/dictionary.rs:472, 488-507`):**
   `to_wwk1_bytes` writes keys verbatim in byte order (`'A'` < `'a'`), while `from_wwk1_bytes` executes `map.entry(lemma.to_lowercase()).or_insert(...)`. Any dictionary containing both `"Alpha"` and `"alpha"` loses the lowercase entry on round-trip because `"Alpha"` sorts first. Restrict `WW-1` to lowercase keys or assert collision behavior explicitly.
5. **`WW-GAP-2` — Non-ASCII uppercase in `lookup_with_context`:**
   Verify how non-ASCII uppercase inputs whose lowercase expands in UTF-8 byte length (e.g., Turkish `'İ'` → `"i\u{0307}"`, German `'ẞ'`/`'ß'`) behave under stemming, acronym gating, and slice operations.
6. **`KFX-GAP-1` — `extract_isbn` lacks checksum and non-ASCII separator handling (`src/packager/metadata.rs:344-372`):**
   Accepts structurally formatted but checksum-invalid ISBNs (e.g., `"0000000000"`, `"9780000000000"`), and strips only ASCII `'-'` and `' '` (not `\t`, `\u{00A0}`, or en-dash `–`). Confirm whether permissive acceptance is intentional for legacy EPUB metadata.
7. **`SYS-GAP-1` — `sanitize_filename` / `is_dos_reserved` Unicode whitespace mismatch (`src/storage.rs:1724-1729, 1744-1789`):**
   `sanitize_filename` calls `str::trim()` (Unicode whitespace), whereas `is_dos_reserved` uses `c.is_ascii_whitespace()`. Test inputs such as `"CON\u{00A0}.txt"` or `"CON\u{200B}"` and `"book_"` + 128-byte UTF-8 multibyte truncation edge cases to confirm idempotence and DOS-device rejection.

### 4.7 Optional `#[cfg(kani)]` Harness Blueprints (Tier 3 — Deferred)

If `cargo-kani` is later installed, these 5 pure functions have the highest proof-per-line ROI:

1. `ion::kani_proofs::proof_varuint_roundtrip` — `let v: u64 = kani::any();` → `decode_varuint` recovers `v` in `1..=10` bytes.
2. `ion::kani_proofs::proof_varint_roundtrip` — `let v: i64 = kani::any();` → `decode_varint_slice` recovers `v` (proving `i64::MIN` symbolically!).
3. `enhancements::klld_extractor::kani_proofs::proof_difficulty_total` — `let c: Option<i64> = kani::any();` → proves output $\in 1..=5$ and exact monotonicity.
4. `sync::device::kani_proofs::proof_compute_storage_gb_no_panic` — arbitrary `(u64, u64, u64)` → proves zero overflow/NaN/infinity and `avail <= total` when `avail_blocks <= total_blocks`.
5. `epub::archive::kani_proofs::proof_budget_charge_sound` — bounded loop (`#[kani::unwind(5)]`) of arbitrary `u64` charges → proves no wrapping overflow past `MAX_EPUB_UNCOMPRESSED_TOTAL`.

---

## 5. Exact Phase 2 File Layout & `Cargo.toml` / CI Changes

### 5.1 Files to Create / Modify in Phase 2

`wasm/` (`wasm/Cargo.toml`, `wasm/src/*`) remains **completely untouched**.

| Action | Path | Purpose |
| --- | --- | --- |
| **Modify** | `Cargo.toml` | Add `[dev-dependencies]` with `proptest = { version = "1.6", default-features = false, features = ["std"] }` (no `[lints.rust] unexpected_cfgs` unless user opts into in-tree `#[cfg(kani)]`). |
| **Modify** | `Cargo.lock` | Lock `proptest` and its transitive dev-only dependencies (mandatory for `--locked` CI jobs). |
| **Create** | `tests/prop_ion.rs` | `ION-1`..`ION-9` (`varuint`/`varint` round-trips, `IonValue` trees, depth/node caps, `i128` decimals, invalid Ion bytes, `decode_value_bounded`). |
| **Create** | `tests/prop_container.rs` | `KFX-3`..`KFX-5` (`KfxContainer` bounds, DRM rejection, entity IDs, embedded markers). |
| **Create** | `tests/prop_packager_and_symbols.rs` | `KFX-1`, `KFX-2`, `KFX-9`, `KFX-12`, cover key exact boundary matching, `KfxPreflightValidator` mutation soundness. |
| **Create** | `tests/prop_css_and_xhtml.rs` | `WEB-2`, `WEB-8`, `WEB-10` (CSS limits/cascade, dropcap UTF-8 boundaries, `<ruby>`/list/table EOF fuzzing via `EpubReader`/public entry points; `WEB-9` lives in `src/epub/css_style.rs`). Use `ProptestConfig::with_cases(32..=64)` for heavy integration properties (`KFX-5`, `KFX-12`, `WEB-2`). |
| **Create** | `tests/prop_word_wise.rs` | `#![cfg(not(target_arch = "wasm32"))]`. `WW-1`..`WW-6` (`WWK1` round-trip & malformed rejection, stemming false-positive guards, `difficulty_from_corpus_count` exhaustive proof, pacing invariants, UTF-16 PID parity). |
| **Create** | `tests/prop_sync_sanitize.rs` | `#![cfg(not(target_arch = "wasm32"))]`. `SYS-1`..`SYS-4` (using an independent 22-name DOS reserved reference list) + `collect_sidecar_stems` / `normalize_asin_10` (`7bc2283`). |
| **Modify / Extend** | `src/epub/xhtml/tests.rs` | `WEB-1` (`is_non_body_nav` exhaustive matrix) + `<ruby>` / nested list / table truncation properties (`0f5617c`, `be7ab6b`, `6c12ee3`, `17d4bf7`). |
| **Modify / Extend** | `src/epub/css_style.rs` | Inline `#[cfg(test)] mod prop_tests`: `WEB-9` (`parse_dark_mode_safe_rgb` BT.601 luma bounds). |
| **Modify / Extend** | `src/epub/archive.rs` | Inline `#[cfg(test)] mod prop_tests`: `WEB-6` (`DecompressionBudget::charge`), `WEB-7` (`ZipEntryIndex::resolve`), `CountingReader` ratio check. |
| **Modify / Extend** | `src/util.rs` | Inline `#[cfg(test)] mod prop_tests`: `WEB-3` (`decode_percent`), `WEB-4` (`collapse_zip_path`/`resolve_zip_path`), `WEB-5` (`decode_html_entities`), plus `WEB-GAP-2` probe on `decode_general_ref`. |
| **Modify / Extend** | `src/media.rs` | Inline `#[cfg(test)] mod prop_tests`: `KFX-11` (`inspect_jpeg_sof` on arbitrary bytes & SOF markers). |
| **Modify / Extend** | `src/packager/resources.rs` | Inline `#[cfg(test)] mod prop_tests`: `KFX-11` (`resolve_raster_payload` fallback invariant). |
| **Modify / Extend** | `src/packager/tests/prop_tests.rs` (wired from `src/packager/tests/mod.rs`) | `KFX-6` (`is_reserved_packager_symbol`), `KFX-7` (`normalize_bcp47_tag`, `kindle_metadata_language`), `KFX-8` (`extract_isbn`), `KFX-10` (`strip_part_suffix`), `KFX-GAP-1` probe. |
| **Modify / Extend** | `src/enhancements/word_wise_tests.rs` | `WW-7` (`normalize_sqlite_header` byte scoping & idempotence). |
| **Modify / Extend** | `src/ir_tests.rs` | `BookIR::normalize()` idempotence (`67248ee`). |
| **Modify / Extend** | `src/storage.rs` | Inline `#[cfg(test)] mod prop_tests`: `SYS-5` (`is_gvfs_mtp_path_with`), `SYS-6` (GIO URI helpers), `SYS-7` (`parse_gio_list_line`), `SYS-GAP-1` (`is_dos_reserved`/`clamp_and_trim_filename`). |
| **Modify / Extend** | `src/sync/device.rs` | Inline `#[cfg(test)] mod prop_tests`: `SYS-8` (`unescape_proc_mounts_field`), `SYS-9` (`compute_storage_gb`), `SYS-10` (`build_linux_udisks_unmount_command`, `build_macos_eject_command`, Windows root helpers). |
| **Auto-generated (only on failure)** | `proptest-regressions/` | Committed only for real failing seeds discovered & fixed. |

### 5.2 `Cargo.toml` Change Detail

Minimal diff in root `Cargo.toml` (between `[target."cfg(windows)".build-dependencies]` and `[profile.release]`):

```toml
[dev-dependencies]
proptest = { version = "1.6", default-features = false, features = ["std"] }
```

Notes:
- Zero changes to `[dependencies]`, `[features]`, `[[bin]]`, `[profile.*]`, or `wasm/Cargo.toml`.
- Zero `#[cfg(kani)]` lint entries needed under ADR-003 (unless user selects Option B in §6.3).
- Verify `proptest = "1.6"` (or latest `1.x` compatible with `rustc 1.100.1` and `edition = "2024"`) resolves cleanly with `cargo audit` (zero advisories).

### 5.3 CI, `release.yml`, `pages.yml` & Runtime Budget Impact

- **Existing workflow commands remain valid with zero YAML edits required:**
  - `ci.yml`:
    - `lint-and-format`: `cargo fmt -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` (checks new property tests too!).
    - `test` (Linux, macOS, Windows): `cargo test --locked --all-features --verbose`, `--lib --no-default-features`, `--no-default-features --features cli`, `--no-default-features --features gui --bin kfx-studio`.
    - `coverage`: `cargo llvm-cov --locked --no-report --all-features --workspace` (property tests naturally improve line coverage over the 60% floor!).
    - `build-and-docs`: `cargo build --locked --release --all-features --bins` and `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`.
    - `security-audit`: `cargo audit` (audits new `proptest` transitive deps in `Cargo.lock`).
    - `wasm-demo`: `scripts/build_wasm_demo.py --out-dir dist/web --validate` and `node --test tests/test_wasm_demo.mjs` — completely unaffected because `[dev-dependencies]` are not compiled for `kfx-converter-wasm`.
  - `release.yml`:
    - Uses `--locked` for clippy, tests, and cross-target release builds; committing updated `Cargo.lock` keeps every release job green.
  - `pages.yml`:
    - Only builds `wasm32-unknown-unknown`; unaffected.
- **Target runtime budget:** Total added `cargo test` wall-clock time across all new property tests: **< 5 seconds** in debug mode locally and **< 15 seconds** on slower Windows/macOS CI runners (well within the 25-minute job timeout in `ci.yml:68`).
- **Optional follow-up (not required in Phase 2):** Adding a weekly scheduled `PROPTEST_CASES=2048` step on Linux in `ci.yml` when `github.event_name == 'schedule'` (already configured at `ci.yml:8-9`) if deeper background exploration is desired later.

### 5.4 Security & Supply-Chain Constraints

- **No GitHub Actions workflow edits required**, preserving all existing commit-SHA-pinned actions in `.github/workflows/ci.yml` (e.g., `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1`, `dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca`, `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0`, `taiki-e/install-action@fe3acb53a98b62c772db35de75ce0e4595e7ca8c`, `actions/upload-artifact@cf430e030ddbb5b0abf93d22962f4752f3646cd9`, `actions/setup-node@8fccf151e3ba8038c300f83b40c8fd1e94f9c5ce`).
- **No secrets or tokens** are used or introduced; tests run strictly offline with synthetic in-memory data and `tempfile` directories.
- **Supply-chain hygiene:** Keep `proptest` minimal (`default-features = false, features = ["std"]`), commit `Cargo.lock`, and run `cargo audit` (if installed locally; mandatory in CI `security-audit` job) to verify zero CVEs.
- **Test safety / DoS hygiene:** Property generators must cap allocation sizes (e.g., Ion tree depth `<= 16`, ZIP payload sizes `<= 64 KiB`, CSS rule counts bounded) so tests cannot exhaust CI runner RAM or disk. Never run subprocesses in property loops (only test pure command *builders* such as `build_linux_udisks_unmount_command` / `build_macos_eject_command`).

---

## 6. Phased Execution Plan & Acceptance Criteria (Phase 2)

### 6.1 Implementation Sequence

1. **Step 2.1 — Dependency & Lockfile:** Add `proptest` to `[dev-dependencies]` in `Cargo.toml`, update `Cargo.lock`, confirm `wasm` demo build is unaffected.
2. **Step 2.2 — Kernels 1 & 2 (Ion, Container, Symbols, Packager, Validator, Media):** Implement `tests/prop_ion.rs`, `tests/prop_container.rs`, `tests/prop_packager_and_symbols.rs`, `src/packager/tests/prop_tests.rs`, `src/media.rs` prop tests.
3. **Step 2.3 — Kernel 3 (XHTML, Archive, Util, CSS, Dropcap):** Extend `src/epub/xhtml/tests.rs`, `src/epub/archive.rs`, `src/util.rs`, `src/ir_tests.rs`, and add `tests/prop_css_and_xhtml.rs`.
4. **Step 2.4 — Kernels 4 & 5 (Word Wise, Dictionary, KLLD, Storage, Sync):** Implement `tests/prop_word_wise.rs`, `tests/prop_sync_sanitize.rs`, extend `src/enhancements/word_wise_tests.rs`, `src/storage.rs`, and `src/sync/device.rs`.
5. **Step 2.5 — Gap Triage & QA Report:** Record results for all 7 subtle gaps (§4.6) in `docs/qa/qa-property-tests-and-invariants.md` (with minimal counterexamples if any real bugs surface). Do **not** silently alter production code inside the test PR without user approval.

### 6.2 Exact Verification Commands & Acceptance Criteria

Phase 2 passes only when **all** of the following pass cleanly (zero failures, zero warnings):

```bash
cargo fmt -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --all-features
cargo test --locked --lib --no-default-features
cargo test --locked --no-default-features --features cli
cargo test --locked --no-default-features --features gui --bin kfx-studio
RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features
```

Plus, if `wasm32-unknown-unknown` target / `node` are available locally:

```bash
cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown
```

And (optional, if `cargo-audit` is installed locally):

```bash
cargo audit
```

**Acceptance Criteria:**
- Every bug class in §3.1 has a corresponding deterministic test mapping back to its commit hash in doc comments.
- Every invariant in §4.1–§4.5 has an active exhaustive or `proptest` assertion (zero `#[ignore]` stubs, zero skipped tests without platform `#[cfg]`).
- All 7 subtle gaps in §4.6 are explicitly probed and documented in `docs/qa/qa-property-tests-and-invariants.md`.
- No production visibility widened (`pub`/`pub(crate)` unchanged except zero-risk `#[cfg(test)]` module declarations).
- Total added property-test runtime stays `< 5s` locally (`debug` profile, default `PROPTEST_CASES`).
- Zero changes to `wasm/` and zero uncommitted lockfile drift (`--locked` passes everywhere).

### 6.3 Approved Decisions (Locked by User)

1. **`proptest` feature set:** `proptest = { version = "1.6", default-features = false, features = ["std"] }` (minimal, cross-platform, no `fork` sandbox).
2. **Optional `#[cfg(kani)]` harnesses (`ADR-003`):** Deferred as blueprints only (no `#[cfg(kani)]` code or `unexpected_cfgs` entry in `Cargo.toml`).
3. **Handling real counterexamples from §4.6:** Probe and document current behavior without modifying production code in Phase 2; record any real counterexamples in `docs/qa/qa-property-tests-and-invariants.md` for a separate user-approved follow-up `fix:` commit.
4. **Borderline OPF title precedence (`8e89a1f`):** Out of scope for property tests.
