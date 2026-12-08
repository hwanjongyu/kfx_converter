# Technical Specification: Dec 8 Project Review — P1 High Remediation (`P1-1` through `P1-8`)

**Status:** Draft (Phase 1 Specification)  
**Date:** 2026-12-08  
**Scope:** Bounded remediation of all 8 P1 High findings from the December 8 project review across `src/enhancements/dictionary.rs`, `src/packager/`, `src/ui/`, `src/storage.rs`, and `src/sync/`.

---

## Overview Table

| ID | Affected Files | Primary Defect | Summary of Fix |
|----|----------------|----------------|----------------|
| **P1-1** | `src/enhancements/dictionary.rs` | `-es` stemming prematurely terminates on `Miss`, dropping 428 `-ze`/`-che`/`-she`/`-sse`/`-xe`/`-oe` lemmas and 2,802 single-`-s` lemmas | Fall through from bare `stem` to `with_e` on `StemOutcome::Miss` in `is_sibilant_or_o`; fall through from `with_e` to bare `stem` on `StemOutcome::Miss` when `stem.ends_with('s')`; preserve `CommonStop` short-circuiting |
| **P1-2** | `src/enhancements/dictionary.rs` | `CASE_SENSITIVE_ACRONYMS` bypassed by lowercase plurals (`leds`, `urls`, `roms`, `atms`) while mid-sentence uppercase plurals (`LEDs`, `APIs`, `URLs`, `CPUs`) are suppressed as Title-Case proper nouns | Add `is_plural_all_upper`, exempt `plural_upper` from mid-sentence `title_case` suppression, and gate `probe_stem` against `acronyms.contains(s) && !(is_upper || plural_upper)` |
| **P1-3** | `src/packager/storylines.rs`, `src/packager/navigation.rs` | $O(L \times S)$ quadratic scan in `has_concrete_anchor_target` during `build_storylines_and_sections_pass1` | Build `SectionTargetIndex` once before the orphan-endnote scan, query indexed sibling maps in `has_concrete_anchor_target`, and reuse `self.section_target_index` downstream when `missing_endnotes.is_empty()` |
| **P1-4** | `src/ui/main.rs` | Release `kfx-studio.exe` on Windows opens with a blank console window | Add `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` at crate root of `src/ui/main.rs` |
| **P1-5** | `src/storage.rs`, `src/sync/catalog.rs` | Missing `gio remove` helper, GVFS FUSE `fchmod` failures (`EOPNOTSUPP`/`ENOSYS`/`EINVAL`/`Unsupported`), and no `is_gio_uri` support in `delete_book_file_safe` / `clean_stale_sdr_files_unlocked` | Add `run_gio_remove_with_timeout`, tolerate chmod unsupported errors on verified non-symlink regular files in `prepare_writable_non_symlink`, and implement validated `is_gio_uri` branches in `delete_book_file_safe` and `clean_stale_sdr_files_unlocked` |
| **P1-6** | `src/sync/catalog.rs` | `scan_gio_uri_recursive` interpolates raw entry names into URIs (breaking `#`, `?`, `%`, spaces) and stores only a lowercase `HashSet` for `.sdr` lookup (breaking `.SDR` casing on case-sensitive backends) | Add `encode_gio_uri_segment` and replace `dir_names_lower` with `dir_names_by_lower: HashMap<String, String>` while keeping unencoded names for display metadata and stem extraction |
| **P1-7** | `src/sync/device.rs` | `GetDriveTypeW` receives unnormalized root paths lacking trailing `\`; `windows_eject_volume` fails on transient lock contention, latched media-removal locks, and opaque `CreateFileW` `ERROR_ACCESS_DENIED` | Add `windows_drive_root_for_api`; harden `windows_eject_volume` with `CreateFileW` error guidance, `FSCTL_LOCK_VOLUME` retry loop, and `IOCTL_STORAGE_MEDIA_REMOVAL` (`PreventMediaRemoval = 0`) |
| **P1-8** | `src/ui/state.rs`, `src/ui/app/folder_browser.rs`, `src/ui/app/actions.rs`, `src/ui/app/mod.rs` | Synchronous `std::fs::canonicalize` and `.exists()` syscalls execute on the GPUI main UI thread during conversion enqueue/completion and device deletion | Precompute `canonical_path` off-thread in `LocalEpubItem` and `collect_incoming_epub_paths`, track raw-to-canonical mappings without UI syscalls, and precompute local `.kfx` existence off-thread before `apply_device_delete_success` |

---

## P1-1: `-es` Stemming Recovery for Sibilant/+o `+e` and Single-`-s` Lemmas

### Location & Current Behavior
- **File:** [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L1056-L1080)
- **Symbol:** `LemmaDictionary::lookup_with_context` (Section `2. -es (sibilant / -o vs non-sibilant +e) and bare -s`)
- **Current Bug:**
  1. When `is_sibilant_or_o` is `true` (`stem` ends with `"ss"`, `"sh"`, `"ch"`, `'x'`, `'z'`, or `'o'`), `probe_stem(stem)` immediately returns `None` on `StemOutcome::Miss` without probing `with_e = format!("{stem}e")`. This drops 428 `-ze`/`-che`/`-she`/`-sse`/`-xe`/`-oe` lemmas in `wordwise_dict.bin` (WWK1), including all `-ize` verbs (`galvanizes -> galvanize`, `scrutinizes -> scrutinize`, `utilizes -> utilize`), plus `seizes -> seize`, `avalanches -> avalanche`, `caches -> cache`, `canoes -> canoe`, `finesses -> finesse`, `axes -> axe`.
  2. When `is_sibilant_or_o` is `false`, only `with_e = format!("{stem}e")` is probed. For nouns/verbs ending in a single `-s` (2,802 WWK1 lemmas such as `hiatuses -> hiatus`, `nexuses -> nexus`, `caucuses -> caucus`, `biases -> bias`, `aliases -> alias`), `stem` ends with `'s'` (not `"ss"`), so `is_sibilant_or_o` is `false`, `with_e` (`"hiatuse"`, `"nexuse"`, `"caucuse"`, `"biase"`, `"aliase"`) misses, and bare `stem` is never probed.

### Required Design
Replace lines 1057–1075 in `LemmaDictionary::lookup_with_context` with bounded fallthrough on `StemOutcome::Miss` only (never on `StemOutcome::CommonStop`):

```rust
        // 2. -es (sibilant / -o vs non-sibilant +e / single -s) and bare -s
        if let Some(stem) = clean.strip_suffix("es") {
            let is_sibilant_or_o = stem.ends_with("ss")
                || stem.ends_with("sh")
                || stem.ends_with("ch")
                || stem.ends_with('x')
                || stem.ends_with('z')
                || stem.ends_with('o');
            if is_sibilant_or_o {
                match probe_stem(stem) {
                    StemOutcome::Found(res) => return Some(res),
                    StemOutcome::CommonStop => return None,
                    StemOutcome::Miss => {}
                }
                let with_e = format!("{stem}e");
                return match probe_stem(&with_e) {
                    StemOutcome::Found(res) => Some(res),
                    StemOutcome::CommonStop | StemOutcome::Miss => None,
                };
            }
            let with_e = format!("{stem}e");
            match probe_stem(&with_e) {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
            if stem.ends_with('s') {
                return match probe_stem(stem) {
                    StemOutcome::Found(res) => Some(res),
                    StemOutcome::CommonStop | StemOutcome::Miss => None,
                };
            }
            return None;
        } else if let Some(stem) = clean.strip_suffix('s') {
```

### Invariants & Edge Cases
1. **`CommonStop` Short-Circuiting Preserved:**
   - `passes` -> `stem = "pass"` -> `COMMON_ENGLISH_LEMMAS` -> `StemOutcome::CommonStop` -> immediately returns `None` (never probes `"passe"`).
   - `crosses` -> `stem = "cross"` -> `StemOutcome::CommonStop` -> immediately returns `None` (never probes `"crosse"` in WWK1).
   - `boxes` -> `stem = "box"` -> `StemOutcome::CommonStop` -> immediately returns `None` (never probes `"boxe"`).
   - `phones` -> `!is_sibilant_or_o`, `with_e = "phone"` -> `StemOutcome::CommonStop` -> immediately returns `None` (never probes `"phon"` in WWK1).
   - `does` / `goes` -> `stem = "do"` / `"go"` (`ENGLISH_STOPWORDS` / `COMMON_ENGLISH_LEMMAS`) -> `StemOutcome::CommonStop` -> immediately returns `None`.
2. **Non-Sibilant `+e` Priority Preserved:**
   - `poles` -> `!is_sibilant_or_o`, `with_e = "pole"` -> `Found` (`pole` in WWK1, Diff 5) -> returns `pole`, never `pol` (Diff 2).
   - Non-`s` stems like `mates`, `hates`, `bites`, `rates`, `canes` never fall back to bare `stem` (`mat`, `hat`, `bit`, `rat`, `can`) because `stem.ends_with('s')` is `false`.
   - `-se` words (`roses`, `curses`, `cases`, `corpses`, `muses`, `loses`, `uses`) probe `with_e` (`rose`, `curse`, `case`, `corpse`, `muse`, `lose`, `use`) **before** single-`-s` fallback, preventing false matches against `"corps"`, `"curs"`, etc.
3. **`axes` Boundary (`min_word_len = 3`):**
   - `clean = "axes"` -> `stem = "ax"` (len 2 < `min_word_len = 3`, not in stopwords/common lemmas) -> `StemOutcome::Miss` -> `with_e = "axe"` (len 3 >= `min_word_len`).

### Acceptance Tests (`src/enhancements/dictionary.rs`)
Add/extend unit tests verifying:
- Positive `-ze`/`-che`/`-she`/`-sse`/`-xe`/`-oe` lookups (`galvanizes`, `scrutinizes`, `utilizes`, `seizes`, `avalanches`, `caches`, `canoes`, `finesses`) match `vocab.get(base).copied()`.
- Positive single-`-s` lookups (`hiatuses`, `nexuses`, `caucuses`, `biases`, `aliases`) match `vocab.get(base).copied()`.
- Existing assertions remain green: `passes == None`, `crosses == None`, `boxes == None`, `phones == None`, `poles == vocab.get("pole").copied()`.

---

## P1-2: `CASE_SENSITIVE_ACRONYMS` Plural Gating & Mid-Sentence Uppercase Plurals

### Location & Current Behavior
- **File:** [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L848-L868) (`is_all_upper`, `is_title_case`) and [dictionary.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/dictionary.rs#L992-L1042) (`lookup_with_context`, `probe_stem`)
- **Current Bug:**
  1. **Lowercase plural bypass:** `acronyms.contains(clean.as_str())` at line 1016 only checks the unstemmed token (`"leds"`, `"urls"`, `"roms"`, `"atms"`). Those miss `vocab.get(clean)`, then strip `-s` and call `probe_stem("led")`, which has no acronym check and returns `Some((1, 40903))` for lowercase `"leds"`, `"urls"`, `"roms"`, `"atms"`, etc.
  2. **Mid-sentence uppercase plural suppression:** For `"LEDs"`, `"APIs"`, `"URLs"`, `"CPUs"`, `is_all_upper("LEDs")` is `false` and `is_title_case("LEDs")` is `true` (starts uppercase, ends lowercase `'s'`). At `at_sentence_start == false`, line 1020 (`if !at_sentence_start && title_case { return None; }`) suppresses them as proper nouns.

### Required Design
1. **Add helper `is_plural_all_upper(s: &str) -> bool`** right after `is_title_case` in `src/enhancements/dictionary.rs`:
   ```rust
   fn is_plural_all_upper(s: &str) -> bool {
       let Some(prefix) = s.strip_suffix('s') else {
           return false;
       };
       prefix.chars().filter(|c| c.is_ascii_uppercase()).count() >= 2 && is_all_upper(prefix)
   }
   ```
   - Requires trailing lowercase `'s'`, `is_all_upper(prefix) == true`, and **at least 2 ASCII uppercase letters** in `prefix`.
   - Returns `true` for `"LEDs"`, `"APIs"`, `"URLs"`, `"CPUs"`, `"ATMs"`, `"ROMs"`, `"IDEs"`, `"PCs"`, `"CD-ROMs"`.
   - Returns `false` for Title-Case words/names (`"Ms"`, `"As"`, `"Is"`, `"Us"`, `"Os"`, `"Los"`, `"Las"`, `"Gus"`, `"Wes"`, `"Grace"`, `"Leds"`, `"Urls"`) and lowercase (`"leds"`, `"urls"`).
2. **Compute `plural_upper` and adjust mid-sentence guard in `lookup_with_context`:**
   ```rust
   let is_upper = is_all_upper(raw_base);
   let plural_upper = is_plural_all_upper(raw_base);
   let title_case = is_title_case(raw_base);
   ```
   - Keep `if acronyms.contains(clean.as_str()) && !is_upper { return None; }` unchanged.
   - Change line 1020 from:
     ```rust
     if !at_sentence_start && title_case {
         return None;
     }
     ```
     to:
     ```rust
     if !at_sentence_start && title_case && !plural_upper {
         return None;
     }
     ```
3. **Add acronym gating inside `probe_stem`:**
   ```rust
   let probe_stem = |s: &str| -> StemOutcome {
       if acronyms.contains(s) && !(is_upper || plural_upper) {
           return StemOutcome::CommonStop;
       }
       if s.len() >= min_word_len
           && let Some(&res) = vocab.get(s)
       {
           return StemOutcome::Found(res);
       }
       if common_lemmas.contains(s) || stopwords.contains(s) {
           return StemOutcome::CommonStop;
       }
       StemOutcome::Miss
   };
   ```

### Invariants & Edge Cases
- `"leds"`, `"urls"`, `"roms"`, `"atms"`, `"cpus"`, `"apis"`, `"Leds"`, `"Urls"`, `"ides"` -> `!(is_upper || plural_upper)` is `true` -> `probe_stem` returns `StemOutcome::CommonStop` -> `None`.
- `"LEDs"`, `"URLs"`, `"ROMs"`, `"ATMs"`, `"CPUs"`, `"IDEs"` at both `at_sentence_start = true` and `at_sentence_start = false` -> `plural_upper == true`, not suppressed by `title_case`, and `probe_stem` permits matching `vocab.get("led")`, etc.
- `"LEDS"` (all uppercase) -> `is_upper == true` -> `probe_stem("led")` permitted.
- `"LEDs'"` (trailing apostrophe trimmed by `raw_trimmed`) -> `raw_base = "LEDs"` -> `plural_upper == true`.
- `"LED's"` (possessive singular) -> `raw_base = "LED"` -> `is_upper == true` -> direct lookup succeeds.
- `"APIs"` -> not suppressed at line 1020; returns `vocab.get("api").copied()` (if `"api"` is absent from `WWK1`, returns `None` from `probe_stem` miss rather than mid-sentence suppression; if `"api"` is present in vocab, returns `Some(...)`).
- Mid-sentence Title-Case proper nouns (`"Grace"`, `"Los"`, `"Gus"`, `"Ms"`) remain suppressed (`plural_upper == false`).

### Acceptance Tests (`src/enhancements/dictionary.rs`)
- Unit tests on `is_plural_all_upper` covering `"LEDs"`, `"APIs"`, `"URLs"`, `"CPUs"`, `"PCs"` (`true`) vs `"Leds"`, `"leds"`, `"LED"`, `"LEDS"`, `"Ms"`, `"Us"`, `"Los"`, `"Grace"` (`false`).
- `lookup_with_context` tests verifying:
  - Lowercase & Title-Case plurals (`"leds"`, `"Leds"`, `"urls"`, `"roms"`, `"atms"`, `"cpus"`, `"ides"`) return `None` at both `at_sentence_start = true` and `false`.
  - Mid-sentence (`at_sentence_start = false`) `"LEDs"`, `"URLs"`, `"ROMs"`, `"ATMs"`, `"CPUs"` return `vocab.get("led" | "url" | "rom" | "atm" | "cpu").copied()`.
  - Mid-sentence `"APIs"` is not suppressed by the Title-Case guard (matches `dict.lookup("API", 3)` when `"api"` is queried as uppercase singular).

---

## P1-3: Eliminate $O(L \times S)$ Orphan-Footnote Scan via `SectionTargetIndex`

### Location & Current Behavior
- **Files:**
  - [storylines.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L823-L887) (`has_concrete_anchor_target`)
  - [storylines.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L1634-L1764) (`build_storylines_and_sections_pass1`)
  - [storylines.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/storylines.rs#L2162-L2178) (`build_storylines_and_sections`)
  - [navigation.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/navigation.rs#L13-L108) (`SectionTargetIndex`)
- **Current Bug:**
  1. `build_storylines_and_sections_pass1` iterates over every link across all storylines ($L$ links) and calls `has_concrete_anchor_target(&section_data, ...)`, which linearly loops over all $S$ elements of `section_data` and calls `KfxPackager::normalize_ir_path(&sec.raw_id)` on each section every single time — $O(L \times S)$ complexity and repeated string allocations.
  2. `build_storylines_and_sections` then builds `SectionTargetIndex::build(&section_data)` unconditionally at line 2169, even though the same index could be built once before the orphan scan and reused when no `"endnotes"` section is appended (`missing_endnotes.is_empty()`).

### Required Design
1. **Expose `pub(crate)` query helpers on `SectionTargetIndex` in `src/packager/navigation.rs`:**
   - Change `fn matches(&self, section_data: &[SectionPackData]) -> bool` (line 103) to `pub(crate) fn matches(&self, section_data: &[SectionPackData]) -> bool`.
   - Add `pub(crate)` accessor methods on `SectionTargetIndex`:
     ```rust
     #[inline]
     pub(crate) fn norm_raw_id(&self, idx: usize) -> &str {
         self.norm_raw_ids.get(idx).map(String::as_str).unwrap_or("")
     }

     pub(crate) fn sibling_indices_stripped(&self, stripped_raw: &str, stripped_norm: &str) -> (&[usize], &[usize]) {
         let raw_slice = self
             .siblings_by_stripped_raw
             .get(stripped_raw)
             .map(Vec::as_slice)
             .unwrap_or(&[]);
         let norm_slice = if stripped_norm.is_empty() {
             &[]
         } else {
             self.siblings_by_stripped_norm
                 .get(stripped_norm)
                 .map(Vec::as_slice)
                 .unwrap_or(&[])
         };
         (raw_slice, norm_slice)
     }
     ```
2. **Build `self.section_target_index` once before orphan-endnote resolution in `build_storylines_and_sections_pass1` (`src/packager/storylines.rs`):**
   - Immediately after the first `for (idx, sec) in sections.iter().enumerate()` loop (after line 1670) and **before** line 1674 (`let mut missing_endnotes...`):
     ```rust
     self.section_target_index = super::navigation::SectionTargetIndex::build(&section_data);
     ```
   - Inside `build_storylines_and_sections_pass1`, `check_orphan_href` borrows `&self` (including `&self.section_target_index`).
3. **Rewrite `has_concrete_anchor_target` in `src/packager/storylines.rs` to query `&self.section_target_index` in $O(1)$ amortized time:**
   - Add a helper closure or method `any_sibling_has_anchor(&self, section_data: &[super::SectionPackData], indices: &[usize], anchor: &str) -> bool` checking `(sec.raw_id, anchor)`, `(sec.name, anchor)`, and `(self.section_target_index.norm_raw_id(idx), anchor)` against `self.anchor_targets`.
   - If `sec_part.is_empty()`:
     - Compute `base_src`, `norm_src`, `base_norm_src`.
     - Query `let (raw_sibs, norm_sibs) = self.section_target_index.sibling_indices_stripped(base_src, base_norm_src);`.
     - If either `raw_sibs` or `norm_sibs` has a matching anchor in `self.anchor_targets`, return `true`.
     - Otherwise return `self.global_anchor_targets.contains_key(anchor)`.
   - If `!sec_part.is_empty()`:
     - Check direct hit `(sec_part, anchor)` and `(norm_sec, anchor)` in `self.anchor_targets`.
     - Compute `stripped_sec` and `stripped_norm`.
     - Query `let (raw_sibs, norm_sibs) = self.section_target_index.sibling_indices_stripped(stripped_sec, stripped_norm);`.
     - Return `true` if either slice has a matching anchor in `self.anchor_targets`, else `false`.
4. **Reuse `self.section_target_index` downstream when `missing_endnotes.is_empty()`:**
   - In `build_storylines_and_sections` (`src/packager/storylines.rs` line 2169):
     ```rust
     if !self.section_target_index.matches(&section_data) {
         self.section_target_index = super::navigation::SectionTargetIndex::build(&section_data);
     }
     ```
   - When `missing_endnotes.is_empty()`, `section_data` is unchanged, `matches(&section_data)` is `true`, and `SectionTargetIndex` is reused directly by `build_links_and_finalize_storylines` and `navigation.rs` with zero rebuild.
   - When `!missing_endnotes.is_empty()`, `process_section_pass1` appends the synthesized `"endnotes"` section to `section_data` (changing `section_data.len()` and `last_sec_sym`), so `matches(&section_data)` returns `false` and triggers a clean rebuild once before Pass 2.

### Invariants & Edge Cases
- Exact boolean parity with the prior linear scan for all `sec_part` empty, non-empty, `_pN`-fragmented, and percent/path-normalized cases (`siblings_by_stripped_raw` and `siblings_by_stripped_norm` in `SectionTargetIndex::build` index every `sec` in `section_data`).
- `SectionPackData::sec_sym_id` is unique per section, so `section_count`, `first_sec_sym`, and `last_sec_sym` reliably detect the appended `"endnotes"` section.
- If `sections.is_empty()`, `SectionTargetIndex::build(&[])` produces empty maps and `has_concrete_anchor_target` safely checks `global_anchor_targets` / returns `false`.

### Acceptance Tests (`src/packager/`)
- Existing orphan footnote and link parity tests (`test_packager_emits_epub_footnotes_yj_note_and_orphan_fallback_without_pid_shift`, `test_orphan_self_section_endnote_and_normalized_sibling_part_resolution`, `test_section_target_index_parity`) pass unchanged.
- Add a unit test verifying:
  1. When a book has no orphan footnotes (`missing_endnotes.is_empty()`), `build_storylines_and_sections_pass1` leaves `packager.section_target_index.matches(&section_data) == true`.
  2. Indexed `has_concrete_anchor_target` returns `true` for sibling `_p2` targets when `sec_part` is empty or matches `_p1`, `true` via `global_anchor_targets` when `sec_part` is empty and no sibling matches, and `false` for non-existent anchors (triggering endnote synthesis).

---

## P1-4: Suppress Windows Console Window in Release `kfx-studio.exe`

### Location & Current Behavior
- **File:** [main.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/main.rs#L1-L30)
- **Current Bug:** `src/ui/main.rs` lacks `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]`, causing Windows release builds of `kfx-studio.exe` to link with the `CONSOLE` PE subsystem and spawn an unwanted terminal window when launched from Explorer or Start Menu.

### Required Design
Add the inner crate attribute at the top of `src/ui/main.rs` (before `use gpui::*;`):

```rust
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
```

### Invariants & Edge Cases
- Scoped exclusively to `[[bin]] name = "kfx-studio"` (`src/ui/main.rs` in `Cargo.toml`); CLI binary `kfx-conv` (`src/main.rs`) keeps the default console subsystem.
- Active only when `not(debug_assertions)` (release builds), preserving console output for `cargo run --features gui` and `cargo test` debug builds.
- Startup error handling (`eprintln!` on line 26) remains non-panicking when stderr is detached in Windows GUI subsystem mode.

### Acceptance Tests
- `cargo check --features gui` and `cargo build --release --bin kfx-studio --features gui` (and Windows CI target check `x86_64-pc-windows-msvc` if available) compile cleanly with zero warnings.
- Static inspection confirms `#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]` is present in `src/ui/main.rs` and absent from `src/main.rs`.

---

## P1-5: `gio remove` Support, GVFS FUSE Chmod Tolerance, and GIO URI Deletion / Stale `.sdr` Cleanup

### Locations & Current Behavior
1. **File:** [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L162-L226) (`run_gio_*_with_timeout`)
   - Has `run_gio_mkdir_with_timeout`, `run_gio_info_with_timeout`, and `run_gio_list_long_with_timeout`, but no `run_gio_remove_with_timeout`.
2. **File:** [storage.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs#L518-L537) (`prepare_writable_non_symlink`)
   - Only catches `ErrorKind::NotFound` and `ErrorKind::PermissionDenied`. On Linux GVFS FUSE (`/run/user/$UID/gvfs/mtp:...`), `set_permissions` / `fchmod` fails with `EOPNOTSUPP` (`ErrorKind::Unsupported`), `ENOSYS` (`ErrorKind::Unsupported`), or `EINVAL` (`ErrorKind::InvalidInput`), aborting `write_bytes_local_safe`, `delete_book_file_safe`, `clear_readonly_recursive_non_symlink`, and `SdrDeployer`.
3. **File:** [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L412-L580) (`delete_book_file_safe`)
   - Calls `std::fs::symlink_metadata` / `canonicalize` unconditionally, which fails on `mtp://` and `gio://` URIs.
4. **File:** [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L589-L654) (`clean_stale_sdr_files_unlocked`)
   - Calls `std::fs::symlink_metadata(sdr_dir)` unconditionally and returns `Ok(())` on `mtp://` / `gio://` URIs without cleaning stale sidecar files.

### Required Design

#### 5a. `run_gio_remove_with_timeout` in `src/storage.rs`
```rust
/// Executes `gio remove -- <uri>` under a bounded watchdog timeout.
#[allow(dead_code)]
pub(crate) fn run_gio_remove_with_timeout(uri: &Path, timeout: Duration) -> io::Result<()> {
    let mut cmd = Command::new("gio");
    cmd.arg("remove").arg("--").arg(uri);
    let output =
        run_command_with_timeout("gio remove", &mut cmd, timeout).map_err(io::Error::other)?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stderr_lower = stderr.to_ascii_lowercase();
        let kind = if stderr_lower.contains("no such file")
            || stderr_lower.contains("doesn't exist")
            || stderr_lower.contains("does not exist")
            || stderr_lower.contains("not found")
        {
            io::ErrorKind::NotFound
        } else {
            io::ErrorKind::Other
        };
        Err(io::Error::new(
            kind,
            format!(
                "gio remove failed for {:?} (status {:?}): {}",
                uri,
                output.status.code(),
                stderr.trim()
            ),
        ))
    }
}
```
- Note: Do **not** pass `-f` so callers can distinguish `ErrorKind::NotFound` (fail-closed when `allowed_root.is_some()`, idempotent ignore for `.part`/`.sdr` cleanup).

#### 5b. `prepare_writable_non_symlink` Tolerance in `src/storage.rs`
Add helper `is_chmod_unsupported(err: &io::Error) -> bool` and extend `prepare_writable_non_symlink`:
```rust
fn is_chmod_unsupported(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::Unsupported {
        return true;
    }
    #[cfg(unix)]
    {
        if matches!(
            err.raw_os_error(),
            Some(libc::EOPNOTSUPP | libc::ENOSYS | libc::EINVAL)
        ) {
            return true;
        }
    }
    false
}
```
In `prepare_writable_non_symlink(path: &Path) -> io::Result<()>`:
```rust
    match set_readonly_non_symlink(path, false) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied || is_chmod_unsupported(&e) => {
            let meta = std::fs::symlink_metadata(path)?;
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink path: {:?}", path),
                ));
            }
            if meta.file_type().is_file() {
                return Ok(());
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
```
- **Invariant:** Even when `fchmod` fails with `Unsupported`/`EOPNOTSUPP`/`ENOSYS`/`EINVAL`, `prepare_writable_non_symlink` **must** still verify via `symlink_metadata(path)` that `path` is not a symlink and is a regular file before returning `Ok(())`. Note `libc::ENOTSUP` aliases `libc::EOPNOTSUPP` on Linux, so only `libc::EOPNOTSUPP | libc::ENOSYS | libc::EINVAL` are matched to avoid unreachable-pattern warnings.

#### 5c. `is_gio_uri` Branch in `delete_book_file_safe` (`src/sync/catalog.rs`)
Before local `std::fs::symlink_metadata` / `canonicalize` logic (after the existing `allowed_exts` check at lines 418–429), add a dedicated `if crate::storage::is_gio_uri(full_path)` branch (still protected by `DEVICE_SYNC_LOCK`):

1. **Strict GIO URI Validation Helper (`validate_gio_delete_target`):**
   - Require valid UTF-8 `full_str = full_path.to_str()`.
   - Reject control/NUL (`'\0'`), query (`'?'`), fragment (`'#'`), and backslash (`'\\'`) anywhere in `full_str` (`ErrorKind::InvalidInput`).
   - Extract `scheme` (`"mtp://"` or `"gio://"`) and split remainder into `authority` and `path_segments`.
     - Reject missing/empty `authority` or empty `path_segments` (`ErrorKind::InvalidInput`).
     - Reject any segment that is empty (`""`, including trailing slash), `"."`, `".."`, or whose percent-decoded form (`crate::util::decode_percent`) is `"."`, `".."`, or contains `'/'`, `'\\'`, or `'\0'` (`ErrorKind::InvalidInput` / `ErrorKind::PermissionDenied`).
   - If `allowed_root` is `Some(root)`:
     - Require `crate::storage::is_gio_uri(root)` (else `ErrorKind::PermissionDenied`).
     - Validate `root` similarly (no `?`, `#`, `\`, `\0`, no traversal segments).
     - Normalize `root_prefix = root_str.trim_end_matches('/')`.
     - Require `full_str.starts_with(&format!("{root_prefix}/"))` (strict boundary check so `mtp://dev/documents2/Book.kfx` never passes `mtp://dev/documents`) (else `ErrorKind::PermissionDenied`).
     - Validate all relative segments after `root_prefix/` against raw and percent-decoded `.`/`..`/`/`/`\`/`\0` traversal.
2. **Pre-Delete Target Verification:**
   - Call `crate::storage::run_gio_info_with_timeout(full_path, Duration::from_secs(10))`:
     - If `Ok(())`: target exists.
     - If `Err(e)` and `e.kind() == ErrorKind::NotFound && allowed_root.is_none()`: treat `target_exists = false` (matching local `delete_book_file_safe` line 462).
     - Otherwise (including `NotFound` when `allowed_root.is_some()`): fail closed and return `Err(e)` without deleting `.part` or `.sdr`.
3. **Target, `.part`, and Recursive `.sdr` Deletion:**
   - Delete `full_path` via `run_gio_remove_with_timeout(full_path, Duration::from_secs(15))` (ignoring `NotFound` only if `allowed_root.is_none()`).
   - Construct `part_uri = format!("{full_str}.part")` and run `run_gio_remove_with_timeout(Path::new(&part_uri), Duration::from_secs(15))` (ignoring `NotFound`).
   - Derive `parent_uri` (everything before the final `'/'` in `full_str`) and `raw_stem` (`crate::util::decode_percent` on `full_path.file_stem()`, or fallback to `file_stem` encoded cleanly).
   - Resolve companion `.sdr` directory URI under `parent_uri`:
     - List `parent_uri` via `run_gio_list_long_with_timeout(Path::new(parent_uri), Duration::from_secs(10))` and look up `format!("{}.sdr", raw_stem).to_lowercase()` in `dir_names_by_lower` (handling `.SDR` / mixed case!), falling back to `encode_gio_uri_segment(&format!("{raw_stem}.sdr"))` if listing fails.
     - Note: Because `gio remove` has **no recursive flag** and fails on non-empty directories, implement `remove_gio_dir_recursive_safe(dir_uri: &str, max_depth: usize) -> io::Result<()>`:
       - Verify `dir_uri` passes traversal checks and (at top call) ends with `.sdr` (case-insensitive) or `/.pagination.cache`.
       - List children via `run_gio_list_long_with_timeout(Path::new(dir_uri), Duration::from_secs(10))`; return `Ok(())` on `NotFound`.
       - For each child entry parsed via `parse_gio_list_line`:
         - Encode `entry_name` via `encode_gio_uri_segment` (skipping `.`, `..`, invalid segments).
         - If `GioEntryKind::Directory`: recurse when `max_depth > 0`.
         - Else: call `run_gio_remove_with_timeout(Path::new(&child_uri), Duration::from_secs(15))` (ignore `NotFound`).
       - Finally call `run_gio_remove_with_timeout(Path::new(dir_uri), Duration::from_secs(15))` (ignore `NotFound`).

#### 5d. `is_gio_uri` Branch in `clean_stale_sdr_files_unlocked` (`src/sync/catalog.rs`)
At the top of `clean_stale_sdr_files_unlocked(sdr_dir: &Path, ...)` (before line 595):
- If `crate::storage::is_gio_uri(sdr_dir)`:
  - `let sdr_uri = sdr_dir.to_string_lossy();`
  - `let sdr_base = sdr_uri.trim_end_matches('/');`
  - Call `run_gio_list_long_with_timeout(sdr_dir, Duration::from_secs(10))`:
    - `Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(())`
    - `Err(e) => return Err(SyncError::GioFailed(e.to_string()))`
  - Compute `stale_exts` and `valid_stems` identically to lines 602–608.
  - For each `(entry_name, _, kind)` from `parse_gio_list_line`:
    - `let Ok(encoded) = encode_gio_uri_segment(&entry_name) else { continue; };`
    - `let child_uri = format!("{sdr_base}/{encoded}");`
    - If `kind == GioEntryKind::Regular`: apply identical `.bad_file` / `stale_exts` / `purge_word_wise` / `.kll`+`.asc` `valid_stems` matching as lines 619–641, deleting matches via `let _ = crate::storage::run_gio_remove_with_timeout(Path::new(&child_uri), Duration::from_secs(15));`.
    - Else if `kind == GioEntryKind::Directory && entry_name == "data"`:
      - Compute `pag_cache_uri = format!("{child_uri}/.pagination.cache");`
      - Best-effort `let _ = remove_gio_dir_recursive_safe(&pag_cache_uri, 4);` (which returns `Ok(())` when absent).
  - Return `Ok(())`.

### Acceptance Tests (`src/storage.rs`, `src/sync/catalog.rs`)
- `src/storage.rs`:
  - `run_gio_remove_with_timeout` tested for missing-command / timeout / `NotFound` stderr classification (or mock helper test).
  - `prepare_writable_non_symlink` tested on regular files, missing files, symlinks (`PermissionDenied`), and helper unit tests for `is_chmod_unsupported` covering `ErrorKind::Unsupported` and Unix `EOPNOTSUPP`/`ENOSYS`/`EINVAL`.
- `src/sync/catalog.rs`:
  - Unit tests for GIO URI validation in `delete_book_file_safe` (must reject without spawning `gio`):
    - Non-ebook extension (`mtp://Kindle/documents/run.sh`) -> `InvalidInput`
    - Outside `allowed_root` (`mtp://Kindle/documents2/Book.kfx` under `Some("mtp://Kindle/documents")`) -> `PermissionDenied`
    - Raw and percent-encoded traversal (`mtp://Kindle/documents/../secret.kfx`, `mtp://Kindle/documents/%2e%2e/secret.kfx`, `mtp://Kindle/documents/foo%2fbar.kfx`) -> error
    - Unencoded query/fragment/backslash (`mtp://Kindle/documents/Book#1.kfx`, `mtp://Kindle/documents/Book?a=1.kfx`, `mtp://Kindle/documents\\Book.kfx`) -> `InvalidInput`

---

## P1-6: GIO URI Segment Percent-Encoding and Case-Preserving `.sdr` Lookup

### Location & Current Behavior
- **File:** [catalog.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L68-L167) (`scan_gio_uri_recursive`)
- **Current Bug:**
  1. Line 102 builds `let child_uri = format!("{}/{}", base_trimmed, name);` using the unencoded entry name. Any file or folder containing `#`, `?`, `%`, or spaces produces a malformed or mis-parsed GIO URI (truncating at `#` or `?`, corrupting `%`).
  2. Lines 113–124 extract `ext` and `file_stem` from `PathBuf::from(&child_uri)` instead of the raw filename `name`. Once `child_uri` is percent-encoded, extracting `file_stem` from `child_uri` would leak `%20` / `%23` into `title` and `.sdr` lookup.
  3. Line 86 uses `let mut dir_names_lower = HashSet::new();` and line 133 builds `sdr_uri = format!("{}/{}", base_trimmed, sdr_name)` with lowercase `".sdr"`. On MTP devices where the folder is `"Book.SDR"` or `"Book.Sdr"`, `gio list` on `"Book.sdr"` fails if case-sensitive, and unencoded spaces/special chars in `sdr_name` also break `gio list`.

### Required Design
1. **Add `encode_gio_uri_segment(segment: &str) -> Result<String, std::io::Error>` in `src/sync/catalog.rs`:**
   - Reject (`Err(io::Error::new(ErrorKind::InvalidInput, ...))`) if:
     - `segment.is_empty()`
     - `segment == "." || segment == ".."`
     - `segment.contains('/') || segment.contains('\\') || segment.contains('\0')`
   - Percent-encode every byte of `segment.as_bytes()` that is **not** RFC 3986 `unreserved` (`ALPHA / DIGIT / "-" / "." / "_" / "~"`):
     - Keep `b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~')` unencoded.
     - Encode all other bytes (including `' '`, `'#'`, `'?'`, `'%'`, `'&'`, `'+'`, non-ASCII UTF-8 bytes) as uppercase `%XX` hex (e.g., `write!(&mut out, "%{b:02X}")` or direct hex nibble push).
2. **Update `scan_gio_uri_recursive` in `src/sync/catalog.rs`:**
   - Replace `let mut dir_names_lower = HashSet::new();` with:
     ```rust
     let mut dir_names_by_lower: HashMap<String, String> = HashMap::new();
     ```
     and populate:
     ```rust
     if kind == GioEntryKind::Directory {
         dir_names_by_lower
             .entry(name.to_lowercase())
             .or_insert_with(|| name.clone());
     }
     ```
   - Skip hidden/dot entries (`if name.starts_with('.') { continue; }`) and encode `name`:
     ```rust
     let Ok(encoded_name) = encode_gio_uri_segment(&name) else {
         continue;
     };
     let child_uri = format!("{}/{}", base_trimmed, encoded_name);
     ```
   - For `GioEntryKind::Directory`:
     - Push unencoded `name` into `next_rel` (preserving human-readable author names for `derive_title_author_from_rel`) and recurse with `&child_uri`.
   - For `GioEntryKind::Regular`:
     - Extract `ext` and `file_stem` from `Path::new(&name)` (**not** from `child_path`), so `title`, `author`, and `sdr_lookup_key` use the raw unencoded filename!
     - Store `full_path: PathBuf::from(&child_uri)` (percent-encoded valid GIO URI).
     - Look up `.sdr` directory using `dir_names_by_lower`:
       ```rust
       let sdr_lower = format!("{}.sdr", file_stem).to_lowercase();
       let actual_sdr_name = dir_names_by_lower.get(&sdr_lower);
       let has_sdr = actual_sdr_name.is_some();
       let mut has_word_wise = false;
       if let Some(sdr_dir_name) = actual_sdr_name
           && let Ok(encoded_sdr) = encode_gio_uri_segment(sdr_dir_name)
       {
           let sdr_uri = format!("{}/{}", base_trimmed, encoded_sdr);
           if let Ok(sdr_listing) = crate::storage::run_gio_list_long_with_timeout(
               Path::new(&sdr_uri),
               Duration::from_secs(10),
           ) {
               ...
           }
       }
       ```

### Invariants & Edge Cases
- Special characters (`#`, `?`, `%`, spaces, Unicode) round-trip cleanly into valid GIO URIs in `KindleBookFile.full_path` while `KindleBookFile.name`, `title`, and `author` stay human-readable unencoded strings.
- `.SDR` / `.Sdr` / `.sdr` directory casing is preserved verbatim from `gio list` output via `dir_names_by_lower`.
- Path traversal / malformed segments (`""`, `.`, `..`, `a/b`, `a\b`, `\0`) are unconditionally rejected by `encode_gio_uri_segment`.

### Acceptance Tests (`src/sync/catalog.rs`)
- Unit tests for `encode_gio_uri_segment`:
  - Rejects `""`, `"."`, `".."`, `"foo/bar"`, `"foo\\bar"`, `"foo\0bar"`.
  - Leaves RFC 3986 unreserved characters untouched (`"Book_Name-1.2~test.kfx"`).
  - Encodes `"Book #1? 100% (v2).kfx"` -> `"Book%20%231%3F%20100%25%20%28v2%29.kfx"`.
- Unit test verifying `dir_names_by_lower` / helper resolves `"Book #1.SDR"` -> `"Book%20%231.SDR"` and `Path::new(&raw_name)` preserves unencoded stem/extension.

---

## P1-7: Windows `GetDriveTypeW` Root Normalization & `windows_eject_volume` Hardening

### Location & Current Behavior
- **File:** [device.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L293-L534) (Win32 FFI constants, `windows_volume_device_path`, `windows_eject_volume`), [device.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L844-L855) (`is_mounted_kindle_root` Windows branch), and [device.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L991-L1008) (`detect_device_info_with_override` Windows loop)
- **Current Bug:**
  1. `is_mounted_kindle_root` passes `path` raw to `GetDriveTypeW`. Win32 `GetDriveTypeW` requires a trailing backslash (`E:\`); paths like `"E:"`, `"E:/"`, `"E:\\documents"`, or `"\\\\?\\E:\\"` fail or return `DRIVE_NO_ROOT_DIR`.
  2. `windows_eject_volume` calls `CreateFileW` without user-friendly guidance on `ERROR_ACCESS_DENIED` (5), calls `FSCTL_LOCK_VOLUME` only once without retrying transient sharing/lock/access contention from Windows Search Indexer/Defender/Explorer, and does not send `IOCTL_STORAGE_MEDIA_REMOVAL` (`PreventMediaRemoval = FALSE`) before `IOCTL_STORAGE_EJECT_MEDIA`.

### Explicitly Out of Scope
- **Non-Goal:** Full native Windows WPD (Windows Portable Devices COM API) and macOS `libmtp` backends for MTP-only Kindles (e.g., 2024+ Scribe/Paperwhite/Colorsoft models when connected purely over MTP without UMS drive letters) are **explicitly out of scope** for this P1 bugfix pass.

### Required Design
1. **Add `windows_drive_root_for_api(path: &Path) -> String` in `src/sync/device.rs`:**
   - Annotated `#[cfg_attr(not(windows), allow(dead_code))] pub(crate) fn windows_drive_root_for_api(path: &Path) -> String` so it compiles and can be unit-tested on all platforms.
   - Normalization rules:
     - Convert `path.to_string_lossy()`.
     - Strip `\\?\` or `\\.\` prefix when followed by `<ASCII_ALPHA>:` (preserving UNC `\\?\UNC\...` -> `\\...\`).
     - If the normalized string starts with `<ASCII_ALPHA>:` (e.g., `"e:"`, `"E:\\"`, `"E:/"`, `"E:\\documents"`), return `format!("{}:\\", drive_ascii.to_ascii_uppercase())`.
     - Otherwise, normalize `/` to `\` and ensure a trailing `\` if non-empty.
   - Use `windows_drive_root_for_api(path)` in `is_mounted_kindle_root` (`#[cfg(windows)]`) before encoding UTF-16 for `GetDriveTypeW`, and use `windows_drive_root_for_api(&drive_path)` in `detect_device_info_with_override` (`#[cfg(windows)]`).
2. **Win32 Constants & Helpers in `src/sync/device.rs` (`#[cfg(windows)]`):**
   - Add constants:
     - `const IOCTL_STORAGE_MEDIA_REMOVAL: u32 = 0x002D_4804;`
     - `const ERROR_ACCESS_DENIED: u32 = 5;`
     - `const ERROR_SHARING_VIOLATION: u32 = 32;`
     - `const ERROR_LOCK_VIOLATION: u32 = 33;`
   - Add pure helper `#[cfg_attr(not(windows), allow(dead_code))] pub(crate) fn is_transient_windows_lock_error(code: u32) -> bool` returning `matches!(code, 5 | 32 | 33)` (`ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION`).
3. **Harden `windows_eject_volume(root: &Path) -> Result<(), SyncError>`:**
   - **`CreateFileW` `ERROR_ACCESS_DENIED` guidance:**
     - On invalid handle, read `GetLastError()`.
     - If `code == ERROR_ACCESS_DENIED`, return `SyncError::Io(io::Error::new(ErrorKind::PermissionDenied, format!("CreateFileW failed for {} (Win32 error 5: Access Denied). Close any Explorer windows, terminal sessions, or programs accessing the Kindle drive, or run as Administrator / use Windows 'Safely Remove Hardware'.", volume_path)))`.
     - Otherwise preserve `windows_last_error_for_code("CreateFileW", &volume_path, code)`.
   - **`FSCTL_LOCK_VOLUME` bounded retry loop:**
     - Retry `FSCTL_LOCK_VOLUME` up to `MAX_LOCK_ATTEMPTS = 10` with `100 ms` sleep between attempts (`~1 s` max) whenever `DeviceIoControl` returns `0` and `is_transient_windows_lock_error(code)` is `true`.
     - If retries exhaust on a transient lock error, return `SyncError::Io(io::Error::new(os_err.kind(), format!("FSCTL_LOCK_VOLUME failed for {} after {} attempts (Win32 error {}: {}). Another application (Windows Explorer, Search Indexer, or antivirus) is still holding open files on the Kindle volume.", volume_path, MAX_LOCK_ATTEMPTS, code, os_err)))`.
     - On any non-transient error code, fail immediately without sleeping.
   - **`IOCTL_STORAGE_MEDIA_REMOVAL` before `IOCTL_STORAGE_EJECT_MEDIA`:**
     - After `FSCTL_DISMOUNT_VOLUME` succeeds, construct `#[repr(C)] struct PreventMediaRemoval { prevent_media_removal: u8 }` initialized to `0` (`FALSE`).
     - Call `DeviceIoControl(guard.handle, IOCTL_STORAGE_MEDIA_REMOVAL, &raw const pmr as *const c_void, core::mem::size_of::<PreventMediaRemoval>() as u32, core::ptr::null_mut(), 0, &mut bytes_returned, core::ptr::null_mut())`.
     - If it returns `0`, read `GetLastError()`: ignore `ERROR_INVALID_FUNCTION` (1) and `ERROR_NOT_SUPPORTED` (50); for any other code log a warning via `eprintln!` and proceed to `IOCTL_STORAGE_EJECT_MEDIA`.

### Invariants & Edge Cases
- `VolumeGuard::drop` still runs `FSCTL_UNLOCK_VOLUME` (when `guard.locked == true`) and `CloseHandle` on all early error returns.
- `FSCTL_LOCK_VOLUME` retry loop runs inside `DEVICE_SYNC_LOCK` (held by `eject_device`) and is bounded to ~1s max so it cannot hang the UI indefinitely.
- All `unsafe` Win32 calls remain accompanied by accurate `// SAFETY:` comments.

### Acceptance Tests (`src/sync/device.rs`)
- Cross-platform unit tests for `windows_drive_root_for_api`:
  - `"e:"` -> `"E:\\"`, `"E:\\"` -> `"E:\\"`, `"E:/"` -> `"E:\\"`, `"E:\\documents\\book.kfx"` -> `"E:\\"`, `r"\\?\e:\"` -> `"E:\\"`, `r"\\.\E:"` -> `"E:\\"`, `r"\\server\share"` -> `r"\\server\share\"`.
- Cross-platform unit tests for `is_transient_windows_lock_error` (`5`, `32`, `33` -> `true`; `1`, `2`, `50` -> `false`).

---

## P1-8: Eliminate Synchronous `canonicalize` & `.exists()` Syscalls on the GPUI Main UI Thread

### Location & Current Behavior
- **Files:**
  - [state.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L222-L234) (`LocalEpubItem`), [state.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L712-L743) (`collect_incoming_epub_paths`), [state.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L1045-L1057) (`scan_local_epub_directory_with_progress`)
  - [folder_browser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/folder_browser.rs#L812-L885) (`render_epub_card`)
  - [mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/mod.rs#L29-L33) (`DropJob`), [mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/mod.rs#L92) (`active_conversion_paths`)
  - [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L92-L94) (`normalize_conversion_path`), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L542-L545) (`apply_conversion_outcome`), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L819-L913) (`apply_device_delete_success`, `delete_file`), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1265-L1337) (`try_prepare_batch_run`), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1562-L1790) (`try_prepare_single_convert`, `convert_single_epub`, `handle_incoming_path`, `process_epub_file`, `enqueue_drop_jobs_state`)
- **Current Bug:**
  1. `normalize_conversion_path` calls `std::fs::canonicalize` synchronously on the GPUI main UI thread in `try_prepare_batch_run` (twice per selected item), `try_prepare_single_convert`, `enqueue_drop_jobs_state`, and `apply_conversion_outcome`.
  2. `apply_device_delete_success` calls `item.path.with_extension("kfx").exists()` synchronously on the GPUI main UI thread for every matching `OnDevice` item in `self.folder_state.items`.

### Required Design

1. **Precompute `canonical_path` in `LocalEpubItem` (`src/ui/state.rs`):**
   - Add `pub canonical_path: PathBuf` to `LocalEpubItem`.
   - Add helper `pub fn canonicalize_path_fallback(path: &Path) -> PathBuf`:
     `std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())` (called **only** on background threads and test fixtures).
   - In `scan_local_epub_directory_with_progress` (off-thread worker), compute `let canonical_path = canonicalize_path_fallback(&path);` and store it in `LocalEpubItem`.

2. **Precompute `canonical_path` in `collect_incoming_epub_paths` (`src/ui/state.rs`):**
   - Define:
     ```rust
     #[derive(Debug, Clone, PartialEq, Eq)]
     pub struct IncomingEpubPath {
         pub path: PathBuf,
         pub canonical_path: PathBuf,
         pub size_str: String,
     }
     ```
   - Update `pub fn collect_incoming_epub_paths(path: &Path) -> Vec<IncomingEpubPath>` (executed off-thread in `handle_incoming_path` via `cx.background_executor()`) to compute `canonical_path: canonicalize_path_fallback(&p)` alongside `size_str`.

3. **Pass `canonical_path` from `folder_browser.rs` and track `active_canonical_by_raw` in `KindleStudio` (`src/ui/app/mod.rs`, `src/ui/app/folder_browser.rs`, `src/ui/app/actions.rs`):**
   - In `src/ui/app/mod.rs`:
     - Add `pub(super) active_canonical_by_raw: HashMap<PathBuf, PathBuf>` to `KindleStudio` (initialized empty in `new_unconnected` / `new_for_test`).
   - In `src/ui/app/folder_browser.rs`:
     - In `render_epub_card` (lines 818, 880), clone `let item_canon = item.canonical_path.clone();` and pass `item_canon.clone()` to `this.convert_single_epub(p.clone(), item_canon.clone(), false, cx);`.
   - In `src/ui/app/actions.rs`:
     - **Remove/forbid UI-thread `normalize_conversion_path` calls:**
       - `try_prepare_batch_run`: read `(i.path.clone(), i.canonical_path.clone(), i.file_size_str.clone())` directly; use `item.canonical_path` at lines 1265 and 1329; insert `raw_path -> canonical_path` into `self.active_canonical_by_raw` alongside `self.active_conversion_paths.insert(norm)` (using `or_insert` so duplicates never clobber).
       - `try_prepare_single_convert(&mut self, path: &Path, canonical_path: Option<&Path>, sync_to_kindle: bool)`: resolve `norm` from `canonical_path`, else from `self.folder_state.items.iter().find(|i| i.path == path).map(|i| i.canonical_path.clone())`, else `path.to_path_buf()` — **zero `std::fs::canonicalize`**. Return `(run_settings, norm, size_opt)`.
       - `convert_single_epub(&mut self, path: PathBuf, canonical_path: PathBuf, sync_to_kindle: bool, cx: &mut Context<Self>)`: pass `(path, canonical_path, size_opt)` into `enqueue_drop_epub_jobs`.
       - `enqueue_drop_jobs_state(&mut self, items: Vec<(PathBuf, PathBuf, Option<String>)>, run_settings: ConversionSettings)` (or `PendingDropItem` struct): use the precomputed `canonical_path` directly instead of `normalize_conversion_path(&path)`, inserting into `self.active_conversion_paths` and `self.active_canonical_by_raw`.
       - `handle_incoming_path`: maps `IncomingEpubPath` from `collect_incoming_epub_paths` directly to `(entry.path, entry.canonical_path, Some(entry.size_str))` and calls `enqueue_drop_epub_jobs`.
       - `process_epub_file`: delegate to `self.handle_incoming_path(path, cx)` (or compute `canonical_path` on `cx.background_executor()`) so no code path calls `canonicalize` on the UI thread.
       - `apply_conversion_outcome`: look up `let norm = self.active_canonical_by_raw.remove(target_path).unwrap_or_else(|| target_path.to_path_buf());` and call `self.active_conversion_paths.remove(&norm);` — **zero `std::fs::canonicalize`**.

4. **Precompute local `.kfx` existence off-thread before `apply_device_delete_success` (`src/ui/app/actions.rs`):**
   - Extract a pure helper:
     ```rust
     pub(super) fn item_matches_deleted_kfx_stem(
         item: &LocalEpubItem,
         deleted_stem_lower: &str,
         deleted_sanitized_lower: &str,
     ) -> bool
     ```
     containing lines 838–847 with zero I/O.
   - In `delete_file` (before spawning onto `background_executor`):
     - Collect `candidate_kfx_paths: Vec<PathBuf>` for every `item` in `self.folder_state.items` where `item.status == LocalEpubStatus::OnDevice` and `item_matches_deleted_kfx_stem(...)` is `true`, pushing `item.path.with_extension("kfx")`.
   - Inside `cx.background_executor().spawn(async move { ... })`:
     - After `delete_device_file` and `detect_kindle_device()`, compute:
       ```rust
       let existing_local_kfx: HashSet<PathBuf> = candidate_kfx_paths
           .into_iter()
           .filter(|kfx_path| kfx_path.exists())
           .collect();
       ```
   - Update signature of `apply_device_delete_success`:
     ```rust
     pub(super) fn apply_device_delete_success(
         &mut self,
         target_path: &Path,
         display_name: &str,
         new_device: DeviceStatus,
         existing_local_kfx: &HashSet<PathBuf>,
     )
     ```
   - Inside `apply_device_delete_success`, replace `item.path.with_extension("kfx").exists()` with `existing_local_kfx.contains(&item.path.with_extension("kfx"))`.

### Invariants & Edge Cases
- **Zero Synchronous UI-Thread Filesystem Syscalls:** No call to `std::fs::canonicalize`, `.exists()`, `is_file()`, `is_dir()`, or `metadata()` occurs on the GPUI main UI thread across `src/ui/app/`.
- **Symlink Deduplication Preserved:** Because `canonical_path` is precomputed off-thread via `std::fs::canonicalize` in both `scan_local_epub_directory_with_progress` and `collect_incoming_epub_paths`, batch/drop/single-convert deduplication across symlinked paths remains identical.
- **`active_canonical_by_raw` Cleanup:** Every code path inserting into `active_conversion_paths` also records `raw_path -> canonical_path` in `active_canonical_by_raw`, and `apply_conversion_outcome` removes both on `Finished`, `Failed`, or `Cancelled` (including `ActiveTaskGuard` and `DropJobGuard` drops).

### Acceptance Tests (`src/ui/state.rs`, `src/ui/app/actions.rs`)
- Update all `LocalEpubItem` test literals (`state.rs` and `actions.rs` `dummy_item`) and `collect_incoming_epub_paths` / `try_prepare_single_convert` / `enqueue_drop_jobs_state` / `apply_device_delete_success` test callers.
- Verify `test_collect_incoming_epub_paths_and_scan_skip_symlinks` asserts `canonical_path` is precomputed accurately.
- Verify `test_duplicate_inflight_path_deduplicated_across_batch_and_drop` passes including symlinked-path deduplication across `try_prepare_batch_run`, `enqueue_drop_jobs_state`, `try_prepare_single_convert`, and `apply_conversion_outcome`.
- Verify `apply_device_delete_success` test (`actions.rs:3631, 3645`) transitions `OnDevice -> ConvertedLocal` when `existing_local_kfx` contains the `.kfx` path and `OnDevice -> Unconverted` when absent.
- Static verification: `grep -rn -E "canonicalize|\.exists\(\)" src/ui/app/` returns zero matches on any UI-thread handler/render path.

---

## Cross-Cutting Verification Plan

After implementation, the verification suite must run and pass cleanly:
1. `cargo test` (default CLI + library tests across `dictionary`, `packager`, `storage`, `sync`).
2. `cargo test --features gui` (all UI state and GPUI action unit tests).
3. `cargo clippy --all-targets --features gui -- -D warnings` (zero Clippy warnings).
4. `cargo check --bin kfx-conv` and `cargo check --bin kfx-studio --features gui`.
