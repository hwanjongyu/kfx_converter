# Specification: EPUB 3 Standard Corpus Support & Implementation Plan

> **Status:** Complete (M0–M4 Verified)
> **Scope:** Comprehensive EPUB 3.3 gap analysis, automated conformance corpus harness design (`M0`), and phased implementation roadmap (`M1`–`M4`) grounded in `kfx-converter` `v0.1.5` (`edition = "2024"`, workspace `[".", "wasm"]`).
> **Target Output File:** `docs/spec-epub3-corpus-support.md`
> **Non-Goal of Phase 1:** Zero edits to `src/**/*.rs`, `Cargo.toml`, `Cargo.lock`, `scripts/`, or `.github/workflows/`.

---

## 1. Executive Summary & Honest Scope Boundary

`kfx-converter` already handles core reflowable EPUB 2/3 prose, nested TOC/page-list navigation, footnotes (`$617 yj_note`), Japanese ruby (`$756 ruby_content`), dropcaps (`src/epub/dropcap.rs`), basic CSS cascading, and `KfxPreflightValidator` integrity checks automatically inside `KfxPackager::package()` (`src/packager/core.rs:216-218`). However, **we have not yet measured `kfx-conv` systematically against the official W3C EPUB 3.3 test suites or real-world EPUB 3 books**. Source inspection also exposes concrete packaging, navigation, i18n, CSS, semantic HTML5, and content-leak defects.

Rather than promising impossible "100% EPUB 3 in KFX" parity, this plan splits EPUB 3.3 explicitly into **three honesty-bounded tiers**:

### 1.1 Tier Definitions

| Tier | Name | Guarantee | Examples |
| :--- | :--- | :--- | :--- |
| **Tier 1** | **KFX-Native Reflowable EPUB 3** | Full structural/semantic fidelity in KFX output, verified by corpus scorecard and `KfxPreflightValidator`. Zero unintended content loss or leakage. | OPF 3.3 metadata (`dcterms:modified`, `refines`, `role`, `page-progression-direction`), `manifest` `fallback` chains, `spine` `linear="no"`, `nav.xhtml` (`hidden` handling, real `landmarks`/`<guide>`, `toc`, `page-list`), `epub:type="pagebreak"`/`role="doc-pagebreak"`, RTL & vertical CJK (`$560`, `$192`, `$425`), ruby positioning (`$762..$770`), `<pre>` block fix, `dl`/`dt`/`dd`, `figure`/`figcaption`, CSS typography (`text-transform: lowercase`, `color`, essential selectors), `epub:switch` default selection. |
| **Tier 2** | **KFX-Partial / Best-Effort Fidelity** | Structural mapping or deterministic fallback (no text leakage, no panic, no firmware crash risk). Advanced native Yellowjacket encodings are **gated behind explicit validation** against real Kindle hardware or KFX Output reference samples. | Native KFX tables (`$278`/`$279` + `$148`/`$149` + `$629`/`$630`/`$751`/`$753`/`$821..$825`) vs enhanced flattened tables; native lists (`$276`/`$277`); embedded fonts (`$262 font` / `$418 bcRawFont` / `$463 PRIVATE_doc_fonts`) vs Kindle system fonts; inline/external `<svg>` raster fallback vs `$272 kvg` gate; `<math>` MathML clean alt/plain fallback vs `$688..$690` gate; `<details>`/`<summary>` unrolled static fallback; complex CSS combinators/box properties. |
| **Tier 3** | **Fundamentally Incompatible with KFX Reflowable** | **Graceful degradation + structured warning + zero panic.** Features are intentionally stripped or downgraded cleanly with explicit machine-readable diagnostics (`EXPECTED_UNSUPPORTED`) rather than leaking junk text or emitting invalid fragments. | JavaScript / EPUB scripting (`<script>`, `scripted`), SMIL Media Overlays (`media-overlay`, `.smil`), live `<audio>` / `<video>` playback, `<canvas>`, `<iframe>`, interactive `<object>` embeds, interactive fixed-layout (`rendition:layout="pre-paginated"` with scripting/spreads), remote live resources (`remote-resources`). |

### 1.2 Real-Device Compatibility Warning (`libYJSDK`)

> [!WARNING]
> Passing `KfxPreflightValidator` (`src/validator/mod.rs`) confirms structural/symbol/reference invariants of the KFX container, **not** Kindle firmware rendering safety. Emitting unverified Yellowjacket fragments — especially:
> - Embedded fonts (`$262 Font`, `$418 Bcrawfont`, `$463 PrivateDocFonts`)
> - Vector graphics (`$272 Kvg`, `$686 KvgContentType`, `$273 Shape`)
> - Native MathML (`$688 Math`, `$689 Mathsegment`, `$690 Mathml`)
> - Native KFX tables (`$278 Table`, `$279 TableRow` + `yj_table` / `yj_table_viewer` feature negotiation in `src/packager/metadata.rs:193-258`)
> - Vertical writing / bidi / ruby layout extensions (`$558`/`$559`, `$674..$682`, `$762..$770`)
>
> carries real **Kindle firmware crash risk (`libYJSDK`)** if even one nested Ion field type, symbol ID, or `content_features` version (`$585`) deviates from Amazon KFX Output conventions. Therefore, every Tier 2 native Yellowjacket encoder introduced in `M2`–`M3` **must** remain gated behind feature validation against real Kindle hardware (or verified KFX Output reference dumps) before becoming the default emission path.

---

## 2. Corpus Selection & Automation Harness Design

### 2.1 Architecture Decision Records (`ADR-001`–`ADR-003`)

#### ADR-001: External Pinned Corpora Downloaded On-Demand (Zero Git Binary Bloat)
- **Decision:** Keep all EPUB test corpora **out of Git**. Store only a small pinned JSON manifest at `tests/fixtures/epub3_corpus_manifest.json` containing repository URLs, pinned 40-char commit SHAs / release tags, relative test paths, license notes, expected tier classifications, and SHA-256 checksums. Download corpora on-demand into `.cache/epub3-corpus/` (added to `.gitignore` in `M0`).
- **Corpora (Unpacked Directory Reality):** Both `w3c/epub-tests` (`eb2a2eb0ba49c3dc9885c825739bd6315b49587f`, `tests/` contains 211 unpacked EPUB directories) and `IDPF/epub3-samples` (`7651e2002b631e6577fadf7e9e0692fa6efb8746`, `30/` contains unpacked EPUB directories) are stored upstream as **unpacked EPUB directories**, NOT pre-packaged `.epub` binaries. Therefore, `scripts/run_epub3_corpus.py` packs each unpacked directory deterministically into a compliant `.epub` (`mimetype` as the **first** entry using `ZIP_STORED`, remaining entries sorted using `ZIP_DEFLATED`) inside `.cache/epub3-corpus/`.
  1. **`w3c/epub-tests`** (pinned SHA `eb2a2eb0ba49c3dc9885c825739bd6315b49587f`) — Authoritative EPUB 3.3 feature conformance tests (atomic, single-feature micro-EPUBs covering all 13 W3C categories). License: W3C Software and Document License.
  2. **`IDPF/epub3-samples`** (pinned SHA `7651e2002b631e6577fadf7e9e0692fa6efb8746`) — Real-world showcase EPUB 3 publications (including CJK/RTL, MathML, SVG, audio/media overlays, scripting, FXL, and rich typography). License: varies per sample (CC/public domain — manifest records per-file license and excludes any restrictive items).
  3. **`Standard Ebooks` (optional curated subset, 5 titles)** — High-craft modern reflowable EPUB 3.3 books with clean CSS, semantics, footnotes, and typography. Downloaded only when `--include-standard-ebooks` is passed (respecting rate limits and User-Agent etiquette).
- **Why:** Committing hundreds of binary `.epub` blobs bloats Git history forever, complicates licensing audits, and slows every clone. A SHA-256-pinned manifest gives reproducibility with zero repo bloat.
- **Rejected Alternative:** Vendoring `w3c/epub-tests` as a Git submodule — pulls unnecessary assets/history and still fails for `Standard Ebooks` / selective per-sample licensing.

#### ADR-002: Stdlib Python 3 Harness + Lightweight CLI Machine-Readable Reporting
- **Decision:** Implement `scripts/run_epub3_corpus.py` using **Python 3 standard library only** (matching existing repository scripts `scripts/build_calibre_plugin.py`, `scripts/build_wasm_demo.py`, and `scripts/generate_package_manifests.py`).
  - Current gap: `kfx-conv` (`src/main.rs:28-82`) accepts only `input`, `-o/--output`, `-i/--inspect`, `-s/--sync`, `-w/--word-wise`, `--word-wise-dict`, `--import-klld`, and `-c/--content-type`. It has **no `--validate` or `--json` flag**, and `KfxPreflightValidator` executes automatically inside `KfxPackager::package()` (`src/packager/core.rs:216-218`). Exit codes follow Clap / runtime conventions (`0` success, `1` conversion/runtime error, `2` CLI usage/conflict error as tested in `src/main.rs:540-615`).
  - Harness strategy:
    1. In **M0 (Zero Rust changes):** Invoke `kfx-conv <epub> -o <tmp.kfx> --word-wise=false` (`-w/--word-wise` accepts an explicit `=true|false` value and defaults to `true`, so disabling Word Wise avoids unnecessary sidecar work during corpus runs). Also run `kfx-conv <tmp.kfx> --inspect` to verify container header readability (note: `--inspect` prints only header & first 10 chunks, NOT body text). Capture exit code, stderr warnings, wall-clock conversion time, output byte size, and crash/panic detection (`panic` / signal / non-zero exit). Optionally cross-check source EPUBs with local `epubcheck` if installed (never mandatory).
    2. In **M0.5 (`--json`):** Add an optional `--json` flag to `kfx-conv` emitting deterministic single-line JSON: `{"status":"ok"|"error","input_bytes":<u64>,"output_bytes":<u64>,"duration_ms":<u64>,"warnings":["..."],"warning_count":<usize>,"preflight_ok":true|false,"error":null|"..."}` (falling back to stderr parsing if non-JSON). Keep existing human output untouched.
- **Why:** Stdlib Python 3 requires zero extra runtime/CI dependencies, keeps the harness orthogonal to Rust compilation failures, and allows baseline measurement **before** modifying a single line of Rust.
- **Rejected Alternative:** A Rust integration test binary downloading corpora over HTTPS — drags TLS/HTTP dependencies into `Cargo.toml`/`Cargo.lock` and risks polluting offline `cargo test --locked`.

#### ADR-003: Opt-In Scheduled / Manual CI Workflow (Never Blocking Fast PR CI)
- **Decision:** Add a dedicated `.github/workflows/epub3-corpus.yml` triggered **only** by `workflow_dispatch` and a weekly `schedule` (`cron`), **never** on every PR push.
  - Reuse the repository's existing CI security posture (`.github/workflows/ci.yml:16-45`):
    - `permissions: contents: read`
    - `persist-credentials: false` on checkout
    - All actions pinned to **40-char commit SHAs** (e.g., `actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1`, `dtolnay/rust-toolchain@39008827e6b4319a349e9a42dfc90579dd25f1ca`, `Swatinem/rust-cache@d1527c8f67ef9af357290475d4af4b0fab8f12e0`)
    - **Zero `${{ ... }}` interpolation inside `run:` blocks** (pass workflow inputs solely via `env:`)
    - Cache `.cache/epub3-corpus/` keyed on `hashFiles('tests/fixtures/epub3_corpus_manifest.json')`
  - Upload JSON report + Markdown scorecard as workflow artifacts (`docs/corpus-scorecard.md` optionally refreshed manually or committed as a small Markdown artifact after milestone sign-off; raw JSON logs stay ignored or in artifacts).
- **Why:** External downloads, network flakes, and large sample corpora should never slow down or break fast PR CI (`ci.yml`), while weekly runs catch silent regressions against pinned EPUB 3.3 fixtures.

### 2.2 Harness Output Schema & Conformance Classifications

Each corpus test case is classified into exactly one status:

| Status | Meaning | Counts as Regression vs Baseline? |
| :--- | :--- | :--- |
| `PASS` | Exited `0`, produced valid non-empty `.kfx` passing `KfxPreflightValidator` (`--inspect` clean), zero warnings. | Yes if degrades to anything else. |
| `PASS_WITH_WARNINGS` | Exited `0`, valid `.kfx`, emitted expected/benign structured warnings (e.g., CSS property ignored). | Yes if degrades to `FAIL`/`PANIC` or new unexpected warning code appears. |
| `EXPECTED_UNSUPPORTED` | Tier 3 fixture (JS/SMIL/audio/video/interactive FXL) degraded cleanly with exit `0` + structured warning, **or** explicitly flagged non-reflowable rejection per manifest expectation. | Yes if degrades to `PANIC` or silent leak/corruption. |
| `FAIL` | Non-zero exit (non-panic), empty/corrupt KFX, or `KfxPreflightValidator` / `--inspect` header failure. *(Note: `--inspect` does not dump body text; automated text-leak assertions belong to `M0.5` `--json` / Rust integration tests in `M3`.)* | Always flagged as failing. |
| `PANIC` | Rust panic message, abort signal (`SIGABRT`/`SIGSEGV`), or timeout exceeded. | **Blocker (P0)** — must never occur on any corpus input. |

**Tracked metrics per test case:** `id`, `corpus`, `category`, `expected_tier`, `status`, `exit_code`, `duration_ms`, `input_bytes`, `output_bytes`, `warning_codes[]`, `warning_count`, `epubcheck_status` (optional), `error_excerpt`.

**Summary scorecard (`docs/corpus-scorecard.md` or CI artifact):**
- Aggregate counts & percentages by status and by W3C category
- Delta vs committed baseline JSON summary (e.g., `tests/fixtures/epub3_corpus_baseline.json` — tiny JSON numbers only, no EPUBs!)
- Top 10 warning codes and slowest 10 conversions (feeds directly into `benches/pipeline_bench.rs` if hot spots appear).

### 2.3 Harness Data Flow

```mermaid
flowchart LR
    M["tests/fixtures/epub3_corpus_manifest.json (pinned SHAs + SHA-256)"] --> F["scripts/run_epub3_corpus.py fetch"]
    F -->|"HTTPS-only, SHA-256 verify, safe extract, pack .epub (mimetype ZIP_STORED)"| C[".cache/epub3-corpus/ (gitignored)"]
    C --> R["scripts/run_epub3_corpus.py run"]
    K["target/release/kfx-conv"] --> R
    E["epubcheck (optional)"] -.-> R
    R --> J["logs/corpus-report.json (gitignored / CI artifact)"]
    R --> S["Conformance Scorecard (Markdown + diff vs baseline)"]
```

---

## 3. Complete EPUB 3.3 Feature-to-KFX Gap Matrix

Every `file:line` and symbol ID below is verified against the current repository (`src/symbols.rs`, `src/epub/**`, `src/packager/**`, `src/css.rs`, `src/ir.rs`, `src/main.rs`).

### 3.1 Category Gap Matrix (All 13 W3C `epub-tests` Categories)

| Category | Current Status in `kfx_converter` (`file:line`) | Target KFX Mapping (`src/symbols.rs`) | Tier | Effort | Priority |
| :--- | :--- | :--- | :---: | :---: | :---: |
| **`core-media-types`** | Extracts CSS, XHTML, nav/NCX, and raster `image/*` excluding SVG (`src/epub/mod.rs:369`, `src/ir.rs:454-462`). Fonts, SVG, audio, video, and SMIL are skipped silently. Manifest `fallback` attribute is ignored (`src/epub/opf.rs:10-16`). | Keep raster image pipeline; add `manifest` `fallback` resolution chain; register graceful skip + structured warning for unsupported non-core/Tier 3 media types. (Fonts/SVG tracked separately below.) | 1 (fallbacks) / 3 (av/smil) | M | P0 |
| **`pkg-opf`** | `META-INF/container.xml`: `find_opf_path_with_budget_counted` (`src/epub/archive.rs:514-551`) reads first `<rootfile>` only; multi-rendition ignored. `BookMetadata` (`src/ir.rs:85-95`) stores only `title`, `creators`, `publisher`, `language`, `identifier`, `date`, `description`, `cover_image_id`. `dcterms:modified`, `rendition:*`, `belongs-to-collection`, `role`, `file-as`, `display-seq`, `alternate-script`, `page-progression-direction` unsupported. `ManifestItem` (`src/epub/opf.rs:10-16`) checks `"cover-image"` (`opf.rs:99,377`) & `"nav"` (`src/epub/nav.rs:107-110`), ignoring `svg`, `mathml`, `scripted`, `remote-resources`, `switch`, `fallback`, `media-overlay`. `spine` is `Vec<String>` (`opf.rs:18,24`); `linear="no"`, `properties`, `toc`, `<guide>`, `<collection>` ignored. | Map `page-progression-direction` → `PageProgressionDirection` (`$425`), `BindingDirection` (`$216`), `BindingDirectionLeft` (`$220`) / `BindingDirectionRight` (`$221`). Carry `ManifestItem.fallback`/`properties` & spine `linear`/`properties` in IR. Map `<guide>` references into landmarks (`$236`/`$238`). Parse `dcterms:modified`, `refines`, `role`, `file-as`, `display-seq`, `belongs-to-collection` into metadata (`$490`/`$258`) where applicable. Multi-rendition: pick first EPUB rendition deterministically + warn. | 1 | L | P0 |
| **`nav`** | `toc` (`src/epub/nav.rs:542-766`), `page-list` (`nav.rs:581-608,737-748` + NCX fallback `156-202`), nested `<ol>/<ul>`, `<span>` headings (when `li.children` non-empty), external/blocked href filtering (`nav.rs:771-796`), NCX/heading fallbacks **implemented**. However: `landmarks` stripped from body (`src/epub/xhtml/helpers.rs:549-615`) and skipped in `nav.rs:587-589,633-635,749`; KFX landmarks (`src/packager/navigation.rs:579-651`) hardcoded to `CoverPage` (`$233`) & `Index` (`$403`) only; `hidden` attribute ignored in `nav.rs:572-645`. | Emit real EPUB `landmarks` + `<guide>` entries using `Landmarks` (`$236`), `LandmarkType` (`$238`), `Toc` (`$212`), `CoverPage` (`$233`), `Srl` (`$396`), `Index` (`$403`), `Erl` (`$408`), plus `PageList` (`$237`). Respect `hidden` on `<nav>` / `<li>` / items without breaking `toc` fallback. | 1 | M | P0 |
| **`content-xhtml`** | `blockquote` implemented (`src/epub/xhtml/parser.rs:2000-2035`). **Bugs/gaps:** `<pre>` treated as **inline** monospace (`parser.rs:1426-1427,1689-1720`) — does NOT flush open `<p>`! `figure`/`figcaption` treated like `div` (no grouping, `parser.rs:1433`). `details`/`summary` unsupported (text leaks). `dl`/`dt`/`dd` anchor-only (no list structure). `table`: `caption` emitted as preceding `<p>`, `thead`/`tbody`/`tfoot` pass-through, `colspan`/`rowspan` ignored (`parser.rs:1601-1648`, `src/ir.rs:394-398`); KFX flattens tables to `$269 text` with `\t`/`\n` (`src/packager/storylines.rs:512-563,1531-1564`); `yj_table` in `src/packager/metadata.rs:193-258` is dead-code-guarded. `list` flattens to `$269 text` without bullets/numbers (`storylines.rs:568-825,1417-1530`). `epub:switch` unsupported (both `case` and `default` emitted!). | Fix `<pre>` to flush `<p>` and emit block preformatted runs. Map `dl`/`dt`/`dd` and `figure`/`figcaption` cleanly in IR. Implement `epub:switch` (`default`-only selection, skip `case`). Phase native lists (`$276 List`, `$277 Listitem`) and native tables (`$278 Table`, `$279 TableRow`, `$148 TableColumnSpan`, `$149 TableRowSpan`, `$150 TableBorderCollapse`, `$629 YjTableFeatures`, `$630 YjTableSelectionMode`, `$751 YjLargeTables`, `$753 YjTableViewer`, `$821..$825 TableMetadata*`) **strictly behind real-device validation gate**. | 1 (`pre`, `dl`, `figure`, `switch`) / 2 (native tables, lists, `details`) | L–XL | P1 |
| **`css`** | Selectors: `tag`, `.class`, `tag.class`, `.a.b`, `::first-letter`, `:link`, `:visited` with `!important` cascade implemented. Combinators (` `, `>`, `+`, `~`), `:first-child`, `[attr]`, `#id` rejected (`src/css.rs:1205-1212`). `@media` implemented (`all`/`screen`/`amzn-kf8`/`amzn-et`); `@supports` unwrapped unconditionally; `@font-face`/`@page`/`@keyframes`/`@import` skipped. `break-before`/`after`, `page-break-before`/`after` implemented. `font-size` bucketed into 5 tokens; **`text-transform: lowercase` dropped** in `src/packager/storylines.rs:313-352`; **`color` emitted only on `:link`/`:visited`** (ignored on normal elements); `float`/`margin`/`text-indent` heuristic-only; `width`/`height`/`padding*`/`background-color`/`line-height`/`letter-spacing`/`border*`/`list-style-type` ignored/unparsed. Dropcaps implemented (`src/epub/dropcap.rs:36-183`, 8 fixed `$157` variants). | Tier 1 fixes: wire `lowercase` in `InlineStyleFlags::parse` (`storylines.rs:313-352`), emit `color` on regular text styles, support `break-inside` (`BreakInside` `$135`, alongside `BreakAfter` `$133`, `BreakBefore` `$134`, `YjBreakAfter` `$788`, `YjBreakBefore` `$789`). Add bounded `#id` and simple descendant/child combinator support (` `, `>`) with complexity caps to keep linear-time parsing. Parse `list-style-type`, `line-height`, `letter-spacing`, basic `padding`/`border`/`background-color` where KFX mapping is verified. | 1 (fixes, breaks) / 2 (combinators, box props) | L | P1 |
| **`i18n-rtl-cjk-ruby`** | `build_document_data` (`src/packager/metadata.rs:661-684`) **hardcodes** `Direction` (`$192`) = `Ltr` (`$376`), `WritingMode` (`$560`) = `HorizontalTb` (`$557`). `writing-mode`, `direction`, `text-combine-upright`, `ruby-position`, `break-inside` unsupported in `src/epub/css_style.rs:83-250`. `dir="rtl"`, `<bdi>`, `<bdo>`, `xml:lang`, `lang` all unsupported. Ruby (`<ruby>`, `<rt>`, `<rp>`, `<rb>`, `<rtc>`) **implemented** (`$756 RubyContent`, `$157 style_ruby`), though `<rtc>` treated as `<rt>` and nested formatting dropped. | Drive `Direction` (`$192`) → `Rtl` (`$375`) / `Ltr` (`$376`), `WritingMode` (`$560`) → `HorizontalTb` (`$557`) / `VerticalLr` (`$558`) / `VerticalRl` (`$559`), `PageProgressionDirection` (`$425`), `TextOrientation` (`$706`) → `Sideways` (`$778`) / `Upright` (`$779`), `TextCombine` (`$707`), `HangPunctuation` (`$511`). Map `<bdi>`/`<bdo>`/`dir` to `BidiUnicode` (`$674`), `BidiEmbed` (`$675`), `Isolate` (`$676`), `Override` (`$677`), `IsolateOverride` (`$678`), `Plaintext` (`$679`), `Start` (`$680`), `End` (`$681`), `BidiDirection` (`$682`). Map `ruby-position` / `<rtc>` using `RubyPositionHorizontal` (`$762`), `RubyPositionVertical` (`$763`), `RubyMerge` (`$764`), `RubyTextAlign` (`$765`), `RubyBaseAlign` (`$766`), `RubyOverhangChars` (`$767`), `RubyOverhangAmount` (`$768`), `RubyTextGap` (`$769`), `RubyBaseEdgeAlign` (`$770`). | 1 (writing-mode/rtl/ppd) / 2 (advanced ruby/bidi/tcy) | XL | P1 |
| **`svg-mathml`** | Inline `<svg>` unsupported (**inner text leaks** into paragraphs); `<img src="*.svg">` stripped (falls back to `alt`/`"[Image]"`). `<math>` unsupported (**flat text leak** into paragraphs). | **M3 baseline (safe):** Stop inner text leakage for inline `<svg>` and `<math>`; emit `alt`/`aria-label`/`<title>`/`<desc>` or explicit placeholder + structured warning. **Optional validated gate:** Rasterize SVG/MathML to PNG, or emit `$272 Kvg` / `$686 KvgContentType` / `$273 Shape` and `$688 Math` / `$689 Mathsegment` / `$690 Mathml` only after real-device validation passes. | 2 | L–XL | P2 |
| **`footnotes-semantics`** | `footnote`/`endnote`/`rearnote`/`backlink`/`noteref` **implemented** (`$617 YjNote` popups + orphan endnotes). **`epub:type="pagebreak"` / `role="doc-pagebreak"` ignored** — only `class`/`style` pagebreaks detected (`src/epub/xhtml/parser.rs:1032-1052`). `glossref` ignored. | Detect `epub:type="pagebreak"` and `role="doc-pagebreak"` (including hidden spans preserved by `helpers.rs:547-549`) and register pagebreak markers aligned with `PageList` (`$237`). Map `glossref` as hyperlink/popup candidate (or warn if unsupported). Keep `$617 YjNote` regression-tested. | 1 | S–M | P1 |
| **`fonts`** | Fonts skipped during archive extraction (`src/epub/mod.rs:369`, `src/ir.rs:454-462`). `@font-face` skipped in CSS. `build_document_data` hardcodes `font_family: "serif"` (`src/packager/metadata.rs:681`) and `override_kindle_font: false` (`metadata.rs:442-444`). | **Decision Gate (§6):** Either (a) stay on Kindle system fonts with clean `@font-face` skip warning (zero DRM/subset/crash risk), or (b) add opt-in font embedding using `Font` (`$262`), `Bcrawfont` (`$418`), `PrivateDocFonts` (`$463`) after validating subsetting/obfuscation (`META-INF/encryption.xml` IDPF/Adobe font mangling) and Kindle firmware safety. | 2 | L | P2 |
| **`fxl`** | `rendition:layout="pre-paginated"` and other `rendition:*` properties completely ignored (`src/ir.rs:85-95`). Fixed-layout books convert as broken reflowable text. | Detect `rendition:layout="pre-paginated"`, `rendition:orientation`, `rendition:spread`. Emit structured warning (`FXL_NOT_SUPPORTED` — Tier 3 interactive FXL / best-effort reflowable warning), never panic. (Full KFX Fixed-Layout/Comic format is a separate future spec.) | 3 | S | Degrade |
| **`media-overlays`** | `media-overlay` manifest attribute and `.smil` resources completely ignored (`src/epub/opf.rs:10-16`, `src/epub/mod.rs:369`). | Detect `media-overlay` attributes and `.smil` MIME types (`application/smil+xml`); strip cleanly, skip extraction, emit structured warning (`MEDIA_OVERLAY_UNSUPPORTED`), preserve underlying XHTML text cleanly. | 3 | S | Degrade |
| **`scripting`** | `<script>` ignored via `ignore_stack`. `scripted` manifest property ignored. `<audio>`, `<video>`, `<canvas>`, `<iframe>`, `<object>` unsupported (**fallback text leaks**). | Strip `<script>`, `<noscript>`, `<audio>`, `<video>`, `<canvas>`, `<iframe>`, `<object>` cleanly (respecting safe `alt`/fallback policy without polluting prose); detect `scripted` & `remote-resources` manifest flags and emit structured warnings (`SCRIPTING_UNSUPPORTED`, `MEDIA_ELEMENT_UNSUPPORTED`, `REMOTE_RESOURCES_SKIPPED`). Zero panic. | 3 | S–M | Degrade |
| **`a11y`** | `epub:type="pagebreak"`/`role="doc-pagebreak"` ignored; `xml:lang`/`lang` ignored; `landmarks` hardcoded; `hidden` ignored in `nav.xhtml`; `alt` text used only as fallback for stripped SVG images. | Emit real `Landmarks` (`$236`), `PageList` (`$237`), `pagebreak` anchors, preserve `alt` text on images (`aria-label`/`alt` fallback for stripped non-raster embeds), carry language metadata (`xml:lang`/`lang`) where KFX supports it, and honor `hidden` in navigation. | 1 | M | P1 |

### 3.2 Subtle Current Bugs Flagged for Immediate Fix

These concrete defects were discovered directly in the source and should be fixed in their respective milestones (never masked in the harness):

1. **`<pre>` parsed as inline instead of block** (`src/epub/xhtml/parser.rs:1426-1427,1689-1720`): Does not flush an open `<p>`, merging preformatted blocks into preceding paragraphs.
2. **Inner text leakage from unsupported elements**: `<svg>`, `<math>`, `<audio>`, `<video>`, `<canvas>`, `<iframe>`, `<object>`, and `<details>` do not suppress/isolate unsupported descendant markup, leaking raw labels/fallback strings directly into body paragraphs.
3. **`epub:switch` emits both `case` and `default`** (`src/epub/xhtml/parser.rs`): Both branches render consecutively, duplicating content.
4. **`hidden` attribute ignored in `nav.xhtml`** (`src/epub/nav.rs:572-645`): Hidden navigation sections or items can leak into visible KFX TOC/page-list.
5. **`epub:type="pagebreak"` / `role="doc-pagebreak"` ignored** (`src/epub/xhtml/parser.rs:1032-1052`): Only `class` substrings (`pagebreak`/`page-break`) and inline CSS `page_break_before`/`page_break_after` are detected.
6. **`text-transform: lowercase` token dropped** (`src/packager/storylines.rs:313-352`): `InlineStyleFlags::parse` handles `"uppercase"` and `"small_caps"` but silently drops `"lowercase"` in `_ => {}`.
7. **`color` ignored on normal elements**: Emitted only for `:link`/`:visited` pseudo-classes.
8. **`landmarks` hardcoded** (`src/packager/navigation.rs:579-651`): Only synthetic `CoverPage` (`$233`) and `Index` (`$403`) are emitted, ignoring actual EPUB `nav.xhtml` landmarks (`nav.rs:587-589,633-635,749`) and OPF `<guide>`.
9. **`kfx-conv` lacks machine-readable output (`--json`)** (`src/main.rs:28-82`): Warning counts and structured degradation reasons cannot yet be scraped reliably without adding a lightweight `--json` option (or relying temporarily on stderr parsing in `M0`).

---

## 4. Phased Implementation Roadmap (`M0` → `M4`)

Dependency order: **`M0` (measure truth) → `M1` (packaging/nav) → `M2` (i18n/HTML5/CSS) → `M3` (rich content & degradation) → `M4` (real-world fidelity & regression CI)**. Each milestone ends with passing `cargo test --locked --all-features`, clean `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`, and an updated conformance scorecard delta.

### M0 — Corpus Harness & Baseline Scorecard *(Do First — Zero Rust Edits)*
- **Objective:** Measure exact current baseline conformance on `w3c/epub-tests` and `IDPF/epub3-samples` before altering a single line of Rust.
- **Files to Create / Touch:**
  - `.gitignore` (add `.cache/`, `logs/corpus-*.json` if not already covered by `logs/`)
  - `tests/fixtures/epub3_corpus_manifest.json` (pinned commits, SHA-256 checksums, category tags, expected tiers, license metadata)
  - `scripts/run_epub3_corpus.py` (stdlib Python 3: `fetch`, `run`, `scorecard`, `diff`)
  - `tests/test_run_epub3_corpus.py` (unit tests for manifest validation, path-traversal guards, SHA-256 check, scorecard diffing — zero network calls)
  - `tests/fixtures/epub3_corpus_baseline.json` (tiny baseline summary JSON committed after first run)
  - `.github/workflows/epub3-corpus.yml` (opt-in `workflow_dispatch` + weekly `schedule`, pinned 40-char SHAs, zero `${{ ... }}` in `run:`)
  - Optional follow-up small PR (`M0.5`): `src/main.rs` (`--json` machine-readable report flag + warning structs)
- **Risk / Verification Strategy:** Validate harness offline via unit tests on mock temp ZIPs and fake `kfx-conv` stub; test real fetch/run locally against pinned `w3c/epub-tests` release.
- **Exit Criteria:**
  - `python3 -m unittest discover -s tests -p "test_run_epub3_corpus.py" -v` passes.
  - Baseline scorecard generated with zero uncategorized exceptions; every `PANIC` and top `FAIL` category identified and ranked for `M1`–`M3`.
  - Zero EPUB binaries exist in `git status`.

### M1 — Packaging, OPF 3.3, Fallback Chains & Navigation Completeness
- **Objective:** Close all `P0` packaging and navigation gaps affecting Tier 1 EPUB 3.3 conformance.
- **Files to Touch:**
  - `src/epub/archive.rs` (multi-rendition `<rootfile>` selection policy + warning)
  - `src/ir.rs` (extend `BookMetadata` with `modified`, `page_progression_direction`, `rendition_layout`, `roles`, `file_as`, `collections`, `landmarks`, `fallback_warnings`; extend IR spine metadata for `linear="no"`)
  - `src/epub/opf.rs` (parse `dcterms:modified`, `refines`, `role`, `file-as`, `display-seq`, `alternate-script`, `page-progression-direction`, `rendition:*`, `ManifestItem.fallback`, `media-overlay`, `properties`, `spine` `linear="no"`, `<guide>`, `<collection>`)
  - `src/epub/mod.rs` (apply manifest `fallback` resolution chain; record structured warnings for skipped Tier 3 media)
  - `src/epub/nav.rs` (honor `hidden` on `<nav>`/`<li>`/links; parse `landmarks` instead of discarding at lines `587-589,633-635,749`)
  - `src/epub/xhtml/parser.rs` (detect `epub:type="pagebreak"` and `role="doc-pagebreak"` at `1032-1052`)
  - `src/packager/navigation.rs` (emit real EPUB `landmarks` + `<guide>` via `$236`/`$238`/`$212`/`$233`/`$396`/`$403`/`$408`; ensure `page-list` `$237` stays aligned)
  - `src/packager/metadata.rs` (emit `PageProgressionDirection` `$425` / `BindingDirection` `$216` where resolved)
  - `src/packager/core.rs` (propagate structured warnings cleanly)
- **Risk / Verification Strategy:** Preserve full backwards compatibility with EPUB 2 (`NCX`/`<guide>`) and existing `tests/pipeline_tests.rs`. Unit tests for every OPF 3.3 attribute and fallback loop detection (prevent cyclic `fallback="a"` → `fallback="b"` → `fallback="a"` DoS!). **Non-negotiable regression guardrail (`0f5617c`):** When `src/epub/nav.rs` parses `<nav epub:type="landmarks">` for KFX `$236 Landmarks`, `is_non_body_nav` (`src/epub/xhtml/helpers.rs:549`) MUST remain unchanged so `landmarks`/`page-list`/hidden `<nav>` subtrees never leak into chapter body flow.
- **Exit Criteria:**
  - `w3c/epub-tests` `pkg-opf` and `nav` Tier 1 tests show measurable uplift with zero regressions vs `M0` baseline.
  - Cyclic fallback chains terminate cleanly with a warning and zero panic.
  - Real `landmarks` + `pagebreak` verified via `kfx-conv --inspect` and `KfxPreflightValidator`.

### M2 — Internationalization (RTL, Vertical CJK, Ruby) & HTML5/CSS3 Typography
- **Objective:** Enable real RTL/vertical CJK layout metadata, fix core HTML5 block/CSS bugs, and evaluate Tier 2 native tables/lists/fonts under explicit gates.
- **Files to Touch:**
  - `src/epub/css_style.rs` (parse `writing-mode`, `direction`, `text-combine-upright`, `ruby-position`, `break-inside`, `list-style-type`, `color` on normal elements, bounded box/spacing properties)
  - `src/css.rs` (bounded `#id` and simple descendant/child combinators ` `, `>` with strict complexity caps; preserve DoS limits)
  - `src/epub/xhtml/parser.rs` (fix `<pre>` to flush `<p>` and emit block preformatted; add `dl`/`dt`/`dd`, `figure`/`figcaption`, `details`/`summary` static fallback; preserve `dir`/`lang`/`xml:lang`, `<bdi>`, `<bdo>`, `<rtc>`)
  - `src/epub/ruby.rs` (preserve nested formatting and distinguish `<rtc>` / `ruby-position`)
  - `src/packager/metadata.rs` (replace hardcoded `ltr`/`horizontal_tb` at `661-684` with document-level `Direction` `$192` → `$375`/`$376`, `WritingMode` `$560` → `$557`/`$558`/`$559`, `PageProgressionDirection` `$425`, `BindingDirection` `$216`/`$220`/`$221`)
  - `src/packager/styles.rs` & `src/packager/storylines.rs` (wire `"lowercase"` at `storylines.rs:313-352`; emit normal-element `color`; emit `BreakInside` `$135`; wire `TextOrientation` `$706`/`$778`/`$779`, `TextCombine` `$707`, `HangPunctuation` `$511`, `Bidi*` `$674..$682`, `RubyPosition*` `$762..$770`; **gated** native lists `$276`/`$277` and native tables `$278`/`$279` + `$148`/`$149` + `$629`/`$630`/`$751`/`$753`/`$821..$825`)
  - **Decision Gate:** Embedded fonts (`$262`/`$418`/`$463`) — implement **only** if approved in §6.
- **Risk / Verification Strategy:** High Kindle firmware sensitivity (`libYJSDK`) for vertical CJK, bidi, native tables, and embedded fonts. Gate native `$278`/`$279` tables and `$262` fonts behind opt-in flag until verified on real Kindle hardware (or verified KFX Output reference samples). **Cache correctness guardrail:** Because `ElementStyleCache` currently keys on `(tag, classes)` only, introducing CSS combinators (` `, `>`) MUST either include ancestor context in the cache key or bypass `ElementStyleCache` for combinator-targeted tags so elements with different parents cannot collide. Benchmark CSS combinator parsing with `benches/pipeline_bench.rs` to guard against $O(N^2)$ blowups.
- **Exit Criteria:**
  - `i18n-rtl-cjk-ruby`, `content-xhtml`, and `css` Tier 1 scores improve against `M1` baseline with zero regressions.
  - `<pre>` regression test confirms no merging into preceding `<p>`.
  - `text-transform: lowercase` and normal-element `color` verified in output KFX style fragments.
  - Any enabled Tier 2 native Yellowjacket encoder passes `KfxPreflightValidator` **and** real-device smoke check before default-on.

### M3 — Rich Content & Graceful Degradation
- **Objective:** Eliminate all text leakage from unsupported/rich markup, handle `epub:switch` correctly, and harden Tier 3 degradation guarantees.
- **Files to Touch:**
  - `src/epub/xhtml/parser.rs` (implement `epub:switch` `default`-only selection; prevent text leakage from `<svg>`, `<math>`, `<audio>`, `<video>`, `<canvas>`, `<iframe>`, `<object>`; preserve safe `alt`/`aria-label`/`<title>` where appropriate)
  - `src/epub/xhtml/helpers.rs` (helper classification for Tier 3 stripped elements & `epub:switch`)
  - `src/epub/opf.rs` & `src/epub/mod.rs` (emit structured warnings for `scripted`, `media-overlay`, `remote-resources`, `rendition:layout="pre-paginated"`, `.smil`, audio/video)
  - Optional gated Tier 2 module (only if approved in §6): SVG/MathML PNG rasterizer or `$272 kvg` / `$688 math` encoders.
- **Risk / Verification Strategy:** Ensure stripping `<svg>`/`<math>` does **not** accidentally strip legitimate sibling text or `epub:switch` `<epub:default>` prose. Test deeply nested malformed `<switch>`/`<svg>`/`<object>` inputs for stack/recursion safety (respecting existing `ignore_stack` depth caps).
- **Exit Criteria:**
  - Zero `PANIC` and zero `FAIL` on Tier 3 categories (`scripting`, `media-overlays`, `fxl`) — all classify as `EXPECTED_UNSUPPORTED` with structured warnings.
  - Zero raw SVG/MathML/audio/video junk text leakage verified by automated corpus assertions.

### M4 — Real-World Fidelity Gate (`Standard Ebooks` + Stage 1 `proptest` + Regression CI)
- **Objective:** Lock in conformance gains across real-world books, fuzz-test every new parser edge case discovered in the corpus, and enable steady-state regression detection.
- **Files to Touch:**
  - `tests/fixtures/epub3_corpus_manifest.json` & `tests/fixtures/epub3_corpus_baseline.json` (enable curated `Standard Ebooks` subset + updated baseline thresholds)
  - `tests/prop_css_and_xhtml.rs` (add Stage 1 `proptest` properties for `epub:switch`, cyclic `manifest` `fallback` chains, `<pre>` block splitting, `nav.xhtml` `hidden`, CSS combinator boundedness, `pagebreak` semantics)
  - `tests/prop_packager_and_symbols.rs` (verify any newly emitted Yellowjacket symbols & `content_features` negotiation invariants)
  - `docs/corpus-scorecard.md` (final milestone snapshot)
- **Risk / Verification Strategy:** Keep `proptest` deterministic and fast inside `ci.yml`. Verify real Kindle device smoke checklist on a small set of real-world books (EN novel, RTL Arabic/Hebrew sample, vertical CJK + ruby sample, footnote/table-heavy book, `Standard Ebooks` title).
- **Exit Criteria:**
  - Zero `PANIC` across all corpora (`w3c/epub-tests`, `IDPF/epub3-samples`, curated `Standard Ebooks`).
  - Zero regressions against `M3` baseline.
  - All new `proptest` invariants pass in `cargo test --locked --all-features`.
  - Kindle device smoke checklist signed off before promoting any Tier 2 native encoder from opt-in to default.

---

## 5. Security & Operational Constraints

### 5.1 Harness Fetching & Archive Handling (`scripts/run_epub3_corpus.py`)
- **HTTPS-only:** Reject `http://`, `file://`, and unexpected schemes when fetching corpora. Validate redirect targets stay HTTPS.
- **SHA-256 verification:** Verify every downloaded archive/EPUB against the pinned `sha256` in `tests/fixtures/epub3_corpus_manifest.json` **before** extracting or passing to `kfx-conv`. Abort immediately on mismatch.
- **Path-traversal protection on extraction:** When unpacking a downloaded GitHub release/commit tarball or ZIP into `.cache/epub3-corpus/`:
  - Reject absolute paths (`/etc/...`), `..` segments, drive letters, and symlinks/hardlinks escaping the destination root.
  - Verify `os.path.commonpath([dest_root, resolved_target]) == dest_root` for every member before writing.
  - Enforce per-archive total unpacked byte limits and entry count limits (zip-bomb defense).
- **Rate limits & network etiquette:** Send an explicit descriptive `User-Agent`, honor HTTP `429`/`Retry-After` with bounded backoff (no busy loops), cache aggressively under `.cache/epub3-corpus/`, and never hit external hosts during `cargo test`.
- **Safe subprocess execution:** Invoke `kfx-conv` and optional `epubcheck` using `subprocess.run([...], shell=False, timeout=...)` with explicit argument lists — never `shell=True`. Treat EPUB filenames/titles as untrusted input.

### 5.2 GitHub Actions Security (`.github/workflows/epub3-corpus.yml`)
- Match `.github/workflows/ci.yml` hardening strictly:
  - `permissions: contents: read` (least privilege; no write tokens).
  - `persist-credentials: false` on `actions/checkout`.
  - Pin **every** third-party action to its full **40-char commit SHA** with a version comment.
  - Pass all `workflow_dispatch` inputs and env values via `env:` blocks — **never** interpolate `${{ ... }}` directly inside `run:` shell commands.
  - Never print secrets/tokens or commit downloaded artifacts back to the repo automatically.

### 5.3 Copyright, Licensing & Repository Hygiene
- **Zero Git binary bloat:** `.cache/epub3-corpus/` and raw `logs/corpus-*.json` must be gitignored. Never commit `.epub` or `.kfx` binary outputs from external corpora.
- **Per-item license tracking:** Record license identifiers in `tests/fixtures/epub3_corpus_manifest.json` for every `IDPF/epub3-samples` entry and exclude any entry lacking clear redistribution/test rights.
- **Standard Ebooks politeness:** Opt-in flag only, small curated count (5–10 books), cached locally/in CI by manifest hash, never hammered on every push.

---

## 6. Risks, Trade-offs & Pre-Approval Open Decisions

### 6.1 Key Risks & Mitigations

| Risk | Impact | Mitigation |
| :--- | :--- | :--- |
| Kindle `libYJSDK` crashes on unverified Yellowjacket features (`$262`, `$272`, `$278`/`$279`, `$688`, vertical CJK) | Severe (unopenable books on device) | Gate every Tier 2 native encoder behind real-device smoke tests / KFX Output reference dumps; keep safe fallback as default until proven. |
| CSS combinator / cyclic `fallback` parsing causes $O(N^2)$ slowdown or stack overflow | High (DoS / slow conversions) | Strict depth/count budgets, cycle detection sets, and `benches/pipeline_bench.rs` regression checks. |
| W3C `epub-tests` contains tests assuming interactive JS/FXL/audio browsers | Medium (noisy "false failures") | Explicit `expected_tier` & `EXPECTED_UNSUPPORTED` classification in the manifest so scorecard tracks *honest* progress. |
| Upstream corpus repo URLs or layouts change | Low (harness fetch breaks) | Pin exact 40-char commit SHAs + SHA-256 checksums + mirror-friendly URL field in manifest. |

### 6.2 Approved Decisions (Locked by User)

1. **Execution Order (`M0` First):** Start strictly with **`M0` (Corpus Harness & Baseline Scorecard)** to measure real `w3c/epub-tests` + `IDPF/epub3-samples` numbers before touching any `.rs` files (zero Rust edits in `M0`).
2. **Embedded Fonts Strategy (`$262 Font` / `$418 Bcrawfont` / `$463 PrivateDocFonts`):** **Option A** — keep Kindle system fonts + clean `@font-face` skip warning (zero firmware crash risk, smallest `.kfx` size).
3. **Native KFX Tables & SVG/MathML Strategy:** **Option A** — safe non-leaking fallbacks first (enhanced flattened tables, SVG/MathML alt-text/placeholder + warning) — ship fast and crash-free.
4. **`Standard Ebooks` Subset Inclusion:** Opt-in curated **5 titles** (fetched only via `--include-standard-ebooks`).

---

## 7. Kindle Device Smoke Verification Checklist

Before promoting any future Tier 2 native Yellowjacket encoder (e.g., native `$278`/`$279` tables, `$272` KVG vector graphics, `$688` MathML, or `$262` embedded fonts) from opt-in to default-on, verify the following real-world samples on physical Kindle hardware (`libYJSDK`):

- [ ] **EN Reflowable Novel:** Opens cleanly, cover thumbnail renders in library, chapter navigation/TOC/landmarks (`Start`, `TOC`) work, dropcaps and italics/bold render crisply, dark-mode color stays legible.
- [ ] **RTL Arabic / Hebrew Sample:** Document direction (`$192` → `$375`) and page progression direction (`$425`) swipe right-to-left correctly; punctuation and embedded LTR spans stay properly ordered; no crash on page turn.
- [ ] **Vertical CJK + Ruby Sample:** Writing mode (`$560` → `$559` / `$558`) renders vertically with right-to-left column flow; furigana (`$756`) aligns cleanly above/beside base characters without clipping or line overlap.
- [ ] **Footnote / Table-Heavy Book:** Noterefs open `$617 yj_note` popups with working backlinks; flattened tables and `<pre>` blocks preserve line breaks and never merge into adjacent paragraphs; `break-inside: avoid` keeps grouped blocks readable.
- [ ] **`Standard Ebooks` Title:** High-craft EPUB 3.3 book converts cleanly without panic, preserves real `landmarks` / `page-list`, renders typography cleanly with Kindle system fonts, and navigates reliably end-to-end. *(Note: automated fetch of the 5 curated `Standard Ebooks` URLs remains opt-in with `sha256: null` because `standardebooks.org` returned HTTP 200 `application/xhtml+xml` instead of an `.epub` ZIP binary.)*

---

*End of Specification — M0–M4 Verified.*
