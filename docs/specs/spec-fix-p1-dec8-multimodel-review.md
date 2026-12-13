# Technical Specification: Dec 8 Multi-Model Review — P1 High Remediation (`P1-1` through `P1-8`)

- **Document ID:** `docs/specs/spec-fix-p1-dec8-multimodel-review.md`
- **Source Audit:** [`docs/multi_model_review_report_2026-12-08.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/multi_model_review_report_2026-12-08.md) (audited commit `e6539b8`)
- **Target Crate:** `kfx-converter` (`Cargo.toml` — Rust 2024 Edition, binaries `kfx-conv` [`cli`] and `kfx-studio` [`gui`])
- **Status:** Phase 1 Specification (Pending Approval)
- **Scope:** Complete architectural and implementation specification for all 8 `P1 High` findings (`P1-1` through `P1-8`).

---

## 1. Executive Summary & Cross-Cutting Constraints

### Overview Matrix

| ID | Affected Files | Primary Defect | Summary of Remediation |
| :--- | :--- | :--- | :--- |
| **P1-1** | `src/storage.rs`, `src/enhancements/sdr.rs` | Substring `is_mtp_path` (`"/gvfs/mtp:"`) lets arbitrary local paths bypass symlink checks, `.kll` purges, and `ensure_non_symlink_dir` via `gio mkdir` fallback | Anchor `is_mtp_path` strictly to `is_gio_uri` or verified Linux GVFS mounts (`/run/user/<uid>/gvfs/mtp:` / `$XDG_RUNTIME_DIR/gvfs/mtp:`); never fall back to `gio mkdir` on symlink rejection or non-GVFS paths |
| **P1-2** | `src/storage.rs`, `src/sync/catalog.rs`, `src/sync/transfer.rs`, `src/sdr_fs.rs` | `transfer.rs` and `sdr.rs` construct `mtp://`/`gio://` URIs with raw `Path::join`, breaking on `#`, `?`, `%`, spaces, and non-ASCII characters | Share `encode_gio_uri_segment`, `validate_gio_uri_*`, and new `join_path_or_gio_uri` / `join_path_or_gio_uri_segments` in `src/storage.rs`; route all GIO URI joins through them |
| **P1-3** | `src/epub/archive.rs`, `src/epub/nav.rs`, `src/epub/mod.rs` | `read_entry_bytes` / `read_bounded_stream` trusts header `entry.compressed_size()` for `MAX_COMPRESSION_RATIO` and `DecompressionBudget::charge_compressed` | Wrap `ZipArchive` readers with `CountingReader<R>` via `open_counted_zip_archive` and meter actual compressed stream bytes consumed per chunk in `read_bounded_stream` |
| **P1-4** | `src/storage.rs`, `src/sync/transfer.rs`, `src/sync/catalog.rs` | Path-based Windows `set_readonly_non_symlink`, path-based `write_bytes_local_safe`, unjailed `allowed_root: None` parent check, and `std::fs::remove_dir_all` TOCTOU | Use handle-based Win32 `CreateFileW` (`FILE_FLAG_OPEN_REPARSE_POINT`) + `FileBasicInfo` on Windows; `openat`/`O_NOFOLLOW`/`renameat` dir-fd anchoring on Unix; full ancestor check + `remove_dir_all_non_symlink` in `catalog.rs` |
| **P1-5** | `src/util.rs`, `src/css.rs`, `src/epub/mod.rs` | Bidirectional module cycle `css` ↔ `epub` via `crate::epub::unescape_attr_value` | Move XML/HTML unescaping helpers into Level-0 `src/util.rs`; update `src/css.rs` to call `crate::util::unescape_attr_value`; re-export in `src/epub/mod.rs` |
| **P1-6** | `src/lib.rs`, `src/media.rs`, `src/sdr_fs.rs`, `src/enhancements/`, `src/packager/`, `src/validator/`, `src/sync/`, `src/pipeline.rs` | Core `packager`/`validator`/`sync` depend upward/horizontally on `enhancements`, and `pipeline.rs` reaches into `sync::transfer` | Extract `src/media.rs` (`CoverOptimizer`, `CoverError`, constants) and `src/sdr_fs.rs` (sidecar planning/deployment), preserve `enhancements` re-exports, and expose `KindleSync::expected_sync_sdr_dir` |
| **P1-7** | `.github/workflows/release.yml` | `--all-features --bins` stamps Windows `kfx-conv.exe` with `kfx-studio`'s GUI `FileDescription` | Split release workflow into `--no-default-features --features cli --bin kfx-conv` and `--no-default-features --features gui --bin kfx-studio` |
| **P1-8** | `src/packager/core.rs`, `src/packager/symbols.rs`, `docs/WORD_WISE.md` | `resolve_asin` docstrings and `docs/WORD_WISE.md` §7.1 contradict `asin = content_id.clone()` in `packager/core.rs` | Keep `asin = content_id.clone()` (lockscreen & Calibre requirement), document `resolve_asin`'s legacy/alias role in `symbols.rs`, and align `docs/WORD_WISE.md` §7.1 |

### Binding Cross-Cutting Guardrails

1. **Zero New External Crates:** `Cargo.toml` and `Cargo.lock` MUST remain untouched (no new dependencies; Windows handle hardening uses direct `#[link(name = "kernel32")] unsafe extern "system"` FFI matching `src/sync/device.rs`).
2. **Strict Dependency Direction (Acyclic Module DAG):**
   - **Level 0:** `util`, `storage` (depend only on `std`, `quick_xml` in `util`, `tempfile`/`libc` in `storage`).
   - **Level 1:** `media` (`image`, `thiserror`), `sdr_fs` (`storage`, `libc`), `css` (`util`, `quick_xml`), `ion`, `container`, `symbols`, `ir`.
   - **Level 2:** `epub` (`css`, `ir`, `util`), `packager` (`container`, `ion`, `ir`, `media`, `symbols`, `util`), `validator` (`container`, `ion`, `ir`, `media`, `symbols`), `sync` (`storage`, `sdr_fs`, `util`), `enhancements` (`ir`, `media`, `sdr_fs`, `storage`, `rusqlite`).
   - **Level 3:** `pipeline` (`epub`, `packager`, `validator`, `enhancements`, `sync`, `media`, `storage`).
   - **Level 4:** `main.rs` (`cli`) and `ui/` (`gui`).
3. **Public API & Wire-Format Compatibility:** All public crate exports (`kfx_converter::*`, `enhancements::*`, `packager::*`, `epub::*`, `sync::*`) and KFX binary output (`$490`, `$164`, `$417`, sidecars) remain backward-compatible.
4. **USB Gadget Safety:** Preserve the no-per-file-`fsync`/`fdatasync` rule in `src/storage.rs` and `src/sync/transfer.rs` so Kindle `fsg` USB mass-storage never stalls on `SYNCHRONIZE CACHE`.

---

## 2. P1-1: Tighten `is_mtp_path` Heuristic & `ensure_dir_exists_safe` Fallback

### 2.1 Root Cause & Inspected Locations

- [`src/storage.rs#L20-L31`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L20-L31): `is_mtp_path` evaluates `is_gio_uri(path) || path.to_string_lossy().contains("/gvfs/mtp:")`. Any local path containing `"/gvfs/mtp:"` anywhere (e.g., `/tmp/attacker/gvfs/mtp:evil/documents`) is classified as MTP, causing:
  - [`src/sync/transfer.rs#L73,L142,L213,L244,L278`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L73-L278) to skip `reject_symlink_ancestors_under` and read-only mount probes;
  - [`src/enhancements/sdr.rs#L309`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L309) to skip stale `.kll` purging;
  - [`src/storage.rs#L603-L609`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L603-L609) (`ensure_dir_exists_safe`) to fall back to `run_gio_mkdir_with_timeout` whenever `ensure_non_symlink_dir` returns any error other than `PermissionDenied` (including `AlreadyExists` when a regular file blocks creation).
- **Existing Test Coupling Inspected:**
  - [`src/storage.rs#L851-L864`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L851-L864) (`test_is_mtp_path_unified_schemes`) runs on **all** OSes (no `#[cfg(unix)]`) and hardcodes `"/run/user/1000/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents"`.
  - [`src/enhancements/sdr.rs#L668-L676`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L668-L676) (`test_plan_sidecar_targets_case_insensitive_deduplication`) calls `is_case_insensitive_target` on `"/run/user/1000/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents/Book.sdr"`. On Linux CI runners (where `geteuid()` is typically `1001`, not `1000`), checking `uid == geteuid()` without updating these hardcoded UID `1000` test strings would fail on Linux CI and non-Unix runners.

### 2.2 Detailed Design (`src/storage.rs`)

1. **Add Pure GVFS Mount Verifier `is_gvfs_mtp_path_with` and Platform Wrapper `is_gvfs_mtp_path`:**
   ```rust
   fn is_gvfs_mtp_path_with(
       path: &Path,
       uid: u32,
       xdg_runtime_dir: Option<&std::ffi::OsStr>,
   ) -> bool {
       if path
           .components()
           .any(|c| matches!(c, Component::ParentDir))
       {
           return false;
       }

       let mut bases = Vec::with_capacity(2);
       if let Some(rt) = xdg_runtime_dir.filter(|v| !v.is_empty()) {
           let rt_path = Path::new(rt);
           if rt_path.is_absolute()
               && !rt_path
                   .components()
                   .any(|c| matches!(c, Component::ParentDir))
           {
               bases.push(rt_path.join("gvfs"));
           }
       }
       let run_user_gvfs = PathBuf::from(format!("/run/user/{uid}/gvfs"));
       if !bases.iter().any(|b| b == &run_user_gvfs) {
           bases.push(run_user_gvfs);
       }

       bases.into_iter().any(|gvfs_base| {
           let Ok(rel) = path.strip_prefix(&gvfs_base) else {
               return false;
           };
           let Some(Component::Normal(mount)) = rel.components().next() else {
               return false;
           };
           let mount_str = mount.to_string_lossy();
           mount_str.starts_with("mtp:") && mount_str.len() > "mtp:".len()
       })
   }

   fn is_gvfs_mtp_path(path: &Path) -> bool {
       #[cfg(unix)]
       {
           // SAFETY: `libc::geteuid` has no side effects and takes no pointer arguments.
           let uid = unsafe { libc::geteuid() } as u32;
           let xdg = std::env::var_os("XDG_RUNTIME_DIR");
           is_gvfs_mtp_path_with(path, uid, xdg.as_deref())
       }
       #[cfg(not(unix))]
       {
           let _ = path;
           false
       }
   }

   pub(crate) fn is_mtp_path(path: &Path) -> bool {
       is_gio_uri(path) || is_gvfs_mtp_path(path)
   }
   ```
   - **Why component-level `strip_prefix` + `ParentDir` rejection:**
     - Prevents arbitrary substring spoofing (`/tmp/evil/gvfs/mtp:host=foo/documents` → `false`).
     - Prevents UID spoofing (`/run/user/9999/gvfs/mtp:...` when `euid != 9999` → `false`).
     - Prevents `..` escape (`/run/user/1000/gvfs/mtp:host=x/../../../tmp/evil` → `false`).
     - Requires a non-empty mount name after `mtp:` (rejects bare `/run/user/1000/gvfs/mtp:`).
     - Mirrors [`src/sync/device.rs#L1072-L1088`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1072-L1088) (`gvfs_candidate_dirs`) for `$XDG_RUNTIME_DIR/gvfs` when `XDG_RUNTIME_DIR` is non-empty, absolute, and `..`-free.

2. **Harden `ensure_dir_exists_safe` (`src/storage.rs:599-610`):**
   ```rust
   pub(crate) fn ensure_dir_exists_safe(dir: &Path) -> io::Result<()> {
       if is_gio_uri(dir) {
           let dir_str = dir.to_str().ok_or_else(|| {
               io::Error::new(
                   io::ErrorKind::InvalidInput,
                   format!("GIO URI {:?} is not valid UTF-8", dir),
               )
           })?;
           validate_gio_uri_prefix(dir_str, true)?;
           return run_gio_mkdir_with_timeout(dir, Duration::from_secs(15));
       }
       match ensure_non_symlink_dir(dir) {
           Ok(()) => Ok(()),
           Err(err)
               if is_gvfs_mtp_path(dir)
                   && !matches!(
                       err.kind(),
                       io::ErrorKind::PermissionDenied | io::ErrorKind::AlreadyExists
                   ) =>
           {
               run_gio_mkdir_with_timeout(dir, Duration::from_secs(15))
           }
           Err(err) => Err(err),
       }
   }
   ```
   - **Guarantees:**
     - Symlink rejections (`PermissionDenied`) and regular-file collisions (`AlreadyExists`) NEVER fall back to `gio mkdir`.
     - Local non-GVFS paths NEVER fall back to `gio mkdir` under any error condition.
     - Explicit `mtp://`/`gio://` URIs are validated with `validate_gio_uri_prefix(dir_str, true)` before spawning `gio`.

3. **Test Adjustments for Real UID & Cross-Platform CI:**
   - Update [`src/storage.rs#L851-L864`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L851-L864) (`test_is_mtp_path_unified_schemes`):
     - Keep `mtp://...`, `gio://...`, and `/media/user/Kindle/documents` assertions cross-platform, and assert `is_mtp_path(Path::new("/tmp/evil/gvfs/mtp:host=Amazon_Kindle/documents")) == false`.
     - Gate the live `is_mtp_path` GVFS assertion under `#[cfg(unix)]` using `unsafe { libc::geteuid() }`, and directly unit-test `is_gvfs_mtp_path_with` cross-platform for: matching UID `1000`, mismatched UID `1001`, valid `$XDG_RUNTIME_DIR/gvfs/mtp:...`, empty/relative `XDG_RUNTIME_DIR`, `..` traversal rejection, and arbitrary `/gvfs/mtp:` prefix rejection.
   - Update [`src/enhancements/sdr.rs#L668-L670`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L668-L670) (and after P1-6, [`src/sdr_fs.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs)):
     - On `#[cfg(unix)]`, construct `/run/user/{uid}/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents/Book.sdr` using `libc::geteuid()`, and assert that `/tmp/fake/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents/Book.sdr` is NOT classified as MTP (`is_mtp_path == false`).

---

## 3. P1-2: Percent-Encode `mtp://` / `gio://` URI Segments Instead of Raw `Path::join`

### 3.1 Root Cause & Inspected Locations

- [`src/sync/catalog.rs#L69-L92`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L69-L92) and [`#L447-L527`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L447-L527) implement `encode_gio_uri_segment`, `validate_gio_uri_segment_raw`, and `validate_gio_uri_prefix`, but keep them private to `catalog.rs`.
- [`src/sync/transfer.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs) joins segments onto `device_root` / `docs_dir` / `thumb_dir` using raw `Path::join`:
  - `expected_sync_sdr_dir` (`#L86,L96`),
  - `sync_to_device` (`#L114,L201-L202,L230-L237,L259`).
  - Furthermore, lines `225-237` call `std::fs::symlink_metadata` (`is_real_dir`) on `.system` and `system`, which always fails for `mtp://` URIs, causing `thumb_dirs` to fall back to `device_root.join("system").join("thumbnails")` + `device_root.join("amazon-cover-bug")` unencoded.
- [`src/enhancements/sdr.rs#L225-L251`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L225-L251) (`plan_sidecar_targets`) uses `sdr_dir.join(...)` for `.kll`, `cover.jpg`, and `thumbnail_*.jpg`.
- Unencoded `#`, `?`, `%`, spaces, or non-ASCII bytes in `mtp://` URIs cause `gio` to parse `#...` as a URI fragment, `?` as a query string, or `%` as an invalid escape.

### 3.2 Detailed Design

1. **Move Shared GIO URI Helpers to Level-0 `src/storage.rs`:**
   Move verbatim (upgraded to `pub(crate)`) from `src/sync/catalog.rs`:
   - `pub(crate) fn encode_gio_uri_segment(segment: &str) -> io::Result<String>`
   - `pub(crate) fn validate_gio_uri_segment_raw(seg: &str) -> io::Result<()>`
   - `pub(crate) fn validate_gio_uri_prefix(uri: &str, require_path_segments: bool) -> io::Result<()>`
   Update `src/sync/catalog.rs` to import them from `crate::storage`.

2. **Add Unified Path/URI Joiners in `src/storage.rs`:**
   ```rust
   /// Joins a single validated path segment onto either a local filesystem `Path`
   /// or a `mtp://` / `gio://` URI (percent-encoding the segment for GIO).
   pub(crate) fn join_path_or_gio_uri(base: &Path, segment: &str) -> io::Result<PathBuf> {
       if is_gio_uri(base) {
           let base_str = base.to_str().ok_or_else(|| {
               io::Error::new(
                   io::ErrorKind::InvalidInput,
                   format!("GIO URI {:?} is not valid UTF-8", base),
               )
           })?;
           validate_gio_uri_prefix(base_str, false)?;
           let encoded = encode_gio_uri_segment(segment)?;
           let base_trimmed = base_str.trim_end_matches('/');
           Ok(PathBuf::from(format!("{base_trimmed}/{encoded}")))
       } else {
           if segment.is_empty()
               || segment == "."
               || segment == ".."
               || segment.contains('/')
               || segment.contains('\\')
               || segment.contains('\0')
           {
               return Err(io::Error::new(
                   io::ErrorKind::InvalidInput,
                   format!("Invalid path segment {:?}", segment),
               ));
           }
           Ok(base.join(segment))
       }
   }

   /// Folds multiple single segments through `join_path_or_gio_uri`.
   pub(crate) fn join_path_or_gio_uri_segments(
       base: &Path,
       segments: &[&str],
   ) -> io::Result<PathBuf> {
       let mut cur = base.to_path_buf();
       for seg in segments {
           cur = join_path_or_gio_uri(&cur, seg)?;
       }
       Ok(cur)
   }
   ```
   - **Note on `Path::starts_with` and `.with_extension("sdr")`:**
     - `PathBuf::from("mtp://Kindle/documents/Book%20%231.kfx").starts_with(Path::new("mtp://Kindle/documents"))` compares slash-delimited components (`["mtp:", "Kindle", "documents", ...]`) and evaluates to `true`.
     - `.with_extension("sdr")` replaces `.kfx` with `.sdr` while preserving percent-encoding of the stem.
     - `validate_gio_uri_prefix(base_str, false)` rejects any pre-existing `#`, `?`, `\`, NUL, control chars, or `..` traversal in `base` before appending.

3. **Update All Callers in `src/sync/transfer.rs`:**
   - `resolve_in_place_kfx_under_docs` (`#L48-L77`): return `None` immediately when `is_gio_uri(docs_dir)` (avoids `symlink_metadata`/`canonicalize` syscalls on virtual URIs).
   - `expected_sync_sdr_dir` (`#L81-L97`):
     - Compute `docs_dir = join_path_or_gio_uri(device_root, "documents").unwrap_or_else(|_| device_root.join("documents"))`.
     - Return `join_path_or_gio_uri(&docs_dir, &format!("{safe_title}.sdr")).unwrap_or_else(|_| docs_dir.join(format!("{safe_title}.sdr")))`.
   - `sync_to_device` (`#L114-L269`):
     - `let docs_dir = join_path_or_gio_uri(device_root, "documents").map_err(|e| SyncError::SecurityViolation(e.to_string()))?;`
     - `dest_kfx_path` and `sdr_dir`: join `&kfx_filename` and `format!("{}.sdr", safe_title)` via `join_path_or_gio_uri(&docs_dir, ...)`.
     - Thumbnail directory discovery (`#L225-L238`):
       - Define `dir_exists_safe(p: &Path) -> bool`: if `is_gio_uri(p)`, call `run_gio_info_with_timeout(p, Duration::from_secs(10)).is_ok()`; else `std::fs::symlink_metadata(p).is_ok_and(|m| !m.file_type().is_symlink() && m.file_type().is_dir())`.
       - Probe `join_path_or_gio_uri(device_root, ".system")` and `join_path_or_gio_uri(device_root, "system")` via `dir_exists_safe`.
       - Construct thumbnail targets via `join_path_or_gio_uri_segments(device_root, &[".system", "thumbnails"])`, `join_path_or_gio_uri_segments(device_root, &["system", "thumbnails"])`, and `join_path_or_gio_uri(device_root, "amazon-cover-bug")`.
       - Construct each thumbnail file path (`#L259`) via `join_path_or_gio_uri(&thumb_dir, name)`.

4. **Update `plan_sidecar_targets` (`src/sdr_fs.rs`, extracted from `src/enhancements/sdr.rs`):**
   - Change `plan_sidecar_targets` to return `io::Result<Vec<SdrSidecarTarget<'a>>>`.
   - Replace all `sdr_dir.join(...)` calls (`LanguageLayer.{tag}.{id}.kll`, `cover.jpg`, `thumbnail_{id}_{cde}_portrait.jpg`, `thumbnail_{id}_portrait.jpg`) with `join_path_or_gio_uri(sdr_dir, &filename)?`.
   - Update `clean_stale_sdr_files_unlocked` (`src/sync/catalog.rs:978`) to construct `.pagination.cache` via `join_path_or_gio_uri(Path::new(&child_uri), ".pagination.cache")`.

---

## 4. P1-3: Measure Actual Compressed Stream Bytes in ZIP Decompression Accounting

### 4.1 Root Cause & Inspected Locations

- [`src/epub/archive.rs#L76-L147`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L76-L147): `read_entry_bytes` reads `let compressed = entry.compressed_size();` from the ZIP header and passes it to `read_bounded_stream`, which calls `budget.charge_compressed(compressed)` upfront.
- A malicious EPUB can spoof `compressed_size` in ZIP central/local headers:
  - Setting `compressed_size = 50_000_000` on a 100-byte deflate bomb inflates `budget.total_compressed`, defeating both per-entry `MAX_COMPRESSION_RATIO` (`100.0`) and `DecompressionBudget::charge` aggregate ratio checks (`MIN_AGGREGATE_RATIO_CHECK_BYTES = 1 MiB`).
  - Conversely, setting `compressed_size = 0` on a valid stored/deflated entry triggers false-positive rejection above `64 KiB`.

### 4.2 Detailed Design (`src/epub/archive.rs`, `src/epub/nav.rs`, `src/epub/mod.rs`)

1. **Add `CountingReader<R>` and `open_counted_zip_archive` in `src/epub/archive.rs`:**
   ```rust
   use std::io::{Read, Seek, SeekFrom};
   use std::sync::Arc;
   use std::sync::atomic::{AtomicU64, Ordering};

   /// Transparent `Read + Seek` adapter that counts actual bytes pulled via `Read::read`
   /// into a shared atomic counter (ignoring `Seek` offsets).
   pub(crate) struct CountingReader<R> {
       inner: R,
       bytes_read: Arc<AtomicU64>,
   }

   impl<R> CountingReader<R> {
       pub(crate) fn new(inner: R, bytes_read: Arc<AtomicU64>) -> Self {
           Self { inner, bytes_read }
       }
   }

   impl<R: Read> Read for CountingReader<R> {
       fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
           let n = self.inner.read(buf)?;
           self.bytes_read.fetch_add(n as u64, Ordering::Relaxed);
           Ok(n)
       }
   }

   impl<R: Seek> Seek for CountingReader<R> {
       fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
           self.inner.seek(pos)
       }
   }

   pub(crate) fn open_counted_zip_archive<R: Read + Seek>(
       reader: R,
   ) -> Result<(ZipArchive<CountingReader<R>>, Arc<AtomicU64>), EpubError> {
       let bytes_read = Arc::new(AtomicU64::new(0));
       let counting = CountingReader::new(reader, Arc::clone(&bytes_read));
       let archive = ZipArchive::new(counting)?;
       Ok((archive, bytes_read))
   }
   ```
   - **Why `CountingReader` wraps `BufReader<File>` (and not `File` directly):** `ZipFile`'s `DeflateDecoder` / `Stored` reader calls `CountingReader::read` directly for the exact compressed bytes consumed from the entry slice, whereas `BufReader`'s 8 KiB OS syscall refill stays beneath `CountingReader`. Thus `bytes_read` advances by the true compressed payload bytes consumed, never by OS buffer alignment padding.
   - **Why `Seek` does NOT increment `bytes_read`:** `ZipArchive::by_index` seeks between central directory and local headers; only `Read::read` calls count toward stream consumption.

2. **Live Per-Chunk Stream Accounting in `read_bounded_stream` (`src/epub/archive.rs`):**
   Add `stream_counter: Option<&AtomicU64>` to `read_bounded_stream` and expose `pub(crate) fn read_entry_bytes_counted` / `read_entry_string_counted` / `read_entry_string_lossy_fallback_counted` (while preserving `pub fn read_entry_bytes` / `read_entry_string` / `read_entry_string_lossy_fallback` with `None` for external compatibility):
   ```rust
   fn read_bounded_stream<R: Read>(
       reader: &mut R,
       entry_name: &str,
       declared_size: u64,
       fallback_compressed: u64,
       max_entry_bytes: u64,
       budget: &mut DecompressionBudget,
       stream_counter: Option<&AtomicU64>,
   ) -> Result<Vec<u8>, EpubError> {
       if stream_counter.is_none() {
           budget.charge_compressed(fallback_compressed);
       }
       let mut prev_stream_bytes = stream_counter
           .map(|c| c.load(Ordering::Relaxed))
           .unwrap_or(0);
       let mut entry_compressed: u64 = if stream_counter.is_some() {
           0
       } else {
           fallback_compressed
       };

       let mut out = Vec::with_capacity(declared_size.min(max_entry_bytes).min(64 * 1024) as usize);
       let mut entry_read: u64 = 0;
       let mut buf = [0u8; 64 * 1024];

       loop {
           match reader.read(&mut buf) {
               Ok(0) => {
                   if let Some(counter) = stream_counter {
                       let now = counter.load(Ordering::Relaxed);
                       let delta = now.saturating_sub(prev_stream_bytes);
                       prev_stream_bytes = now;
                       entry_compressed = entry_compressed.saturating_add(delta);
                       budget.charge_compressed(delta);
                   }
                   break;
               }
               Ok(n) => {
                   if let Some(counter) = stream_counter {
                       let now = counter.load(Ordering::Relaxed);
                       let delta = now.saturating_sub(prev_stream_bytes);
                       prev_stream_bytes = now;
                       entry_compressed = entry_compressed.saturating_add(delta);
                       budget.charge_compressed(delta);
                   }
                   entry_read = entry_read.checked_add(n as u64).ok_or_else(|| {
                       EpubError::Security(format!(
                           "Member '{}' decompressed size overflows u64",
                           entry_name
                       ))
                   })?;
                   if entry_read > max_entry_bytes {
                       return Err(EpubError::Security(format!(
                           "Member '{}' exceeds {} byte entry limit",
                           entry_name, max_entry_bytes
                       )));
                   }
                   budget.charge(n as u64)?;
                   if entry_read > MAX_ZERO_COMPRESSED_ENTRY_BYTES {
                       if entry_compressed == 0 {
                           return Err(EpubError::Security(format!(
                               "Member '{}' exceeds {} byte limit with zero compressed size",
                               entry_name, MAX_ZERO_COMPRESSED_ENTRY_BYTES
                           )));
                       }
                       let ratio = (entry_read as f64) / (entry_compressed as f64);
                       if ratio > MAX_COMPRESSION_RATIO {
                           return Err(EpubError::Security(format!(
                               "Member '{}' actual compression ratio {:.1}:1 exceeds limit",
                               entry_name, ratio
                           )));
                       }
                   }
                   out.extend_from_slice(&buf[..n]);
               }
               Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
               Err(e) => return Err(EpubError::Io(e)),
           }
       }

       Ok(out)
   }
   ```
   - **Edge-Case Walkthrough:**
     1. **Internal `flate2` / `BufReader` pre-buffering:** When a small deflated bomb (~100 compressed bytes) is pulled completely on the first `entry.read` (`n = 65536`, `delta = 100`, `entry_compressed = 100`), the second `entry.read` inflates from `DeflateDecoder`'s internal buffer (`n = 65536`, `delta = 0`). Because `entry_compressed` accumulates across the entire entry (`100`, not `delta`), `entry_read = 131072` yields `ratio = 1310.7:1 > 100.0` and triggers immediate `EpubError::Security` rejection.
     2. **Stored (uncompressed) entries:** Each `entry.read` pulls `n` raw bytes directly from `CountingReader`, so `delta == n`, `ratio == 1.0`, and `budget.charge_compressed(delta)` executes *before* `budget.charge(n)` checks aggregate ratio.
     3. **Local file header isolation:** `archive.by_index(idx)` reads the local file header *before* returning `ZipFile`, so `prev_stream_bytes` sampled on entry into `read_bounded_stream` excludes header bytes and measures compressed payload bytes only.
     4. **Direct `read_bounded_stream` tests (`src/epub/archive.rs:488-568`):** Passing `stream_counter = None` preserves exact fallback behavior for existing `Cursor<&Vec<u8>>` unit tests.

3. **Thread `stream_counter` Through `archive.rs`, `nav.rs`, and `mod.rs`:**
   - `src/epub/archive.rs`: add `pub(crate) fn find_opf_path_with_budget_counted<R: Read + Seek>(archive: &mut ZipArchive<R>, budget: &mut DecompressionBudget, stream_counter: Option<&AtomicU64>) -> Result<String, EpubError>`. Keep `find_opf_path_with_budget` delegating with `None`.
   - `src/epub/nav.rs`: add `stream_counter: Option<&AtomicU64>` to an internal `extract_navigation_with_budget_counted` helper calling `read_entry_string_counted`; keep `extract_navigation_with_budget*` delegating with `None`.
   - `src/epub/mod.rs`:
     - `EpubReader::read_metadata_from_file` (`#L403-L426`) and `EpubReader::read_from_file_with_total_limit` (`#L435-L443`) open the archive via `archive::open_counted_zip_archive(reader)?`.
     - Add `read_from_counted_archive_with_limit` (calling internal `read_from_archive_inner(archive, Some(&counter), max_total_bytes, skip_prescan)`) and keep `read_from_archive_with_limit` delegating with `None` for existing tests.
     - Inside `read_from_archive_inner`, pass `stream_counter` to `find_opf_path_with_budget_counted`, `read_entry_string_counted` (OPF & CSS), `read_entry_bytes_counted` (resources), `read_entry_string_lossy_fallback_counted` (chapters), and `extract_navigation_with_budget_counted`.

---

## 5. P1-4: Eliminate Local/Windows Path-Based TOCTOU & Unjailed Catalog Fallback

### 5.1 Root Cause & Inspected Locations

1. **Windows `set_readonly_non_symlink` (`src/storage.rs:537-552`):** Calls `std::fs::symlink_metadata(path)` followed by path-based `std::fs::set_permissions(path, perms)`, leaving a classic symlink/junction swap window between check and attribute update.
2. **Local `write_bytes_local_safe` (`src/storage.rs:616-635`) & `write_bytes_unlocked` (`src/sync/transfer.rs:444-460`):** Perform path-based `reject_symlink_parent(parent)` → `tempfile_in(parent)` → `prepare_writable_non_symlink(dst)` → `reject_symlink_path(dst)` → `tmp.persist(dst)`, leaving ancestor and leaf TOCTOU windows.
3. **Unjailed `delete_book_file_safe` (`src/sync/catalog.rs:832-835`) & `remove_dir_all` (`#L900-L905,L1043`):**
   - `allowed_root: None` calls `verify_non_symlink_parent(raw_parent)` (`#L387-L405`), which only inspects `symlink_metadata(raw_parent)` and misses symlinked grandparents (`link_grandparent/real_sub/Book.kfx`).
   - `.sdr` deletion (`#L900-L901`) runs path-based `clear_readonly_recursive_non_symlink` + `std::fs::remove_dir_all(&sdr_path)` and `.pagination.cache` (`#L1043`) runs path-based `std::fs::remove_dir_all(&pag_cache)`.

### 5.2 Detailed Design

#### 5.2.1 Handle-Based Windows `set_readonly_non_symlink` (`src/storage.rs`)

Add a `#[cfg(windows)]` `#[link(name = "kernel32")] unsafe extern "system"` block matching the pattern in [`src/sync/device.rs#L325-L369`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L325-L369):

- **Win32 Constants & ABI Struct:**
  ```rust
  #[cfg(windows)]
  const FILE_READ_ATTRIBUTES: u32 = 0x0080;
  #[cfg(windows)]
  const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
  #[cfg(windows)]
  const FILE_SHARE_READ: u32 = 0x0001;
  #[cfg(windows)]
  const FILE_SHARE_WRITE: u32 = 0x0002;
  #[cfg(windows)]
  const FILE_SHARE_DELETE: u32 = 0x0004;
  #[cfg(windows)]
  const OPEN_EXISTING: u32 = 3;
  #[cfg(windows)]
  const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
  #[cfg(windows)]
  const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
  #[cfg(windows)]
  const FILE_ATTRIBUTE_READONLY: u32 = 0x0001;
  #[cfg(windows)]
  const FILE_ATTRIBUTE_NORMAL: u32 = 0x0080;
  #[cfg(windows)]
  const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
  #[cfg(windows)]
  const FILE_BASIC_INFO_CLASS: i32 = 0;

  #[cfg(windows)]
  #[repr(C)]
  struct FileBasicInfo {
      creation_time: i64,
      last_access_time: i64,
      last_write_time: i64,
      change_time: i64,
      file_attributes: u32,
  }
  ```
- **Win32 Functions:** `CreateFileW`, `GetFileInformationByHandleEx`, `SetFileInformationByHandle`, `CloseHandle` (with explicit `// SAFETY:` comments on the `extern "system"` block and every `unsafe` call).
- **RAII Guard:** `struct WinHandleGuard(*mut core::ffi::c_void);` closing non-null/non-`INVALID_HANDLE_VALUE` (`-1isize as *mut c_void`) handles in `Drop`.
- **Execution Sequence in `set_readonly_non_symlink` (`#[cfg(windows)]`):**
  1. Convert `path` via `OsStrExt::encode_wide().chain(Some(0)).collect::<Vec<u16>>()`.
  2. Open handle without following symlinks/junctions:
     `CreateFileW(wide.as_ptr(), FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, ptr::null(), OPEN_EXISTING, FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS, ptr::null_mut())`.
     If `handle == INVALID_HANDLE_VALUE`, return `Err(io::Error::last_os_error())` (`ERROR_FILE_NOT_FOUND`/`ERROR_PATH_NOT_FOUND` map cleanly to `io::ErrorKind::NotFound`, keeping `prepare_writable_non_symlink`'s `NotFound => Ok(())` semantics intact!).
  3. Query `FileBasicInfo` on the **open handle** via `GetFileInformationByHandleEx(handle, FILE_BASIC_INFO_CLASS, &mut info as *mut _ as *mut c_void, size_of::<FileBasicInfo>() as u32)`.
  4. If `info.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0`, return `Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("Refusing symlink/reparse point path: {:?}", path)))`.
  5. Compute `is_ro = (info.file_attributes & FILE_ATTRIBUTE_READONLY) != 0`. If `is_ro == readonly`, return `Ok(())`.
  6. Compute `next_attrs = if readonly { info.file_attributes | FILE_ATTRIBUTE_READONLY } else { let cleared = info.file_attributes & !FILE_ATTRIBUTE_READONLY; if cleared == 0 { FILE_ATTRIBUTE_NORMAL } else { cleared } };` (critical Win32 rule: `FileBasicInfo.FileAttributes == 0` is a no-op, so `FILE_ATTRIBUTE_NORMAL` is mandatory when clearing the sole attribute bit).
  7. Set `creation_time = 0, last_access_time = 0, last_write_time = 0, change_time = 0` (leave timestamps untouched) and call `SetFileInformationByHandle(handle, FILE_BASIC_INFO_CLASS, &next_info as *const _ as *const c_void, size_of::<FileBasicInfo>() as u32)`.

#### 5.2.2 Descriptor-Anchored `write_bytes_local_safe` (`src/storage.rs` & `src/sync/transfer.rs`)

- **On Unix (`#[cfg(unix)]`):**
  1. Validate `leaf = dst.file_name()` as a single `CString` component (no `/`, `\0`, `.`, `..`).
  2. Implement `open_non_symlink_dir_fd(parent: &Path) -> io::Result<OwnedFd>` (wrapping `RawFd` + `libc::close` in `Drop`):
     - Start from `open("/", O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC)` if `parent.is_absolute()`, else `AT_FDCWD` (duplicate/track via `Option<OwnedFd>`).
     - Walk `parent.components()` left-to-right:
       - Skip `RootDir` / `CurDir`.
       - Reject `ParentDir` (`..`) or handle non-root traversal? Wait: if `parent` contains `..` (unlikely, or normalize? Better: reject `ParentDir` with `PermissionDenied` or step carefully — rejecting `Component::ParentDir` in local safe write targets is safest, or check existing tests to confirm none pass `..` to `write_bytes_local_safe`).
       - For each `Component::Normal(seg)` accumulating `cur_path`:
         - If `is_os_root_symlink(&cur_path)` (`#[cfg(target_os = "macos")]` `/tmp`, `/var`, `/etc`, `std::env::temp_dir()`), open without `O_NOFOLLOW` while requiring `O_DIRECTORY` and verifying `fstat` is a directory (`S_ISDIR`).
         - Otherwise open via `libc::openat(cur_fd, seg_cstr.as_ptr(), libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)`. Map `ELOOP` → `PermissionDenied` and `ENOTDIR` → `AlreadyExists`.
  3. On the pinned `parent_fd`:
     - Inspect existing `leaf` via `fstatat(parent_fd, leaf_cstr, AT_SYMLINK_NOFOLLOW)`:
       - If found and `S_ISLNK` → return `PermissionDenied`.
       - If found and `S_ISREG` → open via `openat(parent_fd, leaf_cstr, O_RDONLY | O_NOFOLLOW | O_CLOEXEC)`, clear `0o222` / set `0o200` via `fchmod` (tolerating `is_chmod_unsupported` or `PermissionDenied` when `fstat` confirms `S_ISREG`, matching `prepare_writable_non_symlink` tests at `src/storage.rs:1105-1130`).
     - Create unique staging file inside `parent_fd` via `openat(parent_fd, tmp_cstr, O_WRONLY | O_CREAT | O_EXCL | O_NOFOLLOW | O_CLOEXEC, 0o600)` (name `.kfx_tmp.<pid>.<atomic_seq>.part`, retrying on `EEXIST`), guarded by an RAII `UnlinkOnDrop` calling `unlinkat(parent_fd, tmp_cstr, 0)`.
     - Wrap staging fd in `std::fs::File::from_raw_fd`, call `write_all(data)` and `flush()` (no `fsync`/`fdatasync`).
     - Re-verify `fstatat(parent_fd, leaf_cstr, AT_SYMLINK_NOFOLLOW)` is not `S_ISLNK` (`PermissionDenied` if swapped).
     - Commit atomically via `libc::renameat(parent_fd, tmp_cstr, parent_fd, leaf_cstr)` and disarm `UnlinkOnDrop`.
- **On Windows (`#[cfg(not(unix))]`):**
  - Reject symlink/reparse ancestors & leaf, write staged tempfile in `parent`, call handle-based `prepare_writable_non_symlink(dst)`, verify `dst` is not a reparse point via `CreateFileW(..., FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)` (or `reject_symlink_path`), and `tmp.persist(dst)`.
- **Deduplication in `src/sync/transfer.rs`:**
  - Update `write_bytes_unlocked` (`#L443-L460`) to call `crate::storage::write_bytes_local_safe(dst, data)` (mapping `PermissionDenied` to `SyncError::SecurityViolation` and other errors to `SyncError::Io`).
  - Similarly, in `copy_file_unlocked` (`#L387-L415`), replace `reject_symlink_destination`/`reject_symlink_parent`/`prepare_writable_sync` with `open_non_symlink_dir_fd` + `renameat` on Unix (or keep `write_bytes_local_safe` pattern for `copy_file_unlocked` streaming).

#### 5.2.3 Harden `delete_book_file_safe` & Add `remove_dir_all_non_symlink` (`src/storage.rs`, `src/sync/catalog.rs`)

1. **Add `pub(crate) fn remove_dir_all_non_symlink(dir: &Path, max_depth: usize) -> io::Result<()>` in `src/storage.rs`:**
   - Check `std::fs::symlink_metadata(dir)`:
     - `NotFound` → `return Ok(())`
     - `is_symlink()` → `return Err(io::Error::new(PermissionDenied, ...))`
     - `!is_dir()` → `return Err(io::Error::new(InvalidInput, ...))`
   - Clear read-only on `dir` safely (Unix: `OpenOptions::new().read(true).custom_flags(libc::O_NOFOLLOW | libc::O_DIRECTORY).open(dir)` + `fchmod`; Windows: handle-based `set_readonly_non_symlink(dir, false)`). Keep `dir_file` open on Unix for `dir_fd`.
   - Iterate `std::fs::read_dir(dir)?`:
     - For each entry, inspect `let meta = std::fs::symlink_metadata(&entry_path)` (and on Unix `fstatat(dir_fd, name_cstr, AT_SYMLINK_NOFOLLOW)`):
       - `NotFound` → `continue`
       - `is_symlink()` → **fail closed** with `Err(io::Error::new(PermissionDenied, format!("Refusing symlink inside directory: {:?}", entry_path)))` (never traverse or follow!).
       - `is_dir()`:
         - If `max_depth == 0`, return `Err(io::Error::new(PermissionDenied, "Maximum directory recursion depth exceeded"))`.
         - Recurse `remove_dir_all_non_symlink(&entry_path, max_depth - 1)?`.
       - `is_file()`:
         - On Unix: clear read-only via `openat(dir_fd, name_cstr, O_RDONLY | O_NOFOLLOW | O_CLOEXEC)` + `fchmod` (tolerating `is_chmod_unsupported`), then `libc::unlinkat(dir_fd, name_cstr, 0)` (maps `ENOENT` to `Ok(())`).
         - On Windows: `prepare_writable_non_symlink(&entry_path)?` + `std::fs::remove_file(&entry_path)`.
       - Any other special file type → return `Err(io::Error::new(InvalidInput, ...))`.
   - Finally, verify `dir` is still a non-symlink directory and remove it via `std::fs::remove_dir(dir)` (POSIX `rmdir` never follows symlinks; maps `NotFound` to `Ok(())`).

2. **Harden `src/sync/catalog.rs`:**
   - Update `verify_non_symlink_parent(raw_parent)` (`#L387-L405`) to call `crate::storage::reject_symlink_ancestors_chain(raw_parent)?` **before** checking `std::fs::symlink_metadata(raw_parent)` (`!is_symlink() && is_dir()`). This closes the symlinked-grandparent bypass in the `allowed_root: None` branch (`#L832-L835, L847, L872, L898`).
   - In `allowed_root: Some(root)` (`#L795-L831`), if `full_path.strip_prefix(root).is_ok()`, also call `crate::storage::reject_symlink_ancestors_under(root, full_path)?` so symlinks planted *inside* `allowed_root` are rejected before canonicalization.
   - Replace [`src/sync/catalog.rs#L900-L905`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L900-L905) (`clear_readonly_recursive_non_symlink` + `std::fs::remove_dir_all(&sdr_path)`) with `crate::storage::remove_dir_all_non_symlink(&sdr_path, 8)?` (and remove dead `clear_readonly_recursive_non_symlink`).
   - Replace [`src/sync/catalog.rs#L1038-L1044`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1038-L1044) (`std::fs::remove_dir_all(&pag_cache)`) with `let _ = crate::storage::remove_dir_all_non_symlink(&pag_cache, 4);`.

---

## 6. P1-5: Break `css` ↔ `epub` Bidirectional Module Cycle

### 6.1 Root Cause & Inspected Locations

- [`src/epub/mod.rs#L13`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L13) and [`src/epub/xhtml/parser.rs#L16`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L16) depend downward on `crate::css`.
- [`src/css.rs#L1381,L1389`](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L1381-L1389) (`extract_stylesheet_link_href`) calls upward into `crate::epub::unescape_attr_value(&attr)`. No other `crate::` imports exist in `src/css.rs`.

### 6.2 Detailed Design

1. **Move XML/HTML Entity Unescaping into Level-0 `src/util.rs`:**
   Move the following symbols from [`src/epub/mod.rs#L29-L382`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L29-L382) into [`src/util.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs):
   - `pub fn unescape_xml_or_html(e: &quick_xml::events::BytesText) -> String`
   - `pub(crate) fn decode_general_ref(e: &quick_xml::events::BytesRef<'_>) -> String`
   - `pub(crate) fn unescape_attr_value(attr: &quick_xml::events::attributes::Attribute<'_>) -> String`
   - `fn decode_named_entity(name: &str) -> Option<&'static str>`
   - `pub fn decode_html_entities(s: &str) -> String`
2. **Update `src/css.rs`:**
   - Replace `crate::epub::unescape_attr_value(&attr)` at lines `1381` and `1389` with `crate::util::unescape_attr_value(&attr)`.
3. **Preserve 100% Backwards Compatibility in `src/epub/mod.rs`:**
   Replace the moved definitions in `src/epub/mod.rs` with:
   ```rust
   pub use crate::util::{decode_html_entities, unescape_xml_or_html};
   pub(crate) use crate::util::{decode_general_ref, unescape_attr_value};
   ```
   All callers inside `src/epub/{archive,nav,opf,xhtml/helpers,xhtml/parser}.rs` and `epub::*` tests remain untouched and compile identically.

---

## 7. P1-6: Decouple `packager` / `validator` / `sync` from `enhancements` & Clean `pipeline` Facades

### 7.1 Root Cause & Inspected Locations

- `packager` (`src/packager/resources.rs:34-112,260`, `src/packager/storylines.rs:1087`) and `validator` (`src/validator/mod.rs:1741`) import `CoverOptimizer`, `CoverError`, `detect_image_format`, `FALLBACK_PLACEHOLDER_JPEG`, `KINDLE_MAX_CONTENT_IMAGE_DIM`, and `MAX_SAFE_IMAGE_PIXELS` from `crate::enhancements`.
- `sync::transfer` (`src/sync/transfer.rs:283`) calls `crate::enhancements::SdrDeployer::deploy_unlocked(...)`, coupling device transfer directly to `enhancements`.
- `pipeline.rs` (`src/pipeline.rs:618,634`) reaches into `crate::sync::transfer::expected_sync_sdr_dir` directly instead of calling a `KindleSync` facade method.

### 7.2 Detailed Design

1. **Extract Pure Raster Media Primitives to `src/media.rs` (`pub(crate) mod media;` in `src/lib.rs`):**
   - Move lines `1-353` of [`src/enhancements/cover.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L1-L353) into `src/media.rs`:
     - `KINDLE_THUMB_MAX_WIDTH`, `KINDLE_THUMB_MAX_HEIGHT`, `KINDLE_MAX_CONTENT_IMAGE_DIM`, `MAX_SAFE_IMAGE_DIMENSION`, `MAX_SAFE_IMAGE_PIXELS`
     - `CoverError`, `FALLBACK_PLACEHOLDER_JPEG`
     - `has_known_raster_magic`, `detect_image_format`, `inspect_jpeg_sof`
     - `#[cfg(test)] pub(crate) fn is_progressive_jpeg` & `#[cfg(test)] pub(crate) fn is_cmyk_or_non_baseline_jpeg`
     - `CoverOptimizer` and all methods (`optimize_content_image`, `optimize_cover_image`, `get_image_dimensions`, `optimize_thumbnail`, `decode_with_safety_limits`, `transcode_to_baseline_jpeg`, `to_rgb_with_white_bg`).
   - In [`src/enhancements/cover.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs):
     - Re-export `pub use crate::media::{CoverError, CoverOptimizer, FALLBACK_PLACEHOLDER_JPEG, KINDLE_MAX_CONTENT_IMAGE_DIM, KINDLE_THUMB_MAX_HEIGHT, KINDLE_THUMB_MAX_WIDTH, MAX_SAFE_IMAGE_DIMENSION, MAX_SAFE_IMAGE_PIXELS, detect_image_format, has_known_raster_magic};`.
     - Retain `#[cfg(test)] mod tests` in `src/enhancements/cover.rs` (importing `is_progressive_jpeg` and `is_cmyk_or_non_baseline_jpeg` under `#[cfg(test)]`), keeping `src/enhancements/mod.rs` and `src/lib.rs` public re-exports 100% compatible.
   - Update production callers to import from `crate::media`:
     - [`src/packager/resources.rs#L34-L112,L260`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L34-L112)
     - [`src/packager/storylines.rs#L1087`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L1087)
     - [`src/validator/mod.rs#L1741`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1741)
     - [`src/pipeline.rs#L273,L477`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L273)

2. **Extract Core `.sdr` Filesystem Deployment into `src/sdr_fs.rs` (`pub(crate) mod sdr_fs;` in `src/lib.rs`):**
   - **Why `src/sdr_fs.rs` over `src/storage.rs`:** `src/storage.rs` already exceeds 1,170 lines and focuses on generic FS/MTP/sanitization primitives. A dedicated Level-1 `src/sdr_fs.rs` (depending only on `crate::storage` and `libc` on Linux) avoids bloating `storage.rs` while sitting strictly below both `sync` and `enhancements`.
   - Move `SdrSidecarTarget`, `SdrSidecarFiles`, `is_case_insensitive_target`, `sanitize_language_tag`, `collect_language_tags`, `plan_sidecar_targets`, `purge_stale_kll_non_symlink`, and `deploy_sdr_inner` from [`src/enhancements/sdr.rs#L14-L330`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L14-L330) into `src/sdr_fs.rs`, exposing:
     - `pub(crate) fn deploy_sdr(...) -> io::Result<()>`
     - `pub(crate) fn deploy_sdr_unlocked(...) -> io::Result<()>`
     - `pub(crate) fn plan_sidecar_targets(...) -> io::Result<Vec<SdrSidecarTarget<'a>>>` (used by `sdr.rs` tests)
     - `#[cfg(test)] pub(crate) fn is_case_insensitive_target(dir: &Path) -> bool`
   - Update [`src/enhancements/sdr.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs):
     - Retain `pub struct SdrDeployer;` delegating `ensure_dir_exists` → `crate::storage::ensure_dir_exists_safe`, `deploy` → `crate::sdr_fs::deploy_sdr`, and `pub(crate) fn deploy_unlocked` → `crate::sdr_fs::deploy_sdr_unlocked` (plus `#[cfg(all(test, unix))] fn write_file` → `crate::storage::write_bytes_with_mtp(..., true)`), preserving all existing `sdr.rs` tests and public API.
   - Update [`src/sync/transfer.rs#L283`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L283):
     - Replace `crate::enhancements::SdrDeployer::deploy_unlocked(...)` with `crate::sdr_fs::deploy_sdr_unlocked(...)`. Now `sync` has **zero** imports from `enhancements`.

3. **Clean `KindleSync` & `SdrDeployer` Facades in `src/sync/mod.rs` & `src/pipeline.rs`:**
   - In [`src/sync/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/mod.rs), expose on `impl KindleSync`:
     ```rust
     #[inline]
     pub(crate) fn expected_sync_sdr_dir(
         device_root: &Path,
         kfx_source: &Path,
         book_title: &str,
     ) -> PathBuf {
         transfer::expected_sync_sdr_dir(device_root, kfx_source, book_title)
     }
     ```
   - In [`src/pipeline.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs):
     - Line `273`: `use crate::enhancements::{SdrDeployer, WordWiseBuilder};` and `use crate::media::CoverOptimizer;`
     - Line `618`: `let device_sdr = KindleSync::expected_sync_sdr_dir(device_root, &output_path, &ir.metadata.title);`
     - Line `634`: `SdrDeployer::deploy(...)`

---

## 8. P1-7: Split CLI/GUI Windows Release Builds

### 8.1 Root Cause & Inspected Locations

- [`build.rs#L122-L127`](file:///home/drew/github/hwanjongyu/kfx_converter/build.rs#L122-L127) switches Windows PE `FileDescription` on `CARGO_FEATURE_GUI` (`"Native EPUB to Amazon KFX Converter & Kindle Studio"` vs `"Native EPUB to Amazon KFX Converter CLI"`), with `cargo:rerun-if-env-changed=CARGO_FEATURE_GUI` at line `27`.
- [`.github/workflows/release.yml#L133-L134`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/release.yml#L133-L134) builds both binaries in one command (`cargo build --locked --release --all-features --bins --target ${{ matrix.target }}`), stamping `kfx-conv.exe` with `kfx-studio`'s GUI description.
- [`Cargo.toml#L12-L38`](file:///home/drew/github/hwanjongyu/kfx_converter/Cargo.toml#L12-L38) gates `kfx-conv` on `required-features = ["cli"]` and `kfx-studio` on `required-features = ["gui"]`, and neither `src/` nor `tests/` checks `#[cfg(feature = "...")]`.

### 8.2 Detailed Design (`.github/workflows/release.yml`)

Replace lines `133-135` in `.github/workflows/release.yml` with two isolated per-binary build steps:

```yaml
      - name: Build CLI release binary (kfx-conv)
        run: cargo build --locked --release --no-default-features --features cli --bin kfx-conv --target ${{ matrix.target }}

      - name: Build GUI release binary (kfx-studio)
        run: cargo build --locked --release --no-default-features --features gui --bin kfx-studio --target ${{ matrix.target }}
```

- **Why this works cleanly without changing `Cargo.toml` or `Cargo.lock`:**
  - Step 1 runs with `CARGO_FEATURE_GUI` unset → `build.rs` stamps `kfx-conv.exe` with `FileDescription = "Native EPUB to Amazon KFX Converter CLI"`.
  - Step 2 changes `CARGO_FEATURE_GUI` → `build.rs` reruns (via `rerun-if-env-changed=CARGO_FEATURE_GUI`), relinking `kfx-studio.exe` with `FileDescription = "Native EPUB to Amazon KFX Converter & Kindle Studio"`, while leaving the already-linked `kfx-conv.exe` binary intact in `target/${{ matrix.target }}/release/`.
  - CI feature-matrix checks (`--no-default-features`, `--features cli`, `--features gui`, `--all-features`) remain 100% preserved.

---

## 9. P1-8: Unify ASIN Policy (`core.rs`, `symbols.rs`, `docs/WORD_WISE.md`)

### 9.1 Root Cause & Inspected Locations

- [`src/packager/core.rs#L52-L56`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L52-L56) sets `let asin = content_id.clone();` (32-char uppercase hex) in `$490 book_metadata` so Kindle OS lockscreen thumbnail lookups (`thumbnail_{content_id}_{cde_content_type}_portrait.jpg`) and Calibre sideloading match consistently.
- [`src/packager/symbols.rs#L42-L61`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/symbols.rs#L42-L61) exports `pub fn resolve_asin(identifier: &str, content_id: &str) -> String` (tested in [`src/packager/tests/mod.rs#L25-L36`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/mod.rs#L25-L36)) documented to produce `^B[0-9A-Z]{9}$`.
- [`docs/WORD_WISE.md#L216-L223`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L216-L223) claims `$490` `"ASIN"` must never be a 32-char hash and must be `"B" + content_id[0..9]`, contradicting `packager/core.rs` and obscuring why `SdrDeployer` writes multi-alias `.kll` sidecars (`asin`, `normalize_asin_10(&asin)`, `content_id`).

### 9.2 Detailed Design

1. **Preserve Runtime Policy in `src/packager/core.rs`:**
   Keep `let asin = content_id.clone();` (`#L52-L56`) untouched.
2. **Clarify `resolve_asin` Docstring in `src/packager/symbols.rs` (`#L42-L61`):**
   Update the doc comment on `pub fn resolve_asin` to document the authoritative policy:
   - Primary KFX packaging (`KfxPackager::new_with_content_type`) sets `$490 book_metadata` `"ASIN"` equal to the 32-character uppercase hex `content_id` to satisfy Kindle lockscreen thumbnail lookups and Calibre sideloading.
   - `resolve_asin` is retained as a public legacy / sidecar-alias normalization helper yielding `^B[0-9A-Z]{9}$` (`B` + `content_id[0..9]`, matching `crate::storage::normalize_asin_10` used by `SdrDeployer` when deploying `.kll` sidecar aliases).
   - Keep `resolve_asin` signature, implementation, and `src/packager/tests/mod.rs:25-36` tests intact.
3. **Align `docs/WORD_WISE.md` §7.1 (`#L216-L223`):**
   Replace §7.1 with an accurate specification of the unified policy:
   - Document that `$490 book_metadata` sets `"ASIN" == "content_id"` (32-character uppercase hexadecimal digest) for lockscreen cover thumbnail and Calibre sideloading compatibility.
   - Document that because Kindle `WordWisePlugin` / firmware builds may probe `.kll` sidecars by either the 32-character `ASIN`/`content_id` or a normalized 10-character `^B[0-9A-Z]{9}$` ASIN alias (`"B" + content_id[0..9]`), `SdrDeployer` (`collect_sidecar_stems` + `normalize_asin_10`) deploys matching `.kll` sidecar aliases for both forms (and references `resolve_asin` as the legacy/alias generator).

---

## 10. Verification & Acceptance Criteria

All changes implementing this specification must pass:

1. **Formatting & Strict Linting:**
   - `cargo fmt -- --check`
   - `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
2. **Feature-Matrix Compilation:**
   - `cargo check --locked --lib --no-default-features`
   - `cargo check --locked --no-default-features --features cli --bin kfx-conv`
   - `cargo check --locked --no-default-features --features gui --bin kfx-studio`
3. **Full Test Suite:**
   - `cargo test --locked --all-features` (all existing 551+ unit/integration tests pass with zero skipped/relaxed assertions).
4. **Targeted New/Updated Regression Tests:**
   - **P1-1:** `src/storage.rs` tests confirming `is_mtp_path` rejects `/tmp/evil/gvfs/mtp:host=Kindle/documents`, mismatched UIDs, and `..` traversals while accepting live-UID `/run/user/<uid>/gvfs/mtp:...`, valid `$XDG_RUNTIME_DIR/gvfs/mtp:...`, and `mtp://`/`gio://`; plus `ensure_dir_exists_safe` refusing `gio mkdir` fallback on symlinked dirs (`PermissionDenied`), regular-file collisions (`AlreadyExists`), and non-GVFS paths.
   - **P1-2:** `src/sync/transfer.rs` & `src/sdr_fs.rs` / `src/enhancements/sdr.rs` tests confirming `expected_sync_sdr_dir`, `sync_to_device` thumbnail/KFX/SDR URIs, and `plan_sidecar_targets` percent-encode `#`, `?`, `%`, spaces, and non-ASCII segments on `mtp://` and `gio://` bases.
   - **P1-3:** `src/epub/archive.rs` & `src/epub/mod.rs` tests using `open_counted_zip_archive` on a ZIP with patched/spoofed huge `compressed_size` headers (`> 10 MB`) over a tiny deflate bomb (`> 64 KiB` / aggregate `> 1 MiB`), confirming `EpubError::Security` triggers from actual consumed stream bytes.
   - **P1-4:** `src/storage.rs` & `src/sync/catalog.rs` tests confirming `delete_book_file_safe(None, ...)` rejects symlinked grandparents, `remove_dir_all_non_symlink` deletes nested `.sdr` trees cleanly while failing closed on planted symlinks or exceeding `max_depth`, and `write_bytes_local_safe` rejects symlink parents/leaves atomically.
   - **P1-5 & P1-6:** Module-boundary grep/compile checks confirming zero `crate::epub` references in `src/css.rs`, zero `crate::enhancements` references in `src/packager/`, `src/validator/`, and `src/sync/`, and `src/pipeline.rs` using `KindleSync::expected_sync_sdr_dir` + `SdrDeployer`.
   - **P1-7 & P1-8:** Verified `.github/workflows/release.yml` split CLI/GUI build commands (and `git diff Cargo.lock` empty) plus synchronized `src/packager/symbols.rs` docstrings and `docs/WORD_WISE.md` §7.1.
