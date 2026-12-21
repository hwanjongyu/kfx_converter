# Technical Specification: Stage 3 — Zero-Install Browser Demo (WASM + GitHub Pages)

- **Status:** Proposed (Phase 1 Spec — Awaiting Approval)
- **Date:** 2026-12-21
- **Target Crate:** `kfx-converter` v`0.1.4` (`Cargo.toml`, Rust edition 2024) + new workspace member `wasm/` (`kfx-converter-wasm` v`0.1.4`)
- **Scope:** Core WASM compatibility gating, raw C-ABI `wasm32` bridge crate, vanilla zero-dependency web UI, pure-Python build script, Node.js v22 E2E test, CI + GitHub Pages workflows, and `README.md` updates. **Preserve `docs/RELEASE_RUNBOOK.md` untouched.**

---

## 1. Background & Verified Environment/Repository Facts

Every path, line number, registry signature, and GitHub Action SHA below was verified directly in the workspace, `~/.cargo/registry/src`, and `gh api`:

| Item | Verified Fact | Source |
| :--- | :--- | :--- |
| Toolchain installed | `wasm32-unknown-unknown` target, Node `v22.17.0`, Python `3.12.3`. No `wasm-pack`, `wasm-bindgen-cli`, or `npm` build dependencies needed. | Host probe |
| `getrandom 0.4.3` custom backend | Already in `Cargo.lock` (via `zip v9.8.2`). `custom.rs` declares `unsafe extern "Rust" { fn __getrandom_v03_custom(dest: *mut u8, len: usize) -> Result<(), Error>; }`. `error.rs` exposes `pub const UNEXPECTED: Error` (L53) and `pub const fn new_custom(n: u16) -> Error` (L153). | `~/.cargo/registry/src/.../getrandom-0.4.3/src/{backends/custom.rs,error.rs}` |
| `src/epub/mod.rs` OS usage | Only `std::fs::File` in `read_metadata_from_file` (L60–92) and `read_from_file_with_total_limit_and_warnings` (L116–132). Zero `SystemTime`. | `src/epub/mod.rs` L7, L61, L120 |
| `src/container.rs` OS usage | `KfxContainer.reader: File` (L62), `open()` (L67–341), `read_chunk()` (L344–459). Writer methods are already generic over `W: Write + Seek`. | `src/container.rs` L5, L62, L68 |
| `src/packager/core.rs` OS usage | `package()` (L158–257) is 100% pure (zero `std::fs`, `SystemTime`, `tempfile`, `storage`, `sdr_fs`, `pipeline`). Only `package_to_file()` (L138–155) uses `storage` and `tempfile`. | `src/packager/core.rs` L138–257 |
| Pure core modules | `ion.rs`, `css.rs`, `ir.rs`, `symbols.rs`, `media.rs`, `enhancements/cover.rs`, `validator/`, `epub/` (minus `File`), `packager/` (minus `package_to_file`). Zero hidden OS deps verified by grep. | Workspace grep |
| `src/util.rs` OS usage | `format_relative_time` (L426–442) uses `std::time::SystemTime`; `format_file_size` is pure. | `src/util.rs` L425–426 |
| Native-only modules | `pipeline`, `sdr_fs`, `storage`, `sync`, and inside `enhancements`: `dictionary`, `klld_extractor`, `sdr`, `word_wise`. | `src/lib.rs` L4–37, `src/enhancements/mod.rs` L1–14 |
| Workspace CI/release compatibility | `ci.yml` (L53, L93, L141) and `release.yml` (L57) run `--workspace --all-targets --all-features`. `release.yml` L41 filters `cargo metadata` with `select(.name == "kfx-converter")`, so adding `"wasm"` (`name = "kfx-converter-wasm"`) preserves existing behavior verbatim. | `.github/workflows/{ci,release}.yml` |
| Untracked doc to preserve | `docs/RELEASE_RUNBOOK.md` exists in working tree; leave untouched. | `git status --short` |

### Pinned GitHub Action SHAs (Strictly Preserved)

**Existing CI SHAs (`.github/workflows/ci.yml`):**
- `actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4`
- `dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca # stable`
- `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2`

**GitHub Pages SHAs (verified via `gh api`):**
- `actions/configure-pages@45bfe0192ca1faeb007ade9deae92b16b8254a0d # v6.0.0`
- `actions/upload-pages-artifact@184611a949513b20f61dfa428290541c8711cfdf # v5.0.1`
- `actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346 # v5.0.1`

*(Note: For Node.js in CI/Pages workflows, verify preinstalled `node --version` or query the exact 40-char commit SHA for `actions/setup-node` via `gh api` during Phase 2 — never invent or leave an unpinned tag.)*

---

## 2. Goals & Non-Goals

### Goals
1. Compile core EPUB → KFX conversion and KFX container inspection cleanly to `wasm32-unknown-unknown` with **zero new external crate dependencies** and **zero npm/bundler dependencies**.
2. Provide a zero-install, privacy-first browser demo hosted on GitHub Pages where all file processing occurs 100% locally in client memory (zero uploads, zero external CDN requests).
3. Support both **Convert EPUB → KFX** (`EBOK` / `PDOC`) and **Inspect `.kfx` Container** tabs in a clean, accessible, XSS-safe vanilla ES module web app.
4. Keep every existing native CLI, GUI, CI, and release command unchanged and passing (`--no-default-features`, `--features cli`, `--features gui`, `--all-features`).
5. Validate the real compiled `.wasm` end-to-end using Node.js v22 built-in `node:test` in both CI and pre-deploy GitHub Pages gates.

### Non-Goals (Out of Scope)
- Word Wise (`.kll` / SQLite / `rusqlite`) in the browser demo — remains native-only because Word Wise requires user-supplied `.klld` / `WWK1` dictionaries and SQLite compilation.
- Kindle USB/MTP device sync in the browser.
- Adding `wasm-bindgen`, `wasm-pack`, Vite, Webpack, TypeScript, or any `package.json` / `node_modules`.
- Modifying `docs/RELEASE_RUNBOOK.md`, CLI behavior, GUI behavior, or Stage 1/2 packaging scripts.

---

## 3. Architecture Overview & ADRs

```mermaid
flowchart LR
    U["User Browser (Drag & Drop .epub / .kfx)"] --> APP["web/app.js (textContent-only DOM)"]
    APP --> JS["web/kfx-wasm.js (ES Module + 64 KiB CSPRNG)"]
    JS -->|raw C ABI: wasm_alloc / wasm_convert_epub / wasm_inspect_kfx| WASM["kfx_converter_wasm.wasm"]
    WASM --> CORE["kfx-converter (default-features = false, wasm32)"]
    CORE --> EPUB["EpubReader::read_from_bytes_with_warnings"]
    CORE --> PKG["KfxPackager::package(&mut Cursor<Vec<u8>>)"]
    CORE --> CONT["KfxContainer::from_bytes"]
    JS -->|copied Uint8Array + parsed JSON| APP
```

### Architecture Decision Records (ADRs)

- **ADR-1 — Raw C-ABI `wasm32` exports vs. `wasm-bindgen` / `wasm-pack`:**
  - *Decision:* Export a minimal C ABI (`wasm_alloc`, `wasm_dealloc`, `wasm_convert_epub`, `wasm_inspect_kfx`, pointer/length getters) from `wasm/src/lib.rs` consumed by a tiny vanilla ES module (`web/kfx-wasm.js`).
  - *Why:* Requires zero extra Cargo crates, zero CLI codegen tool installation (`wasm-bindgen-cli` version drift), zero `npm` toolchain, and keeps the JS/WASM boundary auditable in ~150 lines.
- **ADR-2 — `getrandom 0.4` custom backend backed by `globalThis.crypto.getRandomValues`:**
  - *Decision:* Compile with `RUSTFLAGS='--cfg getrandom_backend="custom"'` and implement `__getrandom_v03_custom` calling `env.kfx_get_random_values(ptr, len) -> u32`, chunking requests in `65,536`-byte slices inside `kfx-wasm.js`.
  - *Why:* `getrandom 0.4.3` is already locked by `zip v9.8.2`; supplying the custom backend pulls zero new crates and satisfies Web Crypto's 64 KiB per-call limit identically in browsers and Node.js v22.
- **ADR-3 — `thread_local! + RefCell<WasmState>` vs. `static mut`:**
  - *Decision:* Store output/meta/error buffers in `thread_local!` `RefCell<WasmState>`.
  - *Why:* Eliminates `unsafe static mut` completely (sound under Rust 2024 edition lints and strict Clippy `-D warnings`).
- **ADR-4 — Cargo workspace `[workspace] members = [".", "wasm"]`:**
  - *Decision:* Add `wasm` as a member of the root Cargo workspace.
  - *Why:* Shares one `Cargo.lock` and lets existing `--workspace` CI checks automatically compile and run `wasm/src/lib.rs` unit tests natively on Linux, macOS, and Windows while building the `.wasm` cdylib cleanly with `-p kfx-converter-wasm --target wasm32-unknown-unknown`.
- **ADR-5 — Integer `content_type_code` (`0` = `EBOK`, `1` = `PDOC`) across the C ABI:**
  - *Decision:* Pass `u32` instead of a UTF-8 string slice for content type in `wasm_convert_epub`.
  - *Why:* Avoids extra WASM allocations/deallocations and pointer validation across the ABI boundary while validating strictly against `0 | 1`.
- **ADR-6 — `ContainerSource` internal enum vs. generic `KfxContainer<R>`:**
  - *Decision:* Keep `KfxContainer` non-generic by storing `reader: ContainerSource` (`#[cfg(not(target_arch = "wasm32"))] File(File)` | `Memory(Cursor<Vec<u8>>)`).
  - *Why:* Zero breaking API changes for existing callers (`KfxContainer` stays a concrete struct), while `open()`, `from_reader()`, and `from_bytes()` share one single `parse_from_source` parser.

---

## 4. Deliverable 1: Core Library WASM Readiness

### 4.1 `Cargo.toml`
- Add workspace block (preserving all existing `[package]`, `[lib]`, `[[bin]]`, `[features]`, and `[profile.release]` sections):
  ```toml
  [workspace]
  members = [".", "wasm"]
  ```
- Move `rusqlite` and `tempfile` from `[dependencies]` into `[target.'cfg(not(target_arch = "wasm32"))'.dependencies]`.
- Keep `clap`, `byteorder`, `thiserror`, `zip`, `quick-xml`, `sha1`, `image`, `gpui` unchanged (note `clap` and `gpui` are optional features, disabled when `default-features = false`).
- Keep `rusqlite` / `tempfile` in `[dev-dependencies]` ONLY if native tests need them (they are already covered by `target.'cfg(not(target_arch = "wasm32"))'.dependencies` on non-wasm32 test builds!).

### 4.2 `src/lib.rs` & `src/enhancements/mod.rs`
- Gate native-only modules & re-exports with `#[cfg(not(target_arch = "wasm32"))]`:
  - `src/lib.rs`: `pipeline`, `sdr_fs`, `storage`, `sync`, `ConversionOptions`, `ConversionPipeline`, `ConversionReport`, `PipelineError`, `conversion_log_path`, `KindleBookFile`, `KindleSync`, `SyncError`, `format_relative_time`, `WordWiseBuilder`, `WordWiseGloss`, `WordWisePacingConfig`.
  - `src/enhancements/mod.rs`: `dictionary`, `klld_extractor`, `sdr`, `word_wise` (and their `pub use` lines). Keep `cover` and its re-exports enabled on `wasm32`.
  - `src/util.rs`: gate `format_relative_time` (L426–442) and its `SystemTime` test with `#[cfg(not(target_arch = "wasm32"))]`.

### 4.3 `src/epub/mod.rs`
- Gate `use std::fs::File;` (L7) and file-path methods (`read_metadata_from_file`, `read_from_file`, `read_from_file_with_warnings`, `read_from_file_with_total_limit*`) with `#[cfg(not(target_arch = "wasm32"))]`.
- Add reader/byte entry points (available on ALL targets, including `wasm32`):
  - `pub fn read_from_reader_with_warnings<R: Read + Seek>(reader: R) -> Result<EpubReadOutcome, EpubError>`
  - `pub(crate) fn read_from_reader_with_total_limit_and_warnings<R: Read + Seek>(reader: R, max_total_bytes: u64) -> Result<EpubReadOutcome, EpubError>`
  - `pub fn read_from_bytes_with_warnings(bytes: &[u8]) -> Result<EpubReadOutcome, EpubError>` (wraps `Cursor::new(bytes)`)
- Refactor `read_from_file_with_total_limit_and_warnings` to open `BufReader::new(File::open(path)?)` and delegate directly to `read_from_reader_with_total_limit_and_warnings` (zero duplication).

### 4.4 `src/container.rs`
- Gate `use std::fs::File;` (L5) with `#[cfg(not(target_arch = "wasm32"))]`.
- Add private `ContainerSource`:
  ```rust
  #[derive(Debug)]
  enum ContainerSource {
      #[cfg(not(target_arch = "wasm32"))]
      File(File),
      Memory(std::io::Cursor<Vec<u8>>),
  }
  ```
  with private methods `len(&self) -> io::Result<u64>`, `seek(&mut self, pos: SeekFrom) -> io::Result<u64>`, `read_exact(&mut self, buf: &mut [u8]) -> io::Result<()>` (plus `read_u16`/`read_u32` via `Read + Seek` impl on `ContainerSource` so `byteorder::ReadBytesExt` works seamlessly!).
- Replace `reader: File` (L62) with `reader: ContainerSource`.
- Extract `fn parse_from_source(mut source: ContainerSource) -> Result<Self, ContainerError>` from existing `open()` body (L69–341).
- Gate `pub fn open<P: AsRef<Path>>(path: P)` with `#[cfg(not(target_arch = "wasm32"))]` delegating to `parse_from_source(ContainerSource::File(File::open(path)?))`.
- Add cross-target constructors:
  - `pub fn from_bytes(bytes: Vec<u8>) -> Result<Self, ContainerError>` (or `bytes: &[u8]` calling `.to_vec()` — prefer `bytes: &[u8]` for clean parity with `EpubReader::read_from_bytes_with_warnings`)
  - `pub fn from_reader<R: Read + Seek>(mut reader: R) -> Result<Self, ContainerError>` (reads into bounded `Vec<u8>`, rejecting inputs exceeding a safety limit such as `256 MiB`, then delegates to `from_bytes`).
- Ensure `read_chunk()` uses `self.reader` via `ContainerSource` seamlessly on both `File` and `Memory`.

### 4.5 `src/packager/core.rs`
- Gate `pub fn package_to_file` (L138–155) and any `std::fs`/`tempfile` imports solely used by it with `#[cfg(not(target_arch = "wasm32"))]`. `package()` (L158–257) remains available on all targets.

---

## 5. Deliverable 2: WASM Bridge Crate (`wasm/`)

### 5.1 `wasm/Cargo.toml`
```toml
[package]
name = "kfx-converter-wasm"
version = "0.1.4"
edition = "2024"
description = "WebAssembly bridge for kfx-converter browser demo"
authors = ["hwanjongyu"]

[lib]
name = "kfx_converter_wasm"
crate-type = ["cdylib", "rlib"]

[dependencies]
kfx-converter = { path = "..", default-features = false }

[target.'cfg(target_arch = "wasm32")'.dependencies]
getrandom = "0.4"
```

### 5.2 `wasm/src/lib.rs`
- **Pure Rust helpers (compiled & unit-tested natively AND on `wasm32`):**
  - `pub struct WasmConvertOutput { pub kfx_bytes: Vec<u8>, pub metadata_json: String }`
  - `pub fn escape_json_str(s: &str) -> String`: escapes `"`, `\`, `\b` (`\x08`), `\f` (`\x0c`), `\n`, `\r`, `\t`, and every other control char `< 0x20` as `\u00XX` (lowercase hex). Zero external JSON crate needed.
  - `pub fn convert_epub_bytes(epub_bytes: &[u8], content_type: ContentType) -> Result<WasmConvertOutput, String>`:
    1. Reject empty slice or slice exceeding `MAX_WASM_INPUT_BYTES` (`128 * 1024 * 1024`).
    2. `EpubReader::read_from_bytes_with_warnings(epub_bytes)` → `book.normalize()`.
    3. `KfxPackager::new_with_content_type(&book, content_type)` → `package(&mut Cursor::new(Vec::new()))`.
    4. Capture `asin`, `content_id`, `container_id`, `title`, `creators`, `language`, `sections_count`, `resources_count`, `warnings` (from both EPUB reader and packager), `byte_length`, and `chunk_count` (verified via `KfxContainer::from_bytes(&kfx_bytes)`).
    5. Serialize clean JSON string with `escape_json_str`.
  - `pub fn inspect_kfx_bytes(kfx_bytes: &[u8]) -> Result<String, String>`:
    1. Reject empty slice or slice exceeding `MAX_WASM_INPUT_BYTES`.
    2. `KfxContainer::from_bytes(kfx_bytes)`.
    3. Serialize header (`version`, `header_length`, `info_offset`, `info_length`, `total_chunks`, `byte_length`) and `chunks` array (`entity_id`, `chunk_type`, `type_name` via `symbol_name(c.chunk_type as u64).unwrap_or("unknown")`, `offset`, `length`) to JSON using `escape_json_str`.
- **Single-threaded buffer state:**
  ```rust
  #[derive(Default)]
  struct WasmState {
      result_buf: Vec<u8>,
      meta_buf: Vec<u8>,
      error_buf: Vec<u8>,
  }
  thread_local! {
      static STATE: RefCell<WasmState> = RefCell::new(WasmState::default());
  }
  ```
- **Raw C-ABI exports (`#[cfg(target_arch = "wasm32")]`, `#[unsafe(no_mangle)] pub extern "C"`):**
  - `wasm_alloc(len: usize) -> *mut u8` (returns null if `len == 0 || len > MAX_WASM_INPUT_BYTES`; uses `Layout::from_size_align(len, 1)`).
  - `wasm_dealloc(ptr: *mut u8, len: usize)` (no-op if `ptr.is_null() || len == 0`; matching `Layout::from_size_align(len, 1)`).
  - `wasm_convert_epub(epub_ptr: *const u8, epub_len: usize, content_type_code: u32) -> u32`:
    - Clears all 3 buffers at start.
    - Maps `0 => EBOK`, `1 => PDOC`, else sets `error_buf` and returns `1`.
    - Validates `!epub_ptr.is_null() && epub_len > 0 && epub_len <= MAX_WASM_INPUT_BYTES`.
    - On `Ok`: writes `kfx_bytes` → `result_buf`, `metadata_json` → `meta_buf`, returns `0`.
    - On `Err`: writes message → `error_buf`, returns `1`.
  - `wasm_inspect_kfx(kfx_ptr: *const u8, kfx_len: usize) -> u32`:
    - Clears all 3 buffers at start.
    - Validates `!kfx_ptr.is_null() && kfx_len > 0 && kfx_len <= MAX_WASM_INPUT_BYTES`.
    - On `Ok`: writes JSON → `meta_buf`, returns `0`.
    - On `Err`: writes message → `error_buf`, returns `1`.
  - Pointer/length getters (return `(*const u8)` / `usize` from `STATE` or `env!("CARGO_PKG_VERSION").as_bytes()`):
    - `wasm_result_ptr`, `wasm_result_len`
    - `wasm_meta_ptr`, `wasm_meta_len`
    - `wasm_error_ptr`, `wasm_error_len`
    - `wasm_version_ptr`, `wasm_version_len`
- **Custom `getrandom 0.4` backend (`#[cfg(target_arch = "wasm32")]`):**
  ```rust
  #[cfg(target_arch = "wasm32")]
  unsafe extern "C" {
      fn kfx_get_random_values(ptr: *mut u8, len: usize) -> u32;
  }

  #[cfg(target_arch = "wasm32")]
  #[unsafe(no_mangle)]
  pub unsafe extern "Rust" fn __getrandom_v03_custom(
      dest: *mut u8,
      len: usize,
  ) -> Result<(), getrandom::Error> {
      if len == 0 {
          return Ok(());
      }
      if dest.is_null() {
          return Err(getrandom::Error::UNEXPECTED);
      }
      let status = unsafe { kfx_get_random_values(dest, len) };
      if status == 0 {
          Ok(())
      } else {
          Err(getrandom::Error::UNEXPECTED)
      }
  }
  ```
- **Rust unit tests (`#[cfg(test)] mod tests`):**
  - `escape_json_str` covering quotes, backslashes, `\b`, `\f`, `\n`, `\r`, `\t`, `\x00`, `\x1f`.
  - `convert_epub_bytes` with minimal in-memory EPUB (`EBOK` and `PDOC`), verifying `CONT` magic and valid JSON metadata.
  - `inspect_kfx_bytes` round-trip matching `convert_epub_bytes` chunk counts.
  - Error cases: empty input, corrupt EPUB, corrupt KFX, DRM header (`\xeaDRM`).

---

## 6. Deliverable 3: Zero-Install Vanilla Web Demo (`web/`)

- **`web/index.html`:**
  - Strict CSP meta tag:
    `<meta http-equiv="Content-Security-Policy" content="default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self' data: blob:; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none';">`
  - Zero external CDN links, fonts, analytics, or third-party scripts.
  - Prominent privacy badge: **"100% Local in Your Browser — No Files Uploaded"**.
  - Two accessible tabs (`role="tablist"`):
    1. **Convert EPUB → KFX**: drag-and-drop zone + file picker (`.epub`), `EBOK` / `PDOC` selector, Convert button, progress/status banner, metadata & warnings panel, Download `.kfx` button, **"Inspect Output"** shortcut button.
    2. **Inspect `.kfx` Container**: drag-and-drop zone + file picker (`.kfx`), container header summary cards, filterable chunk table (filter by type name / entity ID).
  - Footer with Amazon/Kindle/KFX non-affiliation notice, personal DRM-free e-books disclaimer (not for KDP), and note that Word Wise (`.kll`) requires the native CLI/GUI/Calibre plugin.
- **`web/style.css`:** Clean, responsive layout using CSS custom properties and `prefers-color-scheme: dark` / light parity.
- **`web/kfx-wasm.js`:** Dual browser + Node.js v22 ES module:
  - `export async function loadKfxWasm({ wasmUrl = "./kfx_converter_wasm.wasm", wasmBytes = null } = {})`
  - Uses `wasmBytes` directly (Node.js / tests) or `fetch(wasmUrl)` + `WebAssembly.instantiateStreaming` with `arrayBuffer()` fallback (browser).
  - Imports `{ env: { kfx_get_random_values } }`:
    - Uses `globalThis.crypto.getRandomValues` in **`65,536`-byte chunks** (respecting Web Crypto's 64 KiB quota limit) with unsigned `>>> 0` pointer/length coercion and bounds check against `memory.buffer.byteLength`.
    - Returns `0` on success, `1` if Web Crypto is unavailable or throws.
  - Exposes:
    - `convertEpub(uint8Array, contentType = "EBOK")` → `{ kfxBytes: Uint8Array, metadata: Object }`
    - `inspectKfx(uint8Array)` → `Object`
    - `getVersion()` → `string`
  - Strict memory discipline: `try { ... } finally { wasm_dealloc(ptr, len); }` for every input allocation; immediately copies output/meta/error slices out of `memory.buffer` into fresh `Uint8Array`s before returning.
- **`web/app.js`:**
  - Strictly `document.createElement` + `textContent` (ZERO `innerHTML`, `outerHTML`, `insertAdjacentHTML`, `document.write`, or `eval`).
  - `100 MiB` soft client-side file size warning/guard before allocating into WASM.
  - Tracks and revokes previous `URL.createObjectURL(...)` handles on re-conversion or reset to prevent memory leaks.
  - Sanitizes downloaded output filename (strip path segments, replace unsafe chars, ensure `.kfx` extension).
- **`web/README.md`:** Local build, preview (`python3 -m http.server -d dist/web 8080`), test, and privacy architecture notes.

---

## 7. Deliverable 4: Build Script (`scripts/build_wasm_demo.py`)

Pure Python 3 stdlib, executable (`#!/usr/bin/env python3`).

- **CLI flags:**
  - `--out-dir <path>` (default `dist/web`)
  - `--skip-cargo` (skip `cargo build`, reuse `--wasm-path`)
  - `--wasm-path <path>` (default `target/wasm32-unknown-unknown/release/kfx_converter_wasm.wasm`)
  - `--validate` (verify output artifacts and WASM magic header)
- **Build invocation (when not `--skip-cargo`):**
  - Appends `--cfg getrandom_backend="custom"` to existing `RUSTFLAGS` (space-separated if non-empty) rather than clobbering user/CI flags.
  - Runs `cargo build --locked --release --target wasm32-unknown-unknown -p kfx-converter-wasm` (no `shell=True`).
- **Staging:**
  - Copies `web/*` (`index.html`, `style.css`, `app.js`, `kfx-wasm.js`, `README.md` optional), `kfx_converter_wasm.wasm`, and creates empty `.nojekyll` inside `--out-dir`.
- **`--validate` checks:**
  - Required files exist and are non-empty: `index.html`, `style.css`, `app.js`, `kfx-wasm.js`, `kfx_converter_wasm.wasm` (`.nojekyll` exists, allowed 0 bytes).
  - `kfx_converter_wasm.wasm` starts with exact 8-byte header `b"\x00asm\x01\x00\x00\x00"`.
  - Prints `.wasm` byte size summary.

---

## 8. Deliverable 5: Deterministic E2E Test (`tests/test_wasm_demo.mjs`)

Node.js v22 built-in `node:test` + `node:assert/strict` (zero `npm` dependencies).

- Resolves `WASM_PATH` env var (default `dist/web/kfx_converter_wasm.wasm`).
- Loads real compiled `.wasm` bytes via `fs.readFile` + `loadKfxWasm({ wasmBytes })`.
- Constructs a minimal valid uncompressed ZIP EPUB completely in memory (pure JS CRC-32 + local file headers + central directory + EOCD): `mimetype`, `META-INF/container.xml`, `OEBPS/content.opf`, `OEBPS/chapter1.xhtml`.
- Tests:
  1. `getVersion()` matches `Cargo.toml` `[package].version`.
  2. `convertEpub(epubBytes, "EBOK")` and `convertEpub(epubBytes, "PDOC")`: verifies `CONT` magic bytes (`0x43 0x4f 0x4e 0x54`), metadata JSON (`title`, `asin`, `container_id`, `chunk_count > 0`, `byte_length === kfxBytes.length`, `content_type`).
  3. `inspectKfx(kfxBytes)`: verifies `version === 2`, `chunks.length === total_chunks`, and non-empty `type_name` fields.
  4. Error propagation: corrupt EPUB bytes, corrupt KFX bytes, DRM magic bytes (`\xeaDRM`), empty buffers, and invalid `contentType` (`"INVALID"`).

---

## 9. Deliverable 6: Workflows & Documentation

### 9.1 `.github/workflows/ci.yml`
Add `wasm-demo` job (`if: github.event_name != 'schedule'`, `runs-on: ubuntu-24.04`, `timeout-minutes: 15`, `permissions: { contents: read }`):
1. `actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4` (`persist-credentials: false`).
2. `dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca # stable` with `targets: wasm32-unknown-unknown`.
3. `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0 # v2`.
4. Verify Node.js v22 is present (use preinstalled Node if `>=22`, otherwise in Phase 2 pin `actions/setup-node` to its exact verified 40-char SHA from `gh api`).
5. `python3 scripts/build_wasm_demo.py --out-dir dist/web --validate`.
6. `WASM_PATH=dist/web/kfx_converter_wasm.wasm node --test tests/test_wasm_demo.mjs`.

### 9.2 `.github/workflows/pages.yml` (new)
- Triggers:
  - `push` to `main` with `paths`: `src/**`, `wasm/**`, `web/**`, `Cargo.toml`, `Cargo.lock`, `scripts/build_wasm_demo.py`, `tests/test_wasm_demo.mjs`, `.github/workflows/pages.yml`.
  - `workflow_dispatch`.
- `permissions: { contents: read, pages: write, id-token: write }`.
- `concurrency: { group: "pages", cancel-in-progress: false }`.
- Jobs:
  - `build`: checkout (`persist-credentials: false`), Rust toolchain (`targets: wasm32-unknown-unknown`), Rust cache, build & validate (`python3 scripts/build_wasm_demo.py --out-dir dist/web --validate`), run E2E gate (`WASM_PATH=dist/web/kfx_converter_wasm.wasm node --test tests/test_wasm_demo.mjs`), `actions/configure-pages@45bfe0192ca1faeb007ade9deae92b16b8254a0d # v6.0.0`, `actions/upload-pages-artifact@184611a949513b20f61dfa428290541c8711cfdf # v5.0.1` (`path: dist/web`).
  - `deploy`: `needs: build`, `environment: { name: github-pages, url: ${{ steps.deployment.outputs.page_url }} }`, `actions/deploy-pages@368f82528645a54fb793d4d04e342629a3f51346 # v5.0.1`.

### 9.3 `README.md`
- Add `### Zero-Install Browser Demo (WebAssembly)` under `## 🚀 Installation & Building` (linking to `web/README.md` and explaining 100% local processing + no Word Wise / sync in browser).
- Update `## 📦 Project Structure` with `wasm/`, `web/`, `scripts/build_wasm_demo.py`, `tests/test_wasm_demo.mjs`, and `.github/workflows/pages.yml`.

---

## 10. Security Checklist

- [ ] **Zero server uploads / zero external CDN requests** (enforced by CSP `default-src 'self'`, `'wasm-unsafe-eval'` only for WASM).
- [ ] **Zero XSS sinks:** `web/app.js` uses strictly `textContent` / `createElement` (no `innerHTML`, `outerHTML`, `insertAdjacentHTML`).
- [ ] **CSPRNG safety:** `crypto.getRandomValues` chunked in `<= 65,536`-byte slices with bounds checks against `memory.buffer.byteLength`.
- [ ] **WASM ABI memory safety:** null/zero-len/max-size guards (`MAX_WASM_INPUT_BYTES = 128 MiB`), matching `Layout::from_size_align(len, 1)` on alloc/dealloc, `try/finally` deallocation in JS, immediate copy-out of result buffers, `thread_local! + RefCell` (no `static mut`).
- [ ] **No unpinned GitHub Actions** and no direct `${{ ... }}` interpolation in `run:` scripts; `persist-credentials: false` on every checkout; least-privilege permissions (`pages: write` / `id-token: write` scoped strictly to `pages.yml`).
- [ ] **No `innerHTML` or unsafe shell execution** in `build_wasm_demo.py`.

---

## 11. Acceptance Criteria & Verification Plan

| # | Criterion | Verification Method |
| :-: | :--- | :--- |
| 1 | `python3 scripts/build_wasm_demo.py --out-dir dist/web --validate` compiles `kfx_converter_wasm.wasm` with zero errors and valid `\x00asm\x01\x00\x00\x00` header | Build script run |
| 2 | `WASM_PATH=dist/web/kfx_converter_wasm.wasm node --test tests/test_wasm_demo.mjs` passes (EBOK/PDOC conversion, inspect round-trip, version parity, error paths) | Node v22 E2E test |
| 3 | Native workspace tests & strict Clippy pass across all feature sets (`--no-default-features`, `--features cli`, `--all-features`) | `cargo test --locked --workspace --all-features` && `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` |
| 4 | `web/app.js` contains zero XSS sinks and `web/index.html` contains zero external URLs | Static grep check |
| 5 | `ci.yml` and `pages.yml` parse as valid YAML with exact pinned 40-char SHAs | YAML parse + diff audit |
| 6 | `docs/RELEASE_RUNBOOK.md` remains completely untouched | `git status` check |
