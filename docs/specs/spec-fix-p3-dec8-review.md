# Technical Specification: Dec 8 Project Review — P3 Low Remediation (`P3-1` through `P3-7`)

**Status:** Draft (Phase 1 Specification)  
**Date:** 2026-12-08  
**Scope:** Bounded remediation of all 7 P3 Low findings from the December 8 project review across `src/enhancements/`, `src/ir.rs`, `src/validator/`, `src/epub/`, `src/sync/`, `src/ui/`, and `Cargo.toml`.

---

## Overview Table

| ID | Affected Files | Primary Defect | Summary of Fix |
|----|----------------|----------------|----------------|
| **P3-1** | `src/enhancements/word_wise.rs` | `filter_raw_candidates_priority_paced` early-returns on `max_glosses_per_window == 0` even when `max_glosses_per_window_by_tier` is `Some(tiers)`; `add_gloss_paced` uses `>= cutoff` (`<= window_size`) instead of `< window_size` and fails to handle `window_size == 0` / `max_glosses_per_window == 0` consistently with `exceeds_window_quota` | Gate early-return on `max_glosses_per_window_by_tier` (`Some(tiers)` checks active `tiers[..max_tier]` all zero; `None` checks `max_glosses_per_window == 0`); align `add_gloss_paced` boundary (`< window_size`) and `0`-edge cases with `exceeds_window_quota` and document it as a legacy monotonic flat-window helper |
| **P3-2** | `src/enhancements/dictionary.rs` | Step 4(d) `else` branch skips 3-letter stems not ending in `w/x/y`, causing valid 3-letter naturally doubled-consonant verbs like `"erred"` (`"err"`) and `"ebbed"` (`"ebb"`) to miss | Allow 3-letter `VCC` doubled-consonant stems (`is_ascii_vowel(bytes[0]) && !is_ascii_vowel(bytes[1]) && bytes[1].is_ascii_alphabetic() && bytes[1] == bytes[2]`) in Step 4(d)'s `else` branch, excluding all 7 consonant-initial `WWK1` acronyms (`cnn`, `dss`, `fcc`, `kkk`, `tss`, `uss`, `www`) and all double-vowel stems (`bee`, `boo`, `see`, etc.) |
| **P3-3** | `src/ir.rs` | `BookIR::fragment_large_sections` does not deduplicate generated `_pN` section IDs and hardcodes `format!("{}_p1", orig_id)` in `section_first_part_map`; `BookIR::ensure_cover_section` (and `sections_with_cover`) prepends `"cover"` even when an existing section already uses `id == "cover"` | Track all reserved/emitted section IDs in `fragment_large_sections` via a deterministic collision-free suffix helper (`_2`, `_3`, ...) and store the actual deduplicated `first_part_id`; allocate a unique cover ID (`"cover"`, else `"cover_2"`, ...) in both `ensure_cover_section` and `sections_with_cover` |
| **P3-4** | `src/validator/walk.rs`, `src/epub/ruby.rs`, `src/epub/mod.rs` | `walk_value` validates `SYM_MANDATORY_DEPENDENCIES` / `SYM_OPTIONAL_DEPENDENCIES` twice inside `SYM_ENTITY_DEPENDENCIES`; `RubyState::emit_spans` clones `anchor_id` onto every emitted ruby span; `EpubReader::read_from_file` doc comment erroneously claims it returns a normalized `BookIR` | Track `in_cem_entity_deps` in `WalkContext` and reuse `validate_cem_dep_list_field` inside `validate_cem_entity_dependencies_field` without double-validating on recursion; use `anchor_id: pending_anchor.take()` in `RubyState::emit_spans`; fix `EpubReader::read_from_file` doc comment |
| **P3-5** | `src/sync/catalog.rs` | `clean_stale_sdr_files_unlocked` calls `std::fs::remove_file(&path)` on local sidecar files without clearing read-only attributes first | Call `crate::storage::prepare_writable_non_symlink(&path)` before `std::fs::remove_file(&path)` in the local filesystem branch (skipping symlinks safely; only clearing read-only on regular non-symlink files) |
| **P3-6** | `src/ui/app/actions.rs` | `KindleStudio::apply_device_refresh_result` performs an $O(N \times M)$ linear scan over `self.folder_state.items`, lacks `sanitize_filename` fallback, and does not filter out `"Unknown"` folder authors | Pre-build a 3-tier precedence `HashMap` over `self.folder_state.items` (`item.author != "Unknown"`), inserting keys in `raw_stem_lower` -> `sanitized_stem_lower` -> `sanitized_title_lower` order to resolve both `title` and `author` in $O(1)$ per device file |
| **P3-7** | `Cargo.toml` | `libc = "0.2"` is listed under unconditional `[dependencies]` despite only being referenced in `#[cfg(unix)]` code | Move `libc = "0.2"` from `[dependencies]` to `[target.'cfg(unix)'.dependencies]` |

---

## P3-1: Window Quota Early-Return & Legacy `add_gloss_paced` Alignment (`src/enhancements/word_wise.rs`)

### Location & Current Behavior
- **File:** [word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs)
- **Symbols:**
  - `WordWisePacingConfig` ([word_wise.rs:19-46](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L19-L46))
  - `exceeds_window_quota` ([word_wise.rs:78-120](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L78-L120))
  - `WordWiseBuilder::add_gloss_paced` ([word_wise.rs:234-268](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L234-L268))
  - `WordWiseBuilder::filter_raw_candidates_priority_paced` ([word_wise.rs:295-465](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L295-L465))
- **Current Defects:**
  1. **`filter_raw_candidates_priority_paced` early-return (lines 299–306):**
     Line 301 unconditionally checks `pacing.max_glosses_per_window == 0`. When `pacing.max_glosses_per_window_by_tier` is `Some([2, 3, 5, 9, 14])`, `max_glosses_per_window` is documented as the flat fallback used only when `max_glosses_per_window_by_tier` is `None` (lines 27–28). Setting `max_glosses_per_window = 0` with `Some(tiers)` falsely discards all candidates. Conversely, when `max_glosses_per_window_by_tier` is `Some([0, 0, 0, 0, 0])` (or all active tiers `0..max_tier` are `0`) while `max_glosses_per_window > 0`, it skips the fast-path and executes the full sort and scan unnecessarily.
  2. **`add_gloss_paced` window boundary and zero edge cases (lines 258–262):**
     - Line 259 retains `&p` where `p >= start.saturating_sub(self.pacing.window_size)`, which treats `start - p == window_size` as still inside the window (an off-by-one discrepancy with `exceeds_window_quota` at line 112, which evicts whenever `window_buf[right].saturating_sub(window_buf[left]) >= window_size`, i.e., retains only `< window_size`).
     - When `self.pacing.max_glosses_per_window == 0` and `self.window_positions` is empty, `0 >= 0` correctly rejects; however, when `self.pacing.window_size == 0` and `self.pacing.max_glosses_per_window >= 1`, `cutoff == start`, retaining `p == start` if called monotonically at the same `start` (when `min_distance == 0`) instead of matching `exceeds_window_quota` lines 89–91 (`window_size == 0` disables window throttling when `quota > 0`).
     - Its doc comment (lines 234–235) does not state that it is a legacy monotonic flat-window helper superseded for book generation by `filter_raw_candidates_priority_paced`.

### Required Design
1. **Fix `filter_raw_candidates_priority_paced` early-return** ([word_wise.rs:299-308](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L299-L308)):
   ```rust
   if candidates.is_empty()
       || pacing.max_difficulty_level == 0
       || pacing.max_total_glosses == 0
       || pacing.max_occurrences_per_sense == Some(0)
   {
       return Vec::new();
   }

   let max_tier = pacing.max_difficulty_level.min(5);
   let zero_window_quota = match pacing.max_glosses_per_window_by_tier {
       Some(tiers) => tiers[..max_tier as usize].iter().all(|&q| q == 0),
       None => pacing.max_glosses_per_window == 0,
   };
   if zero_window_quota {
       return Vec::new();
   }
   ```
2. **Align `add_gloss_paced` with `exceeds_window_quota` and clarify documentation** ([word_wise.rs:234-268](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L234-L268)):
   - Update the doc comment on `add_gloss_paced` to state explicitly that it is a **legacy monotonic flat-window helper** (requires monotonically non-decreasing `start` positions, uses flat `max_glosses_per_window` while ignoring `max_glosses_per_window_by_tier`, `min_word_gap`, `repeat_cooldown_chars`, and `max_occurrences_per_sense`; production `generate_from_book` uses `filter_raw_candidates_priority_paced`).
   - Replace lines 258–266 with:
     ```rust
     if self.pacing.max_glosses_per_window == 0 {
         return false;
     }
     if self.pacing.window_size > 0 {
         self.window_positions
             .retain(|&p| start.saturating_sub(p) < self.pacing.window_size);
         if self.window_positions.len() >= self.pacing.max_glosses_per_window {
             return false;
         }
     }

     self.add_gloss(start, end, difficulty, sense_id, low_confidence);
     self.last_gloss_pos = Some(start);
     if self.pacing.window_size > 0 {
         self.window_positions.push(start);
     }
     true
     ```

### Invariants & Edge Cases
- When `max_glosses_per_window_by_tier` is `Some([0, 3, 5, 9, 14])` and `max_difficulty_level == 5`, `tiers[..5]` is not all zero, so difficulty-1 candidates are rejected by `exceeds_window_quota` while difficulty 2..=5 candidates remain eligible.
- When `max_glosses_per_window_by_tier` is `Some([0, 0, 5, 9, 14])` and `max_difficulty_level == 2`, `tiers[..2]` is `[0, 0]`, so `zero_window_quota` is `true` and the fast-path returns `Vec::new()`.
- In `add_gloss_paced`:
  - A candidate at `start = prev + window_size` (`start.saturating_sub(prev) == window_size`) evicts `prev`, matching `exceeds_window_quota` line 112 (`>= window_size`).
  - `max_glosses_per_window == 0` always returns `false`, even when `window_size == 0`.
  - `window_size == 0` with `max_glosses_per_window >= 1` bypasses window eviction/throttling (and avoids unbounded growth of `self.window_positions`).
  - Existing `test_word_wise_pacing` ([word_wise.rs:983-1021](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L983-L1021)) remains unchanged and passing (`110 - 60 = 50 < 100`, `180 - 60 = 120 >= 100`, `180 - 90 = 90 < 100`).

### Acceptance Tests (`src/enhancements/word_wise.rs`)
1. `filter_raw_candidates_priority_paced` with `max_glosses_per_window: 0` and `max_glosses_per_window_by_tier: Some([2, 3, 5, 9, 14])` retains candidates per tier caps instead of returning empty.
2. `filter_raw_candidates_priority_paced` with `max_glosses_per_window: 10`, `max_difficulty_level: 2`, and `max_glosses_per_window_by_tier: Some([0, 0, 5, 9, 14])` returns empty via early-return.
3. `add_gloss_paced` boundary & zero tests:
   - `window_size = 100`, `max_glosses_per_window = 1`, `min_distance = 0`: `start = 60` accepted, `start = 159` rejected (`99 < 100`), `start = 160` accepted (`100` evicts `60`).
   - `window_size = 0`, `max_glosses_per_window = 0`: rejected (`false`).
   - `window_size = 0`, `max_glosses_per_window = 1`, `min_distance = 0`: two glosses at `start = 50` and `start = 50` (or `50` and `51`) both accepted (`true`).

---

## P3-2: 3-Letter Doubled-Consonant Stemming Guard (`src/enhancements/dictionary.rs`)

### Location & Current Behavior
- **File:** [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs)
- **Symbols:**
  - `COMMON_ENGLISH_LEMMAS` ([dictionary.rs:189-203](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L189-L203))
  - `is_ascii_vowel` ([dictionary.rs:876-878](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L876-L878))
  - `ends_in_single_vowel_consonant` ([dictionary.rs:882-897](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L882-L897))
  - `LemmaDictionary::lookup_with_context` Step 4(c)–4(d) ([dictionary.rs:1153-1196](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1153-L1196))
- **Current Defect:**
  For `"-ed"` / `"-ing"` inputs whose stripped stem is a 3-letter naturally doubled-consonant word such as `"erred"` -> `"err"` or `"ebbed"` -> `"ebb"`:
  1. Step 4(c) ([dictionary.rs:1154-1165](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1154-L1165)) undoubles `"err"` to `"er"` (`len == 2 < min_word_len = 3`), returning `StemOutcome::Miss`.
  2. Step 4(d) ([dictionary.rs:1168-1196](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1168-L1196)) sees `ends_in_single_vowel_consonant("err") == false` (since `bytes[1] == b'r'` is not a vowel) and enters the `else` branch at line 1183:
     `if stem.len() >= 4 || (stem.len() >= 3 && stem.ends_with(['w', 'x', 'y']))`
     Because `stem.len() == 3` and `"err"` / `"ebb"` end in `'r'` / `'b'`, `probe_stem(stem)` is skipped and only `with_e` (`"erre"` / `"ebbe"`) is probed, returning `None`.

### Empirical Dictionary Audit (`wordwise_dict.bin`, `BUILTIN_VOCABULARY`, `COMMON_ENGLISH_LEMMAS`)
Direct inspection of all 52,238 entries in `src/enhancements/wordwise_dict.bin` (`WWK1`), `BUILTIN_VOCABULARY`, and `COMMON_ENGLISH_LEMMAS` yields every 3-letter ASCII stem where `bytes[1] == bytes[2]`:
- **3-letter double-consonant entries in `WWK1` (15 total):**
  - **Vowel-initial (`V C C`, 8 entries):** `app` `(5, 5955)`, `ebb` `(5, 13129)`, `eff` `(3, 79287)`, `ell` `(4, 79913)`, `err` `(4, 11098)`, `inn` `(5, 35668)`, `opp` `(1, 44727)`, `ott` `(1, 59459)`.
  - **Consonant-initial (`C C C`, 7 entries — all acronyms/noise):** `cnn` `(1, 30606)`, `dss` `(1, 17059)`, `fcc` `(1, 25858)`, `kkk` `(1, 3591)`, `tss` `(1, 69894)`, `uss` `(1, 77400)`, `www` `(1, 48952)`.
- **3-letter double-vowel entries in `WWK1` (18 total):** `aaa`, `baa`, `bee`, `boo`, `coo`, `faa`, `gee`, `goo`, `lee`, `loo`, `moo`, `pee`, `poo`, `tee`, `wee`, `woo`, `zee`, `zoo`.
- **`COMMON_ENGLISH_LEMMAS`:** Only `"see"` (`V V`, double vowel).
- **`BUILTIN_VOCABULARY`:** Zero 3-letter entries with `bytes[1] == bytes[2]`.
- **Direct inflected entries & absent common verbs:**
  - `"erring"` `(3, 92955)`, `"ebbing"` `(4, 83954)`, and `"inning"` `(3, 23983)` exist directly in `WWK1`, whereas `"erred"` and `"ebbed"` do not.
  - `"add"`, `"egg"`, `"odd"` (as well as `"added"`, `"adding"`, `"egged"`, `"egging"`, `"odded"`, `"adde"`, `"egge"`, `"odde"`) are absent from `WWK1`, `BUILTIN_VOCABULARY`, `ENGLISH_STOPWORDS`, and `COMMON_ENGLISH_LEMMAS`, so probing them returns `StemOutcome::Miss` -> `None`.
  - `"abbe"` `(2, 79008)` is in `WWK1` while `"abb"` is not, so `"abbed"` / `"abbing"` still miss on `"abb"` and resolve to `"abbe"` via `with_e`.

### Required Design
Update the `else` branch of Step 4(d) in `LemmaDictionary::lookup_with_context` ([dictionary.rs:1182-1196](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1182-L1196)) with a strict 3-letter `VCC` doubled-consonant guard:
```rust
} else {
    let bytes = stem.as_bytes();
    let is_vcc_doubled = bytes.len() == 3
        && is_ascii_vowel(bytes[0])
        && !is_ascii_vowel(bytes[1])
        && bytes[1].is_ascii_alphabetic()
        && bytes[1] == bytes[2];
    if stem.len() >= 4
        || (stem.len() >= 3 && stem.ends_with(['w', 'x', 'y']))
        || is_vcc_doubled
    {
        match probe_stem(stem) {
            StemOutcome::Found(res) => return Some(res),
            StemOutcome::CommonStop => return None,
            StemOutcome::Miss => {}
        }
    }
    let with_e = format!("{stem}e");
    match probe_stem(&with_e) {
        StemOutcome::Found(res) => return Some(res),
        StemOutcome::CommonStop => return None,
        StemOutcome::Miss => {}
    }
}
```

### Invariants & Edge Cases
- **Why `VCC` (`is_ascii_vowel(bytes[0]) && !is_ascii_vowel(bytes[1]) && bytes[1].is_ascii_alphabetic() && bytes[1] == bytes[2]`):**
  - Matches real English 3-letter doubled-consonant stems (`"erred"` -> `"err"`, `"ebbed"` -> `"ebb"`, `"added"` -> `"add"`, `"egged"` -> `"egg"`, `"odded"` -> `"odd"`).
  - Blocks all 7 consonant-initial 3-letter acronym entries in `WWK1` (`cnn`, `dss`, `fcc`, `kkk`, `tss`, `uss`, `www`) from matching synthetic `"-ed"` / `"-ing"` strings.
  - Blocks all 18 double-vowel 3-letter entries (`bee`, `boo`, `coo`, `moo`, `pee`, `tee`, `woo`, `zoo`, etc.).
  - Enforces ASCII-only bytes (`is_ascii_vowel` + `is_ascii_alphabetic` with `bytes.len() == 3`), preventing multi-byte UTF-8 continuation-byte coincidences.
- `"lived"`, `"faded"`, `"hoped"`, `"cared"` continue to enter the `if ends_in_single_vowel_consonant(stem)` branch (line 1168) and remain unaffected.
- `"seeing"` -> `stem = "see"` (`bytes[1] == bytes[2] == b'e'`) is not `VCC`, misses `"seee"`, and returns `None` as before.

### Acceptance Tests (`src/enhancements/dictionary.rs`)
1. `dict.lookup("erred", 3) == Some((4, 11098))` (`"err"`), `dict.lookup("ebbed", 3) == Some((5, 13129))` (`"ebb"`).
2. `dict.lookup("added", 3) == None`, `dict.lookup("adding", 3) == None`, `dict.lookup("egged", 3) == None`, `dict.lookup("egging", 3) == None`, `dict.lookup("odded", 3) == None`.
3. Regression guards: `dict.lookup("cnned", 3) == None`, `dict.lookup("wwwed", 3) == None`, `dict.lookup("booing", 3) == None`, `dict.lookup("seeing", 3) == None`, `dict.lookup("abbed", 3) == Some((2, 79008))`, and all existing `test_lemma_dictionary_lookups` assertions (`lived`, `faded`, `hoped`, `cared`, `compelled`, `hopped`, multi-byte UTF-8 cases) continue to pass.

---

## P3-3: Section ID Collision Deduplication in `BookIR::fragment_large_sections` & `ensure_cover_section` (`src/ir.rs`)

### Location & Current Behavior
- **File:** [ir.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs)
- **Symbols & Callers:**
  - `Section::is_cover_section` ([ir.rs:415-426](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L415-L426)) — treats index 0 as cover when `self.id.to_lowercase().contains("cover")` or image-only.
  - `BookIR::fragment_large_sections` ([ir.rs:859-1090](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L859-L1090)), specifically part creation at lines 925–982 and `remap_internal_href` at [ir.rs:1350-1395](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1350-L1395).
  - `BookIR::sections_with_cover` ([ir.rs:1224-1245](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1224-L1245)) and `BookIR::ensure_cover_section` ([ir.rs:1258-1276](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1258-L1276)).
  - Packager consumer `SectionTargetIndex::build` ([navigation.rs:30-101](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/navigation.rs#L30-L101)) and `resolve_target_internal` ([navigation.rs:199-437](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/navigation.rs#L199-L437)) — keys `exact_raw_or_name` by `sec.raw_id` with first-section-wins semantics (`or_insert(i)`), and `process_section_pass1` ([storylines.rs:1166-1188](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L1166-L1188)) deduplicates KFX symbol names (`c_{raw_name}`), NOT `Section::id` / `SectionTargetIndex` keys.
- **Current Defects:**
  1. **`fragment_large_sections`:**
     - Generates `format!("{}_p{}", orig_id, part_idx)` at lines 925 and 954 without checking if that ID collides with an existing section ID (e.g., an EPUB that already has sections `"sec1"` and `"sec1_p1"`, or duplicate `"sec1"` sections).
     - Line 980 hardcodes `section_first_part_map.insert(orig_id.clone(), format!("{}_p1", orig_id));` instead of using the actual allocated first-part ID (and uses `.insert` instead of `.entry(...).or_insert(...)`, allowing a later duplicate `orig_id` to overwrite the first).
  2. **`ensure_cover_section` & `sections_with_cover`:**
     - Both hardcode `id: "cover".to_string()` (lines 1230 and 1263) without checking whether `self.sections` already contains a section with `id == "cover"` (e.g. a cover/title XHTML page whose body does not resolve to `cover_res_id`, which moves to index 1). Duplicate `"cover"` IDs cause `SectionTargetIndex` to route TOC/hyperlink references targeting the original `"cover"` section to the synthetic cover image at index 0.

### Required Design
1. **Add private ID-allocation helpers in `src/ir.rs`:**
   ```rust
   fn allocate_unique_section_id(base: &str, used_ids: &mut HashSet<String>) -> String {
       if used_ids.insert(base.to_string()) {
           return base.to_string();
       }
       let mut suffix = 2usize;
       loop {
           let cand = format!("{}_{}", base, suffix);
           if used_ids.insert(cand.clone()) {
               return cand;
           }
           suffix += 1;
       }
   }
   ```
   And on `BookIR`:
   ```rust
   fn allocate_cover_section_id(&self) -> String {
       let candidate = "cover";
       if !self.sections.iter().any(|s| s.id == candidate) {
           return candidate.to_string();
       }
       let mut suffix = 2usize;
       loop {
           let cand = format!("{}_{}", candidate, suffix);
           if !self.sections.iter().any(|s| s.id == cand) {
               return cand;
           }
           suffix += 1;
       }
   }
   ```
   (Using `"cover_2"`, `"cover_3"`, ... ensures `Section::is_cover_section(0)` remains `true` because `"cover_2".to_lowercase().contains("cover")`, while preserving `"cover"` untouched whenever no collision exists.)

2. **Deduplicate `_pN` IDs in `BookIR::fragment_large_sections` ([ir.rs:891-982](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L891-L982)):**
   - Before iterating `self.sections`, pre-populate `used_ids`:
     ```rust
     let mut used_ids: HashSet<String> = self.sections.iter().map(|s| s.id.clone()).collect();
     ```
     (Every existing section ID—including unsplit sections later in the spine or sections with `needs_split == true` that end up with `part_idx == 1`—is reserved up front so a split part can never steal an existing section's ID.)
   - Inside the `for (section, (needs_split, cached_chars))` loop, for a section with `needs_split == true`:
     - Track `let mut first_part_id: Option<String> = None;`.
     - Whenever emitting a split part inside the block loop (lines 925–942):
       ```rust
       let part_id = allocate_unique_section_id(&format!("{}_p{}", orig_id, part_idx), &mut used_ids);
       if first_part_id.is_none() {
           first_part_id = Some(part_id.clone());
       }
       ```
       Register `anchor_part_map` entries with `part_id.clone()` and push `Section { id: part_id, ... }`.
     - In the trailing `if !current_blocks.is_empty()` block (lines 950–976):
       ```rust
       let final_id = if part_idx == 1 {
           orig_id.clone()
       } else {
           let allocated = allocate_unique_section_id(
               &format!("{}_p{}", orig_id, part_idx),
               &mut used_ids,
           );
           if first_part_id.is_none() {
               first_part_id = Some(allocated.clone());
           }
           allocated
       };
       ```
       Register `anchor_part_map` entries (when `part_idx > 1`) with `final_id.clone()`.
     - At lines 978–981:
       ```rust
       if part_idx > 1
           && let Some(first_id) = first_part_id
       {
           actually_split = true;
           section_first_part_map.entry(orig_id).or_insert(first_id);
       }
       ```

3. **Deduplicate `"cover"` ID in both `sections_with_cover` and `ensure_cover_section` ([ir.rs:1224-1276](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1224-L1276)):**
   - Extract a shared helper `fn build_synthetic_cover_section(&self, cover_res_id: String) -> Section` using `id: self.allocate_cover_section_id()`.
   - Use it in both `BookIR::sections_with_cover` (line 1229) and `BookIR::ensure_cover_section` (line 1262).

### Invariants & Edge Cases
- **Zero change on non-colliding books:** When `"cover"` and `"{orig_id}_p{N}"` do not collide, assigned IDs are identical to before (`"cover"`, `"sec1_p1"`, `"sec1_p2"`), preserving all existing tests (`test_ensure_cover_section_idempotent`, `links_and_navigation.rs:1374-1446`, etc.).
- **Suffix shape:** Using `"{base}_{n}"` (`"sec1_p1_2"`, NOT `"{base}_p{n}"`) ensures `strip_part_suffix` ([navigation.rs:146-155](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/navigation.rs#L146-L155)) does **not** strip `_2` onto the unrelated `"sec1"` group, while `SectionTargetIndex::exact_raw_or_name` resolves both `"sec1_p1"` (the original pre-existing section) and `"sec1_p1_2"` (rewritten via `section_first_part_map` / `anchor_part_map` into `toc`, `page_list`, `TextSpan.href`, and `Block::Image.href`) unambiguously.
- **Same-section `#anchor` links:** `sec_orig_ids` continues to store `orig_id`, so `remap_internal_href` ([ir.rs:1367-1374](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1367-L1374)) rewrites cross-part `#anchor` links inside `"sec1_p1_2"` to `"sec1_p2#anchor"` using `(orig_id, anchor)` in `anchor_part_map`.
- **Idempotency:** Calling `ensure_cover_section` twice remains a no-op because `first_section_contains_cover(&cover_res_id)` returns `true` after insertion. Calling `sections_with_cover()` before vs. after `ensure_cover_section()` yields identical section IDs.

### Acceptance Tests (`src/ir.rs`)
1. `fragment_large_sections` with sections `["sec1" (splits into 2 parts), "sec1_p1" (unsplit with anchor "keep"), "sec1_p2" (unsplit)]`, TOC targeting `"sec1"` and `"sec1_p1"`, and `TextSpan.href` targeting `"sec1"`, `"sec1#p2_anchor"`, and `"sec1_p1#keep"`:
   - All resulting section IDs are unique (`"sec1_p1_2"`, `"sec1_p2_2"`, `"sec1_p1"`, `"sec1_p2"`).
   - TOC and href targets for `"sec1"` rewrite to `"sec1_p1_2"` / `"sec1_p2_2"`, while `"sec1_p1"` / `"sec1_p1#keep"` stay pointing to `"sec1_p1"`.
2. `ensure_cover_section` and `sections_with_cover` when `self.sections` already has `Section { id: "cover", blocks: [Paragraph("Title page")] }` and `resources` contains `"cover.jpg"`:
   - Synthetic cover section at index 0 gets `id == "cover_2"` (`is_cover_section(0) == true`), original `"cover"` section remains at index 1 with `id == "cover"`, and packaging/resolving TOC target `"cover"` resolves to index 1 (the original section), not the synthetic cover.

---

## P3-4: Validator Double-Check Removal, Ruby Anchor Deduplication & `read_from_file` Docstring (`src/validator/walk.rs`, `src/epub/ruby.rs`, `src/epub/mod.rs`)

### 1. `src/validator/walk.rs` — Eliminate Redundant CEM Dependency Validation
- **Location:** [walk.rs:4-14, 166-175, 205, 648-1010](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L166-L175)
- **Current Defect:**
  When `walk_value` visits `SYM_CONTAINER_ENTITY_MAP` ($419):
  1. Line 168 calls `self.validate_cem_entity_dependencies_field(referrer, fval, ctx)?;`, which validates `SYM_MANDATORY_DEPENDENCIES` ($254) at lines 718–827 and `SYM_OPTIONAL_DEPENDENCIES` ($255) at lines 829–893 (List type, Symbol items, `SINGLETON_ID`, `target_sym == 0 || !defined_eids.contains`, plus section/ext_res chunk types and storyline refs).
  2. Line 205 then recurses into `fval` (`List<Struct>`), visiting each nested `SYM_MANDATORY_DEPENDENCIES` and `SYM_OPTIONAL_DEPENDENCIES` field and calling `self.validate_cem_dep_list_field(referrer, *fid, fval, ctx)?;` at line 173 — re-running the List/Symbol/`SINGLETON_ID`/`defined_eids` checks a second time, and duplicating lines 722–769 and 833–880 verbatim in `validate_cem_dep_list_field` (lines 945–1010).
  3. **Important caller constraint:** `cem_bad_255_item` in [validator/tests.rs:2381-2399](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/tests.rs#L2381-L2399) places `SYM_OPTIONAL_DEPENDENCIES` directly at the top level of `SYM_CONTAINER_ENTITY_MAP` (outside `SYM_ENTITY_DEPENDENCIES`), so `validate_cem_dep_list_field` must still run on top-level `$254`/`$255` fields!
- **Required Design:**
  1. Add `pub in_cem_entity_deps: bool` to `WalkContext` ([walk.rs:4-14](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L4-L14)) initialized to `false` in `KfxPreflightValidator::validate_with_mode` (check `WalkContext` initialization in `src/validator/mod.rs` — let's ensure the implementer initializes `in_cem_entity_deps: false`).
  2. In `walk_value` ([walk.rs:166-206](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L166-L206)):
     - In `SYM_MANDATORY_DEPENDENCIES | SYM_OPTIONAL_DEPENDENCIES`:
       ```rust
       SYM_MANDATORY_DEPENDENCIES | SYM_OPTIONAL_DEPENDENCIES => {
           if !ctx.in_cem_entity_deps {
               self.validate_cem_dep_list_field(referrer, *fid, fval, ctx)?;
           }
       }
       ```
     - For `SYM_ENTITY_DEPENDENCIES`:
       ```rust
       SYM_ENTITY_DEPENDENCIES => {
           self.validate_cem_entity_dependencies_field(referrer, fval, ctx)?;
           if referrer.chunk_type == SYM_CONTAINER_ENTITY_MAP {
               let prev = ctx.in_cem_entity_deps;
               ctx.in_cem_entity_deps = true;
               let walk_res = self.walk_value(fval, referrer, ctx, depth + 1);
               ctx.in_cem_entity_deps = prev;
               walk_res?;
               continue;
           }
       }
       ```
       (Preserves `MAX_VALIDATOR_DEPTH` recursion checking and validation of any unexpected nested fields inside `entity_dependencies`, while skipping redundant `validate_cem_dep_list_field` re-execution.)
  3. Inside `validate_cem_entity_dependencies_field` ([walk.rs:718-893](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L718-L893)):
     - Replace the duplicated List/Symbol/`SINGLETON_ID`/`defined_eids` checks for `SYM_MANDATORY_DEPENDENCIES` (lines 722–769) and `SYM_OPTIONAL_DEPENDENCIES` (lines 833–880) with calls to `self.validate_cem_dep_list_field(referrer, SYM_MANDATORY_DEPENDENCIES, mand_val, ctx)?;` and `self.validate_cem_dep_list_field(referrer, SYM_OPTIONAL_DEPENDENCIES, opt_val, ctx)?;`, then iterate the validated `Symbol` elements for the section/ext_res chunk-type and storyline checks.

### 2. `src/epub/ruby.rs` — Attach `anchor_id` Only to First Emitted Ruby Span
- **Location:** [ruby.rs:98-158](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/ruby.rs#L98-L158) (caller: [parser.rs:2446](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2446))
- **Current Defect:**
  When `<ruby>` emits multiple `TextSpan`s (in the `ruby_bases.len() == ruby_rts.len()` branch at lines 105–116 and the `ruby_rts.is_empty()` branch at lines 129–140), `anchor_id: anchor.clone()` attaches the same `anchor_id` to every emitted `TextSpan`.
- **Required Design:**
  Keep the public signature of `RubyState::emit_spans` compatible (`anchor: &Option<String>`), bind `let mut pending_anchor = anchor.clone();` at the start of `emit_spans`, and pass `anchor_id: pending_anchor.take()` in all 4 span-emission branches (lines 111, 124, 135, 148). Because each `spans.push(...)` is guarded by `if !b.is_empty()`, only the first non-empty emitted `TextSpan` receives `anchor_id`, and subsequent spans receive `None`.

### 3. `src/epub/mod.rs` — Fix `EpubReader::read_from_file` Doc Comment
- **Location:** [mod.rs:428-449](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L428-L449)
- **Current Defect:**
  Line 428 reads `/// Opens and parses an EPUB file into a normalized \`BookIR\`.` However, `read_from_file` -> `read_from_file_with_total_limit` -> `read_from_archive_with_limit` ([mod.rs:839-846](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L839-L846)) returns a raw `BookIR` without calling `BookIR::normalize()` (which is invoked separately by downstream callers such as [pipeline.rs:445](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L445)).
- **Required Design:**
  Update line 428 to:
  ```rust
  /// Opens and parses an EPUB file into an unnormalized `BookIR`.
  /// Callers should invoke [`BookIR::normalize`] before packaging or Word Wise generation.
  ```

### Acceptance Tests (`src/validator/tests.rs`, `src/epub/ruby.rs`)
1. Existing validator tests (`cem_bad_255_item` at line 2381, orphan/missing CEM dependency tests at lines 1891, 2843, 2888) pass unchanged; add a test verifying a malformed `SYM_MANDATORY_DEPENDENCIES` / `SYM_OPTIONAL_DEPENDENCIES` inside `SYM_ENTITY_DEPENDENCIES` still produces the exact same `ValidationError::IllegalField` / `MissingFragment`.
2. Unit test in `src/epub/ruby.rs`: `<ruby>` with 2+ base/rt pairs (and `ruby_rts.is_empty()` with 2+ bases) and `anchor = Some("r1")` attaches `Some("r1")` solely to `spans[0].anchor_id` and `None` to `spans[1..]` (and if first base is empty/whitespace, attaches `Some("r1")` to the first non-empty emitted span).

---

## P3-5: Clear Read-Only Attributes Before Local `.sdr` Cleanup (`src/sync/catalog.rs`)

### Location & Current Behavior
- **File:** [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L918-L1045)
- **Helper:** `crate::storage::prepare_writable_non_symlink` ([storage.rs:576-595](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L576-L595))
- **Current Defect:**
  In the local filesystem loop of `clean_stale_sdr_files_unlocked` ([catalog.rs:1001-1042](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1001-L1042)), stale sidecar files (lines 1016–1020) and orphaned `.kll`/`.asc` files (lines 1021–1032) are deleted directly with `let _ = std::fs::remove_file(&path);`. On Windows (and read-only FAT/NTFS filesystems), `remove_file` fails with `PermissionDenied` when the target file has the read-only attribute set.

### Required Design
Unify the deletion condition in the `if meta.is_file()` branch ([catalog.rs:1009-1033](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1009-L1033)) and invoke `crate::storage::prepare_writable_non_symlink(&path)` before `std::fs::remove_file(&path)`:
```rust
if meta.is_file() {
    let fname_lower = path
        .file_name()
        .and_then(|n| n.to_str())
        .map(|s| s.to_lowercase())
        .unwrap_or_default();

    let is_stale = fname_lower.contains(".bad_file")
        || stale_exts.iter().any(|ext| fname_lower.ends_with(ext))
        || (purge_word_wise && fname_lower.ends_with(".kll"));

    let is_orphaned_sidecar = !is_stale
        && (fname_lower.ends_with(".kll") || fname_lower.ends_with(".asc"))
        && !valid_stems.is_empty()
        && {
            let stem_id = path
                .file_stem()
                .and_then(|n| n.to_str())
                .and_then(|s| s.rsplit('.').next())
                .map(|s| s.to_lowercase());
            !stem_id.is_some_and(|id| valid_stems.contains(&id))
        };

    if (is_stale || is_orphaned_sidecar)
        && crate::storage::prepare_writable_non_symlink(&path).is_ok()
    {
        let _ = std::fs::remove_file(&path);
    }
}
```

### Invariants & Edge Cases
- **Symlink safety:** Line 1006 skips symlinks via `symlink_metadata`, and `prepare_writable_non_symlink` ([storage.rs:576-595](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L576-L595)) independently uses `O_NOFOLLOW` on Unix and `symlink_metadata` on non-Unix, returning `Err(PermissionDenied)` if `path` was swapped with a symlink between `read_dir` and `remove_file`. Gating `remove_file` on `.is_ok()` prevents unlinking if `prepare_writable_non_symlink` rejects a symlink.
- **VFAT/FUSE compatibility:** `prepare_writable_non_symlink` returns `Ok(())` when `fchmod` fails with `PermissionDenied` or `EOPNOTSUPP`/`ENOSYS`/`EINVAL` on an actual non-symlink regular file ([storage.rs:580-591](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L580-L591)), so `remove_file` still executes on VFAT mounts.
- **Existing tests:** Note the test in `src/sync/catalog.rs` is named `test_clean_stale_sdr_files` ([catalog.rs:1160-1210](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L1160-L1210)). All assertions in `test_clean_stale_sdr_files` and `test_clean_stale_sdr_files_preserves_content_id_sidecars` remain intact.

### Acceptance Tests (`src/sync/catalog.rs`)
1. Existing `test_clean_stale_sdr_files` and `test_clean_stale_sdr_files_preserves_content_id_sidecars` pass.
2. New/extended assertion in `src/sync/catalog.rs`: mark a stale `.han` file and an orphaned `.kll` file as `readonly(true)` via `std::fs::set_permissions`, run `KindleSync::clean_stale_sdr_files(&sdr, Some("NEWASIN"), false)`, and verify both read-only stale/orphaned files are removed while read-only valid sidecars (and any symlinked `.kll`/`.han` targets) are preserved.

---

## P3-6: O(1) Indexed Metadata Enrichment in `apply_device_refresh_result` (`src/ui/app/actions.rs`)

### Location & Current Behavior
- **File:** [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L592-L638)
- **Symbol:** `KindleStudio::apply_device_refresh_result`
- **Reference Precedence Patterns:**
  - `KindleStudio::item_matches_deleted_kfx_stem` ([actions.rs:837-852](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L837-L852))
  - `scan_folder_with_progress` ([state.rs:1042-1050](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L1042-L1050))
- **Current Defect:**
  Lines 606–624 loop over `files` ($N$) and perform `self.folder_state.items.iter().find(...)` ($M$) per `"Unknown"`-author file ($O(N \times M)$). Additionally, it compares `file_stem` case-sensitively without `KindleSync::sanitize_filename` normalization and fails to skip `self.folder_state.items` entries whose own `author == "Unknown"`. Note also that lines 620–621 update **both** `file.title` and `file.author` (`file.title = item.title.clone(); file.author = item.author.clone();`), so the lookup index must resolve to both fields (e.g., `HashMap<String, usize>` indexing `self.folder_state.items` or `HashMap<String, (&str, &str)>`, rather than a single `String` value that would drop `file.title`).

### Required Design
Replace lines 606–624 in `KindleStudio::apply_device_refresh_result` with a single-allocation index built only when needed:
```rust
if files.iter().any(|f| f.author == "Unknown") && !self.folder_state.items.is_empty() {
    let mut item_by_key: HashMap<String, usize> =
        HashMap::with_capacity(self.folder_state.items.len() * 3);

    // Tier 1 (highest precedence): raw_stem_lower
    for (idx, item) in self.folder_state.items.iter().enumerate() {
        if item.author == "Unknown" {
            continue;
        }
        let raw_stem = item.path.file_stem().unwrap_or_default().to_string_lossy();
        let raw_stem_lower = raw_stem.to_lowercase();
        if !raw_stem_lower.is_empty() {
            item_by_key.entry(raw_stem_lower).or_insert(idx);
        }
    }

    // Tier 2: sanitized_stem_lower
    for (idx, item) in self.folder_state.items.iter().enumerate() {
        if item.author == "Unknown" {
            continue;
        }
        let raw_stem = item.path.file_stem().unwrap_or_default().to_string_lossy();
        let sanitized_stem_lower =
            kfx_converter::KindleSync::sanitize_filename(&raw_stem).to_lowercase();
        if !sanitized_stem_lower.is_empty() {
            item_by_key.entry(sanitized_stem_lower).or_insert(idx);
        }
    }

    // Tier 3: sanitized_title_lower (and unsanitized title fallback for synthetic tests)
    for (idx, item) in self.folder_state.items.iter().enumerate() {
        if item.author == "Unknown" {
            continue;
        }
        let sanitized_title_lower =
            kfx_converter::KindleSync::sanitize_filename(&item.title).to_lowercase();
        if !sanitized_title_lower.is_empty() {
            item_by_key.entry(sanitized_title_lower).or_insert(idx);
        }
        let raw_title_lower = item.title.to_lowercase();
        if !raw_title_lower.is_empty() {
            item_by_key.entry(raw_title_lower).or_insert(idx);
        }
    }

    for file in &mut files {
        if file.author == "Unknown" {
            let file_stem_lower = file
                .full_path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            let file_title_lower = file.title.to_lowercase();
            let matched_idx = (!file_stem_lower.is_empty())
                .then(|| item_by_key.get(&file_stem_lower).copied())
                .flatten()
                .or_else(|| {
                    (!file_title_lower.is_empty())
                        .then(|| item_by_key.get(&file_title_lower).copied())
                        .flatten()
                });
            if let Some(idx) = matched_idx {
                let item = &self.folder_state.items[idx];
                file.title = item.title.clone();
                file.author = item.author.clone();
            }
        }
    }
}
```

### Invariants & Edge Cases
- **Complexity:** $O(N + M)$ time (with 3 linear passes over $M$ items to guarantee strict cross-item precedence: any item's `raw_stem_lower` beats any other item's `sanitized_stem_lower`, which beats any item's `sanitized_title_lower`, while `.entry(...).or_insert(idx)` preserves first-seen order within each tier). Zero heap allocations when no device file has `author == "Unknown"`.
- **Non-`"Unknown"` filtering:** `folder_state.items` entries with `item.author == "Unknown"` are skipped so they neither clobber a known-author entry on the same key nor leave `file.author` unchanged when a later item has the real author.
- **Unicode case-insensitivity & sanitization:** Uses `.to_lowercase()` (matching `item_matches_deleted_kfx_stem` and `scan_folder_with_progress`) and matches both unsanitized EPUB stems and sanitized Kindle filenames (e.g., `CON` -> `book_CON`, `"What If?: Book"` -> `"What If_ Book"`).
- **Both `title` and `author` updated:** Using `HashMap<String, usize>` referencing `self.folder_state.items[idx]` updates both `file.title` and `file.author` without cloning unused strings for non-matching folder items.

### Acceptance Tests (`src/ui/app/actions.rs`)
1. All existing `apply_device_refresh_result` tests (`actions.rs:2272, 2420, 2436, 2609, 2977, 2982, 3753`) continue to pass.
2. Unit test for `apply_device_refresh_result` enrichment:
   - Skips `folder_state.items` where `author == "Unknown"`, resolving to a matching item with a known author.
   - Verifies strict precedence: `raw_stem_lower` wins over `sanitized_stem_lower`, which wins over `sanitized_title_lower`.
   - Verifies sanitized filename matching (e.g. `item.title = "What If?: Answer"`, device file `"What If_ Answer.kfx"` with `author == "Unknown"` enriches both `title` and `author`).
   - Verifies device files with `author != "Unknown"` are never overwritten.

---

## P3-7: Move `libc` to Target-Specific Unix Dependencies (`Cargo.toml`)

### Location & Current Behavior
- **File:** [Cargo.toml:22-43](file:///home/drew/github/hwanjongyu/kfx_converter/Cargo.toml#L22-L43)
- **Current Defect:** Line 27 declares `libc = "0.2"` unconditionally under `[dependencies]`, causing Windows builds to download and compile `libc` even though every `libc::` symbol in `src/` is strictly gated under Unix/Linux/macOS (`#[cfg(unix)]`, `#[cfg(target_os = "linux")]`, or `#[cfg(target_os = "macos")]`):
  - [src/storage.rs:505, 509, 563, 1126, 1148, 1155](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L500-L569) (`#[cfg(unix)]`)
  - [src/sync/transfer.rs:148-152, 172, 304-327](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L148-L175) (`#[cfg(unix)]` / `#[cfg(target_os = "linux")]` / `#[cfg(target_os = "macos")]`)
  - [src/sync/device.rs:117-143, 274-277, 1128](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L117-L143) (`#[cfg(target_os = "linux")]` / `#[cfg(unix)]`)
  - [src/enhancements/sdr.rs:76-79](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/sdr.rs#L76-L79) (`#[cfg(unix)]`)
  - [src/pipeline.rs:40-41, 85-86, 93, 197, 205, 220, 251](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L38-L52) (`#[cfg(unix)]`)

### Required Design
Remove `libc = "0.2"` from `[dependencies]` (line 27) and add:
```toml
[target.'cfg(unix)'.dependencies]
libc = "0.2"
```
(Placed alongside `[target."cfg(windows)".build-dependencies]` near line 41.)

### Invariants & Acceptance Checks
- `cargo check --all-targets` and `cargo test` pass on Unix/Linux/macOS.
- `cargo clippy --all-targets -- -D warnings` (and `cargo check --target x86_64-pc-windows-gnu` or CI Windows job if installed) compiles with zero `libc` references outside `cfg(unix)`.

---

## Global Verification Plan
After implementing `P3-1` through `P3-7`, run:
1. `cargo test` (full workspace unit and integration test suite)
2. `cargo clippy --all-targets -- -D warnings`
3. `cargo check --all-features --all-targets` (ensuring `cli` and `gui` features both compile cleanly)
