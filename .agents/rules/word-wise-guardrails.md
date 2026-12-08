# Word Wise Quality & Morphological Guardrails

When modifying `src/enhancements/dictionary.rs`, `src/enhancements/word_wise.rs`, or `src/enhancements/wordwise_dict.bin`, follow these mandatory invariants to prevent Word Wise false positives (`telling -> tel`, `discuss -> discus`, `improving -> improv`, etc.) and Kindle slider regressions:

1. **Read Reference Docs First:** Review `docs/WORD_WISE.md` Sections **8** and **10** before altering stemming, tokenization, pacing, or `.kll` generation.
2. **Preserve Stemming Precedence Invariants (`src/enhancements/dictionary.rs`):**
   - `VOCAB_MAP` direct lookup must always run before `COMMON_ENGLISH_LEMMAS` so curated vocabulary entries are never masked.
   - In Step 2 (`-es` / `-s`):
     - `is_sibilant_or_o` probes bare `stem`, stops on `CommonStop`, and falls through to `{stem}e` only on `Miss` (preserving `-ze`/`-che`/`-she`/`-sse`/`-xe`/`-oe` lemmas like `galvanizes`, `seizes`).
     - Non-sibilant `-es` probes `{stem}e` first, stops on `CommonStop`, and falls back to bare `stem` only when `stem.ends_with('s')` (recovering `hiatuses -> hiatus`).
     - Bare `-s` stripping **must** require `!clean.ends_with("ss")` (never strip single `'s'` from `discuss` to `discus`).
   - In Step 4(c) (doubled-consonant `-ed`/`-ing`):
     - Check `common_lemmas.contains(stem) || stopwords.contains(stem)` **before** undoubling (`telling` must stop on `tell`, `discussing` on `discuss`).
     - For natural double-letter endings (`-ll`, `-ss`, `-ff`, `-zz`), check `vocab.get(stem)` **before** undoubling (`culled -> cull`, `polled -> poll`, `installed -> install`, `canvassed -> canvass`), while keeping CVC-doubled verbs (`charring -> char`, `compelled -> compel`, `setting`/`putting -> None`) undoubling cleanly.
   - In Step 4(d) (`else` non-CVC branch):
     - Check `stem.len() >= 3 && (common_lemmas.contains(stem) || stopwords.contains(stem))` before probing `+e` (`aided -> aid` must stop, never `aide`).
     - Keep the strict 3-letter ASCII `VCC` doubled-consonant guard (`is_vcc_doubled`) and `is_3letter_wxy` (`bytes[1] != bytes[2]`) so `erred`/`ebbed` resolve while `wwwed`/`cnned`/`booing`/`seeing` remain blocked.
   - `CASE_SENSITIVE_ACRONYMS` must remain gated in **both** direct lookup and `probe_stem` (blocking lowercase `led`/`leds`/`urls`, while allowing all-caps singular/plural `LED`/`LEDs`/`URLs` mid-sentence).
3. **Preserve Tokenization & Pacing Invariants (`src/enhancements/word_wise.rs`):**
   - Keep `skip_headings: true` by default while maintaining exact 1:1 UTF-16 PID parity with `KfxPackager`.
   - Preserve honorific/title abbreviation (`Mr.`, `Dr.`, `Prof.`, etc.) and single uppercase initial (`J. R. R.`) sentence-start suppression in `scan_text_for_glosses`.
   - Maintain 5-tier cumulative window pacing (`Some([2, 3, 5, 9, 14])`), `min_word_gap`, `repeat_cooldown_chars`, `max_occurrences_per_sense`, and uniform book-wide boundary pruning.
4. **Mandatory Regression Workflow:**
   - Any newly discovered false positive or wrong-lemma collision **must** be added permanently to `tests/word_wise_quality_tests.rs` (both to the blacklist/whitelist and exact `sense_id` assertions).
   - Always verify with:
     - `cargo test --test word_wise_quality_tests`
     - `cargo test`
     - `cargo clippy --all-targets --all-features -- -D warnings`
