# Specification: Word Wise Selection Algorithm Overhaul

**Document:** `docs/specs/spec-word-wise-selection-algorithm.md`  
**Status:** PROPOSED (Phase 1 Specification — Ready for Approval)  
**Author:** Software Architect  
**Target:** [`kfx-converter`](file:///home/drew/github/hwanjongyu/kfx_converter)  
**Supersedes / Extends:** [`spec-word-wise-priority-pacing.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/specs/spec-word-wise-priority-pacing.md)  

---

## 1. Context & Problem Statement

End-to-end inspection of generated `.kll` sidecar databases against real English EPUBs revealed systemic precision and density defects across [`src/enhancements/dictionary.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs) and [`src/enhancements/word_wise.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs):

1. **Morphological Stemming False Positives & Missed Inflections (`dictionary.rs`):**
   - `wordwise_dict.bin` (`WWK1`) intentionally omits many A1/A2 everyday base lemmas (e.g., *marry*, *pay*, *phone*, *pole*, *cross*, *set*, *point*, *put*, *final*, *supply*). In [`LemmaDictionary::lookup`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L904-L1026), when a candidate stem misses `VOCAB_MAP`, fallback rules keep stripping or appending `-e` and match obscure rare homographs instead:
     - `married` $\rightarrow$ `marri` (Diff 1, missing `-ied -> -y` rule)
     - `paying` $\rightarrow$ `paye` (Diff 1, `+e` attempted before bare stem)
     - `phones` $\rightarrow$ `phon` (Diff 1, `-es` checks bare stem before `+e` on non-sibilant stem)
     - `poles` $\rightarrow$ `pol` (Diff 2, same non-sibilant `-es` defect)
     - `crossed` $\rightarrow$ `crosse` (Diff 2, `+e` attempted before bare stem `cross`)
     - `setting` $\rightarrow$ `sett` (Diff 2, undoubled `set` missed `VOCAB_MAP`, fell through to `stem.len() >= 4`)
     - `pointed` $\rightarrow$ `pointe` (Diff 3, `+e` attempted before bare stem `point`)
     - `putting` $\rightarrow$ `putt` (Diff 3, undoubled `put` missed `VOCAB_MAP`, fell through to `stem.len() >= 4`)
     - `finally` $\rightarrow$ `finale` (Diff 4, `-ly` shares loop with `-ed/-ing` and tries `+e`)
     - `supply` $\rightarrow$ `sup` (Diff 4, `-ly` strips to `supp` and triggers doubled-consonant undoubling)
   - Valid English inflections are simultaneously missed due to missing `-ied -> -y`, `-ily -> -y`, `-cked/-cking -> -c`, and `-ier/-iest -> -y` rules.

2. **Case, Acronym & Proper-Noun Collisions (`dictionary.rs` & `word_wise.rs`):**
   - `lookup()` lowercases unconditionally (`word.trim()...to_lowercase()` at [`src/enhancements/dictionary.rs#L908-L915`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L908-L915)), colliding ordinary words with uppercase-only acronyms in `wordwise_dict.bin` (e.g., `led` $\rightarrow$ `LED` Diff 1, `apr` $\rightarrow$ `APR` Diff 1).
   - Mid-sentence capitalized proper nouns / character names (e.g., *Grace*, *Victor*, *Frank*, *Cliff*, *Wade*) are glossed as common nouns/adjectives because sentence position is never tracked.

3. **Slider Starvation & Flat Window Quota (`word_wise.rs`):**
   - [`WordWisePacingConfig::default`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L34-L45) sets `max_difficulty_level: 3`. Because Kindle filters `.kll` `glosses` client-side (`difficulty <= slider_level`), slider notches **4** and **5** ("More Hints") receive zero additional glosses.
   - `max_glosses_per_window: 4` is flat across all difficulties, making it impossible to preserve clean sparsity at lower slider notches (1–2 hints/page at Notch 1) while scaling to higher density (up to 14 hints/page at Notch 5).

4. **Repetition, Visual Crowding, Tokenization & Edge-Case Bugs (`word_wise.rs` & `dictionary.rs`):**
   - **No repetition controls:** Repeated occurrences of the same `sense_id` (e.g., a recurring motif word) are glossed every page without a cooldown or per-book cap.
   - **No visual gap check:** `min_distance: 20` measures `start` PID deltas only; a long 18-char word followed by a 1-space gap fails to enforce breathing room between end-of-word and next gloss start (`min_word_gap`).
   - **Tokenization defects in [`scan_text_for_glosses`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L258-L306):** Treating `'-'` unconditionally as a word character fuses `"word--next"` across double-hyphen ASCII em-dashes (`"--"`) and skips valid sub-words inside hyphenated compounds (`"well-known"`, `"semi-abstruse"`).
   - **Heading glossing:** [`generate_from_book`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L309-L404) scans `Block::Heading` through the catch-all `_ =>` arm, cluttering chapter titles with inline hints.
   - **Miscalibrated `BUILTIN_VOCABULARY` Diff 1 overrides ([`src/enhancements/dictionary.rs#L187-L816`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L187-L816)):** 12 everyday/literary words (`hazy`, `mischievous`, `somber`, `swig`, `unease`, `colossal`, `coachman`, `clamber`, `indistinct`, `outlandish`, `undoubted`, `sphinx`) are pinned to Difficulty 1, overriding `wordwise_dict.bin`, while 7 entries (`ruinous`, `wry`, `incapable`, `lever`, `mansion`, `shiver`, `splendid`) sit under mismatched `// Difficulty N` section comments.
   - **Second-half book starvation:** [`filter_candidates_priority_paced`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L203-L206) breaks as soon as `selected.len() >= max_total_glosses` while iterating `start ASC`, truncating the boundary tier from the second half of long books.
   - **Degenerate config edge cases:** When `window_size == 0`, `p.saturating_sub(anchor) < 0` is always `false`, silently bypassing `max_glosses_per_window`; when `max_glosses_per_window == 0`, empty output should short-circuit immediately.

---

## 2. Target Architecture Overview

```mermaid
flowchart TD
    IR["BookIR Sections & Blocks"] -->|"Block::Heading skipped when skip_headings=true<br/>(exact UTF-16 PID preserved)"| SCAN
    SCAN["scan_text_for_glosses<br/>- Tracks at_sentence_start<br/>- Splits '--' as hard separator<br/>- Compound-first then '-' sub-words<br/>- Records UTF-16 word_len"] --> DICT
    DICT["LemmaDictionary::lookup_with_context<br/>1. Acronym all-caps gate (ACRONYMS_SET)<br/>2. Title-case mid-sentence guard<br/>3. Direct VOCAB_MAP / Stopword check<br/>4. Suffix stemming with StemOutcome<br/>   (VOCAB_MAP checked before COMMON_LEMMAS_SET)"] --> RAW["Vec&lt;RawCandidate&gt;<br/>(WordWiseGloss + word_len)"]
    RAW --> RANK["filter_raw_candidates_priority_paced<br/>1. Rank occ_idx per sense_id in start ASC order<br/>2. Sort (difficulty ASC, occ_idx ASC, start ASC)<br/>3. Duplicate start + min_distance + min_word_gap<br/>4. Per-sense max_occurrences & repeat_cooldown_chars<br/>5. Cumulative tier O(k) two-pointer window check"]
    RANK --> PRUNE["Book-Wide Fair Pruning<br/>If selected.len() &gt; max_total_glosses:<br/>Keep harder tiers 100%, uniformly sample boundary tier"]
    PRUNE --> KLL[("LanguageLayer.en.ASIN.kll<br/>(sorted by start ASC)")]
```

---

## 3. Exact Specification

### 3.1 Dictionary & Morphological Engine (`src/enhancements/dictionary.rs`)

#### 3.1.1 `COMMON_ENGLISH_LEMMAS`, `COMMON_LEMMAS_SET`, and `StemOutcome`
Add a static curated set of high-frequency A1/A2 English base lemmas intentionally absent from (or unglossed in) `wordwise_dict.bin`, initialized lazily via `OnceLock`:

```rust
pub const COMMON_ENGLISH_LEMMAS: &[&str] = &[
    // Must include all A1/A2 stop-bases that otherwise fall through to homographs:
    // e.g. "marry", "pay", "phone", "pole", "cross", "set", "point", "put",
    // "final", "supply", "box", "pass", "run", "hat", "bit", "car", "son",
    // "live", "fade", "hope", "care", "step", "lie", "rope", "hop", "back",
    // "pack", "pick", "lock", "kick", "rock", "lack", "sack", "cry", "try",
    // "fly", "dry", "easy", "happy", "heavy", "angry", "lucky", ...
];

static COMMON_LEMMAS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StemOutcome {
    Found((u8, u32)),
    CommonStop,
    Miss,
}
```

**Invariants:**
1. **Vocab-First Precedence (Never Mask `VOCAB_MAP`):** A candidate stem `s` is probed through a helper `probe_stem`:
   - First check `s.len() >= min_word_len`: if `vocab.get(s)` returns `Some(&res)`, immediately return `StemOutcome::Found(res)`.
   - Otherwise, if `common_lemmas.contains(s)` or `stopwords.contains(s)`, return `StemOutcome::CommonStop`. (Note: checking `common_lemmas` / `stopwords` even when `s.len() < min_word_len` prevents 2–3 letter common words like `"go"` or `"do"` from falling through to spurious longer/modified stems.)
   - Otherwise return `StemOutcome::Miss`.
2. **Immediate Stop on `CommonStop`:** Whenever any stemming rule receives `StemOutcome::CommonStop`, `lookup_with_context` **MUST immediately return `None`** without attempting further suffix transformations (e.g., `+e`, shorter bare stems, or fallback rules).
3. **Initialization:** `LemmaDictionary::new()` initializes `STOPWORDS_SET`, `VOCAB_MAP`, `COMMON_LEMMAS_SET`, and `ACRONYMS_SET`.

#### 3.1.2 `CASE_SENSITIVE_ACRONYMS` & `ACRONYMS_SET`
Add an uppercase-required acronym table so lowercase/title-case English words do not collide with acronym entries in `wordwise_dict.bin`:

```rust
pub const CASE_SENSITIVE_ACRONYMS: &[&str] = &[
    "abc", "abs", "apr", "atm", "bbc", "bbq", "led",
    // Plus verified short ambiguous acronyms present in wordwise_dict.bin
    // (e.g., "api", "asap", "ceo", "cfo", "cli", "cpu", "cto", "diy", "dna",
    //  "dns", "dvd", "eta", "faq", "fbi", "fyi", "gdp", "gnp", "gps", "gpu",
    //  "gui", "hiv", "html", "http", "ibm", "icu", "ide", "ios", "irs", "isp",
    //  "json", "lan", "lcd", "mba", "mph", "nasa", "nato", "pdf", "phd", "pin",
    //  "psi", "ram", "rna", "rom", "rpm", "sdk", "sim", "sms", "sql", "ssh",
    //  "ssl", "tls", "url", "usa", "usb", "vhs", "vip", "vpn", "wan", "xml",
];

static ACRONYMS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
```

**Rule:**
Let `raw_trimmed` be `word.trim().trim_matches(&['\'', '’', '"', '“', '”', '`', ',', '.', ';', ':', '!', '?', '-'][..])`, and `raw_base` be `raw_trimmed` with trailing `'s` / `’s` / `'S` / `’S` stripped if present. After normalizing to lowercase `clean`:
- If `acronyms.contains(clean.as_str())`, check whether `raw_base` contains at least one ASCII alphabetic character and **all** alphabetic characters in `raw_base` satisfy `c.is_ascii_uppercase()`.
- If `false` (e.g., `"led"`, `"Led"`, `"apr"`, `"Apr"`), immediately return `None`.
- If `true` (e.g., `"LED"`, `"LED's"`, `"APR"`, `"ATM"`), proceed to lookup (and bypass the Title-Case proper noun guard).

#### 3.1.3 `LemmaDictionary::lookup_with_context` & Proper-Noun Guard
Add contextual lookup while preserving the existing `lookup` signature for backward compatibility:

```rust
pub fn lookup_with_context(
    &self,
    word: &str,
    min_word_len: usize,
    at_sentence_start: bool,
) -> Option<(u8, u32)>

pub fn lookup(&self, word: &str, min_word_len: usize) -> Option<(u8, u32)> {
    self.lookup_with_context(word, min_word_len, true)
}
```

**Title-Case / Proper Noun Guard:**
- Compute `is_title_case(raw_base)`: first `char` satisfies `c.is_uppercase()` **and** remaining characters contain at least one `c.is_lowercase()`.
  - `"Grace"`, `"Victor"`, `"Frank"`, `"Cliff"`, `"Wade"`, `"Grace's"` $\rightarrow$ `is_title_case == true`.
  - `"LED"`, `"ABSTRUSE"` $\rightarrow$ `is_title_case == false`.
  - `"grace"`, `"abstruse"` $\rightarrow$ `is_title_case == false`.
- **Guard:** If `!at_sentence_start && is_title_case(raw_base)`, return `None` immediately before dictionary or stemming probes.
- Sentence-initial capitalized words (`at_sentence_start == true`) remain eligible for lookup.

#### 3.1.4 Corrected Suffix-Specific Stemming Rules
After `clean.len() < min_word_len || stopwords.contains(clean.as_str())` returns `None`, and direct `vocab.get(clean.as_str())` returns `Some(&res)` (if `clean` is in `common_lemmas`, direct `vocab` check still runs first so `BUILTIN_VOCABULARY` / `WWK1` entries are never masked, or if `clean` is not in `vocab` and IS in `common_lemmas`, return `None` immediately before stemming!):

1. **`-ies -> -y`:**
   - If `let Some(stem) = clean.strip_suffix("ies")` and `stem.len() >= 2`:
     Probe `format!("{stem}y")`:
     - `Found(res) => return Some(res)`
     - `CommonStop => return None`
     - `Miss => {}` (only falls through for edge cases like `-ies` from `-ie`, e.g., `"belies"` if `stem.len() >= 2` -> `"bely"` miss -> `-es` gives `"belie"`).

2. **`-es` (sibilant / `-o` vs non-sibilant `+e`) and bare `-s`:**
   - If `let Some(stem) = clean.strip_suffix("es")`:
     - **Sibilant or `-o` stem** (`stem.ends_with("ss") || stem.ends_with("sh") || stem.ends_with("ch") || stem.ends_with('x') || stem.ends_with('z') || stem.ends_with('o')`):
       Probe bare `stem` (`"boxes" -> "box"`, `"passes" -> "pass"`, `"crosses" -> "cross"`, `"echoes" -> "echo"`):
       - `Found(res) => return Some(res)`
       - `CommonStop | Miss => return None` (never try `+e` and never fall through to bare `-s` such as `"passes" -> "passe"` or `"crosses" -> "crosse"`).
     - **Non-sibilant, non-`-o` stem** (`"phones"`, `"poles"`, `"ameliorates"`):
       Probe ONLY `format!("{stem}e")` (`"phone"`, `"pole"`, `"ameliorate"`):
       - `Found(res) => return Some(res)`
       - `CommonStop | Miss => return None` (never check bare `stem`, eliminating `phones -> phon` and `poles -> pol`).
   - Else if `let Some(stem) = clean.strip_suffix('s')`:
     Probe ONLY bare `stem` (never try `+e`, never undouble):
     - `Found(res) => return Some(res)`
     - `CommonStop | Miss => return None`.

3. **`-ied -> -y`:**
   - If `let Some(stem) = clean.strip_suffix("ied")` and `stem.len() >= 2`:
     Probe `format!("{stem}y")`:
     - `Found(res) => return Some(res)`
     - `CommonStop => return None` (e.g., `"married" -> "marry" -> None`, preventing fallthrough to `"marri"`)
     - `Miss => {}` (allows `-ie + d` words such as `"belied" -> "belie"` to proceed to `-ed`).

4. **`-ed` and `-ing` (with `-ying -> -ie`, `-cked/-cking -> -c`, doubled-consonant undoubling, and `CommonStop` guards):**
   For `(suffix, is_ing)` in `[("ed", false), ("ing", true)]`:
   If `let Some(stem) = clean.strip_suffix(suffix)`:
   - **(a) `-ying -> -ie` (`is_ing == true`):**
     If `let Some(y_base) = stem.strip_suffix('y')` and `!y_base.is_empty()`:
     Probe `format!("{y_base}ie")` (`"lying" -> "lie"`):
     `Found => return Some(res)`, `CommonStop => return None`.
   - **(b) `-cked / -cking -> -c` (`stem.ends_with("ck")`):**
     First probe `stem` (`"backed" -> "back"`, `"rocked" -> "rock"`, `"lacked" -> "lack"`):
     - `Found(res) => return Some(res)`
     - `CommonStop => return None` (prevents `"rocked" -> "roc"`, `"sacked" -> "sac"`, `"lacked" -> "lac"`).
     - `Miss`: if `stem.len() >= 4` (so `c_stem` is at least 3 chars, e.g., `"panick" -> "panic"`), probe `format!("{}c", &stem[..stem.len() - 1])`:
       `Found => return Some(res)`, `CommonStop => return None`.
   - **(c) Doubled-consonant undoubling (`bytes.len() > 2`, `last.is_ascii_alphabetic() && last == bytes[bytes.len() - 2]`):**
     Probe `single = &stem[..bytes.len() - 1]` (`"compelled" -> "compel"`, `"hopped" -> "hop"`, `"setting" -> "set"`, `"putting" -> "put"`):
     - `Found(res) => return Some(res)`
     - `CommonStop => return None` (stops `"setting"` and `"putting"` before `"sette"` / `"sett"` / `"putte"` / `"putt"`).
   - **(d) Bare `stem` vs `+e` ordering with English CVC orthography guard:**
     - Define `ends_in_single_vowel_consonant(s: &str) -> bool`: true when `s` ends in an ASCII vowel (`a,e,i,o,u`) followed by a single ASCII consonant excluding `w, x, y` (preceded by a non-vowel or start of string).
     - **Non-CVC stems (`!ends_in_single_vowel_consonant(stem)`):**
       If `stem.len() >= 4 || (stem.len() >= 3 && stem.ends_with(['w', 'x', 'y']))`:
       Probe bare `stem` **before** `with_e` (`"crossed" -> "cross" -> CommonStop`, `"pointed" -> "point" -> CommonStop`, `"paying" -> "pay" -> CommonStop`).
       `Found => return Some(res)`, `CommonStop => return None`.
       Then probe `with_e = format!("{stem}e")`:
       `Found => return Some(res)`, `CommonStop => return None`.
     - **CVC stems (`ends_in_single_vowel_consonant(stem)`):**
       Probe `with_e = format!("{stem}e")` **before** bare `stem` (`"ameliorating" -> "ameliorate"`, `"roped" -> "rope"`, `"hoped" -> "hope"`, `"lived" -> "live"`):
       `Found => return Some(res)`, `CommonStop => return None`.
       Then, if `stem.len() >= 4`, probe bare `stem` (`"visiting" -> "visit"`, `"offering" -> "offer"`):
       `Found => return Some(res)`, `CommonStop => return None`.

5. **`-ily -> -y`:**
   - If `let Some(stem) = clean.strip_suffix("ily")` and `stem.len() >= 2`:
     Probe `format!("{stem}y")` (`"happily" -> "happy"`, `"stealthily" -> "stealthy"`):
     - `Found(res) => return Some(res)`
     - `CommonStop => return None`

6. **Separate `-ly` (NO undoubling and NO generic `+e`):**
   - Else if `let Some(stem) = clean.strip_suffix("ly")` and `stem.len() >= 4`:
     Probe bare `stem` ONLY (`"finally" -> "final" -> CommonStop`, `"supply" -> "supp" -> Miss`, `"scarcely" -> "scarce" -> Found`):
     - `Found(res) => return Some(res)`
     - `CommonStop | Miss => return None`
   - Never run consonant undoubling (`supply -> sup`) and never append `'e'` (`finally -> finale`) for `-ly`.

7. **`-ier / -iest -> -y`:**
   - For `suffix` in `["ier", "iest"]`:
     If `let Some(stem) = clean.strip_suffix(suffix)` and `stem.len() >= 2`:
     Probe `format!("{stem}y")` (`"easier" -> "easy"`, `"heaviest" -> "heavy"`, `"loftiest" -> "lofty"`):
     - `Found(res) => return Some(res)`
     - `CommonStop => return None`

#### 3.1.5 `BUILTIN_VOCABULARY` Cleanup
In [`BUILTIN_VOCABULARY`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L187-L816):
- **Remove 12 miscalibrated Difficulty 1 overrides** so `wordwise_dict.bin` (`WWK1`) supplies their natural calibrated difficulty:
  `clamber` (`L207`), `coachman` (`L208`), `colossal` (`L211`), `hazy` (`L266`), `indistinct` (`L284`), `mischievous` (`L305`), `outlandish` (`L315`), `somber` (`L356`), `sphinx` (`L361`), `swig` (`L366`), `undoubted` (`L378`), `unease` (`L379`).
- **Keep intact (exact difficulty & `sense_id`):**
  `abstruse` `(1, 8435)`, `ameliorate` `(1, 35386)`, `elucidate` `(1, 36391)`, `jaundice` `(1, 1306)`, `jaundiced` `(1, 19346)`, `endocrine` `(2, 79933)`, `compel` `(3, 1286)`, `housewife` `(5, 7958)`.
- **Align misplaced entries with matching `// Difficulty N` section comments:**
  - Move `("ruinous", 4, 69462)` (`L348`) into `// Difficulty 4`.
  - Move `("wry", 5, 51965)` (`L392`), `("incapable", 5, 37554)` (`L624`), `("lever", 5, 4712)` (`L634`), `("mansion", 5, 9074)` (`L635`), `("shiver", 5, 65814)` (`L661`), and `("splendid", 5, 54385)` (`L662`) into `// Difficulty 5`.

---

### 3.2 Pacing, Tokenization & Filtering (`src/enhancements/word_wise.rs`)

#### 3.2.1 `WordWisePacingConfig` & Defaults
Extend [`WordWisePacingConfig`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L19-L45) while keeping [`WordWiseGloss`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L10-L16) public fields unchanged:

```rust
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordWisePacingConfig {
    /// Maximum vocabulary difficulty level to retain: `1` (hardest/fewest hints) to `5` (easiest/most hints).
    pub max_difficulty_level: u8,
    /// Minimum physical character distance between consecutive gloss starts.
    pub min_distance: usize,
    /// Minimum character gap between the end of one glossed word and the start of the next.
    /// Enforced only when `min_distance > 0` and both neighbors have `word_len > 0`.
    pub min_word_gap: usize,
    /// Flat fallback maximum allowed gloss annotations within a single reading window
    /// when `max_glosses_per_window_by_tier` is `None`.
    pub max_glosses_per_window: usize,
    /// Optional cumulative per-tier window caps `[tier1, tier2, tier3, tier4, tier5]`.
    /// When `Some(caps)`, at every window of `window_size`, glosses with `difficulty <= tier`
    /// must not exceed `caps[tier - 1]` for all `tier in diff..=max_difficulty_level.min(5)`.
    pub max_glosses_per_window_by_tier: Option<[usize; 5]>,
    /// Size of the sliding reading window in UTF-16 code units (typically 1 Kindle page ~ 800 chars).
    pub window_size: usize,
    /// Number of initial characters to skip (covers, copyright, TOC frontmatter).
    pub frontmatter_skip_chars: usize,
    /// Maximum total annotations allowed per book.
    pub max_total_glosses: usize,
    /// Minimum UTF-16 character distance before the same `sense_id` may be glossed again (`0` disables).
    pub repeat_cooldown_chars: usize,
    /// Optional cap on how many times any single `sense_id` may be glossed per book.
    pub max_occurrences_per_sense: Option<usize>,
    /// Whether to skip gloss extraction on `Block::Heading` while preserving exact PID offsets.
    pub skip_headings: bool,
}

impl Default for WordWisePacingConfig {
    fn default() -> Self {
        Self {
            max_difficulty_level: 5,
            min_distance: 20,
            min_word_gap: 6,
            max_glosses_per_window: 14,
            max_glosses_per_window_by_tier: Some([2, 3, 5, 9, 14]),
            window_size: 800,
            frontmatter_skip_chars: 0,
            max_total_glosses: 25_000,
            repeat_cooldown_chars: 15_000,
            max_occurrences_per_sense: Some(3),
            skip_headings: true,
        }
    }
}
```

#### 3.2.2 Internal `RawCandidate` & `scan_text_for_glosses`
Define an internal candidate wrapper inside `word_wise.rs`:
```rust
#[derive(Debug, Clone)]
struct RawCandidate {
    gloss: WordWiseGloss,
    word_len: usize,
}
```

Update `scan_text_for_glosses` signature and behavior:
```rust
fn scan_text_for_glosses(
    text: &str,
    pid: &mut usize,
    dict: &super::dictionary::LemmaDictionary,
    raw_candidates: &mut Vec<RawCandidate>,
)
```

**Tokenization & Sentence-Start Rules:**
1. **Sentence-start state (`at_sentence_start: bool`):**
   - Initialized to `true` at the start of each `scan_text_for_glosses` invocation (start of block or text segment).
   - Captured as `token_sentence_start` when a word begins, and set to `false` once that word flushes.
   - Outside a word:
     - `.` `!` `?` `…` `\n` sets `at_sentence_start = true`.
     - Whitespace (`' '`, `'\t'`, `'\r'`) and opening/closing quotes or brackets (`'"'`, `'\''`, `'“'`, `'”'`, `'‘'`, `'’'`, `'('`, `')'`, `'['`, `']'`) **preserve** the current `at_sentence_start` value (so `. "Grace"` keeps `at_sentence_start == true`, while `"Wait," said Grace.` keeps `false`).
     - Other non-word punctuation (`,`, `;`, `:`, `—`, `–`, `-`, digits) sets `at_sentence_start = false`.
2. **Hard `"--"` separator:**
   - Using lookahead (`chars().peekable()` or char-index lookahead), if `ch == '-'` and the immediately following char is `'-'`, `"--"` is treated as a **hard non-word separator**:
     - Flush any accumulated `word_str` *before* `"--"` (without appending `'-'`).
     - Consume all consecutive `'-'` characters, advancing `char_idx += c.len_utf16()` for each, and set `at_sentence_start = false`.
3. **Hyphenated compounds (`'-'` when not `"--"`):**
   - Intra-word single `'-'` is collected into `word_str` only when `word_char_start.is_some()` and the next char is alphabetic (or not `'-'`, trimming any trailing `'-'` before lookup/length calculation).
   - When flushing `word_str` starting at `word_start_utf16`:
     - Compute `trimmed_word = word_str.trim_end_matches(['-', '\'', '’'])` (Wait: keep trailing `'s`/`’s` intact; only strip dangling trailing `'-'` so `"well-"` becomes `"well"` with `word_len = 4`).
     - If `trimmed_word.contains('-')`:
       1. First probe the full compound via `dict.lookup_with_context(trimmed_word, 3, token_sentence_start)`. If `Some((difficulty, sense_id))`, emit one `RawCandidate` at `*pid + word_start_utf16` with `word_len = str_utf16_len(trimmed_word)`.
       2. Otherwise (`None`), split `trimmed_word` on `'-'` while tracking exact UTF-16 sub-offsets (`sub_offset_utf16` incremented by `str_utf16_len(part) + 1` per segment):
          - For each non-empty `part` at index `part_idx`:
            - `part_sentence_start = (part_idx == 0) && token_sentence_start`.
            - Probe `dict.lookup_with_context(part, 3, part_sentence_start)`.
            - On `Some((difficulty, sense_id))`, emit `RawCandidate` with `start = *pid + word_start_utf16 + sub_offset_utf16`, `word_len = str_utf16_len(part)`.
     - Else (no `'-'`):
       - Probe `dict.lookup_with_context(trimmed_word, 3, token_sentence_start)`.
       - On `Some((difficulty, sense_id))`, emit `RawCandidate` with `start = *pid + word_start_utf16`, `word_len = str_utf16_len(trimmed_word)`.
4. **Exact UTF-16 PID Advancement:**
   - Unchanged invariant: `*pid += char_idx.max(1);` where `char_idx` accumulates `ch.len_utf16()`.

#### 3.2.3 `Block::Heading` Skipping in `generate_from_book`
In [`WordWiseBuilder::generate_from_book`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L330-L389), add an arm before `_ =>`:

```rust
crate::ir::Block::Heading { .. } if self.pacing.skip_headings => {
    let text = block.plain_text();
    pid += crate::ir::str_utf16_len(&text).max(1);
}
```

**Invariant:** Skipping `Block::Heading` **MUST** advance `pid` by `str_utf16_len(&block.plain_text()).max(1)`, matching [`Block::yellowjacket_pid_len`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L587-L600) and `KfxPackager` `$265 position_id_map` 1:1.

#### 3.2.4 `filter_raw_candidates_priority_paced` & `filter_candidates_priority_paced`
Keep the public signature `pub fn filter_candidates_priority_paced(candidates: &[WordWiseGloss], pacing: &WordWisePacingConfig) -> Vec<WordWiseGloss>` delegating to internal `filter_raw_candidates_priority_paced(candidates: &[RawCandidate], pacing: &WordWisePacingConfig) -> Vec<WordWiseGloss>` (wrapping each `WordWiseGloss` with `word_len: 0`).

**Algorithm & Invariants (`filter_raw_candidates_priority_paced`):**

1. **Early Short-Circuits:**
   - If `candidates.is_empty()` or `pacing.max_difficulty_level == 0` or `pacing.max_glosses_per_window == 0` or `pacing.max_total_glosses == 0` or `pacing.max_occurrences_per_sense == Some(0)`, return `Vec::new()`.

2. **Pre-filter & Reading-Order `occ_idx` Assignment:**
   - Filter candidates satisfying:
     `1 <= c.gloss.difficulty && c.gloss.difficulty <= pacing.max_difficulty_level && c.gloss.start >= pacing.frontmatter_skip_chars`.
   - Sort filtered references by `start ASC`.
   - Scan in `start ASC` order with `sense_seen: HashMap<u32, usize>` to assign each candidate its 0-based `occ_idx` for its `sense_id`.

3. **Priority Sort:**
   - Sort ranked candidates by `(difficulty ASC, occ_idx ASC, start ASC)`.
   - First appearances (`occ_idx == 0`) across all words within a difficulty tier precede repetitions (`occ_idx >= 1`).

4. **Greedy Priority Acceptance Pass:**
   Maintain:
   - `selected: BTreeMap<usize, SelectedEntry>` (storing `gloss` and `word_len`)
   - `selected_by_sense: HashMap<u32, Vec<usize>>`
   - `window_buf: Vec<usize>` (reused across all candidates & tiers to avoid repeated allocations)

   For each `cand` in priority order:
   - **Duplicate `start` guard:** `if selected.contains_key(&start) { continue; }`
   - **Neighbor `min_distance` + `min_word_gap` checks:**
     - Check `prev = selected.range(..start).next_back()`:
       - Reject if `start.saturating_sub(prev_start) < pacing.min_distance`.
       - If `pacing.min_distance > 0 && prev.word_len > 0 && cand.word_len > 0`:
         reject if `start.saturating_sub(prev_start.saturating_add(prev.word_len)) < pacing.min_word_gap`.
     - Check `next = selected.range(start..).next()`:
       - Reject if `next_start.saturating_sub(start) < pacing.min_distance`.
       - If `pacing.min_distance > 0 && cand.word_len > 0 && next.word_len > 0`:
         reject if `next_start.saturating_sub(start.saturating_add(cand.word_len)) < pacing.min_word_gap`.
   - **Per-`sense_id` repetition & cooldown checks:**
     - If `let Some(starts) = selected_by_sense.get(&sense_id)`:
       - If `pacing.max_occurrences_per_sense.is_some_and(|cap| starts.len() >= cap) { continue; }`
       - If `pacing.repeat_cooldown_chars > 0 && starts.iter().any(|&pos| pos.abs_diff(start) < pacing.repeat_cooldown_chars) { continue; }`
   - **Cumulative Tier Sliding-Window Check ($O(k)$ two-pointer sweep):**
     - `let max_tier = pacing.max_difficulty_level.min(5);`
     - `let window_start = start.saturating_sub(pacing.window_size);`
     - `let window_end = start.saturating_add(pacing.window_size);`
     - If `let Some(tier_caps) = pacing.max_glosses_per_window_by_tier`:
       For `tier` in `cand.gloss.difficulty..=max_tier`:
       - `let quota = tier_caps[(tier - 1) as usize];`
       - If `quota == 0` -> reject candidate.
       - If `pacing.window_size > 0`:
         Fill `window_buf` in sorted order (`selected.range(window_start..=window_end)` filtered to `entry.gloss.difficulty <= tier`, inserting `start` at its sorted position without sorting).
         Run $O(k)$ two-pointer sweep:
         ```rust
         let mut left = 0usize;
         for right in 0..window_buf.len() {
             while window_buf[right].saturating_sub(window_buf[left]) >= pacing.window_size {
                 left += 1;
             }
             if right - left + 1 > quota {
                 // window_violated -> reject candidate
             }
         }
         ```
     - Else (`max_glosses_per_window_by_tier == None`):
       Run the same check once with `quota = pacing.max_glosses_per_window` over all `selected.range(window_start..=window_end)`.
   - **Accept:** Insert into `selected` and push `start` to `selected_by_sense[sense_id]`.

   *(Note: Do **not** `break` on `selected.len() >= pacing.max_total_glosses` inside this loop; doing so would starve the second half of long books on the boundary difficulty tier.)*

5. **Book-Wide Fair Pruning (`selected.len() > pacing.max_total_glosses`):**
   - If `selected.len() <= pacing.max_total_glosses`, return `selected.into_values().map(|e| e.gloss).collect()`.
   - Otherwise, bucket retained glosses by difficulty `1..=5` (each bucket already sorted by `start ASC` since `selected` is a `BTreeMap`):
     - Iterate `diff = 1..=5`:
       - If `retained.len() + bucket.len() <= pacing.max_total_glosses`, extend `retained` with all of `bucket`.
       - Else (`budget = pacing.max_total_glosses - retained.len() > 0`):
         Uniformly sample `budget` items across `bucket` (`n = bucket.len()`):
         For `i in 0..budget`, pick `idx = ((i as u128 * n as u128) / budget as u128) as usize` and push `bucket[idx]`.
         Break (all easier tiers dropped).
   - Sort `retained` by `start ASC` before returning.

---

### 3.3 Existing Test Parity & Documentation Updates

1. **`src/packager/tests/links_and_navigation.rs`:**
   Update the four `WordWisePacingConfig` struct literals at lines `1802`, `1917`, `2797`, and `3265` to explicitly preserve their existing test semantics:
   ```rust
   crate::enhancements::WordWisePacingConfig {
       max_difficulty_level: 1,
       min_distance: 0,
       max_glosses_per_window: 100,
       max_glosses_per_window_by_tier: None,
       max_occurrences_per_sense: None,
       repeat_cooldown_chars: 0,
       skip_headings: false,
       frontmatter_skip_chars: 0,
       max_total_glosses: 1000,
       window_size: 800,
       ..crate::enhancements::WordWisePacingConfig::default()
   }
   ```

2. **`src/enhancements/word_wise.rs` existing tests:**
   - Update `test_word_wise_max_difficulty_level_scaling` (`L1012`) to assert `WordWisePacingConfig::default().max_difficulty_level == 5` (plus new default fields).
   - Update existing `WordWisePacingConfig` struct literals (`L665`, `L727`, `L775`, `L828`, `L904`, `L973`, `L1026`, `L1042`, `L1058`, `L1162`, `L1319`, `L1531`) to supply the new fields / `..WordWisePacingConfig::default()` with explicit overrides (`max_glosses_per_window_by_tier: None`, `min_word_gap: 0` where `min_distance == 1`, `max_occurrences_per_sense: None`, `repeat_cooldown_chars: 0`, `skip_headings: false`) so existing unit tests retain their exact test isolation.

3. **`docs/WORD_WISE.md`:**
   - Update **Section 8.2** ([`docs/WORD_WISE.md#L282-L289`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L282-L289)) to document `lookup_with_context`, `COMMON_ENGLISH_LEMMAS` + `StemOutcome`, `CASE_SENSITIVE_ACRONYMS`, proper-noun Title Case guard, and all corrected suffix rules (`-ies`, `-es`, `-s`, `-ied`, `-cked/-cking`, `-ed/-ing`, `-ily`, `-ly`, `-ier/-iest`).
   - Update **Section 8.3** ([`docs/WORD_WISE.md#L290-L297`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md#L290-L297)) to document the new `WordWisePacingConfig` defaults (`max_difficulty_level: 5`, `Some([2, 3, 5, 9, 14])`, `min_distance: 20`, `min_word_gap: 6`, `repeat_cooldown_chars: 15_000`, `max_occurrences_per_sense: Some(3)`, `skip_headings: true`, `max_total_glosses: 25_000` with fair sampling, and `--`/hyphen/heading handling).

---

## 4. Trade-Offs & Design Rationale

| Decision | Alternative Considered | Rationale |
| :--- | :--- | :--- |
| Static `COMMON_ENGLISH_LEMMAS` + `StemOutcome` (`VOCAB_MAP` checked first) | Rebuilding `wordwise_dict.bin` (`WWK1`) | Avoids mutating Amazon ground-truth binary dictionary or breaking `test_builtin_vocabulary_sense_ids_match_wordwise_dict_bin`, while making A1/A2 stop-bases explicit and auditable in Rust. |
| Separate `RawCandidate { gloss, word_len }` internally | Adding `word_len` to public `WordWiseGloss` | Preserves zero breaking changes to public API (`WordWiseGloss` & `filter_candidates_priority_paced`). |
| Cumulative tier window caps `[2, 3, 5, 9, 14]` | Per-tier independent non-cumulative quotas | Matches Kindle's cumulative `difficulty <= slider_level` client query directly, guaranteeing smooth monotonic page density from Notch 1 (2/page) to Notch 5 (14/page). |
| Post-selection uniform boundary-tier sampling | Early `break` at `max_total_glosses` | Prevents second-half book starvation on long novels while still retaining 100% of harder tiers. |
| `O(k)` two-pointer sweep on `window_buf` | Nested `O(k^2)` filter loop | Eliminates per-candidate heap allocation and scales cleanly even for dense Diff 5 chapters. |

---

## 5. Acceptance Criteria & Test Plan

### 5.1 Dictionary Unit Tests (`src/enhancements/dictionary.rs`)
1. **`test_stemming_false_positives_blocked_by_common_lemmas_and_rules`:**
   - Assert `lookup("married", 3) == None` (never `marri`), `lookup("paying", 3) == None` (never `paye`), `lookup("phones", 3) == None` (never `phon`), `lookup("poles", 3) == None` (never `pol`), `lookup("crossed", 3) == None` (never `crosse`), `lookup("setting", 3) == None` (never `sett`), `lookup("pointed", 3) == None` (never `pointe`), `lookup("putting", 3) == None` (never `putt`), `lookup("finally", 3) == None` (never `finale`), `lookup("supply", 3) == None` (never `sup`).
2. **`test_new_inflection_rules_ied_ily_cked_cking_ier_iest`:**
   - Verify `-ied -> -y` (e.g., `embodied` $\rightarrow$ `embody`), `-ily -> -y` (e.g., `stealthily` $\rightarrow$ `stealthy`, while `happily` $\rightarrow$ `None`), `-cked/-cking -> -c` (e.g., `panicked`/`panicking` $\rightarrow$ `panic`, while `rocked`/`sacked` $\rightarrow$ `None` rather than `roc`/`sac`), `-ier/-iest -> -y` (e.g., `loftiest` $\rightarrow$ `lofty`, while `easier`/`happiest` $\rightarrow$ `None`).
3. **`test_vocab_map_not_masked_by_common_lemmas`:**
   - Verify valid `VOCAB_MAP` entries (`abstruse`, `ameliorate`, `compel`, `compelled`, `hopped`, `lying`, `roped`, `scarcely`) continue to resolve accurately.
4. **`test_case_sensitive_acronyms`:**
   - Assert `lookup_with_context("led", 3, true) == None`, `lookup_with_context("Led", 3, true) == None`, `lookup_with_context("apr", 3, true) == None`, `lookup_with_context("atm", 3, true) == None`, while all-uppercase `"LED"`, `"LED's"`, `"APR"`, `"ATM"` resolve if present in `VOCAB_MAP`.
5. **`test_proper_noun_mid_sentence_guard`:**
   - Assert mid-sentence (`at_sentence_start = false`) Title-Case tokens `"Grace"`, `"Victor"`, `"Frank"`, `"Cliff"`, `"Wade"`, `"Grace's"` return `None`, while lowercase `"grace"` / `"cliff"` (if in `VOCAB_MAP`) and sentence-start (`at_sentence_start = true`) tokens behave according to dictionary rules.
6. **`test_builtin_vocabulary_calibration_and_wwk1_parity`:**
   - Assert none of the 12 removed Diff 1 overrides (`hazy`, `mischievous`, `somber`, `swig`, `unease`, `colossal`, `coachman`, `clamber`, `indistinct`, `outlandish`, `undoubted`, `sphinx`) remain pinned to Diff 1 in `BUILTIN_VOCABULARY`, and existing `test_builtin_vocabulary_sense_ids_match_wordwise_dict_bin` passes.

### 5.2 Word Wise Tokenization, Pacing & Integration Tests (`src/enhancements/word_wise.rs`)
7. **`test_pacing_defaults_support_all_five_kindle_tiers`:**
   - Verify `WordWisePacingConfig::default()` values (`max_difficulty_level == 5`, `min_distance == 20`, `min_word_gap == 6`, `max_glosses_per_window == 14`, `max_glosses_per_window_by_tier == Some([2, 3, 5, 9, 14])`, `window_size == 800`, `max_total_glosses == 25_000`, `repeat_cooldown_chars == 15_000`, `max_occurrences_per_sense == Some(3)`, `skip_headings == true`).
8. **`test_scan_text_double_hyphen_separator_and_compound_fallback`:**
   - Verify `"abstruse--elucidate"` splits into two separate tokens at exact UTF-16 PIDs without fusing `"--"`.
   - Verify `"semi-abstruse"` falls back to `"abstruse"` at offset `+5` with `word_len == 8`, and a known compound in `VOCAB_MAP` matches as a single compound token first.
   - Verify sentence-start tracking across `.`, `!`, `?`, quotes, `,`, `;`, `--` suppresses mid-sentence Title-Case proper nouns (`"He met Grace. Grace elucidated."`).
9. **`test_generate_from_book_skips_headings_with_exact_pid_parity`:**
   - Construct a `BookIR` with `Block::Heading` containing `"An Abstruse Chapter"` followed by `Block::Paragraph` containing `"To elucidate."`.
   - Assert `skip_headings: true` produces zero glosses inside the heading while the paragraph gloss PID matches `$265 position_id_map` from `KfxPackager` 1:1.
10. **`test_min_word_gap_and_min_distance_zero_escape`:**
    - Verify two candidates with `start_2 - start_1 >= min_distance` (or short `min_distance`) but `start_2 - (start_1 + word_len_1) < min_word_gap` are separated when `min_distance > 0`, and that `min_distance == 0` disables `min_word_gap`.
11. **`test_sense_id_cooldown_and_max_occurrences_cap_with_occ_idx_priority`:**
    - Verify a single `sense_id` appearing 6 times across 100,000 chars is capped at `3` (`max_occurrences_per_sense: Some(3)`), appearances closer than `repeat_cooldown_chars` (`15_000`) are suppressed, and `occ_idx == 0` of another equal-difficulty word takes priority over `occ_idx == 1`.
12. **`test_cumulative_tier_window_quotas_and_zero_window_edge_cases`:**
    - Verify `Some([2, 3, 5, 9, 14])` allows at most 2 Tier-1 words, 3 Tier-1+2 words, 5 Tier-1..3 words, 9 Tier-1..4 words, and 14 Tier-1..5 words in any 800-char window.
    - Verify `window_size == 0` with `tier_quota == 0` or `max_glosses_per_window == 0` rejects properly (and `window_size == 0` with `quota >= 1` does not loop or panic).
13. **`test_book_wide_fair_pruning_prevents_second_half_starvation`:**
    - Feed 10 Diff-1 glosses and 100 Diff-5 glosses spanning `start = 0..100_000` with `max_total_glosses = 30`: assert all 10 Diff-1 glosses are kept and the 20 retained Diff-5 glosses are uniformly distributed across the full book span (first half and second half both represented).

### 5.3 Verification Commands
All checks must pass with zero warnings and zero regressions before Phase 3 PASS:
- `cargo test`
- `cargo test --features gui`
- `cargo clippy --all-targets --all-features -- -D warnings`
