# Technical Specification: Option A — 100% Clean-Room Word Wise Dictionary Decoupling

- **Status:** Proposed (Phase 1 Spec — Awaiting Approval)
- **Date:** 2026-12-21
- **Target Crate:** `kfx-converter` v`0.1.4` (`Cargo.toml`, Rust edition 2024)
- **Decision:** **Option A (100% Clean-Room)** — remove `src/enhancements/wordwise_dict.bin` (751 KB) and `BUILTIN_VOCABULARY` completely. Zero Kindle `sense_id` constants or `.klld`-derived blobs remain in `src/` or committed tests.
- **Guardrails:** Strictly adheres to [`.agents/rules/word-wise-guardrails.md`](../../.agents/rules/word-wise-guardrails.md) (100% of stemming, stopword, common-lemma, acronym, tokenization, and pacing rules preserved).

---

## 1. Background & Verified Repository Facts

Every file path, line range, helper, and call site below was verified directly in the repository:

| Item | Verified Fact | Source |
| :--- | :--- | :--- |
| Embedded binary blob | `src/enhancements/wordwise_dict.bin` (751 KB), embedded via `include_bytes!("wordwise_dict.bin")` as `WORDWISE_DICT_BYTES` | `src/enhancements/dictionary.rs` L836 |
| Embedded table | `BUILTIN_VOCABULARY: &[(&str, u8, u32)]` containing Kindle `sense_id`s | `src/enhancements/dictionary.rs` L217–834 |
| Guarded static tables (MUST preserve) | `ENGLISH_STOPWORDS` (L9–185), `COMMON_ENGLISH_LEMMAS` (L189–205), `CASE_SENSITIVE_ACRONYMS` (L209–215) | `src/enhancements/dictionary.rs` L9–215 |
| Existing `WWK1` parser | `parse_wwk1_entries_from_bytes(bytes: &[u8]) -> HashMap<&str, (u8, u32)>`, `parse_wwk1_entries()`, `parse_builtin_and_ground_truth_vocab()` | `src/enhancements/dictionary.rs` L902–958 |
| Existing `LemmaDictionary` | Unit struct `LemmaDictionary` backed by global `OnceLock` `VOCAB_MAP`; `lookup_with_context` (L988–1268), `lookup` (L1272–1274), 15 `LemmaDictionary::new()` calls in `mod tests` (L1284–2024) | `src/enhancements/dictionary.rs` L960–2024 |
| Difficulty tier polarity | `1` = **hardest / fewest hints** (rarest words); `5` = **easiest / most hints** (more common non-trivial words) | `src/enhancements/word_wise.rs` L20, `src/enhancements/dictionary.rs` L218 |
| Existing `WordWiseBuilder` | `flush_scanned_word` (L487–551), `scan_text_for_glosses` (L553–642), `generate_from_book` (L645–744) | `src/enhancements/word_wise.rs` L487–744 |
| Existing storage helpers | `reject_symlink_ancestors_chain` (L532), `ensure_dir_exists_safe` (L997), `write_staged_local_safe` (L1491; Unix `O_NOFOLLOW` + `0o600` staging file at L1388 + `renameat`), `write_bytes_local_safe` (L1576) | `src/storage.rs` L532, L997, L1388, L1491–1578 |
| Data dir convention | `conversion_log_path()` checks `LOCALAPPDATA` (Windows) → `XDG_DATA_HOME` → `HOME/.local/share` → UID-scoped `temp_dir` fallback | `src/pipeline.rs` L16–53 |
| Kindle detection | `KindleSync::detect_kindle_root() -> Option<PathBuf>` | `src/sync/mod.rs` L72 |
| `rusqlite` & `tempfile` | `rusqlite = { version = "0.43", features = ["bundled", "serialize"] }`, `tempfile = "3.17"` | `Cargo.toml` L30, L32 |
| `enhancements::mod.rs` | Currently exports `CoverError`, `CoverOptimizer`, `LemmaDictionary`, `SdrDeployer`, `WordWiseBuilder`, `WordWiseGloss`, `WordWisePacingConfig` | `src/enhancements/mod.rs` L1–12 |
| `ConversionOptions` literals | Struct definition at `src/pipeline.rs` L388–404; **13** test literals in `src/pipeline.rs` (L870, L888, L988, L1031, L1059, L1091, L1183, L1291, L1347, L1388, L1514, L1616, L1719); **11** literals in `tests/pipeline_tests.rs` (L27, L112, L146, L200, L279, L334, L568, L760, L1029, L1175, L1429); `src/main.rs` L265; `src/ui/state.rs` L817 | Workspace grep |
| `generate_from_book` calls | `src/pipeline.rs` L577; `src/enhancements/word_wise_tests.rs` (8: L183, L236, L294, L658, L819, L1467, L1844, L2009); `src/packager/tests/links_and_navigation.rs` (4: L1815, L1935, L2820, L3293); `tests/word_wise_quality_tests.rs` L321; `tests/pipeline_tests.rs` L1366 | Workspace grep |
| `LemmaDictionary::new()` calls | `src/enhancements/word_wise.rs` L646; `src/enhancements/word_wise_tests.rs` (3: L1347, L1760, L1871); `src/enhancements/dictionary.rs` (15 in `mod tests`); `tests/word_wise_quality_tests.rs` (4: L36, L142, L221, L264) | Workspace grep |
| Stage 2 Calibre polish items | `calibre-plugin/__init__.py` L302–308 (missing `encoding="utf-8", errors="replace"`), `calibre-plugin/config.py` L110 (missing `or "EBOK"`), `calibre-plugin/README.md` L39 (`File type plugins` → `Conversion output`) | Verified in files |

---

## 2. Goals & Non-Goals

### Goals
1. Eliminate 100% of Kindle-derived binary data (`wordwise_dict.bin`) and hardcoded Kindle `sense_id`s (`BUILTIN_VOCABULARY`) from the repository working tree and compiled binaries.
2. Enable users to extract lemma-to-`(difficulty, sense_id)` metadata cleanly and read-only from their own Kindle device's `kll.en.en.klld` into a local `WWK1` cache (`0o600` on Unix) — never reading or caching definitions or example sentences.
3. Preserve 100% of morphological stemming, acronym, stopword, common-lemma, proper-noun, tokenization, and pacing invariants from `.agents/rules/word-wise-guardrails.md`.
4. Ensure conversion still succeeds cleanly with an actionable warning when no dictionary is available, while failing fast when an explicit `--word-wise-dict` or `KFX_WORDWISE_DICT` path is invalid.
5. Support `--import-klld` and `--word-wise-dict` in the CLI and forward `kfx_word_wise_dict` from the Calibre plugin (plus land the 3 Stage 2 polish items).

### Non-Goals (Out of Scope)
- Rewriting git history (`git filter-repo` is documented as an optional maintainer step only; **never** run automatically).
- Adding a GPUI file-picker widget in `kfx-studio` (`src/ui/state.rs` simply passes `word_wise_dict: None` to pick up cache/Kindle automatically).
- Bundling any open-source replacement dictionary (e.g., Wiktionary/WordNet) — Kindle Word Wise requires `sense_id`s matching the device's own `.klld` database.
- Modifying KFX container packaging, EPUB parsing, or sync modules (other than reusing `KindleSync::detect_kindle_root()`).

---

## 3. Architecture Overview & ADRs

```mermaid
flowchart LR
    U["User Action / CLI / Pipeline"] --> RES["LemmaDictionary::resolve()"]
    RES -->|1. explicit| EXP["--word-wise-dict <path>"]
    RES -->|2. env| ENV["KFX_WORDWISE_DICT"]
    RES -->|3. cache| CACHE["<data_dir>/wordwise_dict.wwk1"]
    RES -->|4. kindle| KLLD["<kindle>/system/kll/kll.en.en.klld"]
    KLLD -->|read-only SQLite, id/lemma/corpus_count/sense_number only| EXT["klld_extractor.rs"]
    EXT -->|atomic 0o600 WWK1 via storage.rs| CACHE
    EXP & ENV & CACHE --> DICT["LemmaDictionary (Arc<HashMap>)"]
    DICT --> WW["WordWiseBuilder::generate_from_book_with_dictionary()"]
    WW --> KLL["LanguageLayer.en.<asin>.kll"]
```

### Architecture Decision Records (ADRs)

- **ADR-1 — Option A (100% clean-room removal) vs. keeping `BUILTIN_VOCABULARY`:**
  - *Decision:* Delete both `src/enhancements/wordwise_dict.bin` and `BUILTIN_VOCABULARY`.
  - *Why:* Eliminates all proprietary/derived Kindle `sense_id` tables from distributed artifacts and source code. Users supply their own dictionary directly from their owned Kindle device (`.klld`) or a previously extracted local `WWK1` cache.
- **ADR-2 — `Result<Option<LoadedDictionary>, DictionaryError>` return type for resolution:**
  - *Decision:* `LemmaDictionary::resolve(...)` returns `Result<Option<LoadedDictionary>, DictionaryError>` where `LoadedDictionary { pub dict: LemmaDictionary, pub source: DictionarySource, pub path: PathBuf }`.
  - *Why:* Idiomatic Rust composition with `?`; cleanly distinguishes three states: `Ok(Some(loaded))` (usable dictionary), `Ok(None)` (no dictionary configured or detected → graceful skip with warning), and `Err(e)` (explicit/env/corrupt cache/extraction error → fail fast with diagnostic).
- **ADR-3 — Fail-fast on explicit paths, env var, and corrupt cache:**
  - *Decision:* Return `Err(DictionaryError)` when `--word-wise-dict`, `KFX_WORDWISE_DICT`, or an existing cache file fails to load/validate. Only return `Ok(None)` when neither an explicit path/env nor cache file exists and no Kindle `.klld` is detected.
  - *Why:* Silently ignoring a user-specified path or corrupted cache hides real failures and causes silent Word Wise regressions. Error messages include exact remediation (`kfx-conv --import-klld <path>` or removing the corrupt cache file).
- **ADR-4 — Read-only SQLite `.klld` extraction omitting all prose/definitions:**
  - *Decision:* Open `.klld` with `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`, inspect schema via `PRAGMA table_info(...)`, and query **only** `lemmas(id, lemma)` and `senses(id, term_lemma_id, corpus_count, sense_number)` (plus optional `difficulty` if present). Never select `short_def`, `full_def`, or `example_sentence`.
  - *Why:* Guarantees the local `WWK1` cache stores strictly lookup indices `(lemma, difficulty, sense_id)` — zero copyrighted dictionary definitions ever enter cache files or memory.
- **ADR-5 — Reuse `src/storage.rs` & extract `default_data_dir()`:**
  - *Decision:* Extract `pub(crate) fn default_data_dir() -> PathBuf` from `conversion_log_path()` (`src/pipeline.rs` L16–53) and reuse `reject_symlink_ancestors_chain`, `ensure_dir_exists_safe`, and `write_bytes_local_safe` (already verified `0o600` + `O_NOFOLLOW` + `renameat` at `src/storage.rs` L1388–1578).
  - *Why:* Zero reinvented security primitives; `conversion.log` and `wordwise_dict.wwk1` share one OS-standard directory across Windows, macOS, and Linux.
- **ADR-6 — Side-effect-free `LemmaDictionary::new()` + test-isolated resolver + synthetic fixtures:**
  - *Decision:* `LemmaDictionary::new()` returns `Self::empty()`. Tests use `resolve_with_cache_and_env(...)` and synthetic sequential `sense_id`s (e.g., `1000+`). No committed test contains real Kindle `sense_id`s or probes USB devices / `~/.local/share`.
  - *Why:* Guarantees 100% deterministic, clean-room CI tests with zero hidden filesystem or hardware dependencies.
- **ADR-7 — Minimal GUI change in this pass:**
  - *Decision:* `src/ui/state.rs::build_conversion_options` sets `word_wise_dict: None`.
  - *Why:* Desktop GUI automatically gains cache and Kindle auto-extraction support without introducing GPUI layout churn in a refactoring/compliance pass.

---

## 4. Deliverable 1: Clean-Room Removal

1. **Delete** `src/enhancements/wordwise_dict.bin`.
2. **Remove from `src/enhancements/dictionary.rs`:**
   - `BUILTIN_VOCABULARY` (L217–834).
   - `WORDWISE_DICT_BYTES` (L836).
   - `VOCAB_MAP` (L841).
   - `parse_wwk1_entries` (L945–947) and `parse_builtin_and_ground_truth_vocab` (L949–958).
   - Docstring references claiming an embedded `wordwise_dict.bin` (L1–4, L187–188, L207–208).
3. **Strictly preserve** in `src/enhancements/dictionary.rs`:
   - `ENGLISH_STOPWORDS` (L9–185)
   - `COMMON_ENGLISH_LEMMAS` (L189–205)
   - `CASE_SENSITIVE_ACRONYMS` (L209–215)
   - `is_all_upper`, `is_title_case`, `is_plural_all_upper`, `is_ascii_vowel`, `ends_in_single_vowel_consonant` (L850–899)
   - Every stemming, acronym, proper-noun, and `StemOutcome::CommonStop` precedence rule inside `lookup_with_context` (L988–1268).

---

## 5. Deliverable 2: Dynamic `LemmaDictionary` (`src/enhancements/dictionary.rs`)

### 5.1 Types & Errors

```rust
pub const WWK1_MAGIC: &[u8; 4] = b"WWK1";
pub const MAX_DICTIONARY_FILE_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB

#[derive(Debug, Error)]
pub enum DictionaryError {
    #[error("I/O error accessing dictionary '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Invalid WWK1 dictionary format: {0}")]
    InvalidFormat(String),
    #[error("Truncated WWK1 dictionary data: {0}")]
    Truncated(String),
    #[error("Invalid UTF-8 lemma in dictionary: {0}")]
    InvalidUtf8(String),
    #[error("SQLite/KLLD extraction error: {0}")]
    Sqlite(String),
    #[error("Refusing unsafe symlink path: {0}")]
    UnsafePath(PathBuf),
    #[error("Dictionary file exceeds size limit ({size} bytes > {limit} bytes): {path}")]
    TooLarge { path: PathBuf, size: u64, limit: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictionarySource {
    Explicit,
    EnvVar,
    Cache,
    KindleAutoExtracted,
}

#[derive(Debug, Clone)]
pub struct LoadedDictionary {
    pub dict: LemmaDictionary,
    pub source: DictionarySource,
    pub path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct LemmaDictionary {
    entries: Arc<HashMap<String, (u8, u32)>>,
}
```

### 5.2 Constructors & Serialization

- `LemmaDictionary::empty() -> Self` — returns empty `Arc<HashMap::new()>`.
- `LemmaDictionary::new() -> Self` — initializes static `STOPWORDS_SET`, `COMMON_LEMMAS_SET`, `ACRONYMS_SET` (unchanged) and returns `Self::empty()`. Pure and side-effect-free.
- `LemmaDictionary::from_entries<I, S>(iter: I) -> Self` where `I: IntoIterator<Item = (S, u8, u32)>`, `S: AsRef<str>`:
  - Lowercases lemma key, trims nothing surprising (or trims ASCII whitespace only if needed — keep exact: skip empty strings and keys with `len() > 255` bytes).
  - Skips entries with `difficulty` outside `1..=5`.
  - First-entry-wins (`entry(key).or_insert((diff, sense_id))`) for deterministic deduplication.
- `LemmaDictionary::from_wwk1_bytes(bytes: &[u8]) -> Result<Self, DictionaryError>`:
  - Strict validation:
    - `bytes.len() < 8` → `Truncated`.
    - `&bytes[0..4] != b"WWK1"` → `InvalidFormat`.
    - `count = u32::from_le_bytes(...) as usize`.
    - Reject if `count > (bytes.len() - 8) / 6` (prevents OOM allocation on forged header).
    - Loop `0..count`: require `len >= 1`, remaining bytes `>= len + 5`, valid UTF-8 lemma (`InvalidUtf8`), `difficulty` in `1..=5` (`InvalidFormat`), `sense_id: u32 LE`; reject duplicate overflow or trailing unexpected bytes (`offset != bytes.len()` → `InvalidFormat`).
    - Store lowercased key (`entry(lemma.to_lowercase()).or_insert((diff, sense_id))`).
  - Keep `parse_wwk1_entries_from_bytes` removed or `#[cfg(test)]` only if needed; prefer testing `from_wwk1_bytes` directly.
- `LemmaDictionary::to_wwk1_bytes(&self) -> Vec<u8>`:
  - Sort entries lexicographically by lemma bytes (`Vec` + `sort_unstable_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()))`) for byte-for-byte deterministic output.
  - Skip any key longer than 255 bytes (invariant already enforced by `from_entries`).
  - Format: `b"WWK1"` + `(count as u32).to_le_bytes()` + repeated `[len: u8][lemma UTF-8 bytes][diff: u8][sense_id: u32 LE]`.
- `LemmaDictionary::load_from_file(path: &Path) -> Result<Self, DictionaryError>`:
  - Open safely, check `metadata.is_file()` and `size <= MAX_DICTIONARY_FILE_BYTES`.
  - Read header bytes (`<= 16` bytes) to sniff magic:
    - Starts with `b"WWK1"` → read bounded bytes and call `from_wwk1_bytes`.
    - Starts with `b"SQLite format 3\0"` → call `klld_extractor::extract_klld_entries(path)` and build `LemmaDictionary` directly in memory (without mutating cache!).
    - Otherwise → `Err(DictionaryError::InvalidFormat(...))`.
  - **Symlink policy:**
    - Explicit user-provided path (`--word-wise-dict`, `KFX_WORDWISE_DICT`, `--import-klld`): allow regular files (including symlinks targeting regular files, e.g., dotfiles/Nix).
    - Local cache reads (`default_cache_path()`): enforce `crate::storage::reject_symlink_ancestors_chain(cache_path)` and refuse symlink leaf (`symlink_metadata` check → `DictionaryError::UnsafePath`).
    - Auto-discovered Kindle `.klld`: refuse symlink leaf (`symlink_metadata` check → `DictionaryError::UnsafePath`).
- `LemmaDictionary::len(&self) -> usize` and `is_empty(&self) -> bool` operate directly on `self.entries`.
- `LemmaDictionary::lookup_with_context(&self, word: &str, min_word_len: usize, at_sentence_start: bool) -> Option<(u8, u32)>`:
  - Identical logic to existing L988–1268, replacing `VOCAB_MAP.get_or_init(...)` with `&*self.entries`.
  - Direct lookup (`self.entries.get(clean.as_str())`) continues to run **before** `common_lemmas.contains(...)`.

### 5.3 Resolution Precedence

- `LemmaDictionary::default_cache_path() -> PathBuf`:
  - Returns `crate::pipeline::default_data_dir().join("wordwise_dict.wwk1")`.
- `LemmaDictionary::resolve(explicit_path: Option<&Path>, kindle_root: Option<&Path>) -> Result<Option<LoadedDictionary>, DictionaryError>`:
  - Reads `std::env::var_os("KFX_WORDWISE_DICT")` (treating empty/whitespace-only as unset) and calls `resolve_with_cache_and_env(explicit_path, env_path.as_deref(), &Self::default_cache_path(), kindle_root, true)`.
- `LemmaDictionary::resolve_with_cache_and_env(explicit_path: Option<&Path>, env_path: Option<&Path>, cache_path: &Path, kindle_root: Option<&Path>, allow_device_probe: bool) -> Result<Option<LoadedDictionary>, DictionaryError>`:
  1. `explicit_path` (`Some(p)`): `load_from_file(p)?` → `Ok(Some(LoadedDictionary { dict, source: Explicit, path: p.to_path_buf() }))`.
  2. `env_path` (`Some(p)`): `load_from_file(p)?` → `Ok(Some(LoadedDictionary { dict, source: EnvVar, path: p.to_path_buf() }))`.
  3. `cache_path` (exists via `symlink_metadata`, refusing symlink leaf/ancestors): `load_from_file(cache_path)?` → `Ok(Some(LoadedDictionary { dict, source: Cache, path: cache_path.to_path_buf() }))`.
     - If corrupted/invalid, return `Err(...)` with actionable recovery hint (`--import-klld` or delete cache file).
  4. `kindle_root` (or `KindleSync::detect_kindle_root()` only when `kindle_root.is_none() && allow_device_probe`):
     - Probe `<root>/system/kll/kll.en.en.klld` (with case-insensitive directory scan fallback for `system` / `kll` / `kll.en.en.klld` on case-sensitive Linux mounts of FAT32/MTP volumes).
     - Refuse symlinks (`UnsafePath`).
     - Call `klld_extractor::import_klld_to_cache(&klld_path, cache_path)?`, then load `cache_path` → `Ok(Some(LoadedDictionary { dict, source: KindleAutoExtracted, path: cache_path.to_path_buf() }))`.
     - If auto-extraction fails on a mounted Kindle (e.g., transient I/O or missing `.klld` file), return `Ok(None)` only if file does not exist; surface `Err(...)` if the file exists and is corrupt/unreadable.
  5. Otherwise: `Ok(None)`.

---

## 6. Deliverable 3: `.klld` Extractor (`src/enhancements/klld_extractor.rs`)

### 6.1 Clean-Room SQLite Extraction

- Open strictly read-only:
  ```rust
  Connection::open_with_flags(
      klld_path,
      OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
  )
  ```
- Inspect table columns using `PRAGMA table_info(lemmas)` and `PRAGMA table_info(senses)` (verify required columns exist; return `DictionaryError::Sqlite` with clear message if schema is unsupported):
  - Required in `lemmas`: `id`, `lemma`.
  - Required in `senses`: `id`, `term_lemma_id`.
  - Optional in `senses`: `corpus_count`, `sense_number`, `difficulty`.
- **Strict column allowlist:** NEVER select or read `short_def`, `full_def`, `example_sentence`, or any gloss/definition text column.
- Query shape (adjusted only for optional columns verified via `PRAGMA table_info`):
  ```sql
  SELECT l.lemma, s.id, s.corpus_count, s.sense_number
  FROM senses s
  INNER JOIN lemmas l ON l.id = s.term_lemma_id
  ORDER BY s.sense_number ASC, s.id ASC
  ```
  (If `difficulty` column exists, select `s.difficulty`; if `sense_number` is absent, order by `s.id ASC`; if `corpus_count` is absent, default to `0`.)
- Deterministic deduplication: first row encountered per lowercased lemma wins (`HashMap::entry(...).or_insert(...)`).
- Lemma filtering:
  - Trim ASCII whitespace; skip empty strings, strings with `len() > 255` bytes, or strings containing control characters / NUL bytes.
  - Skip rows with negative `sense_id` or `sense_id > u32::MAX`.
- Difficulty tier mapping (`1..=5`; matches `src/enhancements/word_wise.rs:20` where `1` = hardest / rarest / fewest hints and `5` = easiest / most common / most hints):
  - If explicit `difficulty` column is present and in `1..=5`, use it directly.
  - Otherwise, map `corpus_count` (clean-room frequency heuristic; tunable without altering `WWK1`):
    - `None` or `<= 20` → `1`
    - `21..=80` → `2`
    - `81..=250` → `3`
    - `251..=800` → `4`
    - `> 800` → `5`

### 6.2 Public API

- `pub fn extract_klld_entries(klld_path: &Path) -> Result<LemmaDictionary, DictionaryError>`
- `pub fn import_klld_to_cache(klld_path: &Path, cache_path: &Path) -> Result<usize, DictionaryError>`:
  1. Extract entries via `extract_klld_entries(klld_path)?`; fail with `DictionaryError::InvalidFormat("No valid lemma entries found in .klld")` if empty.
  2. Serialize via `dict.to_wwk1_bytes()`.
  3. Validate cache parent & destination safely using existing `src/storage.rs` primitives:
     - `crate::storage::reject_symlink_ancestors_chain(cache_path)?;`
     - `if let Some(parent) = cache_path.parent() { crate::storage::ensure_dir_exists_safe(parent)?; }`
     - `crate::storage::write_bytes_local_safe(cache_path, &bytes)?;` (atomic `O_NOFOLLOW` + `0o600` on Unix + `renameat`, `tempfile` + `persist` on Windows).
  4. Return `Ok(dict.len())`.
- `pub fn find_kindle_klld(kindle_root: &Path) -> Option<PathBuf>` — checks `<root>/system/kll/kll.en.en.klld` plus case-insensitive segment matching for `system`/`kll`/`kll.en.en.klld`.

### 6.3 Module Re-Exports (`src/enhancements/mod.rs`)

- Add `pub mod klld_extractor;`
- Re-export:
  - `pub use dictionary::{DictionaryError, DictionarySource, LemmaDictionary, LoadedDictionary};`
  - `pub use klld_extractor::{extract_klld_entries, find_kindle_klld, import_klld_to_cache};`
- Keep `src/lib.rs` changes minimal (no churn required; integration tests import via `kfx_converter::enhancements::*`).

---

## 7. Deliverable 4: Word Wise Builder, Pipeline, CLI & GUI

### 7.1 `src/enhancements/word_wise.rs`
- Add `pub fn generate_from_book_with_dictionary(&mut self, book: &crate::ir::BookIR, dict: &super::dictionary::LemmaDictionary) -> usize` containing the existing body of `generate_from_book` (L645–744) using the passed `&dict`.
- Change `pub fn generate_from_book(&mut self, book: &crate::ir::BookIR) -> usize` to delegate:
  ```rust
  self.generate_from_book_with_dictionary(book, &super::dictionary::LemmaDictionary::empty())
  ```
  (Preserves public API compatibility without embedding any data.)

### 7.2 `src/pipeline.rs`
- Extract `pub(crate) fn default_data_dir() -> PathBuf` from `conversion_log_path()` (L16–53); have `conversion_log_path()` return `default_data_dir().join("conversion.log")`.
- Add `pub word_wise_dict: Option<PathBuf>` (default `None`) to `ConversionOptions` (L388–404).
- Add `PipelineError::Dictionary(#[from] DictionaryError)` variant (or map cleanly into `PipelineError`).
- In Step 4 (`options.word_wise == true` and `is_english_language_tag(&ir.metadata.language)`, L566–609):
  - Call `LemmaDictionary::resolve(options.word_wise_dict.as_deref(), options.device_root.as_deref())`.
  - `Err(err)` → log `ERROR` and return `Err(PipelineError::Dictionary(err))` (fail fast!).
  - `Ok(None)` or `loaded.dict.is_empty()` → push warning to `warnings`:
    `"Word Wise skipped: no dictionary cache found. Connect your Kindle, run 'kfx-conv --import-klld <path/to/kll.en.en.klld>', or pass '--word-wise-dict <path>'."`
    set `word_wise_glosses = Some(0)`, continue generating valid `.kfx` cleanly.
  - `Ok(Some(loaded))` → call `ww_builder.generate_from_book_with_dictionary(&ir, &loaded.dict)`.
- Update all `ConversionOptions { ... }` struct literals in `src/pipeline.rs` (13 test sites) and `tests/pipeline_tests.rs` (11 test sites) with `word_wise_dict: None`.

### 7.3 `src/main.rs`
- Add CLI flags to `Args`:
  - `#[arg(required_unless_present = "import_klld")] input: Option<PathBuf>`
  - `#[arg(long = "word-wise-dict", value_name = "PATH", conflicts_with_all = ["inspect", "import_klld"])] word_wise_dict: Option<PathBuf>`
  - `#[arg(long = "import-klld", value_name = "PATH", conflicts_with_all = ["inspect", "output", "sync", "word_wise_dict"])] import_klld: Option<PathBuf>`
- In `parse_cli_args`:
  - Reject `--import-klld` combined with positional `<INPUT>`, `--word-wise` (when supplied on CLI), or `--content-type` (when supplied on CLI) with `ErrorKind::ArgumentConflict` (exit code `2`).
- In `normalize_cli_args` (L71–192):
  - Set `skip_next_value = true` when encountering `--word-wise-dict` or `--import-klld` (exact match without `=`), so subsequent values like `false` or `-w` are never rewritten as flags.
- In `main`:
  - Handle `if let Some(klld_path) = &args.import_klld`: call `import_klld_to_cache(klld_path, &LemmaDictionary::default_cache_path())`, print imported entry count & cache path, exit `0` on success or print `[ERROR] ...` to stderr and exit `1` on failure. (Do NOT print `Target: {:?}` for `--import-klld`.)
  - Otherwise require `let input = args.input.expect(...)` and pass `word_wise_dict: args.word_wise_dict` into `ConversionOptions`.

### 7.4 `src/ui/state.rs`
- Add `word_wise_dict: None` in `build_conversion_options` (L817). Update any assertions in `src/ui/state_tests.rs` if needed.

---

## 8. Deliverable 5: Calibre Plugin Integration & Stage 2 Polish

1. **`calibre-plugin/binary_manager.py`:**
   - Extend `build_kfx_conv_command(..., word_wise_dict: Optional[str] = None)`: if `word_wise_dict` is non-empty after `.strip()`, append `["--word-wise-dict", str(word_wise_dict).strip()]`.
2. **`calibre-plugin/config.py`:**
   - Add `prefs.defaults["word_wise_dict"] = ""`.
   - Add optional Word Wise dictionary path text field + Browse button (`*.klld` / `*.wwk1`) in `ConfigWidget`, persisted in `save_settings()`.
   - **Polish #3:** Change L110 to `prefs["content_type"] = self.content_type_combo.currentText().strip().upper() or "EBOK"`.
3. **`calibre-plugin/__init__.py`:**
   - Add `kfx_word_wise_dict` `OptionRecommendation` (default `config.prefs["word_wise_dict"]`).
   - Resolve `word_wise_dict` option and pass to `build_kfx_conv_command(...)`.
   - **Polish #1:** Add `encoding="utf-8", errors="replace"` to `subprocess.run(...)` at L302–308.
4. **`calibre-plugin/README.md`:**
   - **Polish #2:** Change L39 `File type plugins` → `Conversion output`.
   - Document `kfx_word_wise_dict`, `kfx-conv --import-klld`, and add the trademark/non-affiliation disclaimer (Section 10).

---

## 9. Deliverable 6: Two-Tier Clean-Room Test Strategy

**Hard rule:** Zero real Kindle `sense_id`s or `.klld`-derived blobs in any committed test file!

1. **Tier 1 — Deterministic Synthetic Tests (always run in CI):**
   - Provide a small `#[cfg(test)]` / test-module helper constructing a `LemmaDictionary` via `LemmaDictionary::from_entries([...])` with sequential synthetic IDs (`1000`, `1001`, …).
   - Migrate `src/enhancements/dictionary.rs` (`mod tests`, 15 tests), `src/enhancements/word_wise_tests.rs` (8 `generate_from_book` + 3 `LemmaDictionary::new`), `src/packager/tests/links_and_navigation.rs` (4 `generate_from_book` where glosses are asserted), `tests/word_wise_quality_tests.rs` (4 tests + `generate_from_book` L321), and `tests/pipeline_tests.rs` (L1366) to use synthetic fixtures so **every single** stemming, stopword, common-lemma, acronym, proper-noun, pacing, heading, and honorific invariant in `.agents/rules/word-wise-guardrails.md` remains 100% tested without proprietary data.
   - Delete `test_builtin_vocabulary_sense_ids_match_wordwise_dict_bin` (`dictionary.rs` L1411) and replace with `WWK1` round-trip / malformed / truncated / forged-count / non-UTF8 / trailing-bytes tests.
   - Add dedicated tests for:
     - `klld_extractor`: synthetic SQLite `.klld` containing dummy `short_def`/`full_def`/`example_sentence` columns → verifies `WWK1` output contains **zero** bytes from those definition columns, verifies read-only opening, verifies difficulty tier mapping (`1..=5`), verifies `ORDER BY sense_number ASC, id ASC` tie-breaking, verifies corrupt/missing schema rejection, and verifies atomic cache write refuses symlink target/ancestor.
     - `LemmaDictionary::resolve_with_cache_and_env`: explicit > env > cache > Kindle auto-extract > `Ok(None)`; explicit/env/corrupt-cache return `Err`.
     - `src/main.rs` CLI tests: `--import-klld`, `--word-wise-dict`, conflicts (exit code `2`), `normalize_cli_args` skipping values after both flags.
     - `tests/pipeline_tests.rs`: missing dictionary produces valid `.kfx` with actionable warning in `report.warnings`; invalid explicit `--word-wise-dict` fails conversion; synthetic `word_wise_dict` produces `.kll` sidecar.
     - `tests/test_calibre_plugin.py`: `word_wise_dict` forwarding in `build_kfx_conv_command` and `convert()`, plus `encoding="utf-8", errors="replace"` verification.
2. **Tier 2 — Optional Env-Gated Real-Dictionary Parity Test:**
   - When `KFX_WORDWISE_DICT` is unset: prints skip note and passes cleanly.
   - When `KFX_WORDWISE_DICT` is set locally: loads real `.klld`/`.wwk1` and asserts `dict.len() >= 50_000` and lookup sanity.

---

## 10. Deliverable 7: Documentation & Trademark Disclaimers

1. **`docs/WORD_WISE.md`:** Update architecture diagram and Section 8 to remove `wordwise_dict.bin` / `BUILTIN_VOCABULARY` references, document clean-room `.klld` → `WWK1` extraction, difficulty heuristic, and `default_data_dir()` cache path.
2. **`docs/CLI_GUIDE.md`:** Document `--import-klld <PATH>`, `--word-wise-dict <PATH>`, and `KFX_WORDWISE_DICT`.
3. **`README.md`:** Update Word Wise bullet to explain bring-your-own `.klld` extraction / cache; add **Disclaimer** section stating non-affiliation with Amazon / Kindle / KFX / Word Wise trademarks and restricting use to **personal, DRM-free e-books only (not for KDP publishing)**.
4. **`calibre-plugin/README.md`:** Add the same trademark non-affiliation & DRM-free personal-use disclaimer, plus the `Conversion output` fix and `kfx_word_wise_dict` docs.
5. **Optional maintainer follow-up (do NOT run automatically):** Document `git filter-repo --path src/enhancements/wordwise_dict.bin --invert-paths` note if the maintainer later wishes to purge the binary from git history.

---

## 11. Security Checklist

- [ ] **Read-only `.klld` access:** `SQLITE_OPEN_READ_ONLY | SQLITE_OPEN_NO_MUTEX`; zero writes to Kindle storage.
- [ ] **Zero definition leakage:** SQL query strictly allowlists `id`, `lemma`, `term_lemma_id`, `corpus_count`, `sense_number` (optional `difficulty`).
- [ ] **Bounded reads:** `MAX_DICTIONARY_FILE_BYTES` (64 MiB), `count <= (len - 8) / 6`, trailing-byte rejection.
- [ ] **Symlink safety:** cache writes use `reject_symlink_ancestors_chain`, `ensure_dir_exists_safe`, `write_bytes_local_safe` (`O_NOFOLLOW`, `0o600` on Unix, `renameat`); cache reads & auto-detected Kindle `.klld` refuse symlinks.
- [ ] **No secrets or real Kindle `sense_id`s** committed in `src/` or `tests/`.
- [ ] **Zero shell execution** in plugin or Rust code; subprocess uses UTF-8 safe decoding (`errors="replace"`).

---

## 12. Acceptance Criteria & Verification Plan

| # | Criterion | Verification Method |
| :-: | :--- | :--- |
| 1 | `src/enhancements/wordwise_dict.bin` deleted; `BUILTIN_VOCABULARY` and `WORDWISE_DICT_BYTES` removed; grep confirms zero Kindle `sense_id` tables in `src/` | `test ! -e src/enhancements/wordwise_dict.bin` + grep |
| 2 | `.klld` extractor opens read-only, omits all definition columns, produces deterministic `WWK1` cache with `0o600` perms on Unix | Unit tests in `klld_extractor.rs` |
| 3 | All stemming/acronym/stopword/common-lemma/pacing invariants pass using synthetic fixtures (no real Kindle IDs) | `cargo test --test word_wise_quality_tests` |
| 4 | Full Rust test suite and strict Clippy pass with zero warnings | `cargo test --all-features` && `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` |
| 5 | `kfx-conv --import-klld` and `--word-wise-dict` work; missing dict warns cleanly and still produces valid `.kfx` | CLI & pipeline tests |
| 6 | Calibre plugin forwards `--word-wise-dict` and includes all 3 Stage 2 polish fixes | `python3 -m unittest discover -s tests -p "test_calibre_plugin.py" -v` |
| 7 | `README.md`, `calibre-plugin/README.md`, `docs/WORD_WISE.md`, `docs/CLI_GUIDE.md` updated with clean-room workflow and trademark disclaimers | Doc diff review |
