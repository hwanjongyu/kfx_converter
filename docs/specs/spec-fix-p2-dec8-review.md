# Technical Specification: Dec 8 Project Review — P2 Medium Remediation (`P2-1` through `P2-14`)

**Status:** Draft (Phase 1 Specification)  
**Date:** 2026-12-08  
**Scope:** Bounded remediation of all 14 P2 Medium findings from the December 8 project review across `src/enhancements/`, `src/pipeline.rs`, `src/epub/`, `src/css.rs`, `src/validator/`, `src/ui/`, `build.rs`, and `src/sync/`.

---

## Overview Table

| ID | Affected Files | Primary Defect | Summary of Fix |
|----|----------------|----------------|----------------|
| **P2-1** | `src/enhancements/word_wise.rs` | Periods after honorific/title abbreviations (`Mr.`, `Dr.`, etc.) and single uppercase initials (`A.`, `J.`) set `at_sentence_start = true`, letting subsequent proper nouns bypass mid-sentence suppression | Track the immediately preceding flushed token before `.` in `scan_text_for_glosses`; suppress `at_sentence_start = true` for the 17 abbreviations and single uppercase initials while preserving normal sentence-start periods |
| **P2-2** | `src/enhancements/cover.rs` | `inspect_jpeg_sof` only flags progressive SOFs and 4-channel CMYK; `optimize_content_image` bypasses fast-paths without checking `has_known_raster_magic` and flattens non-PNG alpha images to JPEG | Mark `non_baseline = true` for any `is_any_sof && marker != 0xC0`; require `has_known_raster_magic` on both fast-path bypasses in `optimize_content_image`; transcode non-JPEG/PNG/GIF images to PNG (if alpha) or baseline JPEG (`Cargo.toml` unchanged) |
| **P2-3** | `src/pipeline.rs` | When `skip_local_sdr` is `true`, `word_wise_kll_emitted` checks `sdr_error.is_none()` instead of `synced_to_device`, falsely reporting `.kll` emission when device sync fails | Require `synced_to_device` when `skip_local_sdr` is `true` (`sdr_error.is_none()` otherwise) |
| **P2-4** | `src/epub/xhtml/parser.rs` | `handle_void_img` clones `self.heading_style` / `self.p_style` onto the pre-image block without stripping one-shot tokens (`"page_break_before"`, `"p_first"`), duplicating them onto the post-image block | Strip `"page_break_before"` and `"p_first"` from `self.heading_style` / `self.p_style` right after flushing a non-empty pre-image block in `handle_void_img` |
| **P2-5** | `src/epub/xhtml/parser.rs` | Implicit paragraphs (`self.in_p = true`) opened in `handle_text_chunk` and `handle_start_inline_tag` (`b"ruby"`) never consume `self.pending_page_break` | Consume `self.pending_page_break` and push deduplicated `"page_break_before"` via shared implicit-paragraph helper in both `handle_text_chunk` and `b"ruby"` |
| **P2-6** | `src/epub/xhtml/parser.rs` | `finish_eof` flushes `open_list_item` before `table_stack`, skips flushing when `list_overflow_depth > 0`, and `handle_end_table_or_list` drops `saved_parent_blocks` when `self.list_stack.is_empty()` | In `finish_eof`, finalize `table_stack` before `flush_open_list_item`, flush open list items / `current_span_text` / `current_spans` regardless of `list_overflow_depth`, and flush `saved_parent_blocks` in both `handle_end_table_or_list` and `finish_eof` when `self.list_stack.is_empty()` |
| **P2-7** | `src/validator/mod.rs` | `$550 location_map` and `$621 yj.location_pid_map` payloads are never structurally/referentially validated, and `$609` running PID sum is discarded without checking `$265` section `$144 length` parity | Validate `$550` (`List([Struct({$182: List([Struct({$155, $143})])})])`), `$621` (`List([Struct({$182: List([Int...])})])`, monotonic PIDs, count parity with `$550`), and `$609`-vs-`$265` section `$144 length` parity |
| **P2-8** | `src/epub/mod.rs`, `src/epub/xhtml/mod.rs`, `src/epub/xhtml/parser.rs` | `parse_image_block` performs an $O(M)$ non-deterministic `self.href_to_id.iter().find(...)` linear scan per image | Pre-build deterministic `href_lc_to_id: HashMap<String, String>` alongside `href_to_id` in `src/epub/mod.rs`, thread `Option<&HashMap<String, String>>` into `XhtmlParser`, and replace the linear scan with $O(1)$ lookup |
| **P2-9** | `src/css.rs`, `src/epub/xhtml/parser.rs` | `ElementStyleCache` maps are unbounded, and `<a href>` resolves `:link`/`:visited` CSS declarations uncached on every link | Cap all `ElementStyleCache` maps at `MAX_STYLE_CACHE_ENTRIES = 16_384`; add `link_unvisited_cache` / `link_visited_cache` keyed by `(tag, class_attr)` and wire `<a href>` in `parser.rs` to use them |
| **P2-10** | `src/ui/app/converter.rs` | `dropzone_card` and its ancestor `single_converter_scroll` both attach `.on_drop(...)`, causing GPUI drop bubbling to invoke `handle_incoming_path` twice per drop | Remove the duplicate `.on_drop(...)` handler from `dropzone_card` while preserving its `.drag_over` hover styling and keeping `.on_drop(...)` on `single_converter_scroll` |
| **P2-11** | `src/ui/app/actions.rs` | `try_prepare_single_convert` prematurely sets `LocalEpubStatus::Processing` before enqueue; `enqueue_drop_jobs_state` never sets `InQueue`; drop workers never set `Processing` on dequeue | Remove premature `Processing` mutation from `try_prepare_single_convert`; set `LocalEpubStatus::InQueue` in `enqueue_drop_jobs_state`; set `LocalEpubStatus::Processing` in `mark_drop_job_started_state` when a drop worker dequeues the job |
| **P2-12** | `src/ui/app/mod.rs` | `KindleStudio::drop` cancels `batch_cancel_token` but leaves `self.scan_cancel_token` uncancelled | Take and signal `self.scan_cancel_token` (`store(true, Ordering::Release)`) inside `KindleStudio::drop` |
| **P2-13** | `build.rs` | Host `/usr/lib*` probing runs on cross-compilation OS/arch mismatches (injecting host `.so` into foreign targets), and Windows warning uses `eprintln!` instead of `println!` | Gate host `/usr/lib*` probing on native Linux host-target OS/arch/triple match; change `eprintln!("cargo:warning=...")` to `println!("cargo:warning=...")` |
| **P2-14** | `src/sync/transfer.rs`, `src/sync/device.rs` | macOS transfer uses global `libc::sync()` instead of `F_FULLFSYNC`; Linux GVFS discovery hardcodes `/run/user/{uid}/gvfs` and ignores `XDG_RUNTIME_DIR` | Use `libc::fcntl(fd, libc::F_FULLFSYNC)` on macOS (falling back to `libc::sync()` only on open/`fcntl` error) in `transfer.rs`; resolve `$XDG_RUNTIME_DIR/gvfs` before `/run/user/{uid}/gvfs` in `device.rs` |

---

## P2-1: Sentence-Start Abbreviation & Initial Handling in `scan_text_for_glosses`

### Location & Current Behavior
- **File:** [word_wise.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L501-L583)
- **Symbol:** `WordWiseBuilder::scan_text_for_glosses`
- **Current Bug:** In the non-word branch (lines 547–565), whenever `word_char_start.take()` flushes a token, line 557 sets `at_sentence_start = false;`, and immediately afterward lines 559–560 match `'.' | '!' | '?' | '…' | '\n' => at_sentence_start = true`. Consequently, `"Mr. Grave"`, `"Dr. Sage"`, `"Prof. Earnest"`, `"A. Noble"`, `"J. R. R. Tolkien"`, or `"etc. and"` set `at_sentence_start = true` right after `.`, causing the following capitalized surname/word to bypass mid-sentence proper-noun filtering in `LemmaDictionary::lookup_with_context`.

### Required Design
1. **Add helper `is_non_sentence_ending_dot_token(token: &str) -> bool`** in `src/enhancements/word_wise.rs`:
   ```rust
   fn is_non_sentence_ending_dot_token(token: &str) -> bool {
       let trimmed = token.trim_matches(|c: char| c == '\'' || c == '’' || c == '-');
       if trimmed.is_empty() {
           return false;
       }
       let mut chars = trimmed.chars();
       if let (Some(c), None) = (chars.next(), chars.next())
           && c.is_uppercase()
       {
           return true;
       }
       matches!(
           trimmed.to_ascii_lowercase().as_str(),
           "mr" | "mrs"
               | "ms"
               | "dr"
               | "st"
               | "prof"
               | "rev"
               | "capt"
               | "gen"
               | "col"
               | "sgt"
               | "lt"
               | "hon"
               | "jr"
               | "sr"
               | "vs"
               | "etc"
       )
   }
   ```
2. **Track the immediately preceding flushed token before `.` in `scan_text_for_glosses`** (lines 510–566):
   - Track `let mut prev_flushed_token: Option<String> = None;` (or evaluate `is_non_sentence_ending_dot_token(&word_str)` immediately before `Self::flush_scanned_word` clears `word_str`, clearing any prior token whenever `--` or any non-word character is consumed).
   - Specifically, when `is_word_char` is `false`:
     - In the `--` branch (line 516): clear `prev_flushed_token = None;` and set `at_sentence_start = false;`.
     - In the `else` branch (line 547):
       ```rust
       let immediately_preceding_token = if let Some(start_c) = word_char_start.take() {
           let captured = if ch == '.' {
               Some(word_str.clone())
           } else {
               None
           };
           Self::flush_scanned_word(
               &mut word_str,
               start_c,
               token_sentence_start,
               *pid,
               dict,
               raw_candidates,
           );
           at_sentence_start = false;
           captured
       } else {
           None
       };
       match ch {
           '.' => {
               let keep_mid_sentence = immediately_preceding_token
                   .as_deref()
                   .is_some_and(is_non_sentence_ending_dot_token);
               if !keep_mid_sentence {
                   at_sentence_start = true;
               }
           }
           '!' | '?' | '…' | '\n' => at_sentence_start = true,
           ' ' | '\t' | '\r' | '"' | '\'' | '“' | '”' | '‘' | '’' | '(' | ')' | '[' | ']' => {}
           _ => at_sentence_start = false,
       }
       ```
     *(Optimization note: checking `let keep_mid_sentence = ch == '.' && is_non_sentence_ending_dot_token(&word_str);` before `flush_scanned_word` is semantically identical to tracking `prev_flushed_token` cleared on every non-word char and avoids a per-period `String` allocation.)*

### Invariants & Edge Cases
1. **Immediate adjacency required:** `"Mr . Grave"` (space before `.`), `"... Next"`, and `"\"Hello.\" Next"` have `immediately_preceding_token == None` (or `"Hello"`), so `.` still sets `at_sentence_start = true`.
2. **Chained initials:** `"J. R. R. Tolkien"` flushes `"J"` at `.` (`keep_mid_sentence = true`), `"R"` at `.` (`keep_mid_sentence = true`), `"R"` at `.` (`keep_mid_sentence = true`), leaving `at_sentence_start == false` for `"Tolkien"`.
3. **Lowercase single letters:** `"a. Next"` has `'a'` (`is_uppercase() == false` and not in the 17 abbreviations), so `.` sets `at_sentence_start = true`.
4. **Line breaks after abbreviations:** `"Mr.\nGrave"` keeps `at_sentence_start = false` at `.`, then `'\n'` sets `at_sentence_start = true` for `"Grave"`.
5. **All 17 abbreviations covered case-insensitively:** `mr`, `mrs`, `ms`, `dr`, `st`, `prof`, `rev`, `capt`, `gen`, `col`, `sgt`, `lt`, `hon`, `jr`, `sr`, `vs`, `etc` (including `"MR."`, `"Dr."`, `"etc."`).
6. **Normal periods preserved:** `"He saw it. Earnest effort..."` flushes `"it"` before `.`, setting `at_sentence_start = true` for `"Earnest"`.

### Acceptance Tests (`src/enhancements/word_wise.rs`)
- Verify `"Mr. Grave arrived."`, `"Dr. Sage spoke."`, `"Prof. Earnest lectured."`, `"Capt. Noble sailed."`, `"J. R. R. Foster wrote."`, `"A. Pierce left."`, and `"Compare X vs. Y."` do NOT emit glosses for the post-abbreviation capitalized word when that word is only glossed at sentence start (or verify directly via `token_sentence_start` behavior against WWK1 words like `"grave"`, `"sage"`, `"earnest"`, `"noble"`, `"foster"`, `"pierce"`).
- Verify `"He left. Grave consequences followed."` and `"Is that a. Grave?"` DO treat `"Grave"` as `at_sentence_start = true`.

---

## P2-2: JPEG Non-Baseline Detection & Content Image Fast-Path Magic Gate

### Location & Current Behavior
- **Files:**
  - [cover.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L65-L253) (`has_known_raster_magic`, `detect_image_format`, `inspect_jpeg_sof`, `CoverOptimizer::optimize_content_image`)
  - [resources.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L73-L88) (`resolve_raster_payload`)
  - [Cargo.toml](file:///home/drew/github/hwanjongyu/kfx_converter/Cargo.toml#L32) (`image = { version = "0.25", default-features = false, features = ["jpeg", "png", "gif"] }` — **do not modify `Cargo.toml`**)
- **Current Interaction & Bugs:**
  1. `resolve_raster_payload` calls `CoverOptimizer::optimize_content_image(data, KINDLE_MAX_CONTENT_IMAGE_DIM)` and then passes the returned bytes to `detect_image_format(&opt_data, ext_hint)`. `detect_image_format` only recognizes JPEG (`\xFF\xD8\xFF`), PNG (`\x89PNG\r\n\x1A\n`), and GIF (`GIF87a`/`GIF89a`), falling back to `ext_hint` (or JPEG) for any other magic bytes.
  2. In `inspect_jpeg_sof` (lines 139–151), `is_progressive_sof` (`0xC2 | 0xC6 | 0xCA | 0xCE`) and 4-channel CMYK (`seg_len >= 8 && data[pos + 7] == 4`) set `non_baseline = true`, but extended sequential (`0xC1`), lossless (`0xC3`), differential sequential/lossless (`0xC5`, `0xC7`), and arithmetic SOF markers (`0xC9`, `0xCB`, `0xCD`, `0xCF`) leave `non_baseline = false` for 1- or 3-channel JPEGs.
  3. In `CoverOptimizer::optimize_content_image` (lines 213–233), **both** fast-path bypasses (header-dimension check at line 221 and post-decode check at line 229) check only `w <= max_dim && h <= max_dim && !needs_jpeg_reencode`, without requiring `has_known_raster_magic(data)`. Any non-JPEG/PNG/GIF format decodable by `image` (now or if extra `image` features are enabled, or a malformed `0xFF 0xD8` missing `0xFF` at byte 2) could be returned verbatim and mislabeled by `detect_image_format`.
  4. In `optimize_content_image` lines 241–250, `if is_png && resized.color().has_alpha()` writes PNG only when `is_png` is `true`, flattening alpha over white to JPEG for any non-PNG/non-GIF image that has an alpha channel.

### Required Design
1. **Mark all non-`0xC0` SOFs as `non_baseline` in `inspect_jpeg_sof`** (`src/enhancements/cover.rs` lines 139–152):
   ```rust
   let is_progressive_sof = matches!(marker, 0xC2 | 0xC6 | 0xCA | 0xCE);
   let is_any_sof = matches!(
       marker,
       0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
   );
   if is_progressive_sof {
       progressive = true;
   }
   if is_any_sof && marker != 0xC0 {
       non_baseline = true;
   }
   if is_any_sof && seg_len >= 8 && data[pos + 7] == 4 {
       // 4-channel CMYK/YCCK JPEGs must be converted to baseline RGB for Kindle.
       non_baseline = true;
   }
   ```
2. **Require `has_known_raster_magic(data)` on both fast-path bypasses in `optimize_content_image`** (`src/enhancements/cover.rs` lines 210–252):
   ```rust
   let is_jpeg = data.starts_with(b"\xff\xd8");
   let known_raster = has_known_raster_magic(data);
   let needs_jpeg_reencode = is_jpeg && is_cmyk_or_non_baseline_jpeg(data);

   // Fast-path: query header dimensions without full raster pixel decode
   if let Some((w, h)) = Self::get_image_dimensions(data) {
       if w > MAX_SAFE_IMAGE_DIMENSION
           || h > MAX_SAFE_IMAGE_DIMENSION
           || (w as u64) * (h as u64) > MAX_SAFE_IMAGE_PIXELS
       {
           return Err(CoverError::ImageTooLarge(w, h));
       }
       if w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode {
           return Ok(data.to_vec());
       }
   }

   let img = Self::decode_with_safety_limits(data)?;
   let (w, h) = (img.width(), img.height());

   if w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode {
       // Already safe dimensions and standard baseline format, zero-cost bypass
       return Ok(data.to_vec());
   }
   ```
3. **Transcode non-JPEG/PNG/GIF images to PNG (if alpha) or baseline JPEG** (`src/enhancements/cover.rs` lines 241–250):
   ```rust
   let mut out = Cursor::new(Vec::new());
   let is_png = data.starts_with(b"\x89PNG\r\n\x1A\n");
   if (is_png || !known_raster) && resized.color().has_alpha() {
       resized
           .write_to(&mut out, image::ImageFormat::Png)
           .map_err(Self::map_image_error)?;
   } else {
       let rgb = Self::to_rgb_with_white_bg(&resized);
       let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 85);
       encoder.encode_image(&rgb).map_err(Self::map_image_error)?;
   }
   ```
   *(Note: Because `Cargo.toml` enables only `features = ["jpeg", "png", "gif"]` on `image`, non-JPEG/PNG/GIF payloads currently return `Err(CoverError::Decode(...))` in `decode_with_safety_limits`, which `resolve_raster_payload` maps to `placeholder_payload()`. Do **not** modify `Cargo.toml`. If non-JPEG/PNG/GIF formats are enabled in `image` or decoded via custom headers, both bypasses reject verbatim passthrough and transcode to PNG/baseline JPEG.)*

### Invariants & Edge Cases
- **Baseline RGB/Grayscale JPEG (`SOF0 == 0xC0`, channels != 4) within `max_dim`:** `known_raster == true` (`\xFF\xD8\xFF`), `needs_jpeg_reencode == false` -> fast-path returns original bytes verbatim.
- **Extended/Lossless/Arithmetic JPEG (`0xC1`, `0xC3`, `0xC5..=0xC7`, `0xC9..=0xCF`):** `non_baseline == true` -> bypasses fast-path and re-encodes as baseline `SOF0` RGB JPEG.
- **Oversized GIF with `Rgba8` palette:** `known_raster == true` and `is_png == false` -> still encodes to baseline JPEG (preserving existing `test_gif_cover_and_oversized_gif_transcoded_to_baseline_jpeg` invariant).
- **Non-`has_known_raster_magic` inputs** (e.g., `0xFF 0xD8 0x00 ...` or WebP/BMP/SVG bytes): never take either verbatim fast-path bypass.

### Acceptance Tests (`src/enhancements/cover.rs`)
- Verify `is_cmyk_or_non_baseline_jpeg` returns `true` for `0xC1` (extended sequential), `0xC3` (lossless), and `0xC9` (arithmetic) SOF probes while `is_progressive_jpeg` remains `false` for non-progressive SOFs.
- Verify `is_cmyk_or_non_baseline_jpeg` returns `false` for 1-channel and 3-channel `0xC0` SOF0 baseline JPEGs.
- Verify `optimize_content_image` rejects or re-encodes inputs lacking `has_known_raster_magic` (never returning raw non-JPEG/PNG/GIF bytes verbatim via fast-path).

---

## P2-3: `ConversionReport::word_wise_kll_emitted` When `skip_local_sdr` Is `true`

### Location & Current Behavior
- **File:** [pipeline.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L615-L734)
- **Symbol:** `ConversionPipeline::convert_epub` (`ConversionReport::word_wise_kll_emitted`)
- **Current Bug:** At lines 617–655, when `skip_local_sdr` is `true` (because `output_path`'s `.sdr` directory is identical to `KindleSync`'s destination `.sdr` directory on the device), local `SdrDeployer::deploy` is skipped and `sdr_error` remains `None`. Step 5 then runs `KindleSync::sync_to_device`. If Step 5 fails (`synced_to_device == false`), line 714 (`kll_bytes.is_some() && word_wise_error.is_none() && sdr_error.is_none()`) still evaluates to `true`, even though no `.kll` file was emitted anywhere.

### Required Design
Update lines 713–714 in `src/pipeline.rs`:
```rust
        let sdr_deployed = if skip_local_sdr {
            synced_to_device
        } else {
            sdr_error.is_none()
        };
        let word_wise_kll_emitted =
            kll_bytes.is_some() && word_wise_error.is_none() && sdr_deployed;
```

### Invariants & Edge Cases
1. `skip_local_sdr == true`, `kll_bytes.is_some()`, `word_wise_error.is_none()`, `synced_to_device == false` -> `word_wise_kll_emitted == false`.
2. `skip_local_sdr == true`, `kll_bytes.is_some()`, `word_wise_error.is_none()`, `synced_to_device == true` -> `word_wise_kll_emitted == true`.
3. `skip_local_sdr == false`, `sdr_error.is_none()`, `synced_to_device == false` -> local `.sdr/*.kll` was deployed -> `word_wise_kll_emitted == true`.
4. `skip_local_sdr == false`, `sdr_error.is_some()` -> `word_wise_kll_emitted == false`.

### Acceptance Tests (`src/pipeline.rs`)
- Add a pipeline test where `output_path` is inside a simulated Kindle `documents/` directory (so `skip_local_sdr == true` and `target_root` is detected/provided) and `KindleSync::sync_to_device` fails (e.g., read-only or symlink obstacle on `documents/`): assert `report.synced_to_device == false`, `report.sync_error.is_some()`, `report.sdr_error.is_none()`, and **`!report.word_wise_kll_emitted`**.
- Verify the positive counterpart where `skip_local_sdr == true` and sync succeeds yields `report.word_wise_kll_emitted == true`.

---

## P2-4: Strip One-Shot Start Tokens After Inline Image Flush in `handle_void_img`

### Location & Current Behavior
- **File:** [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1178-L1216)
- **Symbol:** `XhtmlParser::handle_void_img`
- **Current Bug:** When an `<img>` or `<image>` appears inside an open `<h1..h6>` or `<p>` / `<li>` (e.g., `<p class="pagebreak">Before<img src="a.jpg"/>After</p>`), `handle_void_img` flushes the pre-image text as a `Block::Heading` or `Block::Paragraph` using `self.heading_style.clone()` / `self.p_style.clone()`, leaving `self.in_heading` / `self.in_p` open for the post-image text. Because `"page_break_before"` and `"p_first"` are NOT stripped from `self.heading_style` / `self.p_style`, the post-image block emits a duplicate `"page_break_before"` and/or `"p_first"`.

### Required Design
1. Add a helper function in `src/epub/xhtml/parser.rs`:
   ```rust
   fn strip_one_shot_start_tokens(style: &mut Option<String>) {
       if let Some(existing) = style.take() {
           let kept: Vec<&str> = existing
               .split_whitespace()
               .filter(|t| *t != "page_break_before" && *t != "p_first")
               .collect();
           if !kept.is_empty() {
               *style = Some(kept.join(" "));
           }
       }
   }
   ```
2. Call `strip_one_shot_start_tokens(&mut self.heading_style);` inside `if self.in_heading` -> `if !self.current_spans.is_empty()` right after pushing `h_block` (after line 1192).
3. Call `strip_one_shot_start_tokens(&mut self.p_style);` inside `else if self.in_p || self.in_li` -> `if !self.current_spans.is_empty()` right after pushing `p_block` (after line 1212).

### Invariants & Edge Cases
- **Pre-image block non-empty:** Pre-image block retains `"page_break_before"` / `"p_first"`; post-image continuation retains non-one-shot tokens (e.g., `"align_center"`, `"blockquote"`, `"small_caps"`) and becomes `None` if no other tokens remain.
- **Pre-image block empty (`<p class="pagebreak"><img src="a.jpg"/>After</p>`):** `self.current_spans.is_empty()` is `true`, so no pre-image text block is flushed and `"After"` still retains `"page_break_before"` / `"p_first"`.
- **Multiple images in one paragraph:** The first flushed pre-image block consumes the one-shot tokens; subsequent continuations have neither token.

### Acceptance Tests (`src/epub/xhtml/tests.rs`)
- Parse `<p class="pagebreak" style="text-align:center">Before<img src="a.jpg"/>After</p>`: assert pre-image `Block::Paragraph` style contains `"page_break_before"`, `"p_first"`, `"align_center"`, and post-image `Block::Paragraph` style contains `"align_center"` without `"page_break_before"` or `"p_first"`.
- Parse `<h2 class="pagebreak" style="text-align:right">Title<img src="a.jpg"/>Sub</h2>`: assert pre-image `Block::Heading` has `"page_break_before"` and post-image `Block::Heading` has `"align_right"` without `"page_break_before"`.

---

## P2-5: Consume `self.pending_page_break` on Implicit Paragraph Creation

### Location & Current Behavior
- **File:** [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1537-L1556) (`handle_start_inline_tag`, `b"ruby"` arm) and [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2197-L2212) (`handle_text_chunk`, implicit paragraph arm)
- **Current Bug:** Explicit block starts (`b"p"`, `b"center"`, `b"h1"..="h6"`) consume `self.pending_page_break`, pushing `"page_break_before"`. When `pending_page_break` is set (e.g., by `<div class="pagebreak">` or `<hr style="page-break-after:always"/>`) and the next content is bare text or a `<ruby>` element directly inside `<div>`/`<section>`/`<blockquote>`/`<body>` (triggering an implicit paragraph `self.in_p = true`), `self.pending_page_break` is ignored and leaks onto a later explicit `<p>`/`<h*>`.

### Required Design
Extract a helper method on `XhtmlParser` and invoke it from both `handle_start_inline_tag` (`b"ruby"`) and `handle_text_chunk`:
```rust
    fn open_implicit_paragraph(&mut self) {
        self.in_p = true;
        self.p_has_dropcap = false;
        self.p_dropcap_l2 = false;
        let mut imp_tokens = Vec::new();
        merge_blockquote_and_center_tokens(
            &mut imp_tokens,
            self.blockquote_stack.as_slice(),
            self.center_stack.as_slice(),
        );
        if self.pending_page_break {
            push_unique_tokens(&mut imp_tokens, vec!["page_break_before".to_string()]);
            self.pending_page_break = false;
        }
        self.p_style = if imp_tokens.is_empty() {
            None
        } else {
            Some(imp_tokens.join(" "))
        };
    }
```
- In `handle_start_inline_tag` `b"ruby"` (lines 1538–1556): replace lines 1544–1555 with `self.open_implicit_paragraph();`.
- In `handle_text_chunk` (lines 2197–2212): replace lines 2199–2210 with `self.open_implicit_paragraph();`.

### Invariants & Edge Cases
- **Deduplication:** If an enclosing `<blockquote>` already added `"page_break_before"` to `blockquote_stack`, `push_unique_tokens` ensures `"page_break_before"` appears at most once in `self.p_style`.
- **Single consumption:** `self.pending_page_break` is cleared to `false` immediately, so a subsequent explicit `<p>` does NOT receive a duplicate `"page_break_before"`.
- **Whitespace-only text chunks:** `handle_text_chunk` only enters the implicit paragraph arm when `!text.trim().is_empty()`, so whitespace between `<div class="pagebreak">` and `<p>` still preserves `pending_page_break` for the `<p>`.

### Acceptance Tests (`src/epub/xhtml/tests.rs`)
- Parse `<div class="pagebreak">Bare text</div><p>Next</p>`: assert the implicit paragraph `"Bare text"` has `"page_break_before"` and `"Next"` does NOT.
- Parse `<hr style="page-break-after:always"/><ruby>漢<rt>かん</rt></ruby><p>After</p>`: assert the implicit ruby paragraph has `"page_break_before"` and `"After"` does NOT.
- Parse `<div class="pagebreak"><blockquote class="pagebreak">Quoted</blockquote></div>`: assert `"page_break_before"` appears only once in the paragraph's `style`.

---

## P2-6: EOF Table-Before-List Finalization, List Overflow Flush, and `saved_parent_blocks` Preservation

### Location & Current Behavior
- **File:** [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2387-L2416) (`handle_end_table_or_list`) and [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2528-L2594) (`finish_eof`)
- **Current Bugs:**
  1. In `finish_eof` (lines 2539–2544), `if self.in_li && self.list_overflow_depth == 0 { self.flush_open_list_item(); }` runs **before** `while !self.table_stack.is_empty() { self.finalize_table_frame(); }`. If an unclosed `<table>` is inside an unclosed `<li>`, `flush_open_list_item` closes `self.in_li = false` before the table is finalized, so `finalize_table_frame` pushes the table into `self.blocks` instead of `self.current_list_item_blocks`.
  2. Line 2539 skips `self.flush_open_list_item()` when `self.list_overflow_depth > 0`, stranding any buffered `self.current_span_text` / `self.current_spans` from a deeply nested (>32 levels) unclosed `<li>` at EOF.
  3. In `handle_end_table_or_list` (lines 2393–2413), when `self.list_stack.pop()` leaves `self.list_stack.is_empty()`, `saved_parent_blocks` is silently dropped instead of being flushed to `self.blocks` before pushing the popped `Block::List`. Similarly, in `finish_eof` (lines 2569–2589), when `self.list_stack` becomes empty after `pop()`, `saved_parent_blocks` is either dropped (when `!items.is_empty()`) or stranded in `self.current_list_item_blocks` (when `items.is_empty()`).

### Required Design
1. **In `handle_end_table_or_list`** (`b"ul" | b"ol"` arm, lines 2393–2413):
   ```rust
   } else if let Some((ordered, items, saved_parent_blocks)) = self.list_stack.pop() {
       let has_items = !items.is_empty();
       if !self.list_stack.is_empty() {
           self.current_list_item_blocks = saved_parent_blocks;
           if has_items {
               let list_id = self.alloc_synthetic_id("list");
               self.current_list_item_blocks.push(Block::List {
                   id: list_id,
                   ordered,
                   items,
               });
           }
       } else {
           if !saved_parent_blocks.is_empty() {
               self.blocks.extend(saved_parent_blocks);
           }
           if has_items {
               let list_id = self.alloc_synthetic_id("list");
               self.blocks.push(Block::List {
                   id: list_id,
                   ordered,
                   items,
               });
           }
       }
   }
   ```
2. **In `finish_eof`** (lines 2537–2594):
   - Finalize `table_stack` **before** flushing open list items so unclosed tables inside `<li>` land in `self.current_list_item_blocks` (while `self.in_li` is still `true`):
     ```rust
     self.flush_open_paragraph();
     self.flush_open_heading();
     while !self.table_stack.is_empty() {
         self.finalize_table_frame();
     }
     if self.in_li {
         self.flush_open_list_item();
     }
     if !self.current_span_text.is_empty() || !self.current_spans.is_empty() {
         self.flush_current_span();
         if self
             .current_spans
             .iter()
             .any(|s| !s.text.trim().is_empty() || s.anchor_id.is_some())
         {
             let p_id = self.alloc_synthetic_id("p");
             let blk = Block::Paragraph {
                 id: p_id,
                 spans: std::mem::take(&mut self.current_spans),
                 style: None,
             };
             if !self.list_stack.is_empty() {
                 self.current_list_item_blocks.push(blk);
             } else {
                 self.blocks.push(blk);
             }
         } else {
             self.current_spans.clear();
         }
     }
     ```
     *(Note: `flush_open_list_item` at line 463 already checks `if self.list_overflow_depth == 0` before moving `self.current_list_item_blocks` into `self.list_stack.last_mut()`, so when `self.list_overflow_depth > 0`, `flush_open_list_item` flushes `current_span_text`/`current_spans` into `self.current_list_item_blocks`, which the `list_stack.pop()` loop then appends to the deepest bounded list.)*
   - In the `while let Some((ordered, mut items, saved_parent_blocks)) = self.list_stack.pop()` loop (lines 2569–2589):
     ```rust
     while let Some((ordered, mut items, saved_parent_blocks)) = self.list_stack.pop() {
         if !self.current_list_item_blocks.is_empty() {
             items.push(std::mem::take(&mut self.current_list_item_blocks));
         }
         if !items.is_empty() {
             let list_id = self.alloc_synthetic_id("list");
             let list_block = Block::List {
                 id: list_id,
                 ordered,
                 items,
             };
             if self.list_stack.is_empty() {
                 if !saved_parent_blocks.is_empty() {
                     self.blocks.extend(saved_parent_blocks);
                 }
                 self.blocks.push(list_block);
             } else {
                 self.current_list_item_blocks = saved_parent_blocks;
                 self.current_list_item_blocks.push(list_block);
             }
         } else if self.list_stack.is_empty() {
             if !saved_parent_blocks.is_empty() {
                 self.blocks.extend(saved_parent_blocks);
             }
         } else {
             self.current_list_item_blocks = saved_parent_blocks;
         }
     }
     if !self.current_list_item_blocks.is_empty() {
         self.blocks.append(&mut self.current_list_item_blocks);
     }
     ```

### Invariants & Edge Cases
- **Unclosed `<table>` inside unclosed `<li>` at EOF:** Table is finalized into `current_list_item_blocks`, then flushed into the list item's `Vec<Block>` inside `Block::List`.
- **Deep list (>32 levels) unclosed at EOF:** Overflow-depth `<li>` text in `current_span_text`/`current_spans` is flushed into `current_list_item_blocks` and preserved inside the depth-32 `Block::List`.
- **Stray `<li>` or unclosed item blocks saved before outermost `<ul>`/`<ol>`:** On `</ul>` or EOF, `saved_parent_blocks` is emitted to `self.blocks` in document order before the `Block::List`.

### Acceptance Tests (`src/epub/xhtml/tests.rs`)
- Parse unclosed `<ul><li>Lead<table><tr><td>Cell</td></tr>` at EOF: assert `blocks` contains one `Block::List` whose single item contains both the `"Lead"` paragraph and the `Block::Table`.
- Parse 35 nested `<ul><li>` tags with text `"Deep"` at the innermost unclosed `<li>` at EOF: assert `"Deep"` is preserved in the resulting `Block::List` (not dropped).
- Parse `<li>Orphan</li>` (or unclosed stray `<li>Orphan` followed by `<ul><li>Child</li></ul>`): assert `"Orphan"` is preserved in `blocks` before the `Block::List` when `</ul>` closes.

---

## P2-7: Validate `$550 location_map`, `$621 yj.location_pid_map`, and `$609`-vs-`$265` Length Parity

### Verified Packager Ion Schemas (`src/packager/locators.rs`)
Verified directly in [locators.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/locators.rs#L25-L179):
1. **`$609 section_position_id_map`** (lines 25–68; per-section `entity_id = sec.sec_sym_id`):
   ```text
   Struct {
     $174 section_name: Symbol(sec_sym_id),
     $181 contains: List [
       [0, sec_eid],                 // Int delta=0, Int sec_eid (prev_len = 1)
       Int(prev_len) | [prev_len, eid], ...
       [prev_len_last, 0]            // terminator: eid == 0
     ]
   }
   ```
   Sum of all delta PIDs in `$181 contains` (`running_pid`) equals `1 + sum(p_len for (_, p_len) in sec.block_info)`.
2. **`$265 position_id_map`** (lines 92–112; singleton `entity_id = SINGLETON_ID`):
   ```text
   Struct {
     $181 contains: List [
       Struct { $174 section_name: Symbol(sec_sym_id), $184 pid: Int(start_pid), $144 length: Int(sec_len) },
       ...
     ]
   }
   ```
   Where `sec_len == 1 + sum(p_len for (_, p_len) in sec.block_info)` — identical to `$609`'s accumulated `running_pid`.
3. **`$550 location_map`** (lines 114–164; singleton `entity_id = SINGLETON_ID`):
   ```text
   List [
     Struct {
       $182 locations: List [
         Struct { $155 id: Int(eid), $143 offset: Int(offset) },
         ...
       ]
     }
   ]
   ```
   Every section calibration / 350-PID step pushes one `{ $155 id, $143 offset }` entry to `$550` and one `Int(pid)` to `$621`.
4. **`$621 yj.location_pid_map`** (lines 166–178; singleton `entity_id = SINGLETON_ID`):
   ```text
   List [
     Struct {
       $182 locations: List [
         Int(pid_0), Int(pid_1), ...
       ]
     }
   ]
   ```

### Location & Current Behavior
- **File:** [validator/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L554-L668) (`validate`, `validate_container`) and [validator/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L680-L1137) (`validate_position_maps`)
- **Current Bug:**
  - `validate()` only dispatches `SYM_POSITION_MAP | SYM_POSITION_ID_MAP | SYM_SECTION_POSITION_ID_MAP` to `validate_position_maps` (lines 563–568), ignoring `SYM_LOCATION_MAP` (`$550`) and `SYM_YJ_LOCATION_PID_MAP` (`$621`).
  - `validate_position_maps` computes `running_pid` for `$609` (lines 1002–1132) and discards it without checking parity against `$265` section `$144 length`.

### Required Design
1. **Add symbol constant** in `src/validator/mod.rs` (near line 69):
   `pub(super) const SYM_LOCATIONS: u32 = KfxSymbol::Locations as u32;` (`$182`)
2. **Validate `$550 location_map` (`validate_location_map`)**:
   - Unwrap annotations (`Self::unwrap_annotated(root_val)`).
   - If `!check_eids` (`!has_storylines && internal_eids.is_empty()`) and `matches!(root, IonValue::Struct(fields) if fields.is_empty())`: return `Ok(None)` (consistent with `$264`/`$265` 0-section placeholder handling).
   - Otherwise require `IonValue::List(buckets)` (else `IllegalField` `chunk_type: SYM_LOCATION_MAP`, `field_id: 0`, `field_name: "location_map"`). If `check_eids && buckets.is_empty()`, reject with `IllegalField` (`chunk_type: SYM_LOCATION_MAP`).
   - For each bucket in `buckets`:
     - Require `IonValue::Struct(bfields)` (else `IllegalField` `chunk_type: SYM_LOCATION_MAP`, `field_id: 0`, `field_name: "location_map"`).
     - Require `SYM_LOCATIONS ($182)` -> `IonValue::List(entries)` (else `IllegalField` `chunk_type: SYM_LOCATION_MAP`, `field_id: SYM_LOCATIONS`, `field_name: "locations"`).
     - For each entry in `entries`:
       - Require `IonValue::Struct(efields)` (else `IllegalField` `chunk_type: SYM_LOCATION_MAP`, `field_id: SYM_LOCATIONS`, `field_name: "locations"`).
       - Require `SYM_ID ($155)` -> `IonValue::Int(eid)` with `*eid >= 0` and `(!check_eids || internal_eids.contains(eid))` (else `IllegalField` `chunk_type: SYM_LOCATION_MAP`, `field_id: SYM_ID`, `field_name: "id"`).
       - Require `SYM_OFFSET ($143)` -> `IonValue::Int(off)` with `let off_u = usize::try_from(*off)` (else `IllegalField` `chunk_type: SYM_LOCATION_MAP`, `field_id: SYM_OFFSET`, `field_name: "offset"`).
       - If `let Some(&max_len) = eid_text_utf16_lens.get(eid)` and `off_u > max_len`, reject with `IllegalField` (`chunk_type: SYM_LOCATION_MAP`, `field_id: SYM_OFFSET`, `field_name: "offset"`).
   - Return `Ok(Some(total_entries))`.
3. **Validate `$621 yj.location_pid_map` (`validate_location_pid_map`)**:
   - Unwrap annotations. If `!check_eids` and `matches!(root, IonValue::Struct(fields) if fields.is_empty())`: return `Ok(None)`.
   - Require `IonValue::List(buckets)` (else `IllegalField` `chunk_type: SYM_YJ_LOCATION_PID_MAP`, `field_id: 0`, `field_name: "yj.location_pid_map"`). If `check_eids && buckets.is_empty()`, reject.
   - Track `prev_pid: Option<usize>` and `total_pids = 0usize`.
   - For each bucket in `buckets`:
     - Require `IonValue::Struct(bfields)` and `SYM_LOCATIONS ($182)` -> `IonValue::List(pids)`.
     - For each item in `pids`:
       - Require `IonValue::Int(pid)` and `usize::try_from(*pid)` (non-negative).
       - Enforce strictly increasing PIDs (`if let Some(prev) = prev_pid && pid_u <= prev` -> `IllegalField` `chunk_type: SYM_YJ_LOCATION_PID_MAP`, `field_id: SYM_LOCATIONS`, `field_name: "locations"`).
       - `prev_pid = Some(pid_u); total_pids += 1;`
   - Return `Ok(Some(total_pids))`.
4. **Cross-check `$550` vs `$621` entry count parity in `validate()`**:
   - When both `validate_location_map` and `validate_location_pid_map` return `Some(n550)` and `Some(n621)` with `n550 != n621`, return `IllegalField` (`chunk_type: SYM_YJ_LOCATION_PID_MAP`, `eid: SINGLETON_ID`, `field_id: SYM_LOCATIONS`, `field_name: "locations"`).
5. **Validate `$609` vs `$265` section `$144 length` parity**:
   - Extend `validate_position_maps` to return `PositionMapSummary` (or populate a `PositionMapParityState` collected across `validate()`):
     - From `$265 position_id_map`: for each entry with `SYM_SECTION_NAME: Symbol(sec_sym)` and `SYM_LENGTH: Int(len)` (after validating `SYM_PID`, `SYM_LENGTH`, and `SYM_EID` so existing `pid_map_dangling_eid` test behavior is preserved), record `sec_sym -> len_u` in `pid_map_section_lengths: HashMap<u32, usize>` (rejecting duplicate `sec_sym` entries in `$265`).
     - From `$609 section_position_id_map`: if `SYM_SECTION_NAME ($174)` is present, verify `IonValue::Symbol(s) if *s == ent.entity_id` (else `IllegalField` `chunk_type: SYM_SECTION_POSITION_ID_MAP`, `field_id: SYM_SECTION_NAME`, `field_name: "section_name"`), and record `ent.entity_id -> running_pid` in `spidm_section_lengths: HashMap<u32, usize>`.
   - After the entity loop in `validate()`:
     - For each `(sec_sym, &spidm_len)` in `&spidm_section_lengths`, if `pid_map_section_lengths` is `Some(ref p265_lens)` and `p265_lens.get(sec_sym)` is `Some(&p265_len)` with `spidm_len != p265_len`, return `IllegalField` (`chunk_type: SYM_SECTION_POSITION_ID_MAP`, `eid: *sec_sym`, `field_id: SYM_LENGTH`, `field_name: "length"`).
   - In `validate_container()` (when `!section_ids.is_empty()`, where all required singletons and `$609` entities are present):
     - Also verify every `sec_id` in `&section_ids` has an entry with `$144 length` in `$265` matching `$609`'s `running_pid`.

### Invariants & Edge Cases
- **0-section empty containers:** Empty `Struct([])` for `$264`, `$265`, `$550`, `$621` remains valid when `!has_storylines && internal_eids.is_empty()`.
- **Existing test update note (`src/validator/tests.rs` lines 1463–1515):** In `test_validator_p1_11_required_singletons_609_and_181_contains` step 3 (`with_sec`), `$264` and `$265` were populated while `$550` and `$621` remained `empty_struct`. Because `validate_container()` calls `self.validate()?` before checking missing `$609`, step 3 must populate valid `$550` (`[{ $182: [{ $155: 900, $143: 0 }] }]`) and `$621` (`[{ $182: [0] }]`) alongside `$264`/`$265` so `validate()` reaches the missing-`$609` check.

### Acceptance Tests (`src/validator/tests.rs`)
- Reject `$550` with non-list root, missing `$182 locations`, dangling internal EID (`$155`), negative/non-int `$143 offset`, and UTF-16 out-of-bounds offset.
- Reject `$621` with non-list root, missing `$182 locations`, negative PID, non-strictly-increasing PID (e.g., `[0, 0]` or `[350, 100]`), and count mismatch against `$550`.
- Reject `$609`-vs-`$265` section `$144 length` mismatch (both in `validate()` when both `$265` and `$609` exist, and in `validate_container()` when `$265` omits a section's `$144 length`).

---

## P2-8: Pre-Built Deterministic `href_lc_to_id` for Image Resolution

### Location & Current Behavior
- **Files:**
  - [epub/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L580-L632) (`href_to_id` construction) and [epub/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L753-L768) (`parse_xhtml_with_css_context_and_cache` calls)
  - [xhtml/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/mod.rs#L230-L271) (`parse_xhtml_with_css_context_and_cache`, `parse_xhtml_core`)
  - [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L22-L90) (`XhtmlParser`) and [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L792-L810) (`parse_image_block`)
- **Current Bug:** `parse_image_block` (lines 793–798) falls back to `self.href_to_id.iter().find(|(k, _)| k.eq_ignore_ascii_case(resolved))`, which is $O(M)$ per image and non-deterministic if two manifest items differ only by case (due to `HashMap` randomized iteration order).

### Required Design
1. **Pre-build `href_lc_to_id: HashMap<String, String>` deterministically in `src/epub/mod.rs`** (lines 582–631, where `manifest_items` is already sorted at line 541 by `(a.id, a.href)`):
   - In the first loop over `&manifest_items` (exact paths + IDs):
     For each key in `[&full_path, &decoded_full_path, &item.href, &clean_href, &decoded_href, &decoded_clean_href, &item.id]`:
     `href_lc_to_id.insert(key.to_lowercase(), item.id.clone());`
   - In the second loop over `&manifest_items` (bare filename fallbacks, lines 619–631):
     ```rust
     href_lc_to_id
         .entry(file_name.to_lowercase())
         .or_insert_with(|| item.id.clone());
     href_lc_to_id
         .entry(decoded_file_name.to_lowercase())
         .or_insert_with(|| item.id.clone());
     ```
2. **Thread `href_lc_to_id: Option<&'a HashMap<String, String>>`** without breaking public `XhtmlLinkContext` or public `parse_xhtml_*` signatures:
   - Update `pub(crate) fn parse_xhtml_with_css_context_and_cache` and `fn parse_xhtml_core` in `src/epub/xhtml/mod.rs` to accept `href_lc_to_id: Option<&HashMap<String, String>>` (passing `None` from public `parse_xhtml_with_css_and_context` and `parse_xhtml_with_warnings`, and `Some(&href_lc_to_id)` from `src/epub/mod.rs` lines 753 and 761).
   - Add `href_lc_to_id: Option<&'a HashMap<String, String>>` to `XhtmlParser<'a, 'w>` and `XhtmlParser::new`.
3. **Replace the linear scan in `parse_image_block`** (`src/epub/xhtml/parser.rs` lines 792–799):
   ```rust
   let resolved_hit = resolved_archive_path.as_deref().and_then(|resolved| {
       self.href_to_id.get(resolved).or_else(|| {
           self.href_lc_to_id
               .and_then(|m| m.get(&resolved.to_lowercase()))
       })
   });
   ```

### Invariants & Edge Cases
- **Determinism:** `manifest_items` is sorted by `(id, href)` before populating `href_lc_to_id`; exact paths always take precedence over bare filename fallbacks (`entry(...).or_insert_with(...)`).
- **Zero $O(M)$ `iter().find(...)`:** `parse_image_block` performs only $O(1)$ hash lookups.
- **Public API compatibility:** All existing `EpubReader::parse_xhtml_*`, `xhtml::parse_xhtml_*`, and `XhtmlLinkContext` callers remain untouched and backwards-compatible.

### Acceptance Tests (`src/epub/mod.rs`, `src/epub/xhtml/tests.rs`)
- Build an EPUB in memory with mixed-case image paths (`OEBPS/Images/Fig1.PNG` referenced as `../images/fig1.png`): verify `EpubReader::read_epub` resolves `Block::Image.resource_id` deterministically to the manifest item ID.
- Verify colliding bare filenames (`OEBPS/ch1/fig.jpg` vs `OEBPS/ch2/fig.jpg`) never overwrite exact paths in `href_lc_to_id`.

---

## P2-9: Bounded `ElementStyleCache` (16,384 Cap) and Cached `:link`/`:visited` Lookups

### Location & Current Behavior
- **Files:**
  - [css.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/css.rs#L67-L191) (`ElementStyleCache`)
  - [parser.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1675-L1692) (`handle_start_inline_tag`, `b"a"` arm)
- **Current Bug:**
  1. `ElementStyleCache` (`style_cache`, `first_letter_cache`, `decl_cache`, `parsed_decl_cache`) grows without bound across pathological documents with thousands of unique `(tag, class_attr)` combinations.
  2. In `parser.rs` lines 1675–1692, `<a href>` calls `self.css.link_unvisited_decls_for("a", class_attr.as_deref())` and `self.css.link_visited_decls_for("a", class_attr.as_deref())` + `sanitize_link_state_decls` directly without caching, re-evaluating the CSS cascade and re-sanitizing on every `<a>` tag.

### Required Design
1. **Define cache bound & add `:link`/`:visited` maps in `src/css.rs`:**
   ```rust
   pub const MAX_STYLE_CACHE_ENTRIES: usize = 16_384;

   #[derive(Debug, Clone, Default)]
   pub struct ElementStyleCache {
       style_cache: RefCell<StyleTokenCache>,
       first_letter_cache: RefCell<StyleTokenCache>,
       decl_cache: RefCell<StyleDeclCache>,
       parsed_decl_cache: RefCell<StyleParsedDeclCache>,
       link_unvisited_cache: RefCell<StyleTokenCache>,
       link_visited_cache: RefCell<StyleTokenCache>,
   }
   ```
2. **Enforce `MAX_STYLE_CACHE_ENTRIES` across all 6 maps via a single shared helper** on `ElementStyleCache`:
   ```rust
   fn get_or_resolve_capped<V, F>(
       cell: &RefCell<HashMap<OwnedStyleKey, V>>,
       tag: &str,
       class_attr: Option<&str>,
       resolve: F,
   ) -> V
   where
       V: Clone,
       F: FnOnce(&str, Option<&str>) -> V,
   {
       let lookup = BorrowedStyleKey(tag, class_attr);
       if let Some(cached) = cell.borrow().get(&lookup as &dyn StyleKeyRef) {
           return cached.clone();
       }
       let resolved = resolve(tag, class_attr);
       let mut map = cell.borrow_mut();
       if map.len() < MAX_STYLE_CACHE_ENTRIES {
           map.insert(
               OwnedStyleKey(tag.to_string(), class_attr.map(str::to_string)),
               resolved.clone(),
           );
       }
       resolved
   }
   ```
   - Route `get_or_resolve_style`, `get_or_resolve_first_letter`, `get_or_resolve_declarations`, `get_or_resolve_decls` (which caches `Arc<[(Cow<'static, str>, String)]>`, so `V::clone()` is an $O(1)$ `Arc::clone`), plus two new methods:
     - `pub fn get_or_resolve_link_unvisited<F>(&self, tag: &str, class_attr: Option<&str>, resolve: F) -> Vec<String>`
     - `pub fn get_or_resolve_link_visited<F>(&self, tag: &str, class_attr: Option<&str>, resolve: F) -> Vec<String>`
     through `Self::get_or_resolve_capped`.
   - Update `ElementStyleCache::clear(&self)` to clear `link_unvisited_cache` and `link_visited_cache` as well.
3. **Wire `<a href>` in `src/epub/xhtml/parser.rs` (lines 1675–1692):**
   ```rust
   if href.is_some() && self.css.has_link_pseudo() {
       let unvisited = self.style_cache.get_or_resolve_link_unvisited(
           "a",
           class_attr.as_deref(),
           |t, c| {
               let decls = self.css.link_unvisited_decls_for(t, c);
               if decls.is_empty() {
                   Vec::new()
               } else {
                   sanitize_link_state_decls(&decls, "link_unvisited_")
               }
           },
       );
       if !unvisited.is_empty() {
           push_unique_tokens(&mut css_tokens, unvisited);
       }
       let visited = self.style_cache.get_or_resolve_link_visited(
           "a",
           class_attr.as_deref(),
           |t, c| {
               let decls = self.css.link_visited_decls_for(t, c);
               if decls.is_empty() {
                   Vec::new()
               } else {
                   sanitize_link_state_decls(&decls, "link_visited_")
               }
           },
       );
       if !visited.is_empty() {
           push_unique_tokens(&mut css_tokens, visited);
       }
   }
   ```

### Invariants & Edge Cases
- **Hard cap invariant:** None of the 6 `HashMap`s in `ElementStyleCache` ever exceed `MAX_STYLE_CACHE_ENTRIES` (`16_384`), even under `16_385+` distinct `(tag, class_attr)` keys. Entries beyond `16_384` still resolve accurately via `resolve(tag, class_attr)` without insertion or eviction thrashing.
- **Zero-allocation cache hits:** `BorrowedStyleKey(tag, class_attr)` probes without allocating `String`s.
- **Cache invalidation:** `ElementStyleCache::clear()` clears all 6 maps.

### Acceptance Tests (`src/css.rs`)
- Insert `MAX_STYLE_CACHE_ENTRIES + 64` unique keys into each cache method (`style`, `first_letter`, `declarations`, `decls`, `link_unvisited`, `link_visited`) and assert each internal map `.borrow().len() == MAX_STYLE_CACHE_ENTRIES`.
- Verify `get_or_resolve_link_unvisited` and `get_or_resolve_link_visited` invoke their `resolve` closure only once for repeated `("a", Some("ext"))` lookups, return identical tokens, and recompute after `clear()`.

---

## P2-10: Eliminate Duplicate Nested `on_drop` Dispatch in Converter Pane

### Location & Current Behavior
- **File:** [converter.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/converter.rs#L31-L70)
- **Symbol:** `KindleStudio::render_converter_pane` (`single_converter_scroll` and `dropzone_card`)
- **Current Bug:** Both the parent `div().id("single_converter_scroll")` (line 40) and its child `div().id("dropzone_card")` (line 65) attach `.on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| { for path in paths.paths() { this.handle_incoming_path(path, cx); } }))`. Dropping files onto `dropzone_card` bubbles the GPUI drop event up to `single_converter_scroll`, invoking `handle_incoming_path` twice per file and spuriously surfacing duplicate-EPUB status warnings.

### Required Design
Remove the redundant `.on_drop(...)` listener from `dropzone_card` (lines 65–69) while retaining:
- `.drag_over::<ExternalPaths>(...)` on `dropzone_card` (lines 60–64) for visual amber border/hover highlight, and
- `.drag_over::<ExternalPaths>(...)` + `.on_drop(...)` on `single_converter_scroll` (lines 39–44) so dropping anywhere inside the converter pane (including over `dropzone_card`) dispatches `handle_incoming_path` **exactly once**.

### Invariants & Edge Cases
- Dropping onto `dropzone_card` OR onto the surrounding scroll area below `dropzone_card` triggers `single_converter_scroll`'s single `on_drop` listener once per dropped path.
- Clicking `dropzone_card` continues to open `prompt_for_paths` (`on_click`, lines 84–100).

### Acceptance Tests
- Structural verification via `cargo check --features gui` / `cargo clippy --features gui --all-targets` plus static check confirming `single_converter_scroll` is the sole `on_drop` target in `render_converter_pane` (GPUI `on_drop` event dispatch requires a live windowing session).

---

## P2-11: Fix `convert_single_epub` / `enqueue_drop_jobs_state` Status Transitions

### Location & Current Behavior
- **File:** [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L531-L571) (`apply_conversion_outcome`), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1616-L1685) (`try_prepare_single_convert`, `convert_single_epub`), [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1724-L1799) (`enqueue_drop_jobs_state`), and [actions.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1861-L1895) (`spawn_drop_workers`)
- **Current Bugs:**
  1. `try_prepare_single_convert` (lines 1654–1661) mutates `item.status = LocalEpubStatus::Processing { stage: "Starting...".into(), progress: 5 }` *before* `enqueue_drop_jobs_state` runs — even when all 4 worker slots are busy and the job must wait in `drop_queue`.
  2. `enqueue_drop_jobs_state` (lines 1724–1799) sets `TaskStatus::Queued` on `self.tasks` but never updates matching `self.folder_state.items` to `LocalEpubStatus::InQueue`.
  3. `spawn_drop_workers` (lines 1882–1890) transitions `TaskStatus::Queued -> TaskStatus::Converting` when a worker pops a `DropJob`, but never transitions the matching `LocalEpubItem` from `InQueue` to `Processing { stage: "Starting...".into(), progress: 5 }`.
  4. In `apply_conversion_outcome` (lines 538–570) and `apply_conversion_progress` (line 499), matching `folder_state.items` solely by `i.path == target_path` fails to clear `InQueue` / `Processing` when a symlink pointing to a folder item's `canonical_path` was enqueued.

### Required Design
1. **Remove premature `Processing` mutation from `try_prepare_single_convert`** (`src/ui/app/actions.rs` lines 1653–1661):
   ```rust
   let size_opt = self
       .folder_state
       .items
       .iter()
       .find(|i| i.path == path || i.canonical_path == norm)
       .map(|i| i.file_size_str.clone());
   ```
2. **Set `LocalEpubStatus::InQueue` on enqueue in `enqueue_drop_jobs_state`** (`src/ui/app/actions.rs` lines 1738–1767):
   Inside the `for (path, norm, size_opt) in items` loop, after `!self.active_conversion_paths.insert(norm.clone())` succeeds:
   ```rust
   if let Some(item) = self
       .folder_state
       .items
       .iter_mut()
       .find(|i| i.path == path || i.canonical_path == norm)
   {
       item.status = LocalEpubStatus::InQueue;
       folder_dirty = true;
   }
   ```
   And if `folder_dirty`, call `self.mark_folder_items_dirty();`.
3. **Add `pub(super) fn mark_drop_job_started_state(&mut self, task_id: u64, path: &Path)` and call it on dequeue in `spawn_drop_workers`** (`src/ui/app/actions.rs` lines 1881–1891):
   ```rust
   pub(super) fn mark_drop_job_started_state(&mut self, task_id: u64, path: &Path) {
       if let Some(t) = self.tasks.iter_mut().find(|t| t.id == task_id) {
           t.status = TaskStatus::Converting;
           t.progress = 0.05;
       }
       let norm_opt = self.active_canonical_by_raw.get(path);
       if let Some(item) = self
           .folder_state
           .items
           .iter_mut()
           .find(|i| i.path == path || norm_opt.is_some_and(|norm| &i.canonical_path == norm))
       {
           item.status = LocalEpubStatus::Processing {
               stage: "Starting...".into(),
               progress: 5,
           };
           self.mark_folder_items_dirty();
       }
   }
   ```
   In `spawn_drop_workers` (lines 1882–1890), replace the inline `self.tasks` update with `this.mark_drop_job_started_state(job.task_id, &job.path);`.
4. **Resolve canonical match in `apply_conversion_outcome` and `apply_conversion_progress`:**
   - In `apply_conversion_outcome` (lines 538–567), capture `norm_opt = if !target_path.as_os_str().is_empty() { let norm = self.active_canonical_by_raw.remove(target_path)...; ... Some(norm) } else { None };` and resolve the effective item path in `self.folder_state.items` (`find(|i| i.path == target_path || norm_opt.as_ref().is_some_and(|n| &i.canonical_path == n))`) when updating `folder_state.items` (or pass the matched `item.path` as `effective_folder_path`). Same in `apply_conversion_progress` (using `self.active_canonical_by_raw.get(target_path)`). This guarantees symlink drops never leave a folder item stuck in `InQueue`/`Processing` after completion or cancellation (including existing test `test_active_conversion_paths_dedup` at line 3608).

### Invariants & Edge Cases
- **Enqueue before dequeue:** Calling `try_prepare_single_convert` leaves `item.status` unchanged; calling `enqueue_drop_jobs_state` transitions matching `LocalEpubItem` to `LocalEpubStatus::InQueue` and `ConversionTask` to `TaskStatus::Queued`.
- **Saturated queue:** When 4 workers are already busy, a 5th single-click/drop book remains `LocalEpubStatus::InQueue` until a worker actually pops it and calls `mark_drop_job_started_state`, which transitions it to `LocalEpubStatus::Processing { stage: "Starting...".into(), progress: 5 }`.
- **Epoch tracking:** `mark_folder_items_dirty()` is called whenever `item.status` transitions to `InQueue` or `Processing`.

### Acceptance Tests (`src/ui/app/actions.rs`)
- Verify `try_prepare_single_convert` does NOT mutate `folder_state.items[0].status` from `Unconverted`.
- Verify `enqueue_drop_jobs_state` transitions matching `folder_state.items[0].status` to `LocalEpubStatus::InQueue` and bumps `folder_items_epoch`.
- Verify `mark_drop_job_started_state(task_id, &path)` transitions both `tasks[0].status` (`TaskStatus::Converting`) and `folder_state.items[0].status` (`LocalEpubStatus::Processing { stage: "Starting...".into(), progress: 5 }`).
- Verify `apply_conversion_outcome(..., ConversionOutcome::Cancelled)` resets `InQueue` / `Processing` back to `Unconverted` (for both direct paths and symlink drops).

---

## P2-12: Cancel `scan_cancel_token` in `KindleStudio::drop`

### Location & Current Behavior
- **File:** [ui/app/mod.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/mod.rs#L312-L326)
- **Symbol:** `impl Drop for KindleStudio`
- **Current Bug:** `KindleStudio::drop` clears `drop_queue`/`batch_queue` and signals `batch_cancel_token`, but ignores `self.scan_cancel_token`. If the window closes during an active folder scan, the background directory walk continues until the next 60 ms poll tick detects entity drop.

### Required Design
In `KindleStudio::drop` (`src/ui/app/mod.rs` lines 312–326):
```rust
        if let Some(token) = self.scan_cancel_token.take() {
            token.store(true, std::sync::atomic::Ordering::Release);
        }
```

### Invariants & Edge Cases
- Matches `Ordering::Acquire` loads in `scan_local_epub_directory_with_progress` (`src/ui/state.rs:868,874,939,965`) and `cancel_folder_scan` (`src/ui/app/actions.rs:1000`).
- Safe no-op when `self.scan_cancel_token` is `None`.

### Acceptance Tests (`src/ui/app/actions.rs` or `src/ui/app/mod.rs`)
- Unit test instantiating `KindleStudio::new_for_test()`, attaching `let token = Arc::new(AtomicBool::new(false)); studio.scan_cancel_token = Some(token.clone());`, dropping `studio`, and asserting `token.load(Ordering::Acquire)`.

---

## P2-13: Guard `build.rs` Host `/usr/lib*` Probing & Fix `cargo:warning=` Output Stream

### Location & Current Behavior
- **File:** [build.rs](file:///home/drew/github/hwanjongyu/kfx_converter/build.rs#L1-L114)
- **Current Bugs:**
  1. Lines 13–85 probe host `/usr/lib/x86_64-linux-gnu/libxkbcommon-x11.so.0`, `/usr/lib64/libxkbcommon-x11.so.0`, and `/usr/lib/libxkbcommon-x11.so.0` whenever `CARGO_CFG_TARGET_OS == "linux"` and `#[cfg(unix)]`, without verifying that the **host** OS, architecture, and target triple match the target (for example, cross-compiling `x86_64-unknown-linux-gnu` -> `aarch64-unknown-linux-gnu` or `x86_64-unknown-linux-musl` or macOS -> Linux). In the `aarch64` arm (lines 35–39) and `_` fallback arm (lines 40–45), `/usr/lib64/libxkbcommon-x11.so.0` and `/usr/lib/libxkbcommon-x11.so.0` resolve to host `x86_64` shared objects and emit `cargo:rustc-link-search=native=...` for a foreign target.
  2. Line 106 uses `eprintln!("cargo:warning=Failed to compile Windows resources: {}", e);` (stderr) instead of `println!` (stdout), preventing Cargo from parsing the warning directive.

### Required Design
1. **Emit rerun directives for `HOST`, `TARGET`, and `CARGO_CFG_TARGET_ENV`** at the top of `main()` in `build.rs`:
   ```rust
   println!("cargo:rerun-if-env-changed=HOST");
   println!("cargo:rerun-if-env-changed=TARGET");
   println!("cargo:rerun-if-env-changed=CARGO_CFG_TARGET_ENV");
   ```
2. **Guard host `/usr/lib*` probing** in the `"linux"` arm (lines 13–85):
   ```rust
   let target_arch = std::env::var("CARGO_CFG_TARGET_ARCH").unwrap_or_default();
   let target_env = std::env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();
   let host_triple = std::env::var("HOST").unwrap_or_default();
   let target_triple = std::env::var("TARGET").unwrap_or_default();
   let same_triple =
       !host_triple.is_empty() && !target_triple.is_empty() && host_triple == target_triple;
   let is_native_linux_gnu = std::env::consts::OS == "linux"
       && std::env::consts::ARCH == target_arch
       && (target_env.is_empty() || target_env == "gnu")
       && (host_triple.is_empty() || target_triple.is_empty() || same_triple);
   ```
   - Only run host `/usr/lib*` probing and symlink creation when `is_native_linux_gnu` is `true`!
   - Restrict `system_candidates` inside the native guard to arch-matched paths (`"x86_64"` -> `x86_64-linux-gnu` / `lib64` / `lib`; `"aarch64"` -> `aarch64-linux-gnu` / `lib64` / `lib`; `_` -> `&["/usr/lib64/libxkbcommon-x11.so.0", "/usr/lib/libxkbcommon-x11.so.0"]`, never `x86_64-linux-gnu` or `aarch64-linux-gnu`).
3. **Fix Windows resource warning stream** (`build.rs` line 106):
   ```rust
   println!("cargo:warning=Failed to compile Windows resources: {}", e);
   ```

### Invariants & Edge Cases
- **Cross-compilation (`x86_64` -> `aarch64`, `gnu` -> `musl`, macOS -> Linux):** `is_native_linux_gnu == false`, so zero host `/usr/lib*` symlinks or `cargo:rustc-link-search` directives are emitted.
- **Native Linux GUI build (`x86_64-unknown-linux-gnu` on `x86_64` Linux, or `aarch64` on `aarch64` Linux):** Preserves automatic `libxkbcommon-x11.so` symlink fallback in `OUT_DIR/native-libs`.
- **Windows warning directive:** Written to stdout via `println!` so Cargo displays it reliably.

### Acceptance Tests
- Factor `should_probe_host_linux_libs(host_os, host_arch, host_triple, target_os, target_arch, target_env, target_triple) -> bool` (or verify via `build.rs` / unit test / `cargo check --target aarch64-unknown-linux-gnu` when target std is installed) confirming:
  - `("linux", "x86_64", "x86_64-unknown-linux-gnu", "linux", "x86_64", "gnu", "x86_64-unknown-linux-gnu") -> true`
  - `("linux", "x86_64", "x86_64-unknown-linux-gnu", "linux", "aarch64", "gnu", "aarch64-unknown-linux-gnu") -> false`
  - `("macos", "aarch64", "aarch64-apple-darwin", "linux", "aarch64", "gnu", "aarch64-unknown-linux-gnu") -> false`
  - `("linux", "x86_64", "x86_64-unknown-linux-gnu", "linux", "x86_64", "musl", "x86_64-unknown-linux-musl") -> false`
- Confirm `build.rs` contains zero `eprintln!("cargo:` occurrences.

---

## P2-14: macOS `F_FULLFSYNC` in `transfer.rs` & Linux `XDG_RUNTIME_DIR` GVFS Discovery in `device.rs`

### Location & Current Behavior
- **Files:**
  - [transfer.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L299-L315) (`sync_to_device_unlocked`)
  - [device.rs](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1103-L1114) (`detect_device_info_with_override`)
- **Current Bugs:**
  1. In `transfer.rs` lines 310–314, `#[cfg(all(unix, not(target_os = "linux")))]` calls global `libc::sync()`, which on macOS does not issue `F_FULLFSYNC` (`DKIOCSYNCHRONIZECACHE`) to flush the USB drive's hardware write cache and stalls unrelated volumes.
  2. In `device.rs` lines 1106–1113, Linux GVFS discovery hardcodes `format!("/run/user/{}/gvfs", uid)` and ignores `$XDG_RUNTIME_DIR/gvfs`.

### Required Design
1. **Use `libc::fcntl(fd, libc::F_FULLFSYNC)` on macOS in `src/sync/transfer.rs`** (lines 310–314):
   ```rust
   #[cfg(target_os = "macos")]
   if !is_mtp_path(device_root) {
       use std::os::unix::io::AsRawFd;
       let synced = std::fs::File::open(&dest_kfx_path)
           .or_else(|_| std::fs::File::open(device_root))
           .is_ok_and(|f| {
               // SAFETY: `f` is an open `File` whose raw fd remains valid for `fcntl(F_FULLFSYNC)`.
               unsafe { libc::fcntl(f.as_raw_fd(), libc::F_FULLFSYNC) != -1 }
           });
       if !synced {
           // SAFETY: `libc::sync` takes no arguments and flushes kernel buffers without pointer access.
           unsafe { libc::sync() };
       }
   }
   #[cfg(all(unix, not(any(target_os = "linux", target_os = "macos"))))]
   if !is_mtp_path(device_root) {
       // SAFETY: `libc::sync` takes no arguments and flushes kernel buffers without pointer access.
       unsafe { libc::sync() };
   }
   ```
2. **Respect `XDG_RUNTIME_DIR` in Linux GVFS discovery in `src/sync/device.rs`**:
   Add pure helper (compiled under `#[cfg(any(target_os = "linux", test))]`):
   ```rust
   #[cfg(any(target_os = "linux", test))]
   pub(crate) fn gvfs_candidate_dirs(
       xdg_runtime_dir: Option<&std::ffi::OsStr>,
       uid: u32,
   ) -> Vec<PathBuf> {
       let mut dirs = Vec::new();
       if let Some(runtime_dir) = xdg_runtime_dir.filter(|v| !v.is_empty()) {
           let path = Path::new(runtime_dir);
           if path.is_absolute() {
               dirs.push(path.join("gvfs"));
           }
       }
       let fallback = PathBuf::from(format!("/run/user/{}/gvfs", uid));
       if !dirs.iter().any(|d| d == &fallback) {
           dirs.push(fallback);
       }
       dirs
   }
   ```
   And update `detect_device_info_with_override` (lines 1104–1113):
   ```rust
   #[cfg(target_os = "linux")]
   {
       // SAFETY: `libc::getuid` is a pure POSIX query with no arguments or pointer dereferences.
       let uid = unsafe { libc::getuid() };
       let xdg_runtime_dir = std::env::var_os("XDG_RUNTIME_DIR");
       let usb_kindle_present = probe_unmounted_usb_kindle().is_some();
       for gvfs_dir in gvfs_candidate_dirs(xdg_runtime_dir.as_deref(), uid) {
           if let Some(info) = detect_gvfs_mtp_kindle_in_dir(&gvfs_dir, usb_kindle_present) {
               return Some(info);
           }
       }
   }
   ```

### Invariants & Edge Cases
- **macOS `F_FULLFSYNC`:** Issues `fcntl(fd, F_FULLFSYNC)` on `dest_kfx_path` (falling back to `device_root` if needed), and only falls back to `libc::sync()` if opening fails or `fcntl` returns `-1`.
- **`XDG_RUNTIME_DIR` validation:** Empty or relative `XDG_RUNTIME_DIR` values are ignored per the XDG Base Directory Specification; valid absolute `XDG_RUNTIME_DIR` is checked first (`$XDG_RUNTIME_DIR/gvfs`), with `/run/user/{uid}/gvfs` checked next (deduplicated when identical, covering sandboxed environments like Flatpak).

### Acceptance Tests (`src/sync/device.rs`, `src/sync/transfer.rs`)
- Unit test `gvfs_candidate_dirs`:
  - `Some("/tmp/xdg_rt")` with `uid = 1000` -> `["/tmp/xdg_rt/gvfs", "/run/user/1000/gvfs"]`.
  - `Some("/run/user/1000")` with `uid = 1000` -> `["/run/user/1000/gvfs"]` (deduplicated).
  - `None`, `Some("")`, and `Some("relative/path")` -> `["/run/user/1000/gvfs"]`.
  - End-to-end check calling `detect_gvfs_mtp_kindle_in_dir` on the resolved `$XDG_RUNTIME_DIR/gvfs` temp directory.
- On `transfer.rs`: existing sync tests pass on Linux; macOS `F_FULLFSYNC` branch is verified by code inspection (and macOS CI compilation/tests if run on macOS).
