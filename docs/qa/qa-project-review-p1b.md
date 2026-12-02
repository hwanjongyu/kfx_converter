# Wave P1-B QA Verification Report (`kfx-converter`)

- **Report Path:** `docs/qa/qa-project-review-p1b.md`
- **Specification Reference:** `docs/specs/spec-project-review-remediation.md` (§1.2 Open Decision 1 = Option A, §2, §3 Wave P1-B `P1-B1` .. `P1-B5`, and §5 Verification Matrix)
- **Role:** `test-automation-engineer`
- **Host Target:** Linux (`x86_64-unknown-linux-gnu`)
- **Overall Wave P1-B Gate Status:** **PASS** (All 6 Verification Matrix commands exited `0` after final edit; 481 total tests passed across all targets with 0 failures, 0 ignored, and 0 crate warnings)

---

## 1. Per-Item Verification Status (`P1-B1` .. `P1-B5`)

| Item | Scope & Files | Deterministic Tests Verified / Added | Outcome | Notes |
| :--- | :--- | :--- | :--- | :--- |
| **`P1-B1`** | Suffix-specific `LemmaDictionary::lookup` stemming, `WordWiseBuilder` `enDictionaryId` & idempotent `populate_connection`, and local `.sdr` stale `.kll` purge (`src/enhancements/{dictionary,word_wise,sdr}.rs`) | `enhancements::dictionary::tests::test_s_suffix_never_tries_plus_e_stemming` *(extended with `"bits"` by QA)*<br>`enhancements::word_wise::tests::test_word_wise_kll_database`<br>`enhancements::sdr::tests::test_local_sdr_deploy_without_kll_purges_stale_kll` | **PASS** | `LemmaDictionary::lookup` covers `"sons"`, `"pays"`, `"passes"`, `"crosses"`, `"runs"`, `"stepped"`, `"setting"`, `"lying"`, `"hats"`, `"bits"`, `"cars"`, `"boxes"`, `"ameliorating"`, `"compelled"`, `"hopped"`, `"roped"`; bare `-s` never tries `+e` or consonant undoubling, `-es` skips `+e` on sibilants, and `-ing`/`-ed` handle `-ying -> -ie` and doubled consonants before `+e`. `WordWiseBuilder::populate_connection` writes `kll.{source}.{target}` (`"kll.es.en"`) and clears `metadata`/`glosses` inside the transaction for idempotency. `SdrDeployer::deploy_inner` purges read-only stale `*.kll` files when `kll_bytes` is `None`. |
| **`P1-B2`** | `<style><![CDATA[...]]></style>` stripping, case-insensitive `::first-letter`, `!important` cascade priority, `@media` feature filtering, percent-decoded CSS manifest keys, backslash `opf_dir`, and Windows-1252 chapter fallback (`src/css.rs`, `src/epub/{archive,mod}.rs`) | `css::tests::test_cdata_first_letter_case_important_and_media_features`<br>`epub::tests::test_percent_encoded_css_backslash_opf_and_win1252_chapter_fallback`<br>`epub::tests::test_read_entry_bytes_enforces_entry_limit_and_cumulative_budget` (`bad_utf8.bin`) | **PASS** | `push_css_without_cdata` strips single and multiple `<![CDATA[` / `]]>` blocks. `add_cleaned_css_with_depth` matches `::first-letter` / `:first-letter` case-insensitively (`P::FIRST-LETTER`, `:First-Letter`). `CssCascade` emits normal declarations before `!important` declarations so `!important` wins over higher-specificity normal rules. `is_supported_single_media_query` rejects `not ...`, `(prefers-color-scheme: dark)` (including `screen and (prefers-color-scheme: dark)`), `min-width >= 1200px`, and `max-width < 200px`. `EpubReader` normalizes `OEBPS\content.opf`, indexes percent-decoded CSS keys (`Styles/My%20Style.css`), decodes Windows-1252 chapters (`0x93`/`0x94`) via `read_entry_string_lossy_fallback`, while `read_entry_string` stays strict UTF-8 on `bad_utf8.bin`. |
| **`P1-B3`** | `__kfx_auto_*` synthetic block IDs, unclosed/stray `<li>`, implicit `<p>` for `<ruby>` & whitespace trimming, `parse_image_block` `current_chapter_dir` disambiguation, `nav.xhtml` outside-`<nav>` & `lot`/`loi` exclusion, `<caption>` before `Block::Table`, anchor tag expansion, and dropcap whitespace collapse (`src/ir.rs`, `src/epub/{dropcap,nav,ruby,xhtml/*}.rs`, `src/packager/storylines.rs`) | `epub::xhtml::tests::test_p1_b3_lists_ruby_images_caption_anchors_and_synthetic_ids` *(extended with direct-text `<ruby>` without `<rb>` by QA)*<br>`epub::nav::tests::test_nav_xhtml_ignores_outside_nav_and_lot_loi_navs`<br>`epub::dropcap::tests::test_dropcap_collapses_whitespace_spans_preserving_anchors`<br>`packager::tests::links_and_navigation::test_synthetic_block_id_never_hijacks_author_p_1_anchor` | **PASS** | `XhtmlParser` generates monotonic `__kfx_auto_*` IDs; `collect_block_anchors` and `register_anchor_target` exclude `is_synthetic_block_id`, preventing author `#p_1` hijacking. `flush_open_list_item` flushes unclosed `<li>` and preserves stray `<li>` outside `<ul>`/`<ol>`. `<ruby>` outside block tags opens an implicit paragraph and `RubyState::push_trimmed_segment` trims formatting whitespace (with and without `<rb>`). `parse_image_block` resolves `../ch2/fig.jpg?v=2#frag` and `./fig.jpg` via `current_chapter_dir`. `nav.xhtml` defaults to `NavContext::Other` and excludes `lot`/`loi`. `<caption>` emits as a `Block::Paragraph` before `Block::Table` with anchors preserved; `is_anchor_target_tag` includes `body`, `ul`, `ol`, `pre`, `sup`, `sub`, `caption`. Dropcap Cases A & B collapse intermediate whitespace spans while preserving `anchor_id`. |
| **`P1-B4`** | Packager `p_first align_justify` & `blockquote` `font_style_normal` precedence with frozen `style_link` SID `890`, `ensure_cover_section` normalized key deduplication, and orphan self-section endnote synthesis + sibling `_pN` normalization (`src/packager/{styles,storylines,navigation}.rs`, `src/ir.rs`) | `packager::tests::styles_and_metadata::test_p_first_justify_and_blockquote_precedence_with_style_link_890` *(extended with `blockquote_justify`, `blockquote_normal`, and `italic` inheritance assertions by QA)*<br>`ir::tests::test_ensure_cover_section_dedups_aliased_cover_resource_id`<br>`packager::tests::links_and_navigation::test_orphan_self_section_endnote_and_normalized_sibling_part_resolution` | **PASS** | New styles (`p_first_justify`, `blockquote_justify`, `blockquote_normal`, `blockquote_normal_justify`) are interned strictly after `style_link` (verified SID `890`). `p_first align_justify` preserves `text_indent: 0.0` + `Justify`; `blockquote` + `font_style_normal` omits `FontStyle: Italic` and suppresses inherited italic on spans. `first_section_contains_cover` and Tier 2 `resolve_cover_resource_id` normalize via `resolve_resource_key`. Orphan `ch1.xhtml#fn1` synthesizes `endnotes`, and `./ch1.xhtml_p1#sib_target` resolves across sibling `_pN` parts via normalized IR paths. |
| **`P1-B5`** | Open Decision 1 Option A (`"gif"` feature in `Cargo.toml`), bounded `inspect_jpeg_sof` marker walker, GIF89a cover transcode to `$285 jpg`, `<= 2560px` content GIF `$286 gif`, `> 2560px` GIF resize/placeholder, and thumbnail failure `WARN` log (`Cargo.toml`, `src/enhancements/cover.rs`, `src/packager/resources.rs`, `src/pipeline.rs`) | `enhancements::cover::tests::test_baseline_jpeg_with_0xff_0xc2_in_com_or_scan_not_treated_as_progressive`<br>`enhancements::cover::tests::test_gif_cover_and_oversized_gif_transcoded_to_baseline_jpeg`<br>`packager::tests::resources::test_packager_valid_gif89a_cover_is_preserved_with_dimensions` *(extended with decodable `<= 2560px` content GIF -> `$286 gif` and `2600x100` content GIF -> `$285 jpg` by QA)*<br>`pipeline::tests::test_pipeline_logs_warn_when_cover_thumbnail_optimization_fails` *(added by QA)*<br>`tests/pipeline_tests.rs::test_pipeline_p1_nov24_end_to_end_assets_collisions_utf16_list_images_and_nav` | **PASS** | `Cargo.toml` enables `image` `"gif"` feature cleanly under `--locked`. `inspect_jpeg_sof` walks marker segments up to `SOS`/`EOI`, ignoring `[0xFF, 0xC2]` in `COM` and `SOS` payloads while flagging real `SOF2` (`0xC2`/`0xC6`/`0xCA`/`0xCE`) and 4-channel CMYK `SOF`s. GIF89a covers transcode to baseline JPEG (`$285 jpg`); `<= 2560px` content GIFs stay `$286 gif` verbatim; decodable `> 2560px` GIFs downscale to baseline JPEG `<= 2560px`; undecodable `3000x3000` stub GIFs fall back to the 1x1 placeholder JPEG instead of bypassing `KINDLE_MAX_CONTENT_IMAGE_DIM`. `ConversionPipeline` logs `"WARN Cover thumbnail optimization failed"` when `optimize_thumbnail` errors. |

---

## 2. Deterministic Test Additions & Audit Notes

1. **`src/enhancements/dictionary.rs` (`test_s_suffix_never_tries_plus_e_stemming`):**
   - Added `("bits", "bit", "bite")` to the bare `-s` plural/verb matrix alongside `"sons"`, `"pays"`, `"runs"`, `"hats"`, and `"cars"`.
2. **`src/epub/xhtml/tests.rs` (`test_p1_b3_lists_ruby_images_caption_anchors_and_synthetic_ids`):**
   - Added a direct-text `<ruby>\n  漢\n  <rt>\n  かん\n  </rt>\n</ruby>` block (without `<rb>`) inside `<div>` to verify implicit paragraph wrapping and whitespace trimming on direct ruby text nodes.
3. **`src/packager/tests/styles_and_metadata.rs` (`test_p_first_justify_and_blockquote_precedence_with_style_link_890`):**
   - Extended to verify `style_blockquote_justify` (`TextAlignment::Justify` + `FontStyle::Italic`), `style_blockquote_normal` (omits `FontStyle`), and `inherited_text_tokens(Some("italic"), true) == "italic"` alongside `style_link` == SID `890`.
4. **`src/packager/tests/resources.rs` (`test_packager_valid_gif89a_cover_is_preserved_with_dimensions`):**
   - Extended to test a decodable `64x48` content GIF (`is_cover_res = false`) remaining `$286 gif` (`image/gif`) verbatim, and a decodable oversized `2600x100` content GIF resizing and transcoding to baseline `$285 jpg` (`image/jpeg`) with dimensions `<= 2560`.
5. **`src/pipeline.rs` (`test_pipeline_logs_warn_when_cover_thumbnail_optimization_fails`):**
   - Added deterministic end-to-end pipeline test with an invalid `cover.jpg` payload verifying conversion succeeds with `report.cover_optimized == false` and `"WARN Cover thumbnail optimization failed for 'cover_img'"` written to `log_path`.

---

## 3. Exact Verification Matrix Command Results (Post-Final-Edit)

All 6 Verification Matrix commands were executed **after** the final edit, with zero edits thereafter and zero hard sleeps or timing-dependent assertions.

### 3.1 `cargo fmt -- --check`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:** *(empty stdout/stderr)*

### 3.2 `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Checking kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 2.62s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.3 `cargo test --locked --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Test Target Counts (Total: 481 passed; 0 failed; 0 ignored):**
  - `src/lib.rs` (`kfx_converter`): **364 passed; 0 failed; 0 ignored** (`13.20s`)
  - `src/main.rs` (`kfx-conv`): **2 passed; 0 failed; 0 ignored** (`0.00s`)
  - `src/ui/main.rs` (`kfx-studio`): **53 passed; 0 failed; 0 ignored** (`0.01s`)
  - `tests/cli_tests.rs`: **19 passed; 0 failed; 0 ignored** (`0.21s`)
  - `tests/container_boundary_tests.rs`: **19 passed; 0 failed; 0 ignored** (`0.00s`)
  - `tests/pipeline_tests.rs`: **14 passed; 0 failed; 0 ignored** (`0.29s`)
  - `tests/sync_sanitize_tests.rs`: **10 passed; 0 failed; 0 ignored** (`0.00s`)
  - `Doc-tests kfx_converter`: **0 passed; 0 failed; 0 ignored** (`0.00s`)

### 3.4 `cargo test --locked --lib --no-default-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output Summary:**
```text
   Compiling kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.46s
     Running unittests src/lib.rs (target/debug/deps/kfx_converter-481d07dc1d69ea1f)
...
test result: ok. 364 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 12.34s
```

### 3.5 `cargo check --locked --no-default-features --features gui`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.55s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
```

### 3.6 `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`
- **Exit Code:** `0` (**PASS**)
- **Observed Output:**
```text
 Documenting kfx-converter v0.1.1 (/home/drew/github/hwanjongyu/kfx_converter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.91s
warning: the following packages contain code that will be rejected by a future version of Rust: proc-macro-error2 v2.0.1
note: to see what the problems were, use the option `--future-incompat-report`, or run `cargo report future-incompatibilities --id 1`
   Generated /home/drew/github/hwanjongyu/kfx_converter/target/doc/kfx_converter/index.html and 2 other files
```

### 3.7 Line-Ending Check
- **CRLF check across all 23 modified files (`git diff --name-only`):** `0` files contain `\r\n`.
