# kfx-converter

[![Rust 2024](https://img.shields.io/badge/rust-2024%20edition-orange.svg)](https://www.rust-lang.org/)
[![CI](https://github.com/hwanjongyu/kfx_converter/actions/workflows/ci.yml/badge.svg)](https://github.com/hwanjongyu/kfx_converter/actions/workflows/ci.yml)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Zero-Dependency](https://img.shields.io/badge/runtime%20deps-zero%20Python%2FC-brightgreen.svg)]()

High-performance native EPUB to Amazon KFX (Yellowjacket / Enhanced Typesetting) e-book converter and Kindle toolchain written in Rust.

---

### Background: Bringing Word Wise to Sideloaded Books via KFX

I have always appreciated Kindle's **Word Wise** feature—it provides instant, context-aware definitions right above difficult words, significantly smoothing out the reading experience. However, while official books purchased from Amazon support Word Wise out of the box, personal collections (such as `.epub` files) do not.

To bridge this gap, I looked into converting my books into Amazon's proprietary formats. That journey led me through the evolution of Kindle formats:

* **MOBI:** The legacy format—widely compatible, but practically obsolete and lacking modern layout features.
* **AZW3 (KF8):** The standard modern format with improved CSS and typography support, yet still incapable of integrating Word Wise data.
* **KFX:** Amazon’s state-of-the-art container format, offering advanced typesetting, enhanced hyphenation, and crucially, native support for **Word Wise**.

Because of this, **adding first-class support for the KFX format became my absolute primary objective.** Without KFX, achieving a true, seamless Word Wise experience simply wasn't possible.

The major catch, however, is that producing valid KFX files typically relies on proprietary tools like Amazon Kindle Previewer, which generally require a full Windows environment to run reliably. Hitting this wall of OS-level limitations and platform dependencies made it abundantly clear: there is a pressing need for a **truly universal converter**—one capable of generating KFX files and embedding Word Wise data across any platform without the friction of OS-bound software.

---

## ⚡ Key Highlights

- **Zero Python / Calibre Runtime Dependencies**: Direct binary generation of Amazon KFX containers and Ion serialization without requiring external Python scripts, Calibre plugins, or Java/C runtimes.
- **Pure-Rust Amazon Ion Serializer**: Custom implementation of binary Amazon Ion 1.0 (Binary Version Marker `0xE0 0x01 0x00 0xEA`, 7-bit `VarUInt`/`VarInt`, and type descriptors).
- **Yellowjacket (YJ) Container Packaging**: Complete adherence to the 18-byte `CONT` header, `bcIndexTab` chunk indexing, and `ENTY` envelope wrapping.
- **Full Locator & Position Mapping**: Emits Amazon Kindle internal locator suites including `$609` (section position ID map), `$264` (position map), `$265` (position ID map), `$550` (350 chars/location map), and `$621` (`yj.location_pid_map`).
- **EPUB-to-KFX Links, Anchors & Footnote Popups**: Full two-pass internal cross-chapter/fragment hyperlink resolution and allowlisted external URIs (`http://`, `https://`, `mailto:`) emitted as `$266 anchor` entities, `$179 link_to` + `style_link` (SID `890`) across both prose and `Block::List` rich link spans, and `$617 yj.note` pop-up footnotes in `$597 auxiliary_data`.
- **Kindle OS Crash Mitigation (Section Fragmentation)**: Preserves native EPUB chapter boundaries while splitting oversized sections exceeding `1,000,000` characters or `10,000` blocks (`DEFAULT_MAX_SECTION_CHARS` / `DEFAULT_MAX_SECTION_BLOCKS` in `src/ir.rs`), plus author CSS forced page breaks (`page_break_before` / `page_break_after`), with TOC, Page-List, and internal link remapping to guard against Kindle's 240MB `pmond` memory ceiling.
- **Reading Enhancements**:
  - **Word Wise Sidecars (`.kll`)**: Enabled by default (`-w true`); clean-room bring-your-own dictionary design that extracts lemma index metadata (zero definitions or examples) read-only from your own Kindle's `kll.en.en.klld` via `--import-klld`, auto-extraction on connected devices, `KFX_WORDWISE_DICT`, or `--word-wise-dict` (disable cleanly via `--word-wise false`).
  - **Cover Thumbnails**: Generates baseline JPEG thumbnails matching Kindle display requirements (`EBOK` or `PDOC` via `-c/--content-type`).
- **Universal Kindle Synchronization**: Automated device detection and sideloading supporting all Kindle generations (Paperwhite, Oasis, Voyage, Basic, Scribe, Colorsoft) across USB Mass Storage (UMS), Linux GVFS MTP (`/run/user/$UID/gvfs/mtp:*`), Windows/macOS volumes, and headless sysfs probing with `KINDLE_ROOT` overrides.
- **Automated Multi-Platform CI/CD**: GitHub Actions pipelines testing **Linux, macOS, and Windows** runners with zero-warning lint gates (`-D warnings`) and test-gated releases.
- **Dual Frontends**: Fast CLI tool (`kfx-conv`) and modern GPU-accelerated desktop UI (`kfx-studio` powered by GPUI with embedded Windows PE version metadata and GPUI UAC manifest).

---

## 🏗️ Architecture Overview

```mermaid
flowchart TD
    subgraph Ingestion
        EPUB[EPUB Source File] -->|EpubReader| IR[Intermediate Representation: BookIR]
    end

    subgraph Transformation & Fragmentation
        IR -->|Boundary & Page-Break Fragmentation| FRAG[Sub-fragmented Sections <br/><i>Guards 240MB pmond ceiling</i>]
    end

    subgraph Packaging Engine
        FRAG -->|KfxPackager| PKG[Entity Assembly]
        SYM[Yellowjacket Symbol Table<br/><i>$0..851 standard, $852+ local</i>] --> PKG
        ION[IonWriter<br/><i>Binary Ion 1.0 Serializer</i>] --> PKG
        PKG -->|CONT / ENTY Writer| KFX[Output .kfx Container]
    end

    subgraph Enhancements & Sideloading
        IR -->|CoverOptimizer| THUMB[Cover Thumbnail JPEG]
        IR -->|WordWiseBuilder| KLL[LanguageLayer .kll SQLite DB]
        KFX --> SYNC[KindleSync Engine]
        THUMB --> SYNC
        KLL --> SYNC
        SYNC -->|USB UMS / GVFS MTP| KINDLE[Amazon Kindle Device]
    end
```

---

## 📦 Project Structure

```
kfx_converter/
├── Cargo.toml                           # Package configuration and feature flags
├── build.rs                             # OUT_DIR Linux native library locator & Windows PE resources
├── .github/workflows/
│   ├── ci.yml                           # Multi-platform (Linux, macOS, Windows) CI lint/test/coverage/docs/wasm pipeline
│   ├── pages.yml                        # GitHub Pages deployment workflow for WASM browser demo
│   └── release.yml                      # Test-gated cross-platform release & package-manager publishing workflow
├── calibre-plugin/
│   ├── __init__.py                      # Calibre OutputFormatPlugin (`KfxConverterOutput`)
│   ├── binary_manager.py                # Pure-stdlib kfx-conv locator & verified HTTPS downloader
│   ├── config.py                        # JSONConfig storage & lazy Qt5/Qt6 preferences widget
│   ├── plugin-import-name-kfx_converter_output.txt  # Calibre namespace marker
│   └── README.md                        # Calibre plugin installation & usage guide
├── packaging/
│   └── README.md                        # Maintainer guide for Homebrew, Scoop, and WinGet distribution
├── scripts/
│   ├── build_calibre_plugin.py          # Deterministic, bytecode-free Calibre plugin ZIP builder
│   ├── build_wasm_demo.py               # Pure-stdlib WASM browser demo builder & validator
│   └── generate_package_manifests.py    # Pure-stdlib generator & validator for Homebrew, Scoop, and WinGet manifests
├── wasm/
│   ├── Cargo.toml                       # Raw C-ABI wasm32 cdylib bridge crate (`kfx-converter-wasm`)
│   └── src/lib.rs                       # In-memory EPUB→KFX / inspect C-ABI exports
├── web/
│   ├── index.html                       # Zero-dependency browser demo UI (strict CSP, no CDN)
│   ├── style.css                        # Responsive light/dark styling
│   ├── kfx-wasm.js                      # Dual browser + Node 22 ES module wrapper (raw C-ABI)
│   ├── app.js                           # textContent-only DOM controller
│   └── README.md                        # Local build, preview, and privacy architecture notes
├── tests/
│   ├── test_calibre_plugin.py           # Unit tests & optional live Calibre E2E test for plugin
│   ├── test_package_manifests.py        # Unit tests and release.yml matrix cross-check for manifest generator
│   └── test_wasm_demo.mjs               # Node.js v22 E2E test against compiled WASM module
├── src/
│   ├── lib.rs                           # Core library definitions and re-exports
│   ├── main.rs                          # CLI entry point (`kfx-conv`)
│   ├── symbols.rs                       # 852-entry Yellowjacket symbol table and KfxSymbol enum
│   ├── ion.rs                           # Binary Amazon Ion serializer and ENTY wrapper
│   ├── container.rs                     # CONT header and bcIndexTab chunk reader/writer
│   ├── css.rs                           # CSS parser, font ratio, and element style cache
│   ├── epub/                            # Modular streaming EPUB ingestion subsystem
│   │   ├── mod.rs                       # EpubReader public facade and comprehensive tests
│   │   ├── archive.rs                   # Zip decompression safety limits and bomb protection
│   │   ├── css_style.rs                 # CSS declaration sanitizer and font-size buckets
│   │   ├── dropcap.rs                   # Opening quote detection and drop-cap heuristics
│   │   ├── nav.rs                       # NCX & NAV navigation, TOC and page-list separation
│   │   ├── opf.rs                       # OPF package parsing and manifest resolution
│   │   ├── ruby.rs                      # Furigana state machine (RubyState)
│   │   └── xhtml/                       # Modular Quick-XML XHTML parser & tests
│   │       ├── mod.rs                   # Public facade, link context, and re-exports
│   │       ├── helpers.rs               # Tag/footnote/style stacks & element classifiers
│   │       ├── parser.rs                # XhtmlParser state machine & event handlers
│   │       └── tests.rs                 # XHTML parser unit and regression tests
│   ├── ir.rs                            # Book intermediate representation and section fragmenter
│   ├── packager/                        # Modular Yellowjacket packaging engine
│   │   ├── mod.rs                       # Packager module exports
│   │   ├── core.rs                      # KfxPackager two-pass orchestrator and atomic file writer
│   │   ├── accumulator.rs               # TextAccumulator ($145 content 8 KiB chunking)
│   │   ├── error.rs                     # PackagerError types
│   │   ├── types.rs                     # Shared packager staging structs
│   │   ├── locators.rs                  # Locator maps ($264, $265, $550, $609, $621)
│   │   ├── metadata.rs                  # Book metadata, capabilities, and content features
│   │   ├── navigation.rs                # TOC, reading orders, and page-list nav containers
│   │   ├── resources.rs                 # External resources ($164) and raw binary payloads ($417)
│   │   ├── storylines.rs                # Sections ($260), storylines ($259), anchors ($266), yj.note ($617)
│   │   ├── styles.rs                    # Style dictionary assembly ($157, including style_link 890)
│   │   ├── symbols.rs                   # Local symbol interning and SID allocation ($852+)
│   │   └── tests/                       # Modular packager unit and regression tests
│   │       ├── mod.rs                   # Shared test helpers & core container/ID tests
│   │       ├── resources.rs             # Resource, cover, image, GIF, SVG & font tests
│   │       ├── styles_and_metadata.rs   # Styles, headings, CSS, dropcaps & $490/$585 tests
│   │       └── links_and_navigation.rs  # TOC, page-list, links, tables & footnote tests
│   ├── pipeline.rs                      # Unified ConversionPipeline orchestrator
│   ├── validator/                       # Preflight Yellowjacket entity, link, and reference validator
│   │   ├── mod.rs                       # ValidationError, ValidationReport & container checks
│   │   ├── walk.rs                      # WalkContext & recursive Ion field validators
│   │   └── tests.rs                     # Preflight validator unit and regression tests
│   ├── sync/                            # Universal Kindle sync subsystem
│   │   ├── mod.rs                       # KindleSync facade and DEVICE_SYNC_LOCK
│   │   ├── catalog.rs                   # Device library scanning and stale .sdr cleanup
│   │   ├── device.rs                    # UMS, GVFS MTP, Windows/macOS, sysfs USB & eject
│   │   ├── sanitize.rs                  # FAT32/VFAT filename, DOS name, ASIN & tag sanitization
│   │   ├── transfer.rs                  # Non-blocking MTP/UMS file transfer helpers
│   │   └── types.rs                     # KindleDeviceInfo, KindleBookFile & SyncError types
│   ├── enhancements/
│   │   ├── mod.rs
│   │   ├── cover.rs                     # Baseline JPEG thumbnail & content image optimizer
│   │   ├── dictionary.rs                # Clean-room dynamic WWK1 dictionary & stemming engine
│   │   ├── klld_extractor.rs            # Read-only .klld lemma index extractor (no definitions)
│   │   ├── sdr.rs                       # Unified .sdr sidecar deployment
│   │   └── word_wise.rs                 # Kindle SQLite Word Wise sidecar generator
│   └── ui/                              # GPUI Desktop Application (`kfx-studio`)
│       ├── main.rs                      # Desktop GUI binary entry point
│       ├── state.rs                     # GUI application state and caching helpers
│       ├── theme.rs                     # UI color palettes and styling
│       └── app/                         # Modular GPUI view and controller components
│           ├── mod.rs
│           ├── actions.rs
│           ├── components.rs
│           ├── converter.rs
│           ├── dual_pane.rs
│           ├── folder_browser.rs
│           ├── header.rs
│           └── kindle_explorer.rs
└── docs/
    ├── README.md                        # Documentation hub index and navigation map
    ├── ARCHITECTURE.md                  # Technical architecture and subsystems
    ├── FORMAT_SPEC.md                   # KFX / Yellowjacket container format specification
    ├── CLI_GUIDE.md                     # Detailed CLI user guide and device sync
    ├── YELLOWJACKET.md                  # In-depth Yellowjacket rendering engine monograph
    ├── WORD_WISE.md                     # Amazon Word Wise & LanguageLayer database monograph
    ├── multi_model_review_report.md     # Multi-model consensus audit
    ├── specs/                           # Phase 1 technical specifications
    └── qa/                              # Phase 2 QA verification reports
```

---

## 🚀 Installation & Building

### Package Managers (Recommended)

> **Note:** Homebrew Tap, Scoop Bucket, and WinGet packages are published automatically on tagged releases once the maintainer enables each distribution secret (see [`packaging/README.md`](packaging/README.md)). Prebuilt archives are always available on GitHub Releases.

- **Homebrew (macOS / Linux — `kfx-conv` CLI):**
  ```bash
  brew tap hwanjongyu/tap
  brew install kfx-converter
  ```
- **Scoop (Windows — `kfx-conv` + `kfx-studio`):**
  ```powershell
  scoop bucket add kfx https://github.com/hwanjongyu/scoop-bucket
  scoop install kfx-converter
  ```
- **WinGet (Windows — `kfx-conv` + `kfx-studio`):**
  ```powershell
  winget install hwanjongyu.KfxConverter
  ```
- **Prebuilt Archives (GitHub Releases):**
  Download the archive and `checksums.txt` for your platform (`x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, or `x86_64-pc-windows-msvc`) from the [Releases page](https://github.com/hwanjongyu/kfx_converter/releases).

### Zero-Install Browser Demo (WebAssembly)

Convert DRM-free EPUB files to KFX or inspect `.kfx` containers **100% locally in your browser** via WebAssembly (no uploads, no external CDN scripts, no installation required — see [`web/README.md`](web/README.md)). Note that Word Wise (`.kll` SQLite sidecars) and USB/MTP Kindle sync require the native CLI, GUI, or Calibre plugin:

```bash
python3 scripts/build_wasm_demo.py --out-dir dist/web --validate
python3 -m http.server -d dist/web 8080
```

### Calibre Plugin (One-Click GUI & CLI)

Convert EPUB, AZW3, MOBI, FB2, DOCX, and other Calibre formats directly to native KFX inside Calibre without Kindle Previewer 3 or Wine (see [`calibre-plugin/README.md`](calibre-plugin/README.md)):

- **GUI:** Download `kfx-converter-calibre-plugin.zip` from [GitHub Releases](https://github.com/hwanjongyu/kfx_converter/releases), then open Calibre → **Preferences → Plugins → Load plugin from file**, select the `.zip`, and restart Calibre.
- **CLI:**
  ```bash
  calibre-customize -a kfx-converter-calibre-plugin.zip
  ebook-convert input.epub output.kfx
  ```

### Prerequisites

- [Rust](https://rustup.rs/) (2024 edition, 1.85+ recommended)
- **Linux GUI system packages** (required if compiling with `--features gui` or `--all-features`, matching `.github/workflows/ci.yml`):
  ```bash
  sudo apt-get update
  sudo apt-get install -y --no-install-recommends \
    pkg-config \
    libasound2-dev \
    libxkbcommon-dev \
    libxkbcommon-x11-dev \
    libvulkan-dev \
    libwayland-dev \
    libfontconfig1-dev
  ```

### Build the CLI (`kfx-conv`)

```bash
# Build the default CLI binary
cargo build --release --bin kfx-conv

# Output binary will be at:
# target/release/kfx-conv
```

### Build and Run the GPUI Desktop GUI (`kfx-studio`)

The desktop GUI uses the high-performance GPUI framework. Enable the `gui` feature flag:

```bash
# Build the GUI binary
cargo build --release --bin kfx-studio --features gui

# Run the pre-built release binary directly
./target/release/kfx-studio

# Or build and launch directly via Cargo
cargo run --release --bin kfx-studio --features gui
```

---

## 💻 CLI Usage (`kfx-conv`)

```
High-performance native EPUB to Amazon KFX converter

Usage: kfx-conv [OPTIONS] <INPUT>

Arguments:
  <INPUT>  Input EPUB or KFX file path

Options:
  -o, --output <OUTPUT>              Output destination path
  -i, --inspect                      Inspect / dump KFX container metadata and chunks
  -s, --sync                         Automatically synchronize converted book to connected Kindle device
  -w, --word-wise[=<WORD_WISE>]      Generate Word Wise sidecar (.kll) [default: true] [possible values: true, false]
      --word-wise-dict <PATH>        Explicit path to a Word Wise dictionary cache (.wwk1) or Kindle .klld database
      --import-klld <PATH>           Import lemma index metadata (no definitions) from a Kindle .klld file into the local WWK1 cache
  -c, --content-type <CONTENT_TYPE>  Kindle content definition environment type (EBOK for books/lockscreen, PDOC for personal documents) [default: EBOK] [possible values: EBOK, PDOC]
  -h, --help                         Print help
  -V, --version                      Print version
```

> **Note:** Both `--word-wise=false` and space-separated `--word-wise false` / `-w false` forms are supported (`-w` without a value keeps Word Wise enabled).

### Examples

#### 1. Basic Conversion (Word Wise Enabled by Default)
Convert an EPUB file into a native `.kfx` book with an accompanying Word Wise `.kll` sidecar:
```bash
kfx-conv book.epub -o book.kfx
```

#### 2. Conversion Without Word Wise
Disable Word Wise `.kll` generation explicitly:
```bash
kfx-conv book.epub -o book.kfx --word-wise false
# or: kfx-conv book.epub -o book.kfx --word-wise=false
```

#### 3. Convert as Personal Document (`PDOC`) & Auto-Sync to Kindle
Convert an EPUB (as `EBOK` by default, or `PDOC` with `-c PDOC`), optimize its cover thumbnail, compile Word Wise glosses, and automatically sideload directly to a connected Kindle device:
```bash
kfx-conv book.epub -s
# Or target PDOC content type explicitly:
kfx-conv book.epub -c PDOC -s
```

#### 4. Inspect an Existing KFX File
Examine the internal chunk hierarchy and symbol types of any KFX container:
```bash
kfx-conv book.kfx -i
```

Output:
```text
Valid KFX Container:
  Version: 2
  Header Length: 42 bytes
  ContainerInfo Offset: 88 bytes
  ContainerInfo Length: 124 bytes
  Total Chunks: 14
    [0] ID: 852, Type: bcContId ($409), Offset: 212, Length: 64 bytes
    [1] ID: 853, Type: book_metadata ($490), Offset: 276, Length: 512 bytes
    [2] ID: 854, Type: section ($260), Offset: 788, Length: 4096 bytes
    ...
```

---

## 🧪 Testing

Run standard unit and integration tests across the entire project:

```bash
# Run core library tests without default features
cargo test --lib --no-default-features

# Run full test suite (CLI + GUI + Integration)
cargo test --all-features
```

---

## ⚠️ Disclaimer

`kfx-converter` is an independent open-source project and is **not affiliated with, endorsed by, or sponsored by Amazon.com, Inc.** "Amazon", "Kindle", "KFX", and "Word Wise" are trademarks of Amazon.com, Inc. or its affiliates. This tool is intended strictly for **personal use with DRM-free e-books** and is **not intended for KDP commercial publishing**.

No proprietary Amazon dictionary blobs or definition prose are distributed with this repository. Word Wise metadata is extracted locally and read-only from the user's own Kindle device (`system/kll/kll.en.en.klld`).

---

## 📄 License

This project is licensed under the [MIT License](LICENSE).
