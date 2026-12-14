# Amazon Yellowjacket (KFX Enhanced Typesetting) Technical Monograph

This document provides a comprehensive technical overview of **Yellowjacket (YJ)**, Amazon's proprietary rendering engine, binary format, and document model powering **Enhanced Typesetting (KFX)** across modern Kindle devices and applications.

---

## 1. Background & Evolution

Before Yellowjacket, Amazon Kindle devices relied on older e-book formats:
- **MOBI / AZW (KF7)**: Based on OEBPS 1.0 with rudimentary HTML 3.2 styling, lacking hyphenation, advanced font ligature controls, and vector positioning.
- **KF8 (AZW3)**: Added partial CSS3 and HTML5 support, but still processed documents as monolithic web views rendered via outdated WebKit forks, resulting in sluggish pagination, poor battery life, and inconsistent typographic layouts.

In 2015, Amazon introduced **Enhanced Typesetting (codenamed "Yellowjacket")** alongside the Kindle Paperwhite 3. Yellowjacket fundamentally changed Kindle document delivery:
1. It abandoned raw HTML/CSS DOM parsing at read-time in favor of pre-compiled, binary-serialized layout fragments.
2. It introduced dynamic page-spread justification, drop-caps, hyphenation, kerning, and ligature rendering via custom layout heuristics.
3. It serialized reading data into binary **Amazon Ion** streams packaged within a structured binary container (**KFX / Yellowjacket Container**).

---

## 2. Yellowjacket Runtime Architecture

On modern Kindle e-ink devices (Kindle Paperwhite, Oasis, Scribe, and Basic), the Yellowjacket runtime operates within the **`KPPMainApp`** process running on the Kindle Unified Experience (KUX) application framework:

```mermaid
flowchart TD
    subgraph Kindle OS Runtime
        PMOND[pmond Watchdog Daemon<br/><i>Enforces 240MB RAM Ceiling</i>]
        KUX[Kindle Unified Experience: KUX / Hermes JS]
        YJ_ENGINE[Yellowjacket Native Layout Engine]
    end

    subgraph KFX Container File
        CONT_HDR[CONT Header & bcIndexTab]
        DOC_SYM[Doc Symbol Table: SID 852+]
        FCAP_HDR[Format Capabilities: $593]
        CHUNKS[Enveloped Entity Chunks: ENTY]
    end

    CONT_HDR --> YJ_ENGINE
    DOC_SYM --> YJ_ENGINE
    FCAP_HDR --> YJ_ENGINE
    CHUNKS --> YJ_ENGINE
    YJ_ENGINE --> KUX
    PMOND -.->|Monitors RSS Memory| KPPMainApp
```

### The 240MB Memory Ceiling (`pmond`)
Kindle OS runs an internal monitoring daemon called **`pmond`**. If any reader process (`KPPMainApp` or its layout sub-engine) consumes more than **240MB of resident memory (RSS)**, `pmond` immediately sends a `SIGKILL` to prevent device lockups. 

Because Yellowjacket pre-allocates structures for loaded chapter chunks:
- Rendering an unfragmented section with massive text or block counts can trigger a sudden spike in allocated heap memory.
- To safely operate within Yellowjacket's memory ceiling while preserving native EPUB chapter boundaries, `kfx-converter` employs **Section Fragmentation** (`src/ir.rs`), splitting oversized sections exceeding calibrated defaults (`DEFAULT_MAX_SECTION_CHARS = 1,000,000` characters or `DEFAULT_MAX_SECTION_BLOCKS = 10,000` blocks) as well as author CSS forced page breaks (`page_break_before` / `page_break_after`) into sequential sub-sections.

---

## 3. The Yellowjacket Symbol Table (`YJ_symbols`)

Yellowjacket utilizes string interning via the Amazon Ion symbol protocol to minimize file size and avoid repetitive string comparisons in resource-constrained CPU environments.

### 3.1 Standard Shared Symbols (`$0` – `$851`)
Every Kindle e-reader running Enhanced Typesetting maintains a shared, immutable symbol dictionary named `YJ_symbols` (version `10`, imported with `max_id = 851`).
In the Amazon Ion binary specification, symbols `$1`–`$9` are reserved system symbols. The imported symbols in `YJ_symbols` occupy SIDs `$1`–`$851`.

### 3.2 Document-Local Symbols (`$852+`)
Any identifier, anchor, CSS class, or section name unique to an individual book is allocated dynamically as a document-local symbol:
- Local symbols **must strictly start at SID `852`** (`AMAZON_YJ_SYMBOLS_MAX_ID = 851`).
- Setting `max_id = 851` in the `$ion_symbol_table` import entry guarantees local symbols align exactly at `$852` without an off-by-9 shift (which previously caused cover and chapter images to swap).
- These symbols are serialized into an Ion symbol table chunk annotated with Ion Symbol `3` (`$ion_symbol_table`) and referenced by ID throughout the entity payloads.

```
+-------------------------------------------------------+
| Symbol Space Architecture                             |
+-------------------------------------------------------+
| SID 0..851:   Fixed Shared YJ_symbols (Built into OS) |
| SID 852..N:   Document-Local Symbols (Embedded)       |
+-------------------------------------------------------+
```

---

## 4. Yellowjacket Entity Taxonomy & Structural Graph

In Yellowjacket, a book is not a single linear document, but a directed acyclic graph (DAG) of independent binary Ion entities linked by symbol IDs and entity IDs:

```mermaid
flowchart TD
    BOOK_META[Book Metadata: $490<br/><i>Title, Author, ASIN, Identifiers</i>]
    DOC_DATA[Document Data: $538<br/><i>Baseline Styles & Page Dimensions</i>]
    CONT_MAP[Container Entity Map: $419<br/><i>Full Registry of All Document Entities</i>]

    subgraph Reading Content Chunks
        SEC[Section Template: $260<br/><i>Layout Geometry & Content References</i>]
        STORY[Storyline: $259<br/><i>Block Flow & Structural Hierarchy</i>]
        CONT[Content: $145<br/><i>Text Runs, Spans & Inline Formatting</i>]
        AUX[Auxiliary Data: $597<br/><i>Pagination Boundaries & Metadata</i>]
    end

    subgraph Position & Location Mapping
        POS_MAP[Position Map: $264]
        POS_ID_MAP[Position ID Map: $265]
        SEC_PID[Section Position ID Map: $609]
        LOC_MAP[Location Map: $550<br/><i>350 PIDs / Amazon Location</i>]
        YJ_LOC[yj.location_pid_map: $621]
    end

    BOOK_META --> DOC_DATA
    DOC_DATA --> SEC
    SEC --> STORY
    STORY --> CONT
    SEC --> AUX

    CONT --> POS_MAP
    POS_MAP --> POS_ID_MAP
    POS_ID_MAP --> SEC_PID
    SEC_PID --> LOC_MAP
    LOC_MAP --> YJ_LOC
```

### 4.1 Chunk Type Directory

| Chunk Type | Symbol ID | Role in Yellowjacket |
| :--- | :---: | :--- |
| **`content`** | `$145` | Leaf data chunk containing text runs, styled character arrays, and inline markup. |
| **`style`** | `$157` | Reusable typography descriptors (font sizing, weights, indents, margins). |
| **`external_resource`** | `$164` | Image, SVG, and binary asset descriptors mapped to container chunks. |
| **`metadata`** | `$258` | Publication metadata, cover entity links, and reader parameters. |
| **`storyline`** | `$259` | Hierarchical block tree defining reading sequence and nesting. |
| **`section`** | `$260` | High-level chapter container mapping storylines and auxiliary metadata. |
| **`position_map`** | `$264` | Correlates storyline offset indices with byte positions in `$145`. |
| **`position_id_map`** | `$265` | Maps internal DOM element IDs to linear position markers. |
| **`anchor`** | `$266` | Internal position targets (`$183`) and external URI targets (`$186`) referenced via `$179 link_to`. |
| **`bcContId`** | `$409` | Unique Amazon container ID payload. |
| **`container_entity_map`** | `$419` | Exhaustive table listing every entity ID and its Yellowjacket type. |
| **`book_metadata`** | `$490` | Root book descriptor for library indexing, author display, and ASIN linking. |
| **`document_data`** | `$538` | Default typographic environment, baseline margins, and writing mode. |
| **`location_map`** | `$550` | Standard Kindle location calibration table (Amazon locations). |
| **`content_features`** | `$585` | Declares required rendering capabilities (e.g. drop caps, tables). |
| **`format_capabilities`**| `$593` | Critical capability payload emitted in container header. |
| **`auxiliary_data`** | `$597` | Per-section auxiliary data required for fast seek and pagination. |
| **`section_position_id_map`** | `$609` | Section-level PID index. |
| **`yj.location_pid_map`** | `$621` | High-precision position ID to location map for synchronizing whispersync. |

---

## 5. Reading Locations and Calibration Mechanics

Unlike physical books with static pages, Yellowjacket books reflow across varying font sizes, margins, and screen dimensions. Yellowjacket provides two distinct positioning mechanisms:

### 5.1 Kindle Locations (`$550` & `$621`)
- **Metric**: Standard Amazon locations are calibrated to **350 PIDs per location** (`src/packager/locators.rs#L114-L151`).
- **Calculation**: During packaging, `kfx-converter` advances running PIDs across every section (`+1` PID for the section root, `+1` PID for each image block, and `utf16_len.max(1)` PIDs for each text block). Every 350 PIDs, a new location milestone is emitted into `$550` (`location_map`) and mapped to the corresponding position identifier (PID) in `$621` (`yj.location_pid_map`).
- **Function**: Enables progress percentage calculation ("72% read"), time-to-read estimates, and cross-device Whispersync alignment.

### 5.2 Position IDs (`$264`, `$265`, `$609`)
- Each structural block (paragraph, heading, list item) receives an internal Position Identifier (PID).
- When a user highlights text, Yellowjacket records the range using PIDs and relative offsets rather than fragile DOM paths.

---

## 6. How `kfx-converter` Implements Yellowjacket Native Generation

`kfx-converter` builds Yellowjacket-compliant KFX files from scratch via the following sequence:

1. **Symbol Segregation**: Reserves `$0..851` and automatically delegates any custom book identifiers to `$852+` via `LocalSymbols`.
2. **Ion Envelope Packaging**: Envelopes each payload in a 21-byte `ENTY` header containing uncompressed, DRM-free Ion markers (`$410: 0`, `$411: 0`).
3. **Format Capabilities Placement**: Unlike standard entities listed in `bcIndexTab`, the Yellowjacket specification requires `$593 format_capabilities` to be stored in the container header prior to `ContainerInfo`. Emitting it inside `bcIndexTab` causes reader crashes on real Kindle devices.
4. **Sidecar Generation**:
   - Compiles Word Wise glosses into SQLite `.kll` databases keyed to the deterministic `ContentID`.
   - Normalizes cover images to non-progressive baseline JPEGs keyed to `thumbnail_<ContentID>_EBOK_portrait.jpg`.

---

## 7. Image & External Resource Architecture (`$164`, `$417`, `$271`)

Images in Yellowjacket follow a split-entity model decoupled from storyline flow. The rendering engine coordinates three separate components:

```mermaid
flowchart LR
    STORY["Storyline Element ($259)<br/>type: $271 (image)<br/>resource_name: $175 ($res_id Ion Symbol)<br/>alt_text: $584 ('Alt Text')"]
    EXT_RES["External Resource ($164)<br/>resource_name: $175 ($res_id Ion Symbol)<br/>location: $165 ('resource/res_id')<br/>format: $161 ($285 jpg / $284 png / $286 gif)<br/>mime: $162 ('image/jpeg')<br/><b>resource_width: $422 (px)</b><br/><b>resource_height: $423 (px)</b>"]
    RAW_MEDIA["Raw Media Payload ($417)<br/>bcRawMedia Chunk: 'resource/res_id'<br/><i>Optimized Binary JPEG/PNG/GIF</i>"]

    STORY -->|Resolves by $175 Symbol| EXT_RES
    EXT_RES -->|Maps location to $417| RAW_MEDIA
```

### 7.1 Critical Layout Invariants (Do Not Omit)

1. **Mandatory Pixel Dimensions (`$422 resource_width` & `$423 resource_height`)**:
   > [!IMPORTANT]
   > The Kindle OS e-ink layout engine (`KPPMainApp` / Hermes JS) computes page breaks, line justification, and bounding box geometry strictly ahead of rendering. 
   > Without `$422` and `$423` in the `$164` entity, the layout engine defaults the image bounding box height to `0px`, causing images to completely vanish on Kindle Paperwhite/Oasis/Scribe hardware.

2. **Storyline Link Symbol Contract (`$175 resource_name` vs `$162 mime`)**:
   - In Yellowjacket storyline elements (`$259`), the image block **MUST** use symbol `$175` (`resource_name`) encoded as an **Ion Symbol** (`$res_id`, matching `$164 external_resource`'s `$175` field; `validator/walk.rs` rejects non-Symbol values).
   - **Never** use `$162` (`mime`), raw strings, or prefix paths like `"resource/img_001"` in the storyline block's `$175` field. Symbol `$162` is `"mime"`, which confuses the renderer and breaks the entity lookup graph.

3. **Content Image Memory Guardrail (2560x2560 Max Dimension)**:
   - High-resolution illustrations (e.g., 4K/8K scans) can cause memory allocation spikes exceeding the 240MB `pmond` ceiling during e-ink page composition.
   - `kfx-converter` automatically downscales content images exceeding 2560px on either axis via `CoverOptimizer::optimize_content_image`.

4. **EPUB Ingestion Invariants**:
   - Support both self-closing `<img ... />` (`Event::Empty`) and split `<img></img>` (`Event::Start`).
   - Support SVG image tags (`<image xlink:href="..." />` and `<image href="..." />`).
   - Decode percent-encoded URLs (e.g. `%20` -> space) and recursively strip relative prefixes (`../`, `./`) so chapter references cleanly match OPF manifest identifiers.

---

## 8. Typography & Formatting Preservation Architecture

Yellowjacket replaces arbitrary CSS cascades with fixed `$157 style` entities registered in `bcIndexTab` and referenced by storylines and inline `style_events`.

### 8.1 Relative Units Invariant (`em`)
> [!CRITICAL]
> All dimension and spacing attributes (`font_size`, `line_height`, `margin_*`, `text_indent`, `baseline_shift`) **MUST** use relative units (`$308 em`) instead of absolute points (`pt`) or pixels (`px`).
> Absolute units lock font geometry and completely break the user-facing Kindle font size zoom slider (`Aa` menu) and layout re-flow.

### 8.2 Dark Mode Color Neutralization
Kindle e-ink devices support a system-wide Dark Mode (Inverted Display / White-on-Black):
- When an EPUB stylesheet contains explicit `color: #000000`, `color: black`, or `color: rgb(0,0,0)`, hardcoded black colors cause the Kindle renderer to draw black text directly on a dark background, resulting in completely unreadable black-on-black text.
- `kfx-converter` strips hardcoded pure black colors during XHTML ingestion, allowing Kindle's dynamic palette engine to invert text color automatically.
- Non-black accent colors (e.g. `#003366`, `#8b0000`) are safely preserved.

### 8.3 Chapter Opening Paragraph Indent Invariant (`p_first`)
Standard publishing typography dictates that the opening paragraph of a chapter or following a section break should not have a first-line indent:
- `kfx-converter` assigns `style_p_first` (`text_indent: 0.0em`) to the first paragraph of each section.
- Subsequent body paragraphs use `style_p` (`text_indent: 1.0em`).

### 8.4 Yellowjacket Style Entity Specification

| Style Name | Target | Key Yellowjacket Symbols | Value / Relative Unit |
| :--- | :--- | :--- | :--- |
| **`style_h1`** | `<h1>` | `$16` (font_size), `$13` (font_weight), `$42` (line_height), `$47` (margin_top), `$49` (margin_bottom) | `1.6em`, `$361` (bold), `1.3em`, `1.2em`, `0.6em` |
| **`style_h2`** | `<h2>` | `$16`, `$13`, `$42`, `$47`, `$49` | `1.35em`, `$361` (bold), `1.3em`, `1.0em`, `0.5em` |
| **`style_h3`** | `<h3>` | `$16`, `$13`, `$42`, `$47`, `$49` | `1.2em`, `$361` (bold), `1.3em`, `0.8em`, `0.4em` |
| **`style_p`** | `<p>` | `$42` (line_height), `$49` (margin_bottom), `$36` (text_indent) | `1.4em`, `0.4em`, `1.0em` |
| **`style_p_first`**| Opening `<p>` | `$42`, `$49`, `$36` | `1.4em`, `0.4em`, `0.0em` |
| **`style_align_center`**| `<center>`, `text-align: center` | `$34` (text_alignment), `$42`, `$49`, `$36` | `$320` (center), `1.4em`, `0.4em`, `0.0em` |
| **`style_align_right`** | `text-align: right` | `$34` (text_alignment), `$42`, `$49`, `$36` | `$61` (right), `1.4em`, `0.4em`, `0.0em` |
| **`style_align_justify`**| `text-align: justify` | `$34` (text_alignment), `$42`, `$49`, `$36` | `$321` (justify), `1.4em`, `0.4em`, `1.0em` |
| **`style_blockquote`** | `<blockquote>` | `$48` (margin_left), `$50` (margin_right), `$47`, `$49`, `$12` (font_style) | `1.5em`, `1.5em`, `0.8em`, `0.8em`, `$382` (italic) |
| **`style_bold`** | `<b>`, `<strong>` | `$13` (font_weight) | `$361` (bold) |
| **`style_italic`** | `<i>`, `<em>` | `$12` (font_style) | `$382` (italic) |
| **`style_underline`** | `<u>` | `$23` (underline) | `true` |
| **`style_strikethrough`** | `<del>`, `<s>`, `<strike>` | `$27` (strikethrough) | `true` |
| **`style_superscript`** | `<sup>`, `vertical-align: super` | `$16` (font_size), `$31` (baseline_shift) | `0.75em`, `0.35em` |
| **`style_subscript`** | `<sub>`, `vertical-align: sub` | `$16` (font_size), `$31` (baseline_shift) | `0.75em`, `-0.20em` |
| **`style_code`** | `<code>`, `<pre>`, `<tt>` | `$11` (font_family), `$16` (font_size) | `"monospace"`, `0.9em` |
| **`style_small_caps`** | `<abbr>`, `<acronym>`, `font-variant: small-caps` | `$14` (font_variant) | `$369` (small_caps) |
| **`style_dropcap`** | `span.dropcap`, `p.has-dropcap` | `$16`, `$42`, `$50`, `$125`, `$126` (bold variants use `style_dropcap_l2_bold` / `style_dropcap_l2_c2_bold` / `style_dropcap_l3_bold` / `style_dropcap_l3_c2_bold`) | `3.0em`, `0.9em`, `0.15em`, `3`, `1` |
| **`style_uppercase`** | `text-transform: uppercase`, `.all-caps` | `$41` (text_transform) | `$372` (uppercase) |
| **`style_ruby`** | `<ruby>`, `<rt>` | `$765` (ruby_text_align), `$766` (ruby_base_align), `$770` (ruby_base_edge_align) | `$773` (space_around), `$773` (space_around), `$771` (separate) |
| **`style_link`** | `<a href="...">` | `$23` (underline) (omits `$19` text_color for Light/Dark/Sepia safety) | `true` (symbolic `$ion_symbol_table` entry, emitted iff links exist) |

### 8.5 Forced Page Break & Section Boundary Mechanics
Kindle's e-ink rendering engine does not honor CSS `page-break-*` inside a single layout partition. To achieve guaranteed hardware page breaks:
1. `EpubReader` extracts `page_break_before` and `page_break_after` tokens from CSS properties (`page-break-before`, `break-before`, `page-break-after`, `break-after`) and markup markers (`class="pagebreak"`, `<hr class="pagebreak"/>`, `<div class="pagebreak"/>`).
2. `fragment_large_sections` checks `block.has_page_break_before()` and the preceding block's `has_page_break_after()` as strict partition boundaries.
3. When encountered, a new Yellowjacket `$260 section` entity is spawned immediately.
4. Because the Kindle e-ink display firmware unconditionally flushes the screen buffer and triggers a page turn between Yellowjacket sections, page breaks render identically to physical book leaf transitions.

### 8.6 Drop Caps & Initial Capital Mechanics
In traditional EPUB styling, drop caps are implemented via `<span class="dropcap">` or CSS pseudo-elements (`p::first-letter`):
1. `EpubReader` extracts explicit spans (`dropcap`, `initial`, `first-letter`, `dc`) and detects paragraph-level drop cap classes (`has-dropcap`, `dropcap`).
2. For paragraph-level declarations, `finish_paragraph_spans` automatically splits the opening grapheme (including preceding punctuation like `“I`) into a standalone `TextSpan`.
3. `KfxPackager` maps these spans to `style_dropcap` with:
   - `$16 font_size`: `3.0em`
   - `$42 line_height`: `0.9em`
   - `$50 margin_right`: `0.15em`
   - `$125 dropcap_lines`: `3`
   - `$126 dropcap_chars`: `1`
4. This ensures that the Kindle layout engine allocates a multi-line bounding box for the letter without overlapping text or getting cut off at screen borders.

---

## 9. Pop-up Footnotes & Auxiliary Data (`$617 yj.note`, `$597 auxiliary_data`)

Kindle Enhanced Typesetting avoids disrupting the reading flow on footnotes by rendering an overlay card instead of triggering a full page navigation.

### 9.1 The `$597 auxiliary_data` Container
In Yellowjacket, each section is accompanied by an auxiliary data entity (`$597`) in the container. This chunk carries metadata (such as `IS_TARGET_SECTION`) and an optional `$617 yj.note` list:

```ion
$597 /* auxiliary_data */: {
    $598 /* kfx_id */: $c_sec_1-ad,
    $258 /* metadata */: [
        {
            $492 /* key */: "IS_TARGET_SECTION",
            $307 /* value */: true
        }
    ],
    $617 /* yj.note */: [
        {
            $155 /* id */: $note_1,
            $492 /* key */: "fn1",
            $159 /* type */: $281 /* footnote */,
            $440 /* popup */: true,
            $444 /* popup_text */: "Explanation text..."
        }
    ]
}
```

### 9.2 Note Activation & Kindle OS Interception
1. **Link Tap Interception**: When a reader taps a span with `href="#fn1"`, the layout engine queries the section's `$597 auxiliary_data` entity.
2. **Matching Key**: If an item in `$617 yj.note` has `$492 key == "fn1"` and `$440 popup == true`, `KPPMainApp` intercepts the navigation event.
3. **Modal Dialog Rendering**: The `$444 popup_text` string is rendered into a transient modal dialog overlay without navigating away from the current page.
4. **Backlink Sanitization**: EPUB footnotes typically feature return arrows (`↩`, `↵`, `^`) linking back to the text. `kfx-converter` strips these trailing glyphs so the pop-up modal contains clean, legible explanatory prose without dead-end return characters.

---

## 10. Ruby Text & East Asian Furigana Typography (`$756 ruby_content`)

In East Asian typography (Japanese, Chinese, Korean), phonetic glosses (furigana, pinyin, zhuyin) are printed adjacent to base ideographs (Kanji, Hanja) to guide pronunciation without cluttering the reading line.

### 10.1 Ingestion Invariants (`<ruby>`, `<rt>`, `<rb>`, `<rp>`)
- `<rp>` (ruby parenthesis fallback) tags and their text content (e.g. `(`, `)`) are discarded completely during parsing. Kindle renders phonetic guides as dedicated superscript lines; including parenthesis text would cause duplicate brackets on screen.
- Both compound grouping (`<ruby>漢字<rt>かんじ</rt></ruby>`) and per-character markup (`<ruby><rb>東</rb><rt>とう</rt><rb>京</rb><rt>きょう</rt></ruby>`) are parsed into normalized `TextSpan` elements with `ruby: Option<String>`.

### 10.2 Yellowjacket `style_ruby` Entity
`KfxPackager` defines a global typography entity `$157 style_ruby`:

```ion
$157 /* style */: {
    $173 /* style_name */: $style_ruby,
    $765 /* ruby_text_align */: $773 /* space_around */,
    $766 /* ruby_base_align */: $773 /* space_around */,
    $770 /* ruby_base_edge_align */: $771 /* separate */
}
```

- `$765 ruby_text_align: $773 space_around`: Centers and distributes the phonetic glyphs evenly across the base glyph width.
- `$766 ruby_base_align: $773 space_around`: Aligns the base character when ruby text is wider than the base ideograph.
- `$770 ruby_base_edge_align: $771 separate`: Ensures ruby annotations across adjacent base words do not bleed together or collide at line wraps.

### 10.3 Storyline Event Integration
Inside each section's `$259 storyline`, reading blocks attach ruby annotations using `$142 style_events`:

```ion
$142 /* style_events */: [
    {
        $143 /* offset */: 0,
        $144 /* length */: 2,
        $157 /* style */: $style_ruby,
        $756 /* ruby_content */: "かんじ"
    }
]
```

Kindle's e-ink layout engine renders this inline, maintaining precise alignment and line-spacing without disrupting font zoom sliders or dictionary lookups.
