# Stage 2 Specification: Criterion Benchmarks & Hot-Path Optimizations

**Status:** Phase 1 Specification (awaiting approval before Phase 2 implementation)  
**Target File:** `docs/spec-benchmarks-and-hotpath-opt.md`  
**Toolchain Baseline:** `rustc 1.100.1 (20ddd0171 2026-11-25)`, Rust `edition = "2024"`, workspace members `[".", "wasm"]`  
**Baseline Commit:** `1baf7c2` (696 tests passing across Stage 1 property tests and existing suites)

---

## 1. Context, Goals & Non-Goals

### Context

Stage 1 (`caceb2c`, `1baf7c2`) hardened core invariants across Ion, EPUB, Word Wise, and storage with property-based tests. A targeted read-only performance audit of the conversion pipeline identified high-frequency heap allocations and redundant scans inside five hot paths:

1. **Word Wise lookup & priority pacing** (`src/enhancements/dictionary.rs`, `src/enhancements/word_wise.rs`)
2. **XHTML parser tag lowercasing, stack cloning, & repeated attribute scans** (`src/epub/xhtml/parser.rs`)
3. **Packager style/footnote handling, CSS comment stripping/property parsing, & Ion size calculation** (`src/packager/storylines.rs`, `src/packager/styles.rs`, `src/css.rs`, `src/ion.rs`)
4. **Media decoding** (`src/media.rs`, `src/packager/resources.rs` — **safety-critical, deferred**)
5. **IR helpers** (`src/ir.rs`, `src/packager/metadata.rs` — **low ROI, deferred**)

Before changing any hot-path code, Stage 2 establishes a reproducible `criterion` benchmark baseline so every optimization is empirically justified (kept only if it yields a measurable speedup with zero regressions).

### Goals

- Add a minimal, zero-runtime-impact `criterion` benchmark harness in `benches/pipeline_bench.rs` covering 5 deterministic synthetic workloads.
- Achieve **measurable 1.3×–10× speedups on targeted hot paths** (primarily eliminating per-word/per-tag/per-span heap allocations and redundant linear scans) while staying within a realistic end-to-end gain (proportional to how much of the pipeline those hot paths occupy — **not** fictional 100× end-to-end claims).
- Use **zero `unsafe` code** anywhere.
- Preserve **100% deterministic, byte-identical KFX, Ion, and WWK1 output**, exact error handling, and all safety/fallback guarantees from `34fc9f6` and `17d4bf7`.
- Keep zero changes to `wasm/` (`wasm/Cargo.toml`, `wasm/src/*`) and zero new dependencies in `[dependencies]` or `--no-default-features` builds.
- Keep all existing public entry points intact with **no visibility widening**.

### Non-Goals

- No algorithmic rewrites of `KfxPackager` layout, `KfxContainer` format, or `WordWiseBuilder` selection semantics.
- No `unsafe` optimizations (no SIMD intrinsics, raw pointer slicing, or `from_utf8_unchecked`).
- No bypassing safety validation in `CoverOptimizer::optimize_content_image` or `KfxPreflightValidator` (see Section 2, `ADR-003` Deferred Items).
- No changes to `.github/workflows/*`, `wasm/*`, CLI flags, GUI code, or runtime feature flags.
- No external fixture downloads, corpus files, or non-deterministic inputs in benchmarks.

---

## 2. Architecture Decisions

### ADR-001: Minimal `criterion` Harness & Baseline Workflow

**Decision:** Add `criterion` exclusively under root `[dev-dependencies]` with minimal features and wire a single harness-free bench target:

```toml
[dev-dependencies]
proptest = { version = "1.6", default-features = false, features = ["std"] }
criterion = { version = "0.5", default-features = false, features = ["cargo_bench_support"] }

[[bench]]
name = "pipeline_bench"
harness = false
```

*(Phase 2 Note: Verify compatibility of `criterion = "0.5"` — or the latest compatible minor/patch release — with `rustc 1.100.1` and `edition = "2024"`. Keep `default-features = false` and avoid `plotters`, `html_reports`, `rayon`, `csv_output`, and `async_*` features to minimize compile time and supply-chain surface.)*

**Why:**
- `[dev-dependencies]` are completely excluded from `kfx-converter` library/binary builds, `--no-default-features`, `--features cli`, `--features gui --bin kfx-studio`, and `wasm/` (`wasm/Cargo.toml` depends only on `kfx-converter = { path = "..", default-features = false }`).
- `cargo_bench_support` enables `cargo bench -- --save-baseline before` and `cargo bench -- --baseline before` comparisons without pulling heavy plotting crates.
- A single `benches/pipeline_bench.rs` file avoids sprawling bench boilerplate while keeping all 5 groups cleanly separated via `criterion_group!`.

**Trade-offs:**
- No generated HTML charts/SVG plots (plain terminal statistical comparison with confidence intervals and % delta). Acceptable and preferred for lean, repeatable local engineering checks.
- Note on `wasm32`: The Word Wise benchmark group is gated with `#[cfg(not(target_arch = "wasm32"))]` because `src/enhancements/mod.rs` gates `dictionary` and `word_wise` with `#[cfg(not(target_arch = "wasm32"))]`.

**Workflow:**
1. Add `criterion` + `benches/pipeline_bench.rs` **before** editing any `src/` file.
2. Capture baseline: `cargo bench --bench pipeline_bench -- --save-baseline before`
3. Apply Batch 1 optimizations (OPT-1, OPT-2, OPT-3) one logical unit at a time (or isolated commits/diffs), re-running targeted groups and then the full suite with `--baseline before`.
4. **Keep/revert rule:** Any individual OPT that fails to produce a statistically meaningful improvement on its target benchmark (or causes a measurable regression on another benchmark) MUST be reverted before finalizing Phase 2.

---

### ADR-002: Deterministic Synthetic Benchmark Workloads (`benches/pipeline_bench.rs`)

**Decision:** Construct all inputs purely in memory from deterministic seeded generators (no filesystem I/O, no wall-clock randomness, no external copyrighted books). Configure Criterion groups with `sample_size(20..=50)`, short warm-up (~1–2s), and short measurement times (~3–5s per bench) so the complete suite finishes in **~60–120 seconds locally**.

All 5 workloads use existing public entry points with zero visibility widening:

| # | Benchmark Group / ID | Public Entry Points Exercised | Synthetic Workload Design | Suggested Criterion Config |
|---|---|---|---|---|
| 1 | `epub_to_kfx_e2e` | `EpubReader::read_from_bytes_with_warnings` → `BookIR::normalize` → `KfxPackager::new_with_content_type` → `KfxPackager::package` (into `Cursor<Vec<u8>>`) | In-memory ZIP EPUB (built once outside `b.iter()` using `zip::ZipWriter`): OPF + nav TOC + 1 stylesheet + 12 XHTML chapters (~15–20 KB prose each, ~200 KB total), rich mix of `p`, `h1`/`h2`, `em`/`strong`/`sup`/`sub`/`code`, internal links, and a few simple `table`/`ul` blocks. No raster images so timing isolates text/CSS/XHTML/IR/Ion/packager CPU rather than JPEG codec cost. | `sample_size(20)`, `warm_up_time(1s)`, `measurement_time(4s)` |
| 2 | `css_and_xhtml_parse` | `CssStylesheet::new` + `CssStylesheet::add_css` + `EpubReader::parse_xhtml_with_css` | Two sub-benches: (a) `add_css` on a ~25 KB stylesheet with ~250 rules (mix of comment-free CSS and CSS with `/* ... */` blocks, mixed-case property names, `!important`, media blocks); (b) `parse_xhtml_with_css` on a ~60 KB XHTML chapter with ~400 `<p class="..." style="...">` elements, inline `<em>`/`<strong>`/`<span>`/`<a>`, ruby, and nested `<div>`/`<section>` tags, reusing a pre-parsed `CssStylesheet` and `href_to_id: HashMap<String, String>`. | `sample_size(40)`, `warm_up_time(1s)`, `measurement_time(3s)` |
| 3 | `ion_roundtrip` | `IonWriter::new` / `write_value` + `IonReader::new` / `decode_all` | Realistic KFX-like `IonValue` tree (~200 nested `Struct`/`List`/`Annotated` nodes containing `Symbol`, `Int`, `String`, `Bool`, `Float`, and `Decimal` values like `"1.25"`, `"0.00"`, `"-12.500"`). Separate sub-benches for `encode` and `decode` (using pre-encoded bytes for decode) plus combined `roundtrip` so `IonWriter` gains are not masked by `IonReader`. | `sample_size(50)`, `warm_up_time(1s)`, `measurement_time(3s)` |
| 4 | `packager_and_validator` | `KfxPackager::new_with_content_type` + `KfxPackager::package` + `KfxPreflightValidator::new(&packager.entities, None).validate` | Pre-built normalized `BookIR` (cloned or borrowed immutably for packaging; `KfxPackager::entities` is already `pub`). Sub-bench (a): `package` into `Cursor<Vec<u8>>` (which internally calls `validate_container()` with `Some(&symbols)` at `src/packager/core.rs:216-218`). Sub-bench (b): standalone `KfxPreflightValidator::new(&entities, None).validate()` on the produced entities (kept as a baseline safety-cost gauge; validator itself is NOT weakened). | `sample_size(25)`, `warm_up_time(1s)`, `measurement_time(3s)` |
| 5 | `word_wise_scan_and_pace` (`#[cfg(not(target_arch = "wasm32"))]`) | `LemmaDictionary::from_entries` + `WordWiseBuilder::new` / `with_pacing` / `generate_from_book_with_dictionary` (+ optional standalone `filter_candidates_priority_paced`) | Synthetic `LemmaDictionary` (~5,000 realistic English lemmas covering inflected `-ies`/`-es`/`-s`/`-ied`/`-ed`/`-ing`/`-ily`/`-ly`/`-ier`/`-iest` probes, acronyms, common stopwords, and misses) + multi-chapter `BookIR` (~120 KB English prose with headings, quotes, possessives, abbreviations like `Mr.`/`Dr.`, hyphenated compounds, and non-ASCII curly apostrophes `’`). Sub-bench (a): full `generate_from_book_with_dictionary` with default `WordWisePacingConfig` (5-tier cumulative window caps `[2, 3, 5, 9, 14]`). Sub-bench (b): `filter_candidates_priority_paced` on ~3,000 pre-built `WordWiseGloss` candidates to isolate OPT-1c pacing speedup. | `sample_size(25)`, `warm_up_time(1s)`, `measurement_time(4s)` |

**Why:**
- Workloads 2, 3, and 5 isolate the exact hot paths targeted by OPT-1..OPT-3 with low noise.
- Workloads 1 and 4 validate real end-to-end pipeline impact and guard against regressions across interactions.
- Using `criterion::black_box` on all inputs and outputs prevents dead-code elimination by LLVM.
- `WordWiseBuilder::generate_from_book_with_dictionary` skips `block.plain_text()` only when `skip_headings == true` (the default); including headings in workload 5 exercises that branch truthfully.
- `benches/pipeline_bench.rs` builds its synthetic `BookIR` with zero footnotes (exercising OPT-3a fast-return) **and** can include a variant or rely on workload 1's links to exercise footnote lookup without changing packaging output.

**Alternative Considered:** Benchmarking real EPUB files checked into the repo. Rejected due to copyright/size bloat, CI portability, and non-uniformity.

**Note on Benchmark Compilation:** `criterion` benchmarks run on native targets only; verify `cargo test --bench pipeline_bench --no-run` or `cargo check --benches` if needed, and run `cargo bench` on the native host.

---

### ADR-003: Prioritized, Surgical, Zero-`unsafe` Hot-Path Optimizations (Batch 1)

Every change below is minimal, self-contained, zero-`unsafe`, and semantics-preserving. All exact line references are grounded in commit `1baf7c2`.

#### OPT-1: Word Wise Dictionary Lookup, Scanner, & Pacing (`src/enhancements/dictionary.rs`, `src/enhancements/word_wise.rs`)

**Observed Hot Spots:**
- **OPT-1a (`src/enhancements/dictionary.rs:708-984`, `LemmaDictionary::lookup_with_context`):**
  - Line 733 unconditionally allocates `let mut clean = raw_base.to_lowercase();` for **every** word token in the book (even short words, stopwords, and direct hits).
  - Line 735 allocates a second `String` via `clean.replace('’', "'")` whenever a curly apostrophe is present.
  - Lines 777, 783, 805, 811, 837, 853, 906, 939, 953, and 974 allocate temporary `String`s via `format!("{stem}ie")`, `format!("{stem}y")`, `format!("{stem}e")` on every suffix probe — often multiple heap allocations per word miss.
- **OPT-1b (`src/enhancements/word_wise.rs:134-164`, `487-551`, `676-679`):**
  - Line 146 (`is_non_sentence_ending_dot_token`): allocates `trimmed.to_ascii_lowercase()` on every `.` following a word token.
  - Lines 509, 514, 546 (`flush_scanned_word`): recomputes `crate::ir::str_utf16_len(...)` even though `scan_text_for_glosses` already advances `char_idx` by `ch.len_utf16()` for every character pushed into `word_str`.
  - Lines 676-679 (`generate_from_book_with_dictionary`): calls `block.plain_text()` (allocating a `String`) for skipped `Block::Heading` when `self.pacing.skip_headings == true`, solely to compute `str_utf16_len(&text).max(1)`.
- **OPT-1c (`src/enhancements/word_wise.rs:78-120`, `421-432`):**
  - For default `max_glosses_per_window_by_tier = Some([2, 3, 5, 9, 14])`, lines 422-432 loop `for tier in cand.gloss.difficulty..=max_tier` and call `exceeds_window_quota` up to **5 times per candidate**. Each call re-queries `selected.range(window_start..=window_end)`, clears/repopulates `window_buf`, and runs a two-pointer sweep!

**Proposed Design:**
- **OPT-1a:**
  - Introduce a tiny stack buffer for ASCII normalization (`const STACK_CAP: usize = 64;`), e.g.:
    - Fast path: if `raw_base.is_ascii()` and `raw_base.len() <= STACK_CAP`, write `b.to_ascii_lowercase()` into `[u8; STACK_CAP]` and view as `&str` via `std::str::from_utf8` (zero `unsafe`! — or check `b.is_ascii()` which guarantees valid UTF-8, wait: `std::str::from_utf8(&buf[..len]).unwrap()` is safe, zero-cost, and optimized cleanly by LLVM without `unsafe`!).
    - Also handle `'’'` (`\u{2019}`, bytes `[0xE2, 0x80, 0x99]`) replacement in the same single pass into the stack buffer when total output fits in `STACK_CAP` (Wait: only if all other bytes are ASCII; for any non-ASCII code point other than `'’'`, fall back cleanly to `raw_base.to_lowercase()` + optional `replace('’', "'")`).
    - Early-length check: check `raw_base` length when safe (careful: non-ASCII lowercasing can change byte length, so run `min_word_len` after normalization as today — the ASCII fast path already avoids heap allocation completely!).
  - Replace all `format!("{stem}<suffix>")` probes with a helper writing into a single reusable `stem_buf: [u8; 64]` (falling back to a `String` only if `stem.len() + suffix.len() > 64`). Because `stem` and `suffix` are valid UTF-8 (`"ie"`, `"y"`, `"e"` are ASCII), copying bytes and calling `std::str::from_utf8(&stem_buf[..n]).unwrap()` is 100% safe and zero-allocation.
  - Note: Keep `probe_stem` logic, suffix ordering, `CommonStop` short-circuiting, `acronyms`, `title_case`, and `VOCAB_MAP` precedence **100% identical**.
  - Check `raw_base.to_lowercase()` vs ASCII fast path: for all ASCII bytes `A..=Z`, `to_ascii_lowercase()` is mathematically identical to `char::to_lowercase()`.
- **OPT-1b:**
  - Replace `trimmed.to_ascii_lowercase().as_str()` in `is_non_sentence_ending_dot_token` with `eq_ignore_ascii_case` against the 16 static abbreviation literals (zero allocation).
  - Track `word_utf16_len: usize` (and trailing hyphen count or `char_idx - start_c`) in `scan_text_for_glosses` so `flush_scanned_word` avoids calling `str_utf16_len(trimmed_word)` on non-hyphenated words (the 99% case). Keep exact `trimmed_word = word_str.trim_end_matches('-')` semantics: each stripped `'-'` subtracts `1` from `word_utf16_len`. For hyphenated words that fall back to `.split('-')`, the existing per-part loop remains exact.
  - Add a zero-allocation `fn block_utf16_len(block: &crate::ir::Block) -> usize` helper (or `spans.iter().map(|s| str_utf16_len(&s.text)).sum()`) used in the `Block::Heading { .. } if self.pacing.skip_headings` arm (`word_wise.rs:676-679`). Verify equivalence with `str_utf16_len(&block.plain_text())`: for `Block::Heading { spans, .. }`, `plain_text()` simply concatenates `span.text`, so the sum of `str_utf16_len(&s.text)` is mathematically identical!
- **OPT-1c:**
  - Fuse the multi-tier sliding-window check in `filter_raw_candidates_priority_paced` into a **single** `selected.range(window_start..=window_end)` pass:
    - Collect `(pos: usize, difficulty: u8)` into a reusable `window_buf: Vec<(usize, u8)>` (inserting `(start, cand.gloss.difficulty)` in sorted order, just like today).
    - Compute a quick early-reject for zero quota (`tier_caps[(tier - 1) as usize] == 0` for any `tier in cand.gloss.difficulty..=max_tier`).
    - Maintain **5** independent left pointers `left: [usize; 5]` and **5** cumulative counts `counts: [usize; 5]` as `right` sweeps `0..window_buf.len()` **once**:
      - On entering `window_buf[right] = (r_pos, r_diff)`: for each `t` in `(r_diff.saturating_sub(1)..max_tier)` increment `counts[t]`.
      - For each active tier `t` in `(start_tier..max_tier)`: advance `left[t]` while `window_buf[right].0.saturating_sub(window_buf[left[t]].0) >= window_size` (decrementing `counts[t]` only when `window_buf[left[t]].1 <= t + 1`, OR simpler & strictly equivalent: track `tier_counts[t]` for items in `[left[t]..=right]` where `diff <= t + 1`, wait — even simpler and 100% bug-proof: maintain a single `left` pointer for the window `[left..=right]`!).
      - **Proof of single-`left`-pointer equivalence:** Every tier check asks: "Does there exist any contiguous sub-window `[L..=R]` of width `< window_size` containing more than `quota[t]` elements with `difficulty <= t + 1`?" Because all elements with `difficulty <= t + 1` are a subsequence of `window_buf`, expanding `R` across all elements and advancing a **single** `left` while `window_buf[R].0.saturating_sub(window_buf[left].0) >= window_size` checks the exact maximal window `[left..=R]` ending at `R`! Every time `window_buf[R]` enters, add `1` to `counts[t]` for all `t` in `(r_diff - 1)..max_tier`. Every time `window_buf[left]` exits, subtract `1` from `counts[t]` for all `t` in `(l_diff - 1)..max_tier`. Then check if any `t` in `start_tier..max_tier` has `counts[t] > tier_caps[t]`.
      - Wait — verify edge case: could an element with `difficulty > t + 1` at `R` change the check? No: counts only change for `t >= diff - 1`, and checking `counts[t] > tier_caps[t]` is monotonic in window inclusion (adding non-matching elements never increases `counts[t]`, and `left` is the exact earliest index in `window_buf` within `window_size` of `window_buf[R].0`). So at every `R`, `counts[t]` equals the **exact** count of items in `window_buf[0..=R]` with `pos > window_buf[R].0 - window_size` and `diff <= t + 1`!
      - This reduces up to **5** BTreeMap range scans + **5** `Vec` fills + **5** sweeps to **1** BTreeMap range scan + **1** `Vec` fill + **1** sweep.
    - Keep `exceeds_window_quota` for the flat `None` fallback (or share a tiny helper). Check `cand.gloss.difficulty` is guaranteed `1..=max_tier` (filtered at line 333-334).

**Expected ROI:** High (typically **2×–6×** on `word_wise_scan_and_pace`).  
**Risk:** Very low; Stage 1 property tests + existing `word_wise_tests.rs` + dictionary unit tests strictly verify exact lookup and pacing equivalence.

---

#### OPT-2: XHTML Parser Tag Normalization & Attribute Scans (`src/epub/xhtml/parser.rs`)

**Observed Hot Spots:**
- Lines 922 (`handle_void_or_empty`), 1335 (`handle_start`), 2305 (`handle_end`): `let tag_lc = e.local_name().as_ref().to_ascii_lowercase();` allocates a `String` on **every** open, close, and void/empty XHTML tag.
- Lines 1342, 1348, 1355, 1357, 1363, 1367, 1372 (`handle_start`): `local_bytes.to_vec()` allocates a heap `Vec<u8>` on every stack push (ignore, footnote wrapper, footnote, backlink stacks).
- Repeated `e.attributes()` scans on elements — up to **5–6 passes** on `<p>`:
  1. `is_non_body_nav` (line 1340)
  2. `classify_footnote_element` (line 1352)
  3. `Self::extract_id_attr` (line 1380)
  4. `self.element_style_tokens` (line 2036, calls `e.attributes()` at line 202)
  5. `self.element_first_letter_tokens` (line 2043, calls `e.attributes()` at line 233)
  6. `<p>` attribute loop (lines 2051-2089)

**Proposed Design:**
- **OPT-2a (Stack tag-lowercasing buffer):** Add a small inline helper:
  ```rust
  enum TagBuf<'a> {
      Stack([u8; 32], usize),
      Borrowed(&'a [u8]),
      Heap(Vec<u8>),
  }
  ```
  Wait — even simpler (less abstraction): write a helper `fn lower_tag_bytes<'a>(raw: &'a [u8], stack: &'a mut [u8; 32], heap: &'a mut Option<Vec<u8>>) -> &'a [u8]` (or `Cow<'a, [u8]>`):
  - Fast path 1: if `!raw.iter().any(|b| b.is_ascii_uppercase())`, return `raw` directly (zero copy, zero write — 99%+ of XHTML tags are already lowercase!).
  - Fast path 2: if `raw.len() <= 32`, copy lowercased bytes into `stack` and return `&stack[..raw.len()]` (zero heap allocation).
  - Fallback: allocate `Vec<u8>` with `to_ascii_lowercase()`.
  This eliminates virtually **100%** of `tag_lc` heap allocations across `handle_start`, `handle_end`, and `handle_void_or_empty` with ~15 lines of crystal-clear, safe Rust.
- **OPT-2b (Zero-alloc stack tag matching where safe):**
  - On `handle_end`, `pop_matching(|t| t.as_slice() == local_bytes)` continues to work cleanly; no change needed to `ignore_stack`/`footnote_stack` types unless profiling shows `to_vec()` is dominant.
  - **Minimal Option (preferred):** Keep stack element types unchanged unless needed — OR if `local_bytes` is pushed frequently in nested footnotes/ignored tags, swap `Vec<u8>` for a tiny `TagKey` (`enum TagKey { Inline(u8, [u8; 16]), Heap(Vec<u8>) }` or `smallvec`? No new dependency!). Only do `TagKey` if benchmark data shows `to_vec()` is significant; otherwise avoid extra abstraction.
- **OPT-2c (Fuse `element_style_tokens` + `element_first_letter_tokens` + `<p>` attr pass):**
  - Inside `handle_start` for `<p>` (lines 2035-2089), scan `e.attributes()` **once** to extract `(class_attr, inline_style, align_attr)` and pass the already-decoded `Option<&str>` values into `element_style_tokens_from_attrs` / `element_first_letter_tokens_from_attrs` (keeping `element_style_tokens` untouched for any other caller, or replacing cleanly if all callers are local).
  - Avoid redundant `unescape_attr_value(&attr)` allocations when the same `class` attribute is read 3 times on every `<p>` tag!
  - Note: Preserve exact attribute-override semantics (if duplicate `class`/`style`/`align` attributes exist, keep the exact last-wins or first-wins behavior of the current loops — verify `class_attr` at line 204 is last-wins, line 235 is first-wins; handle carefully so malformed duplicate-attr XHTML produces byte-identical output!).

**Expected ROI:** Moderate-to-high (**1.5×–4×** on `css_and_xhtml_parse` XHTML sub-bench).  
**Risk:** Low. Preserve exact duplicate-attribute semantics and existing `src/epub/xhtml/tests.rs` + Stage 1 XHTML property tests.

---

#### OPT-3: Packager Storylines/Styles, CSS, & Ion (`src/packager/storylines.rs`, `src/packager/styles.rs`, `src/css.rs`, `src/ion.rs`)

**Observed Hot Spots:**
- **OPT-3a (`src/packager/storylines.rs:894-966`, `lookup_footnote_popup`):**
  - Even when `self.book.footnotes.is_empty()` (the common case for novels/non-fiction without footnotes), it classifies URI, splits `#`, percent-decodes `frag` into a `String`, allocates `candidates: Vec<String>`, formats 2–4 `format!` strings, and normalizes paths before discovering the map is empty!
- **OPT-3b (`src/packager/storylines.rs:292-469`, `extract_style_events_with_base`):**
  - Calls `has_token` (`tokens.split_whitespace().any(...)`) **14+ times** per `TextSpan` across `span.style` and `inherited` — plus another `split_whitespace()` loop for `span_bold_override`/`span_italic_override`, another for `dropcap`, and 2 more for `find_font_size`.
- **OPT-3c (`src/packager/styles.rs:57-95`, `inherited_text_tokens`):**
  - Scans `block_style` twice via `split_whitespace()`, pushes into a `Vec<&str>`, and calls `.join(" ")` on every block.
- **OPT-3d (`src/css.rs:375, 1070-1112`, `strip_comments` & `src/css.rs:1166-1189`, `parse_declarations_limited`):**
  - `strip_comments` unconditionally allocates `String::with_capacity(css.len())` and copies the entire stylesheet even when `"/*"` never appears in `css`.
  - `parse_declarations_limited` (line 1178) unconditionally calls `p_trim.to_ascii_lowercase()` before `intern_css_property(&p_lc)` even when the property name is already lowercase (99%+ of CSS).
- **OPT-3e (`src/ion.rs:293-303`, `420`, `531`, `581`):**
  - `decimal_payload_len` (line 294) calls `parse_decimal_wide(s)`, and then `try_write_decimal` (line 531) calls `parse_decimal_wide(s)` a **second time** and allocates a temporary `Vec::with_capacity(...)` payload buffer (lines 545-546) instead of writing directly to `self.buf` (or a small stack buffer for normal decimals).
  - `IonWriter::write_value` (line 420) and `write_annotated_value` (line 581) allocate `let mut sizes = Vec::new()` on every container call.

**Proposed Design:**
- **OPT-3a:** Add a 3-line guard at the top of `lookup_footnote_popup`:
  ```rust
  if self.book.footnotes.is_empty() {
      return None;
  }
  ```
  (Exact equivalence: every `return Some(...)` path in `lookup_footnote_popup` reads from `self.book.footnotes`.)
- **OPT-3b:** Introduce a tiny local `#[derive(Default, Clone, Copy)] struct InlineStyleFlags` (a `u16` bitset or plain `bool` fields + `Option<bool>` overrides + `Option<u32>` font size) parsed in **one** pass over `span.style` and **one** pass over `inherited`:
  - Preserves exact token precedence:
    - `bold`/`font_weight_normal` and `italic`/`font_style_normal`: **last token wins** in `span.style`, falling back to `inherited`.
    - `underline`, `strike`/`strikethrough`, `sup`/`superscript`, `sub`/`subscript`, `code`, `small_caps`, `uppercase`: boolean OR of `span.style` and `inherited`.
    - `dropcap`, `dropcap_2`, `dropcap_l2`: checked on `span.style` only (exact match to lines 385-400).
    - `font_size_{xs,sm,lg,xl,xxl}`: **first match wins** in `span.style` (matching `find_map`), falling back to first match in `inherited`, suppressed when `is_dropcap`.
    - `noteref`: checked on `span.style` only when `span.href.is_some()`.
  - Also note: `inherited` is constant across all spans in a block — parse `inherited_flags = parse_inline_flags(inherited, styles)` **once** outside the `for span in spans` loop!
- **OPT-3c:** Wait — `inherited_text_tokens` returns `String` (public in `src/packager/styles.rs`). Leave its signature intact unless a benchmark specifically warrants refactoring callers; optimize its body to a single pass if keeping `String` return, using `bool`/enum flags + `String::with_capacity` or `""` when empty (zero allocation when no inheritable tokens exist, avoiding `Vec<&str>` allocation).
- **OPT-3d:**
  - Change `fn strip_comments(css: &str) -> Cow<'_, str>`: fast-return `Cow::Borrowed(css)` if `!css.contains("/*")` (or `!css.as_bytes().windows(2).any(|w| w == b"/*")`). Note: even if `"/*"` appears only inside a quoted string, the full quote-aware scanner runs and returns the unchanged text — zero false negatives, zero allocation whenever no `"/*"` sequence exists!
  - In `parse_declarations_limited` (line 1178): only allocate `to_ascii_lowercase()` if `p_trim.bytes().any(|b| b.is_ascii_uppercase())`; otherwise pass `p_trim` directly into `intern_css_property(p_trim)`.
- **OPT-3e:**
  - In `IonWriter::try_write_decimal` (lines 530-562): write the exponent VarInt and sign-magnitude coefficient directly to `self.buf` (after writing the `0x50` type/length header computed from `exp_len + mag_bytes.len() + usize::from(needs_sign_byte)`), eliminating the intermediate heap `Vec` allocation `payload` on every decimal!
  - For `sizes` in `IonWriter::write_value` / `write_annotated_value`: note that adding a `sizes_buf: Vec<usize>` field on `IonWriter` avoids reallocations when a single `IonWriter` is reused across multiple calls (and `sizes` is only allocated once per writer if reused). Keep it minimal: **do not** change `IonWriter`'s public API or add `Default`/field-visibility breaking changes (check if `IonWriter` has private fields — yes, let's keep `write_value` signature unchanged). **Double-`parse_decimal_wide`:** if `ion_roundtrip` shows decimal parsing dominates, cache parsed decimal payloads in a tiny local `Vec` during `collect_container_sizes`? Only if benchmark data proves it pays off; otherwise skip to avoid complexity.

**Expected ROI:**
- OPT-3a: Instantaneous elimination of dead allocations on footnote-free books.
- OPT-3b: **1.5×–3×** reduction in `extract_style_events_with_base` CPU time.
- OPT-3d: **~2×** on comment-free CSS `add_css` (100% elimination of full-stylesheet copy).
- OPT-3e: Measurable improvement on decimal-heavy `ion_roundtrip` encode (and zero intermediate `payload` allocs).

**Risk:** Very low; every byte of Ion/KFX output must remain identical (verified by tests and determinism check).

---

#### Explicitly Deferred / Safety-Critical Items (DO NOT Optimize in Batch 1)

| Item | Location | Why Deferred |
|---|---|---|
| **Skip full pixel decode in `CoverOptimizer::optimize_content_image`** | `src/media.rs:208-254` | **DO NOT DO.** Commit `17d4bf7` (P2-2) and `34fc9f6` **intentionally removed** the header-only bypass specifically so corrupt/truncated JPEGs, PNGs, and GIFs with valid magic bytes/headers fail `decode_with_safety_limits(data)?` and fall back to `FALLBACK_PLACEHOLDER_JPEG` in `src/packager/resources.rs:36-99`. Skipping full decode would re-introduce a corrupt-raster passthrough vulnerability! |
| **Skip full Ion re-decode in `KfxPreflightValidator`** | `src/packager/core.rs:216-218`, `src/validator/mod.rs:414-514` | Safety-critical integrity gate guaranteeing emitted entities round-trip through `IonReader::decode_all()` with valid UTF-16 lengths, symbol IDs, and parity maps. Weakening or bypassing this violates our correctness invariants. |
| **Optimize `Block::char_count()` stack allocation** | `src/ir.rs:604-630`, `886` | `vec![self]` only runs once per block during `fragment_large_sections`, and can be simplified later with a recursive helper (bounded depth) only if profiling shows IR normalization is significant (typically <2% of end-to-end time). |
| **Cache `resolve_cover_resource_id` across packager phases** | `src/packager/resources.rs:110, 187`, `src/packager/metadata.rs:273-274, 278, 496` | Called ~5× per conversion — negligible CPU cost compared to parsing/packaging. Deferred to keep diff minimal. |
| **Eliminate `local_bytes.to_vec()` stack element type change in `parser.rs`** | `src/epub/xhtml/parser.rs:1342-1372` | Deferred unless `css_and_xhtml_parse` profiling after OPT-2a/2c shows stack pushes are still hot. |

---

## 3. Exact Correctness & Determinism Invariants

Phase 2 MUST satisfy **all** of the following invariants without exception:

1. **Zero `unsafe`:** No `unsafe` blocks, functions, or `#[allow(unsafe_code)]` introduced in `src/` or `benches/`.
2. **Byte-identical KFX / Ion / WWK1 output:**
   - For the deterministic synthetic EPUB (workload 1), capture the SHA-256 (or exact byte equality) of the packaged KFX buffer produced **before** OPT-1..OPT-3 and assert it is **byte-identical** after all optimizations.
   - For workload 3 (`IonWriter::write_value`), assert encoded bytes match the baseline exactly.
   - For workload 5 (`WordWiseBuilder::generate_from_book_with_dictionary`), assert the emitted gloss list (`start`, `end`, `difficulty`, `sense_id`, `low_confidence`) is identical before and after OPT-1.
   - *(Note: These determinism assertions can live temporarily during verification or as lightweight debug assertions/unit tests — never slow down the measured `b.iter()` loop.)*
3. **Corrupt-raster fallback guarantee preserved:** `src/media.rs` and `src/packager/resources.rs` are untouched; `decode_with_safety_limits` still executes unconditionally in `optimize_content_image` (`17d4bf7` P2-2 / `34fc9f6`).
4. **No `wasm/` or feature-gate regression:** `wasm/Cargo.toml` and `wasm/src/*` remain completely untouched. `cargo check --target wasm32-unknown-unknown` (and `--lib --no-default-features`) must succeed cleanly.
5. **No visibility widening:** Every public signature in `src/` remains identical.
6. **Full test & doc matrix green:** All 696+ existing tests (including Stage 1 property tests), CLI build, GUI bin build, and `rustdoc -D warnings` pass cleanly.
7. **Empirical win rule:** No speculative optimization stays in the tree if Criterion shows no improvement (or a regression) against `--baseline before`.

### Security Guardrails

- No new runtime dependencies in `[dependencies]`; `criterion` is confined to `[dev-dependencies]` with `default-features = false, features = ["cargo_bench_support"]`.
- No edits to `.github/workflows/*` (existing pinned SHAs and secret handling remain untouched).
- No network access, external downloads, or filesystem writes inside benchmark loops.
- All bounds checks (`STACK_CAP = 64`, `raw.len() <= 32`) fall back safely to standard `Vec`/`String` allocation — zero panics, zero buffer overflows, zero integer truncation.
- `decode_with_safety_limits` (CWE-400 image bomb guard), `KfxPreflightValidator`, and `WordWiseBuilder` symlink/atomic-write guards remain 100% intact.

---

## 4. Exact Phase 2 File Layout & Verification Commands

### Files Allowed to Change in Phase 2

| Path | Action | Scope |
|---|---|---|
| `Cargo.toml` | Edit | Add `criterion` under `[dev-dependencies]` and `[[bench]] name = "pipeline_bench" harness = false` only. |
| `Cargo.lock` | Updated by Cargo | From adding `criterion` dev-dependency only. |
| `benches/pipeline_bench.rs` | Create | Deterministic synthetic workloads 1–5 (with `#[cfg(not(target_arch = "wasm32"))]` on Word Wise group). |
| `src/enhancements/dictionary.rs` | Edit | OPT-1a (stack ASCII/`’` normalization + reusable stem-probe buffer). |
| `src/enhancements/word_wise.rs` | Edit | OPT-1b (zero-alloc dot-token check, tracked UTF-16 word length, zero-alloc skipped heading length) + OPT-1c (fused single-pass multi-tier window check). |
| `src/epub/xhtml/parser.rs` | Edit | OPT-2a (stack/borrowed tag lowercasing) + OPT-2c (fused `<p>` attribute extraction). |
| `src/packager/storylines.rs` | Edit | OPT-3a (`footnotes.is_empty()` fast-return) + OPT-3b (single-pass `InlineStyleFlags` in `extract_style_events_with_base`). |
| `src/packager/styles.rs` | Edit | OPT-3c (single-pass `inherited_text_tokens`, optional if benchmark shows benefit). |
| `src/css.rs` | Edit | OPT-3d (`strip_comments` returning `Cow<'_, str>` + lowercase-only check before `intern_css_property`). |
| `src/ion.rs` | Edit | OPT-3e (direct-write `try_write_decimal` avoiding temp `Vec`; optional `sizes` reuse only if measurable). |
| `docs/qa/qa-benchmarks-and-hotpath-opt.md` | Create | Phase 2 QA report containing baseline vs after Criterion numbers, keep/revert decisions, byte-identity checks, and full test output. |

**Strictly Forbidden to Touch:** `wasm/*`, `src/media.rs`, `src/packager/resources.rs`, `src/validator/*`, `.github/workflows/*`.

### Verification Command Sequence

#### Step 1: Capture Benchmark Baseline (before any `src/` edits)
```bash
cargo bench --bench pipeline_bench -- --save-baseline before
```

#### Step 2: Implement OPT-1..OPT-3 and Compare Against Baseline
```bash
cargo bench --bench pipeline_bench -- --baseline before
```
*(If any OPT fails to show a clear improvement or regresses another bench, revert that specific OPT and re-run `--baseline before`.)*

#### Step 3: Full Verification Matrix (all must exit 0)
```bash
cargo test --locked --all-features
cargo test --locked --lib --no-default-features
cargo test --locked --no-default-features --features cli
cargo test --locked --no-default-features --features gui --bin kfx-studio
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps --all-features
cargo check --locked --target wasm32-unknown-unknown --manifest-path wasm/Cargo.toml
cargo clippy --locked --all-features --benches -- -D warnings
cargo fmt --check
```

*(Note: verify `git diff --stat` confirms zero modifications to `wasm/`, `src/media.rs`, `src/packager/resources.rs`, `src/validator/`, and `.github/workflows/`, and zero occurrences of `unsafe` added via `git diff | grep -n "unsafe"`.)*
