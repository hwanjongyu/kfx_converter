# Amazon Word Wise (LanguageLayer) Technical Monograph

This document provides a comprehensive technical overview of **Word Wise (LanguageLayer)**, Amazon's proprietary linguistic enhancement and dynamic in-line glossing engine integrated into the Kindle ecosystem (Kindle Paperwhite, Oasis, Scribe, Basic, and Kindle apps).

---

## 1. Background & Evolution

Introduced in 2014 alongside Kindle firmware 5.6.1, **Word Wise** was designed to assist English-language learners, young readers, and ESL audiences by displaying concise definitions and synonyms directly above challenging words as small, unobtrusive typographic overlays (glosses).

Historically:
- **Traditional Lookups**: Required readers to pause, highlight a word, and wait for a dictionary popup modal, disrupting reading flow and immersion.
- **Server-Side Generation**: Amazon historically pre-computed Word Wise data strictly on Amazon cloud servers for titles purchased directly from the Kindle Store, deliberately locking out personal documents (`PDOC`) and sideloaded EPUB/MOBI files.
- **Standalone Offline Execution**: On the device, Word Wise functions completely offline without internet connectivity. Definitions are rendered dynamically by combining a book-specific companion sidecar database (`.kll`) with an immutable system master dictionary (`.klld`) built into Kindle OS.

---

## 2. Word Wise Architecture & Runtime Flow

On modern Kindle e-ink devices, Word Wise operates within the **`KPPMainApp`** reader process and the **Kindle Unified Experience (KUX)** application layer through the **`WordWisePlugin`**:

```mermaid
flowchart TD
    subgraph Kindle Storage: /mnt/us/documents
        KFX_FILE["Book.kfx<br/><i>cde_content_type: 'EBOK'<br/>ASIN: 'B00XIYGCDO'<br/>asset_id: 'CR!...'</i>"]
        subgraph SDR_DIR["Book.sdr Directory"]
            KLL_FILE["LanguageLayer.en.B00XIYGCDO.kll<br/><i>glosses: start, difficulty, sense_id</i>"]
            YJF_FILE["Book.yjf / Book.yjr<br/><i>Reader Session & Annotation Cache</i>"]
        end
    end

    subgraph Kindle System Storage: /system/kll
        SYSTEM_DICT["kll.en.en.klld (SQLite)<br/><i>75,819 Lemmas & 86,384 Senses</i>"]
    end

    subgraph Kindle OS Runtime (KPPMainApp)
        PLUGIN["WordWisePlugin (KUX)"]
        SLIDER["Aa -> More -> Word Wise Slider<br/><i>Level 1 (Fewer) .. Level 5 (More)</i>"]
        LAYOUT["Yellowjacket Layout Engine<br/><i>Injects In-line Typographic Glyphs</i>"]
    end

    KFX_FILE -->|Reads ASIN & asset_id| PLUGIN
    KLL_FILE -->|Loads Position & Senses| PLUGIN
    SLIDER -->|Filters WHERE difficulty <= Slider| PLUGIN
    PLUGIN -->|Looks up short_def by sense_id| SYSTEM_DICT
    PLUGIN -->|Passes Gloss Overlays| LAYOUT
    LAYOUT -->|Renders on Screen| DISPLAY[E-Ink Display]
```

### 2.1 The Two-Tier Database Model
Unlike typical annotation formats that store raw definition strings directly within the book metadata, Amazon splits Word Wise into two decoupled components:
1. **The Book-Specific Sidecar (`.kll`)**: Contains *only* lightweight integer tuples: `(start_pid, difficulty_tier, sense_id)`. It contains **no text strings or definitions**.
2. **The Kindle System Master Dictionary (`.klld`)**: A permanent, compressed SQLite database located in `/system/kll/kll.en.en.klld` on the Kindle root filesystem, mapping `sense_id` integers to base64-encoded definitions and parts of speech.

This decoupling guarantees that a 500-page novel with 3,000 glosses requires a sidecar file of only **~60 KB**, preventing flash memory wear and preserving instant seek performance.

---

## 3. The Kindle System Master Dictionary (`kll.en.en.klld`)

Every Kindle running modern firmware maintains the pre-installed master dictionary at `/system/kll/kll.en.en.klld`.

### 3.1 Schema Anatomy
```sql
CREATE TABLE lemmas (
    id INTEGER PRIMARY KEY,
    lemma TEXT
);

CREATE TABLE senses (
    id INTEGER PRIMARY KEY,           -- sense_id referenced by .kll
    display_lemma_id INTEGER,
    term_id INTEGER,
    term_lemma_id INTEGER,            -- Foreign key to lemmas.id
    pos_type INTEGER,                 -- Part of speech enum
    source_id INTEGER,
    sense_number REAL,
    synset_id INTEGER,
    corpus_count INTEGER,             -- Usage frequency metric
    full_def TEXT,                    -- Extended definition (Base64)
    short_def TEXT,                   -- Word Wise gloss definition (Base64)
    example_sentence TEXT
);

CREATE INDEX senses_synset_id_index ON senses(synset_id);
CREATE INDEX senses_term_lemma_id_index ON senses(term_lemma_id);
```

### 3.2 Definition Encoding
The `short_def` column stores definition strings encoded in standard **Base64**:
- `YSBuYW1lIG9yIHRpdGxl` $\rightarrow$ *"a name or title"* (sense 1: `appellation`)
- `dW5hYmxlIHRvIHRoaW5rIG5vcm1hbGx5` $\rightarrow$ *"unable to think normally"* (sense 3: `deranged`)
- `dG8gc2hvdyBldmlkZW5jZSBvZg==` $\rightarrow$ *"to show evidence of"* (sense 22084: `demonstrate`)

At render time, the Kindle decoding routine unpacks the Base64 bytes directly into memory buffers to render above the target word.

---

## 4. The Companion Sidecar Database (`.kll`) Specification

The companion sidecar file resides inside the book's flat companion SDR directory under `/documents/`:
$$\text{/documents/\{safe\_title\}.sdr/LanguageLayer.\{target\_lang\}.\{ASIN\}.kll}$$

### 4.1 SQLite Table Schemas

```sql
CREATE TABLE metadata (
    key TEXT,
    value TEXT
);

CREATE TABLE glosses (
    start INTEGER PRIMARY KEY,  -- Linear Position ID (PID)
    end INTEGER,                -- Optional end PID (NULL for single words)
    difficulty INTEGER,         -- Difficulty Tier: 1 to 5
    sense_id INTEGER,           -- References senses.id in kll.en.en.klld
    low_confidence BOOLEAN      -- Confidence flag (0 = high confidence)
);
CREATE INDEX IF NOT EXISTS idx_glosses_diff_start ON glosses (difficulty, start);
```

### 4.2 Mandatory Metadata Keys

| Metadata Key | Expected Value | Purpose |
| :--- | :--- | :--- |
| **`acr`** | `CR!D6U4CNNQCY7EVD2Y3CK6URXOINP2` | **Amazon Content Reference**. Must match the KFX container's `asset_id` ($409 / $490) byte-for-byte. |
| **`targetLanguages`** | `en` | Target explanation language. |
| **`sourceLanguage`** | `en` | Source book language. |
| **`bookRevision`** | `034be348` | **8-character hexadecimal string**. Must match the book's asset revision hash. |
| **`sidecarRevision`** | `9` | Sidecar schema version (typically `7` or `9`). |
| **`sidecarFormat`** | `1.0` | Container format specification. |
| **`enDictionaryId`** | `kll.en.en` | References system dictionary identifier. |
| **`enDictionaryVersion`** | `2016-09-14` | Matches firmware dictionary version. |
| **`enDictionaryRevision`**| `57` | Matches firmware dictionary revision. |

---

## 5. Difficulty Calibration & The Inverted Pyramid Model

### 5.1 The Kindle Word Wise Slider Mechanics
The user-facing Kindle Word Wise slider offers 5 distinct levels:
- **Level 1**: *"Fewer Hints"*
- **Level 2**
- **Level 3**: Default / Medium
- **Level 4**
- **Level 5**: *"More Hints"*

Under the hood, when a reader adjusts the slider to position $K$ ($K \in [1, 5]$), the Kindle rendering engine executes:
```sql
SELECT start, end, sense_id FROM glosses 
WHERE difficulty <= ? AND start BETWEEN ? AND ?;
```

> [!IMPORTANT]
> Because the query uses `difficulty <= K`, **all difficulty 1 glosses are visible at every slider tier (1 through 5)**. 
> If a database only contains difficulty 4 and 5 entries, moving the slider to level 1, 2, or 3 will display **zero hints on the screen**.

### 5.2 Empirical Analysis of Official Amazon Books
Analysis of 53 commercial Amazon Kindle books on actual Kindle hardware (*The War of the Worlds*, *Dark Matter*, *The Book Thief*, *Olive Kitteridge*) revealed the universal distribution of Word Wise hints:

```
Difficulty Distribution (Inverted Pyramid)
Level 1 (Fewer Hints):  [===]                4.8%  (GRE / Archaic / Esoteric)
Level 2:                [======]            11.1%  (Advanced Academic / CEFR C2)
Level 3 (Default):      [============]      23.4%  (Upper-Intermediate / CEFR C1)
Level 4:                [=================] 33.2%  (Intermediate / CEFR B2)
Level 5 (More Hints):   [============== ]   27.5%  (Foundational Descriptive / CEFR B1)
```

In a full-length 300-page commercial novel:
- At **Slider 1**: ~50 total hints appear across the entire book (only the most esoteric words like *abstruse*, *chicanery*, *anachronism*).
- At **Slider 3 (Default)**: ~300 to 500 hints appear (~1 hint per page).
- At **Slider 5**: ~3,000 to 6,000 hints appear (~10–15 hints per page).

---

## 6. Positional Addressing & PID Accumulation Mechanics

For in-line glosses to render above the exact target word, the `start` integer in `glosses` must match Yellowjacket's internal linear **Position Identifier (PID)**.

### 6.1 Yellowjacket PID Formula
Yellowjacket allocates PIDs linearly across the document using **UTF-16 code units** (`str::encode_utf16().count()` / `ch.len_utf16()`, so non-BMP characters such as emojis count as 2 code units):
1. Each **Section Root** consumes exactly **1 PID**.
2. Each **Text Block Element** (Paragraph, Heading, List, Table, or unresolved `$269` image fallback) consumes PIDs equal to the UTF-16 code-unit length of its plain text:
   $$\text{Block PID Length} = \max(1, \text{utf16\_len})$$
3. Each **Resolved Image Element (`$271 image`)** consumes exactly **1 PID** (`$584 alt_text` is metadata, never flow text).
4. An empty block or section placeholder consumes **1 PID**.

```
+--------------------------------------------------------------------------------+
| Section 0 (PID 0..100)                                                         |
|   PID 0: Section Root Template Element                                         |
|   PID 1..50:   Block 0 Paragraph ("The opening sentence...")                   |
|   PID 51..100: Block 1 Paragraph ("Another paragraph...")                      |
+--------------------------------------------------------------------------------+
| Section 1 (PID 101..250)                                                       |
|   PID 101: Section Root Template Element                                       |
|   PID 102..250: Block 0 Paragraph ("Chapter One starts here...")               |
+--------------------------------------------------------------------------------+
```

### 6.2 Word Start Offset Calculation
Within any text block starting at base `block_base_pid`:
$$\text{Word Gloss PID} = \text{section\_root\_pid} + \text{block\_offset} + \text{utf16\_code\_unit\_index}$$

Where `utf16_code_unit_index` is the 0-indexed UTF-16 code-unit offset of the first letter of the word within the block's plain text string (accumulated via `ch.len_utf16()`).

---

## 7. Firmware Guardrails & Sideloading Invariants

Amazon's Kindle firmware enforces strict security and metadata rules before loading sidecars. Violating any of these rules causes the Kindle reader to log:
`WordWisePlugin_GetDecorationsFlow_GetWordWiseDecorationsCacheMiss`
and completely suppress gloss rendering.

### 7.1 Unified ASIN Policy (`$490` `content_id` & `B`+9 `.kll` Alias)
`kfx-converter` enforces a unified dual-form ASIN policy across KFX packaging and `.sdr` sidecar deployment:

- **Primary KFX `$490 book_metadata` `"ASIN"` (`32-char content_id`)**: `KfxPackager::new_with_content_type` sets `$490` `"ASIN"` equal to the 32-character uppercase hexadecimal `content_id` (e.g., `034BE348BEAA0CDDBF568FB246A84883`). This is required so Kindle OS lockscreen cover thumbnail lookups (`thumbnail_{content_id}_{cde_content_type}_portrait.jpg`) and Calibre sideloading routines match consistently.
- **Sidecar `.kll` Alias (`^B[0-9A-Z]{9}$`)**: Because some Kindle `WordWisePlugin` / firmware builds probe `.kll` sidecars using a 10-character Amazon ASIN (`"B" + content_id[0..9]`), `SdrDeployer` (`collect_sidecar_stems` + `normalize_asin_10`) deploys matching `.kll` sidecar aliases for **both** the 32-character `ASIN`/`content_id` stem and the normalized 10-character `B`+9 alias (`resolve_asin` is retained in `packager::symbols` as the public legacy/alias generator).

### 7.2 Content Type Invariant (`cde_content_type = "EBOK"`)
In `book_metadata` ($490), `cde_content_type` **MUST** be set to `"EBOK"`. If marked as `"PDOC"` (Personal Document), the Kindle firmware completely disables Word Wise, X-Ray, and End Actions.

### 7.3 Book Revision Format
In `metadata`, `bookRevision` **MUST** be an 8-character lowercase hexadecimal hash (e.g. `034be348`). Passing non-hex strings (such as `"1"` or `"v1.0"`) fails revision handshake checks in modern firmware.

### 7.4 Stale Session Cache Invalidation
When testing or re-deploying books via USB, Kindle OS frequently caches previous reader sessions inside the companion SDR directory:
- `*.yjf` (Yellowjacket Journal File / Reading progress)
- `*.yjr` (Yellowjacket Reader Session & cached `annotation.cache.object`)
- `*.yjr.bad_file` (Failed validation markers)

> [!CAUTION]
> If a book was previously opened with a missing or invalid `.kll` file, the Kindle caches the failed `CacheMiss` state in `*.yjr`. 
> Subsequent updates to `.kll` will **not** display on screen until the stale `*.yjf` and `*.yjr` files are deleted from the `.sdr` directory.

### 7.5 English `$490 book_metadata` Language Tag Invariant (`language = "en"`)

Kindle OS `KPPMainApp` (`WordWisePlugin`) resolves **both** the book's sidecar database and the Kindle system master dictionary path directly from the `$490 book_metadata` `"language"` string:
1. Companion sidecar: `LanguageLayer.<$490 language>.<ASIN>.kll`
2. System master dictionary: `/mnt/us/system/kll/kll.<$490 language>.en.klld`

Observed hardware log failure ([`logs/all_system_logs_as_of_Mon_Oct_26_22.53.08_ADT_2026.txt`](../logs/all_system_logs_as_of_Mon_Oct_26_22.53.08_ADT_2026.txt#L253925-L253927)):
```text
KPPMainApp: [WordWisePlugin:ERROR] Database /mnt/us/system/kll/kll.EN-CA.en.klld does not exist
```

- **The Problem**: Kindle OS only ships `/mnt/us/system/kll/kll.en.en.klld`. When an English EPUB carries a regional tag (e.g., `en-US`, `EN-CA`, `en-GB`), emitting that regional tag into `$490` creates a deceptive partial-success state: because `SdrDeployer` deploys matching `LanguageLayer.en-US.<ASIN>.kll` aliases, the Kindle UI enables Word Wise, but `KPPMainApp` fails looking up `/mnt/us/system/kll/kll.en-US.en.klld` and renders **zero glosses on screen**.
- **The Solution**: `KfxPackager::kindle_metadata_language` ([`src/packager/metadata.rs`](../src/packager/metadata.rs#L334-L342)) collapses all English primary subtags (`"en"` and `"eng"`, including `en-US`, `EN-CA`, `en-GB`, `en_US`, `eng-US`, and empty tags) to `"en"` in `$490 book_metadata` while preserving canonical BCP-47 formatting for non-English languages (`zh-Hans-CN`, `pt-BR`, `fr-CA`, `ko`, `ja`). Guarded by `test_kindle_metadata_language_collapses_english_and_preserves_non_english` and `test_book_metadata_490_language_roundtrip_english_vs_non_english` in [`src/packager/tests/styles_and_metadata.rs`](../src/packager/tests/styles_and_metadata.rs#L1035-L1118).

### 7.6 SQLite 100-Byte Header Integrity for In-Memory Serialized `.kll` Files

- **The Problem**: Calling `Connection::open_in_memory()` followed by `conn.serialize(rusqlite::MAIN_DB)` (introduced in `781e0af`) exports raw in-memory pager bytes without running SQLite's disk-commit header stamping, leaving three big-endian `u32` header fields at `0`:
  - Bytes `24..28`: File change counter (`0` vs `4` in file-backed `.kll` databases)
  - Bytes `92..96`: Version-valid-for number (`0` vs `4`)
  - Bytes `96..100`: `SQLITE_VERSION_NUMBER` (`0` vs `3048000`)
- **The Solution**: `WordWiseBuilder::normalize_sqlite_header` ([`src/enhancements/word_wise.rs`](../src/enhancements/word_wise.rs#L786-L827)) validates the 100-byte SQLite 3 magic header and stamps non-zero `change_counter = 1`, `version_valid_for = change_counter.max(1)`, and `sqlite_version = rusqlite::version_number()`, while leaving reserved bytes `72..92` zeroed. Guarded by `test_word_wise_to_bytes_sqlite_header_and_write_to_file_parity` and `test_normalize_sqlite_header_edge_cases` ([`src/enhancements/word_wise_tests.rs`](../src/enhancements/word_wise_tests.rs#L1115-L1325)).

---

## 8. The `kfx-converter` Implementation Architecture

`kfx-converter` incorporates a complete, 100% clean-room native Word Wise engine written in pure Rust — **zero** proprietary dictionary blobs or hardcoded Kindle `sense_id` tables are bundled in the repository or compiled binaries:

```mermaid
flowchart LR
    KLLD["User Kindle kll.en.en.klld<br/><i>(read-only, id/lemma/corpus_count only)</i>"] --> EXT[klld_extractor.rs]
    EXT -->|atomic 0o600 WWK1| CACHE["&lt;data_dir&gt;/wordwise_dict.wwk1"]
    CACHE --> LEMMA_DICT[LemmaDictionary]
    BOOK_IR[BookIR Document] --> WW_BUILDER[WordWiseBuilder]
    LEMMA_DICT -->|Lookup + Stemming| WW_BUILDER
    PACING[WordWisePacingConfig] -->|Distance & Density Guards| WW_BUILDER
    WW_BUILDER --> KLL_DB[(LanguageLayer.en.ASIN.kll)]
```

### 8.1 Clean-Room `.klld` Extraction & Local `WWK1` Cache
Users supply their own dictionary metadata directly from their owned Kindle device (`system/kll/kll.en.en.klld`) via `kfx-conv --import-klld <path>`, `--word-wise-dict <path>`, `KFX_WORDWISE_DICT`, or automatic read-only extraction when a Kindle is mounted:
- **Strict Column Allowlist**: `klld_extractor.rs` opens `.klld` with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`, inspects table schemas via `PRAGMA table_info`, and reads **only** `lemmas(id, lemma)` and `senses(id, term_lemma_id, corpus_count, sense_number)` (plus optional `difficulty`). Prose columns (`short_def`, `full_def`, `example_sentence`) are **never** queried or stored.
- **Difficulty Heuristic**: If no explicit `difficulty` column (`1..=5`) exists, `corpus_count` maps cleanly to tiers (`<=20 -> 1`, `21..=80 -> 2`, `81..=250 -> 3`, `251..=800 -> 4`, `>800 -> 5`), preserving Kindle slider polarity (`1` = hardest / fewest hints, `5` = easiest / most hints).
- **Atomic Symlink-Safe Cache**: Stored in `<data_dir>/wordwise_dict.wwk1` (matching `conversion_log_path()`'s OS-standard directory: `LOCALAPPDATA` / `XDG_DATA_HOME` / `HOME/.local/share`) via `src/storage.rs` (`O_NOFOLLOW`, `0o600` on Unix, `renameat`).
- **Deterministic Format**: `WWK1` stores entries sorted lexicographically by lemma bytes with strict header, count, UTF-8, difficulty (`1..=5`), and trailing-byte validation (`MAX_DICTIONARY_FILE_BYTES = 64 MiB`).

### 8.2 Context-Aware Morphological Stemming Engine
The `LemmaDictionary::lookup_with_context()` routine (with `lookup()` delegating at `at_sentence_start = true`) normalizes tokens and applies guarded English suffix stemming:
- **Case-Sensitive Acronym Gate (`CASE_SENSITIVE_ACRONYMS`)**: Ambiguous short acronyms (e.g., `led`, `apr`, `atm`, `abc`) are gated in both direct lookup and `probe_stem` so lowercase/Title-Case singulars and plurals (`led`, `leds`, `Leds`, `urls`) never match, while all-uppercase singulars (`LED`, `LED's`) and plural acronyms (`LEDs`, `APIs`, `URLs`, `CPUs`) resolve cleanly even mid-sentence.
- **Mid-Sentence Proper Noun & Abbreviation Guard**: Title-Case tokens appearing mid-sentence (`!at_sentence_start`) are suppressed (e.g., character names like `Grace`, `Victor`, `Frank`, `Cliff`, `Wade`). `scan_text_for_glosses()` also suppresses `at_sentence_start = true` after honorific/title abbreviations (`Mr.`, `Mrs.`, `Ms.`, `Dr.`, `St.`, `Prof.`, etc.) and single uppercase initials (`A.`, `J. R. R.`).
- **Common Lemma Stop-Bases (`COMMON_ENGLISH_LEMMAS` & `StemOutcome`)**: High-frequency A1/A2 base words absent from user-supplied dictionaries (e.g., `marry`, `pay`, `phone`, `cross`, `set`, `point`, `put`, `final`, `supply`, `tell`, `discuss`, `improve`, `rent`, `aid`) immediately short-circuit stemming via `StemOutcome::CommonStop` so inflected forms never fall through to rare homographs (`marri`, `paye`, `phon`, `crosse`, `sett`, `pointe`, `putt`, `finale`, `sup`, `tel`, `discus`, `improv`, `rente`, `aide`). Direct dictionary entries are always checked before `COMMON_ENGLISH_LEMMAS` and are never masked.
- **Suffix-Specific Orthography Rules**:
  - Plurals / 3rd-person verbs (`-ies` $\rightarrow$ `-y`; sibilant/`-o` `-es` probes bare stem first and falls through on `Miss` to `+e` for `-ze`/`-che`/`-she`/`-sse`/`-xe`/`-oe` lemmas like `galvanizes`/`seizes`; non-sibilant `-es` probes `+e` first and falls back to bare stem when `stem.ends_with('s')` for `hiatuses` $\rightarrow$ `hiatus`; bare `-s` requires `!clean.ends_with("ss")` so `discuss` never strips to `discus`).
  - Past tense & participles (`-ied` $\rightarrow$ `-y`; `-ying` $\rightarrow$ `-ie`; `-cked`/`-cking` $\rightarrow$ `-c` after probing `-ck`; Step 4(c) doubled-consonant handling checks `COMMON_ENGLISH_LEMMAS`/`ENGLISH_STOPWORDS` and natural double-letter `-ll`/`-ss`/`-ff`/`-zz` lemmas in `VOCAB_MAP` (`culled` $\rightarrow$ `cull`, `polled` $\rightarrow$ `poll`) *before* undoubling CVC-doubled verbs (`compelled` $\rightarrow$ `compel`, `charring` $\rightarrow$ `char`); Step 4(d) checks 3+-letter common/stopword bases in the non-CVC branch before `+e`, enforces CVC bare-stem vs `+e` ordering, and applies a strict 3-letter ASCII `VCC` guard (`erred` $\rightarrow$ `err`, `ebbed` $\rightarrow$ `ebb`) while blocking `wwwed`/`cnned`/`booing`/`seeing`).
  - Adverbs (`-ily` $\rightarrow$ `-y`, separate `-ly` without undoubling or `+e`).
  - Comparatives / superlatives (`-ier` / `-iest` $\rightarrow$ `-y`).
  - Possessives and smart curly apostrophes (`'s`, `’s`, `'S`, `’S`).

### 8.3 Anti-Cluttering Pacing Guards (`WordWisePacingConfig`)
To support all 5 Kindle slider notches while keeping e-ink pages clean and legible, `WordWisePacingConfig` enforces multi-tier typographic pacing and tokenization rules:
- `max_difficulty_level: 5`: Retains all 5 Kindle difficulty tiers (`1..=5`) in the `.kll` sidecar so client-side slider notches 1 through 5 ("Fewer Hints" to "More Hints") scale smoothly.
- `max_glosses_per_window_by_tier: Some([2, 3, 5, 9, 14])` (`max_glosses_per_window: 14`, `window_size: 800`): Enforces cumulative per-tier caps in every 800-char UTF-16 reading window via an $O(k)$ two-pointer sweep (at most 2 Tier-1 glosses, 3 Tier-1..2, 5 Tier-1..3, 9 Tier-1..4, and 14 Tier-1..5 per page).
- `min_distance: 20` & `min_word_gap: 6`: Requires at least 20 UTF-16 code units between consecutive gloss starts and at least 6 code units of breathing room between the end of one glossed word and the start of the next (when `min_distance > 0`).
- `repeat_cooldown_chars: 15_000` & `max_occurrences_per_sense: Some(3)`: Prioritizes first occurrences (`occ_idx ASC`) over repetitions, enforces a 15,000-char cooldown before re-glossing the same `sense_id`, and caps each `sense_id` at 3 glosses per book.
- `max_total_glosses: 25_000`: Retains 100% of harder difficulty tiers and uniformly samples any excess boundary tier across the full book span to prevent second-half book starvation.
- `skip_headings: true` & Tokenization Hygiene: Skips `Block::Heading` gloss extraction while advancing exact UTF-16 PID offsets, splits ASCII double-hyphens (`--`) as hard separators, and probes hyphenated compounds (`deaf-mute`) whole before falling back to sub-words (`semi-abstruse` $\rightarrow$ `abstruse`) at exact UTF-16 offsets.
- `frontmatter_skip_chars: 0`: Immediate hint availability starting from Page 1.

---

## 9. Incident & Remediation Log (For Future Review)

| Date | Commit / Artifact | Symptom & Root Cause | Resolution & Regression Guard |
| :--- | :--- | :--- | :--- |
| **2026-10-26** | [spec-fix-word-wise-language-tag.md](specs/spec-fix-word-wise-language-tag.md) | `Theo of Golden` (`EN-CA`) logged both missing sidecar (`LanguageLayer.EN-CA.*.kll`) and missing system dict (`kll.EN-CA.en.klld`). Lowercase-only `starts_with("en")` check missed uppercase `EN-CA`. | Multi-tag `.sdr` sidecar aliases deployed in `SdrDeployer` (resolved sidecar lookup only; `.klld` mismatch later surfaced for `en-US` too). |
| **2026-11-22** | `877ce3d` (P1) | Replacing `starts_with("en") -> "en"` with `normalize_bcp47_tag` caused all regional English EPUBs (`en-US`, `en-CA`, e.g., `Originals`, `The Three-Body Problem`) to emit regional tags into `$490 book_metadata`. Word Wise UI activated, but 0 glosses rendered because Kindle OS lacks `kll.en-US.en.klld`. | Fixed permanently on 2026-11-26 (see below). |
| **2026-11-26** | [spec-fix-word-wise-kll-header.md](specs/spec-fix-word-wise-kll-header.md)<br/>[qa-fix-word-wise-kll-header.md](qa/qa-fix-word-wise-kll-header.md) | P2-#20 (`781e0af`) switched `WordWiseBuilder::to_bytes()` to `Connection::open_in_memory()` + `conn.serialize()`, leaving SQLite header offsets `24..28`, `92..96`, and `96..100` zeroed (`0`). | Added `WordWiseBuilder::normalize_sqlite_header` in `src/enhancements/word_wise.rs` plus header-parity and edge-case tests (`test_word_wise_to_bytes_sqlite_header_and_write_to_file_parity`, `test_normalize_sqlite_header_edge_cases`). |
| **2026-11-26** | [spec-fix-kfx-english-language-tag.md](specs/spec-fix-kfx-english-language-tag.md)<br/>[qa-fix-kfx-english-language-tag.md](qa/qa-fix-kfx-english-language-tag.md) | Confirmed via Oct 26 Kindle logs + `Originals (1429)` repro that `$490 language = "en-US"` caused `KPPMainApp` to miss `/mnt/us/system/kll/kll.en.en.klld`. | Added `KfxPackager::kindle_metadata_language` in `src/packager/metadata.rs` (collapses `"en"` / `"eng"` to `"en"` in `$490`, keeps non-English BCP-47 tags) + regression tests asserting `"en-US"` is never emitted in `$490`. |
| **2026-12-08** | [spec-word-wise-selection-algorithm.md](specs/spec-word-wise-selection-algorithm.md)<br/>[qa-word-wise-selection-algorithm.md](qa/qa-word-wise-selection-algorithm.md)<br/>[word_wise_quality_tests.rs](../tests/word_wise_quality_tests.rs) | Overhauled selection & uncovered real-world stemming collisions: `telling` $\rightarrow$ `tel` (Step 4(c) undoubled before `COMMON_ENGLISH_LEMMAS` / `-ll`), `discuss` $\rightarrow$ `discus` (`-ss` stripped `'s'`), `improving`/`rented`/`aided` $\rightarrow$ `improv`/`rente`/`aide`, plus `-ize`/single-`-s` drops (`galvanizes`, `hiatuses`), acronym plurals (`leds` vs `LEDs`), and `Mr.`/`Dr.` period resets. | Fixed Step 2 (`!ends_with("ss")`, `-es` miss fallthrough), Step 4(c) (`COMMON_ENGLISH_LEMMAS` + `-ll/-ss/-ff/-zz` precedence before undoubling), Step 4(d) (3+-letter common-lemma stop + 3-letter `VCC` guard), 20 missing everyday lemmas, acronym plural gating, honorific/initial guards, 5-tier pacing, and added permanent regression suite `tests/word_wise_quality_tests.rs` + `.agents/rules/word-wise-guardrails.md`. |

---

## 10. Morphological Invariants & Regression Guardrails

To ensure Word Wise selection precision never silently regresses across future dictionary or packager changes, all modifications to [`src/enhancements/dictionary.rs`](../src/enhancements/dictionary.rs), [`src/enhancements/klld_extractor.rs`](../src/enhancements/klld_extractor.rs), or [`src/enhancements/word_wise.rs`](../src/enhancements/word_wise.rs) must uphold the invariants below and pass the permanent quality suite in [`tests/word_wise_quality_tests.rs`](../tests/word_wise_quality_tests.rs) (also enforced by [`.agents/rules/word-wise-guardrails.md`](../.agents/rules/word-wise-guardrails.md)):

1. **Direct Dictionary Precedence:** Direct dictionary matches always beat `COMMON_ENGLISH_LEMMAS`, preventing accidental masking of loaded entries (e.g., `abstruse`, `ameliorate`, `compel`, `hop`, `rope`, `pole`, `sack`).
2. **Never Undouble Before Stopping or Checking Natural Double-Consonant Lemmas:** In `-ed`/`-ing` stemming (Step 4(c)), `COMMON_ENGLISH_LEMMAS` / `ENGLISH_STOPWORDS` and natural double-letter lemmas (`-ll`, `-ss`, `-ff`, `-zz`) in the loaded dictionary must run *before* stripping a doubled trailing consonant (`telling` stops on `tell`, `culled` $\rightarrow$ `cull`, while `compelled` $\rightarrow$ `compel` and `charring` $\rightarrow$ `char` still undouble).
3. **No Bare-`-s` Stripping on `-ss` Words:** Words ending in `-ss` (e.g., `discuss`) never strip a single trailing `'s'` to match unrelated words (`discus`).
4. **Stop on 3+-Letter Common Bases Before Trying `+e` in Non-CVC Stems:** In Step 4(d)'s `else` branch, 3+-letter `COMMON_ENGLISH_LEMMAS` / `ENGLISH_STOPWORDS` stems (`aid` in `aided`, `ask` in `asking`) must short-circuit before probing `{stem}e` (`aide`).
5. **Dual Acronym Gate & Title-Case Exemption:** `CASE_SENSITIVE_ACRONYMS` must be enforced in both direct lookup and `probe_stem` (blocking lowercase `led`, `leds`, `urls`), while uppercase singulars/plurals (`LED`, `LEDs`, `URLs`) remain eligible mid-sentence.
6. **Clean-Room Synthetic Quality Tests & Optional Real-Dictionary Parity:**
   - All committed tests use synthetic sequential `sense_id`s (zero proprietary blobs or real Kindle IDs in source/tests).
   - Set `KFX_WORDWISE_DICT=/path/to/kll.en.en.klld` locally to additionally run the optional real-dictionary parity test.
   - Run the dedicated quality suite before committing any Word Wise change:
     ```bash
     cargo test --test word_wise_quality_tests
     cargo test
     cargo clippy --all-targets --all-features -- -D warnings
     ```
   - Whenever a new false positive or wrong-lemma collision is reported in real EPUB output, add both the negative case (`None` or `0` glosses) and positive true-lemma `sense_id` assertion permanently to [`tests/word_wise_quality_tests.rs`](../tests/word_wise_quality_tests.rs).
