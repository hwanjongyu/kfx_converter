# KFX Converter Output — Calibre Plugin

One-click conversion from any Calibre-supported e-book format (EPUB, AZW3, MOBI,
FB2, DOCX, HTMLZ, etc.) to **native Amazon KFX** using the Rust
[`kfx-converter`](https://github.com/hwanjongyu/kfx_converter) engine — **no
Amazon Kindle Previewer 3, Wine, or external Python packages required**.

Compatible with Calibre **5.0–9.x** (PyQt5 and PyQt6, embedded Python 3.8–3.14)
on Linux (`x86_64`), macOS (`arm64`), and Windows (`x86_64`).

---

## Installation

Download `kfx-converter-calibre-plugin.zip` from the
[GitHub Releases](https://github.com/hwanjongyu/kfx_converter/releases) page
(or build it locally with `python3 scripts/build_calibre_plugin.py --validate`).

### GUI (One-Click)
1. Open Calibre → **Preferences** → **Plugins**.
2. Click **Load plugin from file**.
3. Select `kfx-converter-calibre-plugin.zip` and confirm.
4. Restart Calibre when prompted.

### CLI
```bash
calibre-customize -a kfx-converter-calibre-plugin.zip
```

---

## Usage

### Calibre GUI
1. Select one or more books → **Convert books**.
2. Choose **Output format: `KFX`** (top-right dropdown).
3. Optionally adjust **KFX Converter Output** settings (`content_type`,
   `word_wise`, `word_wise_dict`, binary path, auto-download) in the left sidebar or under
   **Preferences → Plugins → Conversion output → KFX Converter Output →
   Customize plugin**.
4. Click **OK**.

### `ebook-convert` CLI
```bash
# Default conversion (EBOK, Word Wise off unless enabled)
ebook-convert input.epub output.kfx

# Personal document with Word Wise sidecar (.sdr/.kll) enabled
ebook-convert input.epub output.kfx --kfx-content-type PDOC --kfx-word-wise

# Use an explicit local kfx-conv binary (offline / custom build)
ebook-convert input.epub output.kfx --kfx-conv-path /path/to/kfx-conv
```

| Option | Default | Description |
| :--- | :---: | :--- |
| `--kfx-content-type` | `EBOK` | Kindle content type: `EBOK` (books/lockscreen) or `PDOC` (personal documents). |
| `--kfx-word-wise` | `False` | Generate Word Wise LanguageLayer (`.kll`) sidecars in `<output>.sdr/` for English books. |
| `--kfx-word-wise-dict` | `""` | Optional explicit path to a local `WWK1` cache (`.wwk1`) or Kindle `.klld` database. |
| `--kfx-conv-path` | `""` | Explicit path to `kfx-conv` executable (fails fast if invalid). |
| `--kfx-auto-download` | `True` | Download a SHA-256 verified release binary if none is found locally. |

> **Clean-room Word Wise dictionary note:** `kfx-converter` does **not** bundle any Amazon
> dictionary data. Before enabling Word Wise, connect your Kindle (auto-extracted read-only on
> first run), run `kfx-conv --import-klld /path/to/system/kll/kll.en.en.klld` to build your local
> `WWK1` lemma cache (`0o600` on Unix; zero definitions or example sentences are read or cached),
> or set `word_wise_dict` / `--kfx-word-wise-dict`.

> **Word Wise `.sdr` note:** Sidecar files are merged non-destructively into
> `<output_stem>.sdr/` only when `word_wise` is enabled, the book is English,
> and Calibre writes to a filesystem path (stream outputs emit a warning and
> skip `.sdr` writes). Existing unrelated files inside `.sdr/` are preserved;
> symlink destinations and entries are skipped for safety.

---

## Binary Resolution & Security

`binary_manager.py` locates `kfx-conv` in strict precedence order:
1. Explicit plugin setting / `--kfx-conv-path` (fails immediately if invalid).
2. `KFX_CONV_PATH` environment variable (fails immediately if invalid).
3. System `PATH` and standard package-manager paths (`/opt/homebrew/bin`,
   `/usr/local/bin`, `~/.cargo/bin`, `%USERPROFILE%\scoop\shims`).
4. Plugin cache (`<calibre-config-dir>/plugins/kfx_converter_output_cache/v<version>/<target>/`).
5. Verified on-demand **HTTPS-only** download from GitHub Releases:
   - Enforces allowlisted hosts (`github.com`, `objects.githubusercontent.com`,
     `release-assets.githubusercontent.com`) on the initial request and every
     redirect hop (max 5 redirects, rejects credentialed/non-HTTPS URLs).
   - Verifies the archive SHA-256 against `checksums.txt` **before** opening
     or extracting the archive.
   - Extracts only the single expected binary member with strict size limits
     (100 MiB) and rejects path traversal, symlinks, hardlinks, and duplicates.
   - Installs atomically via temp file + `os.replace`.

For fully offline or unsupported platforms (e.g., `x86_64` macOS or `arm64`
Linux), install or build `kfx-conv` manually and set `kfx_conv_path` or
`KFX_CONV_PATH`.

---

## Comparison vs. Legacy `KFX Output` Plugin

| Feature | `KFX Converter Output` (this plugin) | Legacy `KFX Output` |
| :--- | :--- | :--- |
| External engine required | None (standalone Rust `kfx-conv`) | Amazon Kindle Previewer 3 (Windows/macOS) |
| Linux support | Native (`x86_64`) | Requires Wine |
| Word Wise (`.kll`) sidecars | Clean-room bring-your-own `.klld` / local `WWK1` cache | Not included |
| Plugin ZIP size | Tiny pure-Python wrapper | Pure-Python wrapper + large Previewer install |
| Integrity verification | Mandatory SHA-256 check against `checksums.txt` | Installer-managed |

---

## MobileRead / Distribution Notes

- Releases publish the deterministic, bytecode-free
  `kfx-converter-calibre-plugin.zip` alongside the release `checksums.txt`.
- Manual submission to the MobileRead Calibre Plugins forum / index should
  reference the exact GitHub Release download URL, SHA-256 digest from
  `checksums.txt`, Calibre compatibility (`>= 5.0.0`), and the MIT license.
- Direct Kindle USB/MTP syncing is intentionally out of scope for the plugin;
  use Calibre's built-in **Send to device** or `kfx-conv -s` directly.

---

## Disclaimer

`kfx-converter` and its Calibre plugin are independent open-source tools and are **not affiliated
with, endorsed by, or sponsored by Amazon.com, Inc.** "Amazon", "Kindle", "KFX", and "Word Wise"
are trademarks of Amazon.com, Inc. or its affiliates. This software is intended strictly for
**personal use with DRM-free e-books** and is not intended for KDP commercial publishing.
