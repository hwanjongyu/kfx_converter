# Technical Specification: Stage 2 — Calibre One-Click Output Plugin (`kfx-converter`)

- **Status:** Proposed (Phase 1 Spec — Awaiting Approval)
- **Date:** 2026-12-21
- **Target Crate:** `kfx-converter` v`0.1.4` (`Cargo.toml`, Rust edition 2024)
- **Calibre Compatibility:** Calibre `5.0`–`9.x` (verified locally on Calibre `9.21` / embedded Python `3.14.10`; plugin code uses Python `3.8+` stdlib syntax only)
- **Scope:** `calibre-plugin/`, `scripts/build_calibre_plugin.py`, `tests/test_calibre_plugin.py`, additive updates to `.github/workflows/ci.yml`, `.github/workflows/release.yml`, and `README.md`. **No Rust source, `Cargo.toml`, `Cargo.lock`, or Stage 1 script/manifest logic changes.**

---

## 1. Background & Verified Repository Facts

Every CLI flag, Calibre API, file path, workflow job, and Action SHA in this spec is grounded in actual workspace files and the installed Calibre `9.21` runtime:

| Item | Verified Fact | Source |
| :--- | :--- | :--- |
| Crate version | `kfx-converter` v`0.1.4` (edition `2024`, MIT license in `LICENSE`) | `Cargo.toml` L2–4, `LICENSE` |
| CLI arguments | Positional `<INPUT>`, `-o`/`--output <OUTPUT>`, `-c`/`--content-type <EBOK\|PDOC>` (case-insensitive, default `EBOK`), `-w`/`--word-wise[=<true\|false>]` (default `true`; accepts `--word-wise=true\|false`), `-i`/`--inspect` (conflicts with `-o`, `-s`, `-w`, `-c`), `-s`/`--sync` | `src/main.rs` L28–66, L402–482 |
| CLI exit codes | `0` success (non-fatal warnings may print to `stderr`), `1` runtime/conversion/inspect/sync failure (`[ERROR] ...` to `stderr`), `2` Clap parse/conflict error | `src/main.rs` L257–260, L297–345, L475–480 |
| Sidecar (`.sdr`) behavior | When `sync == false`, `SdrDeployer::deploy` writes `sdr_path = output_path.with_extension("sdr")` alongside `output_path` (including cover/metadata even when `word_wise == false`). When `word_wise == true`, an English tag (`is_english_language_tag`), and `gloss_count > 0`, `LanguageLayer.en.<asin>.kll` (and aliases) are written inside `<output_stem>.sdr/`. | `src/pipeline.rs` L556–609, L659–698 |
| Stage 1 `package-manifests` job | Runs on tag pushes & `workflow_dispatch`; downloads `release-*-*-*` into `artifacts/`; creates & verifies `artifacts/checksums.txt`; resolves `PKG_VERSION` via tag or `Cargo.toml` (`tomllib`); runs `scripts/generate_package_manifests.py --validate` + `ruby -c`; packs `dist/kfx-converter-package-manifests.tar.gz`; uploads `package-manifests`, `release-checksums`, `package-manifests-archive`. | `.github/workflows/release.yml` L218–316 |
| Stage 1 `release` job | `needs: package-manifests`; tag-only; downloads `release-*-*-*`, deletes `artifacts/*.sha256`, downloads `release-checksums` + `package-manifests-archive`, checks `! grep -q $'\r' checksums.txt && sha256sum -c checksums.txt`, publishes `artifacts/*` via `softprops/action-gh-release`. Note: `pattern: release-*-*-*` cleanly excludes a `calibre-plugin` artifact (1 hyphen). | `.github/workflows/release.yml` L318–366 |
| CI `lint-and-format` job | Runs `cargo fmt`, `cargo clippy`, and `test_package_manifests.py` on `ubuntu-24.04` (skipped on `schedule`). | `.github/workflows/ci.yml` L27–56 |
| `README.md` anchors | `## 📦 Project Structure` (L76–172), `## 🚀 Installation & Building` (L176–238, includes Stage 1 `### Package Managers (Recommended)`). | `README.md` L76–238 |
| Existing directories | `scripts/` (`generate_package_manifests.py`), `packaging/` (`README.md`), `tests/` (`test_package_manifests.py`). `calibre-plugin/` does not exist yet. | Workspace listing |
| Local Calibre runtime | Calibre `9.21` (embedded Python `3.14.10`) at `/usr/bin/calibre`, `/usr/bin/calibre-customize`, `/usr/bin/ebook-convert`; `config_dir = ~/.config/calibre`. | Host environment |
| Calibre 9.21 APIs verified | `calibre.customize.conversion.OutputFormatPlugin.convert(self, oeb_book, output, input_plugin, opts, log)`, `OptionRecommendation(recommended_value=..., level=...)` (levels `LOW=1`, `MED=2`, `HIGH=3`), `calibre.customize.ui.plugin_for_output_format('epub')` -> `EPUBOutput`, `calibre.ebooks.ConversionError`, `qt.core.QWidget` -> `PyQt6.QtWidgets.QWidget`. | `calibre-debug` probe |
| `EPUBOutput` option dependencies | `EPUBOutput.convert()` expects `opts` to carry: `dont_split_on_page_breaks`, `epub_flatten`, `epub_inline_toc`, `epub_max_image_size`, `epub_toc_at_end`, `epub_version`, `extract_to`, `flow_size`, `no_default_epub_cover`, `no_svg_cover`, `preserve_cover_aspect_ratio`, `toc_title`. | `calibre-debug` probe |

### Pinned GitHub Action SHAs (Strictly Preserved)

No new third-party GitHub Actions may be added. Reuse only these exact pinned SHAs:

- `actions/checkout@11d5960a326750d5838078e36cf38b85af677262 # v4`
- `actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02 # v4`
- `actions/download-artifact@d3f86a106a0bac45b974a628896c90dbdf5c8093 # v4`
- `softprops/action-gh-release@3bb12739c298aeb8a4eeaf626c5b8d85266b0e65 # v2`

---

## 2. Goals & Non-Goals

### Goals
1. Enable **one-click EPUB/e-book → KFX conversion inside Calibre GUI and `ebook-convert` CLI** without Kindle Previewer 3, Wine, or external Python dependencies.
2. Automatically locate `kfx-conv` across user overrides, system `PATH`, package manager paths, plugin cache, or verified on-demand HTTPS release download.
3. Package the plugin as a **deterministic, bytecode-free `.zip`** (`kfx-converter-calibre-plugin.zip`) with version parity enforced against `Cargo.toml`.
4. Include `kfx-converter-calibre-plugin.zip` in GitHub Releases and verify its hash in the single release `checksums.txt`.
5. Keep Calibre 5–9 / Qt5–Qt6 / Python 3.8–3.14 compatibility and testability outside Calibre.

### Non-Goals (Out of Scope)
- Modifying Rust source code, `Cargo.toml`, `Cargo.lock`, or Stage 1 manifest generator logic.
- Bundling native `kfx-conv` binaries inside `kfx-converter-calibre-plugin.zip`.
- Building a PyO3/C-extension wrapper around `kfx-converter`.
- Implementing Calibre Device Driver / direct Kindle sync inside the plugin (users can use Calibre's native Send-to-Device or `kfx-conv -s`).
- Automatic MobileRead forum submission or Calibre official plugin index registration (documented manually in `calibre-plugin/README.md`).

---

## 3. Architecture Overview

```mermaid
flowchart LR
    C["Calibre GUI / ebook-convert"] --> PLG["KfxConverterOutput (calibre-plugin/__init__.py)"]
    PLG --> EP["EPUBOutput (temp input.epub)"]
    PLG --> BM["binary_manager.py (pure stdlib)"]
    BM --> RES["Override -> ENV -> PATH -> Cache -> HTTPS+SHA256 Download"]
    RES --> BIN["kfx-conv[.exe]"]
    EP & BIN --> SUB["subprocess.run (no shell, 600s timeout)"]
    SUB --> KFX["output.kfx (+ .sdr merge if word_wise=True & path output)"]
    KFX --> C
```

### Architecture Decision Records (ADRs)

- **ADR-1 — Thin Python subprocess wrapper vs. PyO3 native extension:**
  - *Decision:* Invoke the standalone `kfx-conv` CLI binary via `subprocess.run(..., shell=False)`.
  - *Why:* Calibre ships its own embedded Python ABI (`3.8` on Calibre 5 up to `3.14` on Calibre 9). A PyO3 wheel would break across Calibre Python upgrades and OS architectures; shelling out to `kfx-conv` gives zero ABI coupling, isolates panics/memory, and reuses the exact CLI users already run.
- **ADR-2 — Verified on-demand HTTPS download vs. bundling binaries in plugin ZIP:**
  - *Decision:* Ship a tiny pure-Python plugin ZIP and download the matching platform `kfx-conv` binary on demand over HTTPS with mandatory `checksums.txt` SHA-256 verification before extraction.
  - *Why:* Bundling Linux/macOS/Windows native binaries inside a single plugin ZIP would bloat every install, confuse Calibre's plugin updater, and bypass OS-specific package managers. Users who installed `kfx-conv` via Homebrew/Scoop/WinGet/Cargo never trigger a download at all.
- **ADR-3 — Bridge via Calibre's `EPUBOutput` vs. direct `OEBBook` serialization:**
  - *Decision:* Serialize `oeb_book` to a temporary `input.epub` using `plugin_for_output_format('epub')` (`EPUBOutput`), cloning `opts` and filling any missing `EPUBOutput` option defaults before invoking it.
  - *Why:* Preserves full compatibility with all Calibre input formats (AZW3, MOBI, FB2, DOCX, HTMLZ, PDF, etc.) and Calibre metadata/cover transforms without reimplementing EPUB assembly. Cloning `opts` prevents `AttributeError` in `EPUBOutput` when `ebook-convert` only initialized `KfxConverterOutput.options`.
- **ADR-4 — Deterministic, bytecode-free plugin ZIP:**
  - *Decision:* `scripts/build_calibre_plugin.py` sorts entries, pins timestamps to `(1980, 1, 1, 0, 0, 0)`, fixes Unix file permissions, and excludes `__pycache__`/`*.pyc`/`*.pyo`/`.DS_Store`.
  - *Why:* Ensures reproducible builds, clean diffing, and verifiable release checksums across runners and local builds.
- **ADR-5 — Single `checksums.txt` covering OS archives AND plugin ZIP:**
  - *Decision:* Generate Stage 1 package-manager manifests first from OS checksums, then build `kfx-converter-calibre-plugin.zip`, append its lowercase SHA-256 line to `artifacts/checksums.txt` (sorted `LC_ALL=C sort -k2`, LF only), and verify everything in the `release` job with `sha256sum -c checksums.txt`.
  - *Why:* Maintains a single source of truth for release integrity while keeping Stage 1 manifest generation unaffected (`generate_package_manifests.py` already ignores unrelated entries in `checksums.txt`).

---

## 4. Deliverable 1: `calibre-plugin/`

All Python modules inside `calibre-plugin/` must remain compatible with **Python `3.8+` through `3.14+`** (avoid `match`/`case`, runtime `X | Y` type annotations without `from __future__ import annotations`, and `tomllib` at plugin runtime).

### 4.1 `calibre-plugin/plugin-import-name-kfx_converter_output.txt`
- Empty (0-byte) namespace marker file required by Calibre to register the plugin under `calibre_plugins.kfx_converter_output`.

### 4.2 `calibre-plugin/binary_manager.py`
Pure Python 3 stdlib only — **ZERO Calibre or Qt imports**.

- **Constants:**
  - `DEFAULT_REPO = "hwanjongyu/kfx_converter"`
  - `MAX_ARCHIVE_BYTES = 100 * 1024 * 1024` (100 MiB)
  - `MAX_BINARY_BYTES = 100 * 1024 * 1024` (100 MiB)
  - `MAX_CHECKSUMS_BYTES = 1 * 1024 * 1024` (1 MiB)
  - `MAX_REDIRECTS = 5`
  - `ALLOWED_DOWNLOAD_HOSTS = frozenset({"github.com", "objects.githubusercontent.com", "release-assets.githubusercontent.com"})`
- **Exception:** `class BinaryResolutionError(RuntimeError): pass`
- **Platform mapping (`detect_target(system=None, machine=None)`):**
  - `("linux", "x86_64" | "amd64")` → `("x86_64-unknown-linux-gnu", "tar.gz", "kfx-conv")`
  - `("darwin", "arm64" | "aarch64")` → `("aarch64-apple-darwin", "tar.gz", "kfx-conv")`
  - `("windows", "amd64" | "x86_64")` → `("x86_64-pc-windows-msvc", "zip", "kfx-conv.exe")`
  - Any unsupported `(system, machine)` → raise `BinaryResolutionError` with actionable message telling the user to install `kfx-conv` manually and configure `kfx_conv_path`.
- **Executable validation helper (`_validate_executable(path)`):**
  - Must exist, be a regular file (`os.path.isfile`, not a directory; follow symlinks for system PATH shims like Homebrew/Scoop).
  - On POSIX (`os.name != "nt"`): require `os.access(path, os.X_OK)`.
- **Resolution precedence (`resolve_kfx_conv(version, explicit_path="", auto_download=True, cache_root=None, repo=DEFAULT_REPO, log=None)`):**
  1. **Explicit `kfx_conv_path`** (if non-empty after `.strip()`): expand `~`, validate existence & executable bit; **fail immediately** with `BinaryResolutionError` if invalid (do NOT silently fall back when user explicitly set a path!).
  2. **`KFX_CONV_PATH` environment variable** (if non-empty): same strict validation and immediate error if invalid.
  3. **System `PATH` + standard package-manager locations:**
     - `shutil.which("kfx-conv")` (or `"kfx-conv.exe"` on Windows).
     - Fallback candidate list (in order):
       - POSIX: `/opt/homebrew/bin/kfx-conv`, `/usr/local/bin/kfx-conv`, `~/.cargo/bin/kfx-conv`
       - Windows: `%USERPROFILE%\scoop\shims\kfx-conv.exe`, `%USERPROFILE%\.cargo\bin\kfx-conv.exe`
  4. **Plugin cache directory:**
     - `<cache_root>/v<version>/<target>/<binary_name>` (if `cache_root` is provided and file passes validation).
  5. **On-demand HTTPS download** (only if `auto_download=True` and `cache_root` is provided):
     - Validate `version` (bare semver `^\d+\.\d+\.\d+([-.][0-9A-Za-z.]+)?$`, no leading `v`) and `repo` (`^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$`, no `..`).
     - Base URL: `https://github.com/<repo>/releases/download/v<version>/`.
     - Download `checksums.txt` (enforcing `MAX_CHECKSUMS_BYTES`) and archive `kfx-converter-<target>.<ext>` (enforcing `MAX_ARCHIVE_BYTES`) via strict HTTPS-only opener:
       - Custom `urllib.request.HTTPRedirectHandler` validating **every hop**: `scheme == "https"`, `hostname.lower() in ALLOWED_DOWNLOAD_HOSTS`, no `username`/`password` in URL, and hop count `<= MAX_REDIRECTS`. Reject `http://`, `file://`, unknown hosts, or credentialed URLs immediately with `BinaryResolutionError`.
       - Socket timeout (e.g., `60` seconds).
     - Parse `checksums.txt` (reusing strict line format `^([0-9a-fA-F]{64}) [ *](.+)$`, reject malformed/duplicate/traversal entries) and look up exact expected archive filename.
     - Compute SHA-256 of downloaded archive bytes in streaming/chunked fashion; **abort before opening/extracting** if digest != expected lowercase 64-hex hash.
     - **Safe single-member extraction:**
       - Expected member path (normalized `/`): `kfx-converter-<target>/<binary_name>`.
       - `tar.gz`: open with `tarfile.open(..., "r:gz")`. Locate exact normalized member (strip optional leading `./`). Reject if missing, duplicated, non-regular file (`not member.isfile()`, rejects symlinks/hardlinks/FIFOs/devices), `..` or absolute path, or `member.size > MAX_BINARY_BYTES`. Read via `tf.extractfile(member)` in bounded chunks enforcing `<= MAX_BINARY_BYTES` actual decompressed bytes (protects against lying headers / zip-tar bombs).
       - `zip`: open with `zipfile.ZipFile(...)`. Locate exact normalized member (`entry.filename.replace("\\", "/")`). Reject if missing, duplicated, symlink (`(entry.external_attr >> 16) & 0o170000 == 0o120000`), `..` or absolute path, or `entry.file_size > MAX_BINARY_BYTES`. Read in bounded chunks enforcing `<= MAX_BINARY_BYTES` actual decompressed bytes.
     - **Atomic install:**
       - `target_dir.mkdir(parents=True, exist_ok=True)`.
       - Write to temp file via `tempfile.NamedTemporaryFile(dir=target_dir, delete=False)`.
       - Flush, close, set mode `0o755` on POSIX (`os.chmod`), and atomically move into place with `os.replace(tmp_path, dest_path)`. Clean up temp file on any error.
  - If `auto_download=False` (or `cache_root` is `None`) and steps 1–4 found nothing, raise `BinaryResolutionError` telling the user how to install `kfx-conv` or enable `auto_download`.
- **Command builder (`build_kfx_conv_command(binary_path, input_epub, output_kfx, content_type="EBOK", word_wise=False)`):**
  - Normalize `content_type = str(content_type).strip().upper()`; raise `ValueError` if not in `("EBOK", "PDOC")`.
  - Validate `word_wise` is boolean (`bool`).
  - Return:
    ```python
    [
        str(binary_path),
        str(input_epub),
        "-o", str(output_kfx),
        "-c", content_type,
        "--word-wise={}".format("true" if word_wise else "false"),
    ]
    ```
  - Always uses `--word-wise=true` / `--word-wise=false` (equals form matches Clap `require_equals = true` cleanly without relying on `normalize_cli_args`).

### 4.3 `calibre-plugin/config.py`
- Wrap `from calibre.utils.config import JSONConfig` in `try/except ImportError` with a plain dict subclass fallback supporting `.defaults` and dict operations for headless/unit-test imports outside Calibre.
- Store key: `JSONConfig("plugins/kfx_converter_output")`.
- Defaults:
  ```python
  prefs.defaults["kfx_conv_path"] = ""
  prefs.defaults["content_type"] = "EBOK"
  prefs.defaults["word_wise"] = False
  prefs.defaults["auto_download"] = True
  ```
- `ConfigWidget` factory / class:
  - Lazily import Qt widgets from `qt.core` (`QWidget`, `QFormLayout`, `QLineEdit`, `QComboBox`, `QCheckBox`, `QPushButton`, `QHBoxLayout`, `QFileDialog`, `QLabel`) inside widget construction/helper so module import never fails in headless CLI or `unittest` environments.
  - Compatible with both PyQt5 (Calibre 5) and PyQt6 (Calibre 6–9) via Calibre's `qt.core` shim.
  - Exposes `save_settings()` persisting `kfx_conv_path`, `content_type`, `word_wise`, and `auto_download` to `prefs`.
  - Browse button uses `QFileDialog.getOpenFileName` to pick `kfx-conv` / `kfx-conv.exe`.

### 4.4 `calibre-plugin/__init__.py`
- Version constants (single source of truth verified against `Cargo.toml`):
  - `PLUGIN_VERSION = (0, 1, 4)`
  - `PLUGIN_VERSION_STR = "0.1.4"`
- Safe imports:
  - Inside Calibre: `from calibre_plugins.kfx_converter_output import binary_manager, config`
  - Fallback outside Calibre (`ImportError`): `from . import binary_manager, config` (or relative module import) so unit tests can load the package cleanly.
  - Guard Calibre base imports (`OutputFormatPlugin`, `OptionRecommendation`, `ConversionError`, `plugin_for_output_format`, `config_dir`) cleanly for non-Calibre test runners.
- Class definition:
  ```python
  class KfxConverterOutput(OutputFormatPlugin):
      name = "KFX Converter Output"
      description = "Convert e-books directly to native Amazon KFX using kfx-converter (no Kindle Previewer required)."
      author = "hwanjongyu"
      version = PLUGIN_VERSION
      minimum_calibre_version = (5, 0, 0)
      file_type = "kfx"
      commit_name = "kfx_converter_output"
      supported_platforms = ["windows", "osx", "linux"]
  ```
- CLI / Conversion Options (`options = set(...)` of `OptionRecommendation`):
  - `kfx_content_type` (`choices=("EBOK", "PDOC")`, default from `prefs["content_type"]`, help text).
  - `kfx_word_wise` (bool, default from `prefs["word_wise"]`, help text).
  - `kfx_conv_path` (str, default from `prefs["kfx_conv_path"]`, help text).
  - `kfx_auto_download` (bool, default from `prefs["auto_download"]`, help text).
- Customization hooks:
  - `is_customizable()` → `True`
  - `config_widget()` → returns `config.ConfigWidget()`
  - `save_settings(widget)` → calls `widget.save_settings()`
- Conversion method `convert(self, oeb_book, output_path, input_plugin, opts, log)`:
  1. Resolve effective options from `opts` falling back to `config.prefs` (`kfx_content_type`, `kfx_word_wise`, `kfx_conv_path`, `kfx_auto_download`).
  2. Create `tempfile.TemporaryDirectory(prefix="kfx-converter-")`:
     - `temp_epub = os.path.join(tmpdir, "input.epub")`
     - `temp_kfx = os.path.join(tmpdir, "output.kfx")`
  3. **Serialize `oeb_book` via `EPUBOutput`:**
     - `epub_plugin = plugin_for_output_format("epub")`
     - If `epub_plugin is None`, raise `ConversionError("Calibre EPUB output plugin is unavailable.")`.
     - Clone `opts` with `copy.copy(opts)` and for each `rec` in `getattr(epub_plugin, "options", ())`, if `not hasattr(epub_opts, rec.option.name)`, set `setattr(epub_opts, rec.option.name, rec.recommended_value)` (never mutate caller's `opts`).
     - Call `epub_plugin.convert(oeb_book, temp_epub, input_plugin, epub_opts, log)`.
  4. **Resolve `kfx-conv`:**
     - `cache_root = os.path.join(config_dir, "plugins", "kfx_converter_output_cache")`
     - Call `binary_manager.resolve_kfx_conv(version=PLUGIN_VERSION_STR, explicit_path=..., auto_download=..., cache_root=cache_root, log=log)`.
     - Translate `BinaryResolutionError` → `ConversionError(str(err))`.
  5. **Invoke `kfx-conv`:**
     - Build `cmd = binary_manager.build_kfx_conv_command(binary_path, temp_epub, temp_kfx, content_type=..., word_wise=...)`.
     - Run `subprocess.run(cmd, capture_output=True, text=True, check=False, timeout=600)` (strictly `shell=False`).
     - Handle `subprocess.TimeoutExpired` and `OSError` by raising `ConversionError`.
     - Forward non-empty `stdout` lines to `log.info(...)` and non-empty `stderr` lines to `log.warning(...)` (or `log.error(...)` on failure).
     - If `proc.returncode != 0` or not `os.path.isfile(temp_kfx)` or `os.path.getsize(temp_kfx) == 0`: raise `ConversionError` containing exit code and relevant stderr.
  6. **Deliver output `.kfx`:**
     - Detect stream vs filesystem path:
       - If `output_path` has callable `.write` (Calibre sometimes passes an open binary stream): stream-copy `temp_kfx` in chunks (e.g., 64 KiB) to `output_path`. If `word_wise` is `True`, log a warning that `.sdr` sidecar files require a filesystem output path and cannot be written to a stream.
       - Else (`str` / `os.PathLike`): copy `temp_kfx` atomically to `output_path` (temp file in parent directory + `os.replace`, ensuring parent directory exists).
  7. **Safe `.sdr` sidecar copy (when `word_wise=True` and `output_path` is a filesystem path):**
     - `temp_sdr = os.path.join(tmpdir, "output.sdr")`
     - Only proceed if `os.path.isdir(temp_sdr)` and not `os.path.islink(temp_sdr)`.
     - `dest_sdr = Path(output_path).with_suffix(".sdr")`
     - If `dest_sdr.is_symlink()`: log a warning and skip (never traverse or delete a symlink target).
     - Otherwise `dest_sdr.mkdir(parents=True, exist_ok=True)` and copy each regular non-symlink file inside `temp_sdr` (preserving relative subpaths, skipping symlinks) atomically via temp file + `os.replace`. **Do NOT call `shutil.rmtree(dest_sdr)`** — unrelated existing files inside `dest_sdr` (e.g., reading position data) must be preserved.

### 4.5 `calibre-plugin/README.md`
Document:
- GUI one-click installation (*Preferences → Plugins → Load plugin from file → select `kfx-converter-calibre-plugin.zip` → restart Calibre*).
- CLI installation (`calibre-customize -a kfx-converter-calibre-plugin.zip`).
- Usage via Calibre GUI (*Convert books → Output format: KFX*) and `ebook-convert input.epub output.kfx` (with `--kfx-content-type`, `--kfx-word-wise`, `--kfx-conv-path`, `--kfx-auto-download`).
- Binary resolution order & offline/manual setup.
- Word Wise `.sdr` sidecar note (created when `word_wise=True`, English book, and filesystem output path).
- Concise comparison table vs. legacy `KFX Output` plugin (no Kindle Previewer 3 / Wine required; native Rust speed; Word Wise `.kll` built in).
- MobileRead packaging / release notes for users.

---

## 5. Deliverable 2: `scripts/build_calibre_plugin.py`

Pure Python 3 (`>=3.11` stdlib only, using `tomllib` to read `Cargo.toml`; executable with `#!/usr/bin/env python3`).

### 5.1 CLI Interface

| Flag | Required | Default | Behavior |
| :--- | :---: | :--- | :--- |
| `--version <X.Y.Z>` | No | `Cargo.toml` `[package].version` | Bare semver validated against `^\d+\.\d+\.\d+([-.][0-9A-Za-z.]+)?$` |
| `--source-dir <path>` | No | `calibre-plugin` | Plugin source directory |
| `--out <path>` | No | `kfx-converter-calibre-plugin.zip` | Output ZIP path (parent created if needed) |
| `--validate` | No | `False` | Run post-build archive checks; exit non-zero on failure |

### 5.2 Version Parity Check
- Parse `Cargo.toml` via `tomllib` for `cargo_version`.
- Parse `calibre-plugin/__init__.py` via `ast` (never executing plugin code!) to extract literal `PLUGIN_VERSION` tuple and `PLUGIN_VERSION_STR` string.
- Require:
  - `target_version == cargo_version`
  - `PLUGIN_VERSION_STR == target_version`
  - `".".join(str(x) for x in PLUGIN_VERSION) == target_version` (when bare `X.Y.Z`; for prerelease like `0.1.4-rc.1`, numeric prefix matches `PLUGIN_VERSION`)
- Fail loudly with clear stderr message on any mismatch.

### 5.3 Deterministic ZIP Packaging
- Walk `source_dir`, excluding directories named `__pycache__` and files matching `*.pyc`, `*.pyo`, `.DS_Store`, `Thumbs.db`.
- Collect relative POSIX paths sorted lexicographically (`sorted(...)`).
- Write with `zipfile.ZipFile(out_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9)`.
- For every entry construct `zipfile.ZipInfo(arcname, date_time=(1980, 1, 1, 0, 0, 0))` with:
  - `compress_type = zipfile.ZIP_DEFLATED`
  - `create_system = 3` (Unix)
  - `external_attr = 0o100644 << 16` (deterministic regular file permissions)

### 5.4 `--validate` Checks
1. Required root entries present: `__init__.py`, `plugin-import-name-kfx_converter_output.txt`, `binary_manager.py`, `config.py`.
2. Zero entries containing `__pycache__`, ending in `.pyc`/`.pyo`, or named `.DS_Store`.
3. Zero absolute paths, `..` components, or backslashes in entry names.
4. Every `.py` entry compiles cleanly via `compile(source_bytes, arcname, "exec")`.
5. No duplicate entry names.

---

## 6. Deliverable 3: `tests/test_calibre_plugin.py`

Pure Python `unittest` suite (stdlib only). All temp files cleaned via `tempfile.TemporaryDirectory()`. Zero sleeps.

### Required Test Cases
1. **`binary_manager.py` — platform mapping:** Linux/x86_64, Darwin/arm64, Windows/AMD64, and unsupported OS/arch raising `BinaryResolutionError`.
2. **`binary_manager.py` — precedence:** explicit path > `KFX_CONV_PATH` > `PATH` > cache > download; invalid explicit path and invalid `KFX_CONV_PATH` fail immediately without falling back.
3. **`binary_manager.py` — mocked HTTPS download (`tar.gz` & `zip`):** verifies `checksums.txt` lookup, SHA-256 check, single-member extraction, atomic install, POSIX `0o755` bit, and cache reuse on second call.
4. **`binary_manager.py` — security rejections:**
   - SHA-256 mismatch aborts before extraction and leaves no binary in cache.
   - `http://` URL rejected.
   - Redirect from HTTPS to `http://` or disallowed host rejected.
   - Zip-slip (`../../evil`), tar symlink member, tar hardlink member, and non-regular file rejected.
   - Oversized archive / decompressed binary exceeding size guard rejected.
5. **`binary_manager.py` — `build_kfx_conv_command`:** `EBOK`/`PDOC` (case-insensitive normalized to upper), `--word-wise=true|false`, invalid content type raises `ValueError`.
6. **`scripts/build_calibre_plugin.py`:**
   - Byte-for-byte determinism across two builds in separate temp dirs.
   - Required root files present, zero `__pycache__`/`.pyc` entries even when dummy `__pycache__/junk.pyc` exists in temp source copy.
   - Version parity check passes for `Cargo.toml` and fails on mismatched `--version` or mismatched `PLUGIN_VERSION_STR`.
7. **`calibre-plugin/__init__.py` — `convert()`:**
   - Mocked `EPUBOutput` + fake executable `kfx-conv` script: verifies cloned `opts` receives missing `EPUBOutput` defaults (caller `opts` unmutated), verifies exact CLI flags passed, verifies filesystem output path delivery, verifies binary stream output delivery (with warning when `word_wise=True`), verifies `.sdr` merge preserves unrelated existing files and skips symlinks when `word_wise=True`, and verifies non-zero exit code raises `ConversionError`.
8. **Optional live Calibre E2E test:**
   - Auto-skipped via `self.skipTest(...)` if `calibre-customize`/`ebook-convert` or built `kfx-conv` binary is absent.
   - When present (as on this host with Calibre `9.21`), uses isolated `CALIBRE_CONFIG_DIRECTORY` temp dir (never pollutes user's `~/.config/calibre`!), installs built plugin zip, runs `ebook-convert` on a minimal valid EPUB fixture to `.kfx` with `--kfx-conv-path <built kfx-conv>`, and asserts non-empty valid `.kfx` container (starts with `CONT` header).

---

## 7. Deliverable 4 & 5: Additive CI & Release Workflow Updates

### 7.1 `.github/workflows/ci.yml`
In `lint-and-format` (right after `Test package manifest generator` at L55–56), append:

```yaml
      - name: Test Calibre output plugin
        run: python3 -m unittest discover -s tests -p "test_calibre_plugin.py" -v
```

### 7.2 `.github/workflows/release.yml`
Keep all 4 pinned SHAs unchanged; keep Stage 1 `publish-*` jobs untouched.

**Inside `package-manifests` (L218–316):**
1. Keep existing steps through `Generate and validate package manifests` (L274–289) unchanged so Stage 1 manifests are produced cleanly from the OS archive checksums.
2. Add step **Build and validate Calibre output plugin** (passing `PKG_VERSION` via `env:`):
   ```bash
   set -euo pipefail
   python3 scripts/build_calibre_plugin.py \
     --version "$PKG_VERSION" \
     --source-dir calibre-plugin \
     --out dist/kfx-converter-calibre-plugin.zip \
     --validate
   PLUGIN_HASH="$(sha256sum dist/kfx-converter-calibre-plugin.zip | awk '{print tolower($1)}')"
   printf '%s  %s\n' "$PLUGIN_HASH" "kfx-converter-calibre-plugin.zip" >> artifacts/checksums.txt
   LC_ALL=C sort -k2 -o artifacts/checksums.txt artifacts/checksums.txt
   ! grep -q $'\r' artifacts/checksums.txt
   ```
3. Verify the plugin hash explicitly (and keep OS archive verification green):
   ```bash
   (cd dist && grep -F '  kfx-converter-calibre-plugin.zip' ../artifacts/checksums.txt | sha256sum -c -)
   ```
4. Add upload step using pinned `actions/upload-artifact@ea165f8d65b6e75b540449e92b4886f43607fa02 # v4`:
   - `name: calibre-plugin`
   - `path: dist/kfx-converter-calibre-plugin.zip` (**zip only**, no stray `.sha256` file!)
   - `retention-days: 7`

**Inside `release` (L318–366):**
- `pattern: release-*-*-*` continues to match only the 3 OS target artifacts (does NOT match `calibre-plugin`).
- Add download step using pinned `actions/download-artifact@d3f86a106a0bac45b974a628896c90dbdf5c8093 # v4`:
  - `name: calibre-plugin`
  - `path: artifacts`
- Existing `Verify release archives against checksums` step (`! grep -q $'\r' checksums.txt && sha256sum -c checksums.txt`) now verifies **all 3 OS archives AND `kfx-converter-calibre-plugin.zip`** before `softprops/action-gh-release` publishes `artifacts/*`.

---

## 8. Deliverable 6: `README.md` Updates

- Under `## 📦 Project Structure` (L76–172), add:
  - `calibre-plugin/` (`__init__.py`, `binary_manager.py`, `config.py`, `plugin-import-name-kfx_converter_output.txt`, `README.md`)
  - `scripts/build_calibre_plugin.py`
  - `tests/test_calibre_plugin.py`
- Under `## 🚀 Installation & Building` (L176–238), add `### Calibre Plugin (One-Click GUI & CLI)` linking to `calibre-plugin/README.md`, with GUI install steps and `calibre-customize -a kfx-converter-calibre-plugin.zip` + `ebook-convert input.epub output.kfx` quick example.

---

## 9. Security Checklist (Mandatory)

- [ ] **HTTPS-only downloads** enforced on initial request AND every redirect hop; only `ALLOWED_DOWNLOAD_HOSTS` permitted; credentialed URLs rejected.
- [ ] **Mandatory SHA-256 verification** against `checksums.txt` before opening or extracting any archive.
- [ ] **Strict single-member extraction** rejecting path traversal (`..`, absolute paths), symlinks, hardlinks, FIFOs/devices, and duplicate members.
- [ ] **Bounded memory/disk guards:** `MAX_CHECKSUMS_BYTES` (1 MiB), `MAX_ARCHIVE_BYTES` (100 MiB), `MAX_BINARY_BYTES` (100 MiB) enforced on actual bytes read.
- [ ] **Atomic installation & safe `.sdr` copy:** temp file in destination directory + `os.replace`; never follow or delete symlink targets; preserve unrelated files in `.sdr`.
- [ ] **Zero `shell=True`** anywhere in plugin or build script; `subprocess.run` always uses argument list with timeout (`600`s).
- [ ] **AST-based version check** in `build_calibre_plugin.py` (never executes plugin code).
- [ ] **Workflow hardening:** no direct `${{ ... }}` inside `run:` scripts; all values via `env:`; pinned SHAs only; `persist-credentials: false`; least-privilege job permissions.

---

## 10. Acceptance Criteria & Verification Plan

| # | Criterion | Verification Method |
| :-: | :--- | :--- |
| 1 | `calibre-plugin/binary_manager.py` has zero Calibre/Qt imports and passes all resolution/download/security tests | `python3 -m unittest discover -s tests -p "test_calibre_plugin.py" -v` |
| 2 | `scripts/build_calibre_plugin.py --validate` produces byte-for-byte deterministic, bytecode-free `kfx-converter-calibre-plugin.zip` matching `Cargo.toml` version | Unit tests + double-build SHA-256 comparison |
| 3 | `KfxConverterOutput.convert()` handles `opts` cloning, CLI args, errors (`ConversionError`), filesystem/stream outputs, and safe `.sdr` merge | Unit tests with mocked `EPUBOutput` + fake `kfx-conv` |
| 4 | Live Calibre `9.21` E2E test installs plugin into isolated temp `CALIBRE_CONFIG_DIRECTORY`, converts EPUB via `ebook-convert`, and produces valid `CONT`-header `.kfx` | Live test on host (auto-skipped in CI without Calibre/binary) |
| 5 | `ci.yml` and `release.yml` parse as valid YAML, preserve all 4 pinned SHAs, and pass checksum + security rules | YAML parse + diff audit |
| 6 | Stage 1 files (`scripts/generate_package_manifests.py`, `tests/test_package_manifests.py`, `packaging/README.md`, `docs/CLI_GUIDE.md`), `src/`, `Cargo.toml`, and `Cargo.lock` remain completely untouched | `git diff --stat` + Stage 1 tests still pass |
| 7 | `calibre-plugin/README.md` and `README.md` match actual flags, paths, and install commands | Doc diff review |
