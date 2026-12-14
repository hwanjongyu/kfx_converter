# Technical Specification: Dec 8 Multi-Model Review — P2 Medium Remediation (`P2-1` through `P2-10`)

**Status:** Draft (Phase 1 Specification)  
**Date:** 2026-12-13  
**Source Audit:** [`docs/multi_model_review_report_2026-12-08.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/multi_model_review_report_2026-12-08.md)  
**Target Baseline:** `HEAD 6b4e902` (`Cargo.toml` version `0.1.3`; zero new external crates; `Cargo.toml` / `Cargo.lock` and `docs/specs/spec-fix-p2-dec8-review.md` remain untouched)  
**Scope:** Complete, non-breaking remediation of all 10 `P2 Medium` findings (`P2-1` through `P2-10`) across EPUB/XHTML parsing, media validation, KFX preflight validation, conversion pipeline hardening, desktop UI / CI, test maintainability, warning plumbing, and technical documentation.

---

## Overview & Dependency Impact

| ID | Affected Files | Primary Defect | Summary of Fix |
|----|----------------|----------------|----------------|
| **P2-1** | `src/epub/xhtml/parser.rs`, `src/epub/ruby.rs` | Unclosed or nested `<ruby>` leaks `in_ruby = true` across blocks/cells/EOF and drops trailing text | Add `XhtmlParser::flush_open_ruby(&mut self, inside_cell: bool)` and invoke at `</ruby>`, nested `<ruby>`, `flush_open_paragraph`, `flush_open_heading`, `flush_open_list_item`, table cell/caption boundaries, and `finish_eof` |
| **P2-2** | `src/media.rs`, `src/packager/resources.rs`, `src/enhancements/cover.rs`, `src/packager/tests/resources.rs`, `tests/pipeline_tests.rs` | `CoverOptimizer::optimize_content_image` returns raw bytes after header-only dimension checks; `is_valid_safe_gif` bypasses decode failures | Keep pre-decode bomb check, unconditionally call `decode_with_safety_limits(data)?` before zero-reencode return, remove `is_valid_safe_gif` decode bypass, and update 3 legacy 0-frame GIF test stubs |
| **P2-3** | `src/validator/mod.rs`, `src/validator/walk.rs` | Bounds checks skip non-`$145` EIDs; `$265` allows duplicate/overlapping PIDs & missing `$174`/`$144`; `$609` allows orphan/missing `$174`; `$157` skips `$173 == entity_id`; `$164`/`$417` skips non-JPG/PNG/GIF validation | Seed `0` UTF-16 len for non-`$145` EIDs; reject `$265` duplicate/overlapping PIDs and missing `$174`/`$144`; reject orphan `$609` and missing `$609` `$174`; enforce `$157` `$173 == entity_id`; validate non-empty `$417` & recognized `$162` MIME formats |
| **P2-4** | `src/pipeline.rs`, `src/sync/mod.rs` | `log_pipeline_event` allows `\n`/`\r`/ANSI log injection; ancestor Kindle root discovery triggers on unmounted host `documents/` + `.system/` | Sanitize C0/C1/ESC/newline control chars in `append_conversion_log_at`; expose `KindleSync::is_mounted_kindle_root` and require mounted root or explicit `KINDLE_ROOT`/`KINDLE_MOUNT_PATH` match for ancestor auto-discovery |
| **P2-5** | `src/ui/app/actions.rs`, `.github/workflows/ci.yml` | Linux `spawn_file_manager` lacks non-symlink/canonical guards & spawns unbounded reaper threads; CI only `cargo check`s `--features gui` | Harden `build_file_manager_command` (`is_absolute()`) and `spawn_file_manager` (non-symlink + canonicalize + bounded `try_wait()` child pool); upgrade CI to run `cargo test --locked --no-default-features --features gui --bin kfx-studio` |
| **P2-6** | `src/packager/tests/styles_and_metadata.rs` | Style tests assert hardcoded positional SIDs (`852 + N`, `890`) | Resolve style SIDs by name via `$ion_symbol_table` (`syms.get_id("style_...")`) |
| **P2-7** | `src/ir.rs`, `src/sync/catalog.rs`, `src/util.rs`, `src/lib.rs`, `src/ui/state.rs` | Duplicated resource lookup, catalog derivation, byte-size, and relative-time formatters | Unify `BookIR::resolve_resource_key` with `ResourceKeyIndex` canonical matching; call `format_size_bytes` and `derive_title_author_from_rel` in `scan_dir_recursive`; share `format_file_size` and `format_relative_time` via `src/util.rs` / `lib.rs` |
| **P2-8** | `src/epub/mod.rs`, `src/enhancements/word_wise.rs`, `src/ir.rs`, `src/ui/app/actions.rs`, `src/ui/state.rs` | Five >1,100-line inline `#[cfg(test)] mod tests` blocks bloat production files | Extract inline `mod tests` into sibling `tests.rs` / `*_tests.rs` files via `#[cfg(test)] #[path = "..."] mod tests;` without changing visibility or behavior |
| **P2-9** | `src/pipeline.rs`, `src/epub/archive.rs`, `src/epub/mod.rs`, `src/packager/core.rs`, `src/packager/resources.rs`, `src/main.rs`, `src/ui/state.rs`, `src/sync/transfer.rs` | Library `eprintln!` warnings invisible in Windows GUI & logs; double 200ms sleeps under `DEVICE_SYNC_LOCK` | Add `warnings: Vec<String>` to `ConversionReport`, `EpubReadOutcome`, `KfxPackager`, and `ConversionResult`; eliminate double 200ms sleep in `sync::transfer` and skip settle on MTP / unmounted paths |
| **P2-10** | `docs/CLI_GUIDE.md`, `docs/FORMAT_SPEC.md`, `docs/YELLOWJACKET.md`, `docs/WORD_WISE.md`, `docs/ARCHITECTURE.md` | Docs drift from `HEAD` (`0.1.3`, `--inspect`, `$175` Symbol, UTF-16, PID `$550`/`$621`, `style_dropcap`, `$note_1`, `MAIN_DB`, module paths) | Synchronize all five docs accurately with `HEAD` + P2-8 test paths |

### Dependency Direction Check
- Level 0 (`src/util.rs`, `src/storage.rs`, `src/symbols.rs`): zero upward imports. `format_file_size` and `format_relative_time` live in `src/util.rs`.
- Level 1 (`src/media.rs`, `src/ir.rs`, `src/ion.rs`, `src/container.rs`, `src/css.rs`): no `enhancements` or `sync` imports.
- Level 2 (`src/epub/`, `src/packager/`, `src/validator/`, `src/enhancements/`, `src/sync/`): `pipeline.rs` continues to call `KindleSync` facade methods (`KindleSync::is_mounted_kindle_root` added in `src/sync/mod.rs`) rather than reaching into private `sync::device` internals.

---

## P2-1: Flush Open `<ruby>` State on Block Boundaries, Nested `<ruby>`, and EOF

### Location & Current Behavior
- **Files:**
  - [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L387-L475) (`flush_open_paragraph`, `flush_open_heading`, `flush_open_list_item`)
  - [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1539-L1566) (`handle_start_inline_tag` for `b"ruby"`)
  - [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2420-L2450) (`handle_end_inline_or_block` for `b"ruby"`)
  - [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2528-L2566) (`finish_eof`)
  - [`src/epub/ruby.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/ruby.rs#L23-L95) (`RubyState::start_ruby`, `RubyState::on_end_tag`)
- **Defect:** `handle_text_chunk` (`parser.rs:2178-2186`) routes all incoming text to `self.ruby.handle_text(text)` whenever `self.ruby.in_ruby` is `true`, and only `</ruby>` (`parser.rs:2425-2449`) calls `emit_spans` and resets `in_ruby = false`. Unclosed `<ruby>` before `</p>`, `</h1..h6>`, `</li>`, `</td>`/`</th>`/`</caption>`, nested `<ruby>`, or EOF leaves `in_ruby = true`, swallowing subsequent blocks/paragraphs or dropping accumulated ruby text at EOF.

### Required Design

1. **Harden `RubyState::on_end_tag(b"ruby")` in [`src/epub/ruby.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/ruby.rs#L87-L92):**
   Ensure all three boolean flags are cleared when closing a ruby group (in case `</rt>` or `</rp>` was also omitted):
   ```rust
   b"ruby" => {
       self.in_ruby = false;
       self.in_rt = false;
       self.in_rp = false;
       Self::push_trimmed_segment(&mut self.current_base, &mut self.ruby_bases);
       Self::push_trimmed_segment(&mut self.current_rt, &mut self.ruby_rts);
       true
   }
   ```
   *(And keep `emit_spans` clearing `ruby_bases`, `ruby_rts`, `current_base`, `current_rt` unconditionally.)*

2. **Add `XhtmlParser::flush_open_ruby(&mut self, inside_cell: bool)` in [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs):**
   ```rust
   fn flush_open_ruby(&mut self, inside_cell: bool) {
       if !self.ruby.in_ruby {
           return;
       }
       self.ruby.on_end_tag(b"ruby");
       let attrs = resolve_active_span_attrs(&self.style_stack);
       let effective_anchor = if attrs.anchor.is_some() {
           for frame in self.style_stack.iter_mut().rev() {
               if let StyleFrameKind::Inline {
                   tag, emitted_span, ..
               } = frame
                   && tag.as_slice() == b"a"
               {
                   *emitted_span = true;
                   break;
               }
           }
           attrs.anchor
       } else {
           self.pending_anchors.pop_front()
       };
       let mut ruby = std::mem::take(&mut self.ruby);
       {
           let (_, target_spans) = self.active_span_targets(inside_cell);
           ruby.emit_spans(attrs.style, &effective_anchor, &attrs.href, target_spans);
       }
       self.ruby = ruby;
   }
   ```
   - Notice why `if !self.ruby.in_ruby { return; }` is essential: stray `</ruby>` tags without an active `<ruby>` no longer pop an unrelated entry from `self.pending_anchors`.

3. **Wire all flush & boundary call sites in [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs):**
   - `handle_end_inline_or_block` (`L2425-2449`): replace the inline `b"ruby"` arm body with `self.flush_open_ruby(inside_cell);`.
   - `handle_start_inline_tag` (`L1540-1563`, `b"ruby"` arm):
     ```rust
     if !inside_cell
         && !self.in_table_caption()
         && !self.in_p
         && !self.in_heading
         && !self.in_li
     {
         self.open_implicit_paragraph();
     }
     self.flush_open_ruby(inside_cell);
     let mut style_stack = std::mem::take(&mut self.style_stack);
     // ... existing flush_span_into ...
     self.ruby.start_ruby();
     ```
     Flushing any already-open `<ruby>` before `self.ruby.start_ruby()` ensures nested/back-to-back unclosed `<ruby>漢<rt>かん<ruby>字<rt>じ</ruby>` emits `"漢"`(`"かん"`) first instead of wiping it.
   - `flush_open_paragraph` (`L388-390`): call `self.flush_open_ruby(false);` before `self.flush_current_span();`.
   - `flush_open_heading` (`L418-420`): call `self.flush_open_ruby(false);` before `self.flush_current_span();`.
   - `flush_open_list_item` (`L447-449`): after `self.in_li = false;`, call `self.flush_open_ruby(false);` before `self.flush_current_span();` so unclosed `<ruby>` directly inside `<li>` (with no `<p>`) is emitted into `self.current_spans` before creating the list item's `Block::Paragraph`.
   - Table cell & caption boundaries (note: `finish_open_cell_frame` and `finish_open_caption_frame` are associated functions taking `frame: &mut TableFrame`, so `self.flush_open_ruby(...)` must run on `&mut self` right before calling them):
     - `handle_start_table_tag`: before `finish_open_cell_frame` / `finish_open_caption_frame` in `b"caption"`, `b"tr"`, `b"th" | b"td"`, and nested `b"table"` (`L1385-1388`) when `parent.in_cell`, call `self.flush_open_ruby(true)` (when `top.in_cell`) or `self.flush_open_ruby(false)` (when `top.in_caption`).
     - `handle_void_or_empty`: in `b"td" | b"th"` (`L889`), if `top.in_cell`, call `self.flush_open_ruby(true)` before `finish_open_cell_frame`.
     - `handle_end_table_or_list`: in `b"th" | b"td"`, `b"tr"`, `b"caption"`, call `self.flush_open_ruby(true)` / `self.flush_open_ruby(false)` before `finish_open_cell_frame` / `finish_open_caption_frame`.
     - `handle_end` (`_ if inside_cell` block-tag separator at `L2286-2292`, e.g., `<td><p><ruby>漢<rt>かん</p></td>`): call `self.flush_open_ruby(true)` before flushing `top.current_cell_text`.
     - `finalize_table_frame` (`L570-585`): call `self.flush_open_ruby(false)` if `frame.in_caption`, and `self.flush_open_ruby(true)` if `frame.in_cell`, before `finish_open_caption_frame` / `finish_open_cell_frame`.
   - `finish_eof` (`L2537`): call `self.flush_open_ruby(self.in_table_cell());` right after handling `parse_err` and **before** `flush_open_paragraph()`, `flush_open_heading()`, `while !self.table_stack.is_empty() { self.finalize_table_frame(); }`, and `if self.in_li { self.flush_open_list_item(); }`.

### Edge Cases & Verification
- Unclosed `<ruby>` inside `<p>`, `<h1>`, `<li>`, `<td>`, `<caption>`, nested `<ruby>`, and at EOF before `</body>` or malformed-XML `Err` cutoff.
- Unclosed `<ruby>` with open `<rt>` or `<rp>`: `on_end_tag(b"ruby")` clears `in_rt` and `in_rp` and flushes `current_rt` cleanly.
- Stray `</ruby>` when `in_ruby == false`: becomes a no-op and preserves `pending_anchors`.
- **Acceptance Tests (`src/epub/xhtml/tests.rs`):**
  1. `<p><ruby>漢<rt>かん</p><p>Next</p>` emits `"漢"` (`ruby: Some("かん")`) in paragraph 1 and `"Next"` in paragraph 2.
  2. `<h1><ruby>章<rt>しょう</h1><p>Body</p>` emits `"章"` in heading and `"Body"` in paragraph.
  3. `<p><ruby>東<rt>とう<ruby>京<rt>きょう</ruby></p>` emits both `"東"`/`"とう"` and `"京"`/`"きょう"`.
  4. `<table><tr><td><ruby>表<rt>ひょう</td><td>After</td></tr></table>` emits `"表"` (`ruby: Some("ひょう")`) in cell 0 and `"After"` in cell 1.
  5. `<p><ruby>終<rt>おわり` at EOF (no `</ruby>` or `</p>`) emits `"終"` (`ruby: Some("おわり")`).

---

## P2-2: Validate Pixel Integrity in `CoverOptimizer::optimize_content_image`

### Location & Current Behavior
- **Files:**
  - [`src/media.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/media.rs#L208-L257) (`CoverOptimizer::optimize_content_image`)
  - [`src/packager/resources.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L27-L126) (`is_valid_safe_gif`, `resolve_raster_payload`)
  - [`src/enhancements/cover.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L299-L312) (`test_gif_dimensions_and_known_raster_magic_and_safe_limit_fast_path`)
  - [`src/packager/tests/resources.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/resources.rs#L664-L700) (`test_packager_p1_5_empty_corrupt_gif_svg_and_font_resources`)
  - [`tests/pipeline_tests.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/pipeline_tests.rs#L643-L648) (`test_pipeline_end_to_end_mixed_assets_and_metadata`)
- **Defect:**
  1. `CoverOptimizer::optimize_content_image` (`src/media.rs:218-228`) returns `Ok(data.to_vec())` immediately when `get_image_dimensions(data)` returns `Some((w, h))` with `w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode`, bypassing `decode_with_safety_limits(data)`. Corrupt or truncated JPEGs/PNGs/GIFs carrying valid SOF0/IHDR/LSD headers pass through verbatim instead of returning `CoverError::Decode(_)`.
  2. `resolve_raster_payload` (`src/packager/resources.rs:110`) still carries the legacy `is_valid_safe_gif` bypass inside `Err(CoverError::Decode(_) | CoverError::Io(_))` (originally added before `"gif"` was enabled in `Cargo.toml:31`). Leaving `is_valid_safe_gif` in `resolve_raster_payload` would allow corrupt/truncated GIFs with valid 10-byte headers to bypass `CoverError::Decode(_)` and avoid placeholder fallback.

### Required Design

1. **Enforce pixel decode before zero-reencode return in [`src/media.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/media.rs#L208-L237):**
   Keep the fast header bomb guard (`MAX_SAFE_IMAGE_DIMENSION`, `MAX_SAFE_IMAGE_PIXELS`) prior to decoding, remove the pre-decode `return Ok(data.to_vec())`, and validate pixels via `Self::decode_with_safety_limits(data)?`:
   ```rust
   pub fn optimize_content_image(data: &[u8], max_dim: u32) -> Result<Vec<u8>, CoverError> {
       if data.is_empty() {
           return Err(CoverError::EmptyData);
       }

       let is_jpeg = data.starts_with(b"\xff\xd8");
       let known_raster = has_known_raster_magic(data);
       let needs_jpeg_reencode = is_jpeg && is_cmyk_or_non_baseline_jpeg(data);

       // Fast bomb guard: reject oversized dimensions from header before allocating decode buffers
       if let Some((w, h)) = Self::get_image_dimensions(data)
           && (w > MAX_SAFE_IMAGE_DIMENSION
               || h > MAX_SAFE_IMAGE_DIMENSION
               || (w as u64) * (h as u64) > MAX_SAFE_IMAGE_PIXELS)
       {
           return Err(CoverError::ImageTooLarge(w, h));
       }

       // Unconditionally validate pixel decodability within memory/dimension limits
       let img = Self::decode_with_safety_limits(data)?;
       let (w, h) = (img.width(), img.height());

       if w <= max_dim && h <= max_dim && known_raster && !needs_jpeg_reencode {
           // Already safe dimensions and standard baseline format; return original bytes without re-encoding
           return Ok(data.to_vec());
       }
       // ... resize & transcode ...
   }
   ```

2. **Remove `is_valid_safe_gif` fallback in [`src/packager/resources.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L30-L126):**
   - Since `Cargo.toml` enables `image = { ..., features = ["jpeg", "png", "gif"] }`, valid safe GIFs (`<= KINDLE_MAX_CONTENT_IMAGE_DIM`) succeed in `decode_with_safety_limits(data)?` and return `Ok(data.to_vec())` verbatim, while oversized GIFs resize/transcode to baseline JPEG and corrupt/truncated GIFs return `Err(CoverError::Decode(_))`.
   - Delete `is_valid_safe_gif` and simplify `Err(CoverError::Decode(_) | CoverError::Io(_))` in `resolve_raster_payload` to unconditionally warn and return `placeholder_payload()`. (Also drop the now-unused `Option<(u32, u32)>` `forced_dims` tuple element if only `placeholder_payload()` used it, or keep `forced_dims` as `Some((1, 1))` on `placeholder_payload()`.)

3. **Update legacy 0-frame GIF test stubs to valid decodable GIF89a payloads:**
   Three existing tests pass a 13-byte 0-frame GIF header stub (`b"GIF89a" + w + h + [0x00, 0x00, 0x00, 0x3B]`) that has no raster image descriptor and therefore fails real GIF pixel decoding:
   - [`src/enhancements/cover.rs:301-311`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/cover.rs#L301-L311): encode a real 320x240 GIF89a via `image::codecs::gif::GifEncoder` for the `optimize_content_image` verbatim-return assertion, and verify the 13-byte header-only stub returns `Err(CoverError::Decode(_))`.
   - [`src/packager/tests/resources.rs:665-668`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/resources.rs#L665-L668): encode a real 48x32 GIF89a via `GifEncoder` for `anim.gif`.
   - [`tests/pipeline_tests.rs:644-647`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/pipeline_tests.rs#L644-L647): encode a real 64x48 GIF89a via `GifEncoder` for `anim.gif`.

### Edge Cases & Verification
- Valid baseline JPEG, PNG, and GIF `<= max_dim`: pixel decode succeeds, original bytes returned verbatim without quality loss.
- Valid header + truncated/corrupt body (SOF0 JPEG with truncated scan, PNG with IHDR + corrupt/missing IDAT, GIF89a with LSD + garbage/no frame, WebP header): `optimize_content_image` returns `Err(CoverError::Decode(_))` and `resolve_raster_payload` substitutes `FALLBACK_PLACEHOLDER_JPEG`.
- Image bomb header (`10000x10000` PNG or `9000x100` GIF): rejected pre-decode with `Err(CoverError::ImageTooLarge(..))` without allocating pixel buffers.
- **Acceptance Tests (`src/enhancements/cover.rs`, `src/packager/tests/resources.rs`):**
  - Corrupt JPEG (valid SOI + SOF0 16x16, truncated scan), corrupt PNG (valid IHDR 16x16, truncated IDAT), corrupt GIF89a (valid LSD 16x16, no image data), and WebP header all return `Err(CoverError::Decode(_))` from `optimize_content_image` and fall back to `FALLBACK_PLACEHOLDER_JPEG` in `KfxPackager`.

---

## P2-3: Close `KfxPreflightValidator` Structural & Bounds Blind Spots

### Location & Current Behavior
- **Files:** [`src/validator/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs), [`src/validator/walk.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs)
- **Defects:**
  1. `collect_storyline_metadata` (`mod.rs:276-307`) inserts into `eid_text_utf16_lens` only when `resolve_content_ref_utf16_len` returns `Some(seg_len)`. Consequently, `validate_location_map` (`mod.rs:1431`), `validate_anchor_entity` (`mod.rs:1930`), `validate_target_position_field` (`walk.rs:555`), and `validate_style_events_field` (`walk.rs:1004-1017`) skip bounds checks whenever `eid_text_utf16_lens.get(&eid)` is `None` (e.g., `$271 image` elements, `$260 section` EIDs, or textless storyline elements).
  2. `validate_position_maps` (`mod.rs:980-1074`) allows duplicate/overlapping PIDs (`pid_u < prev` permits `pid_u == prev` and `pid_u < prev_pid + prev_len`) and does not require `$174 section_name` or `$144 length` on `$265` entries.
  3. `validate_container` (`mod.rs:721-779`) does not reject orphan `$609 section_position_id_map` entities lacking a matching `$260 section`, and `validate_position_maps` (`mod.rs:1091-1108`) only validates `$174 section_name` on `$609` inside `if let Some(...)`.
  4. `walk.rs:43-58` rejects `$4 name` on `$157 style` but never verifies `$173 style_name == ent.entity_id`.
  5. `validate_external_resource_entity` (`mod.rs:1715-1810`) only validates `$417 bcRawMedia` magic/dimensions when `matches!(fmt_sym, SYM_JPG | SYM_PNG | SYM_GIF)` and never checks `$162 mime` format recognition or non-raster `$417` payloads.

### Required Design

1. **Track all internal/storyline EIDs with explicit `0` UTF-16 length for non-`$145` elements ([`src/validator/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L276-L307), [`L518-L531`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L518-L531), [`src/validator/walk.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L985-L1018)):**
   - After step 3 (`L515`), seed `eid_text_utf16_lens`:
     ```rust
     let mut eid_text_utf16_lens: HashMap<i64, usize> =
         internal_eids.iter().map(|&eid| (eid, 0usize)).collect();
     ```
     And in `collect_storyline_metadata` (`L288-294`), when `resolve_content_ref_utf16_len` returns `Some(seg_len)`, overwrite with `eid_text_utf16_lens.insert(*elem_eid, seg_len);`.
   - **Compatibility guarantee:** `packager/locators.rs:124-125,141` always emits `offset: 0` on section root EIDs and `$271` image EIDs, and `packager/navigation.rs` / `storylines.rs` emit `offset: 0` (or omit `offset`) on non-text anchors. Those pass (`0 <= 0`), while any nonzero `offset` (`> 0`) on a `$260` section EID, `$271` image, or textless element fails in `validate_location_map`, `validate_anchor_entity`, and `validate_target_position_field`.
   - In `walk.rs::validate_style_events_field` (`L1004-1017`):
     - If `resolve_content_ref_utf16_len` is `None`: look up `fields` `SYM_ID` in `ctx.eid_text_utf16_lens`; if absent (`None`) and `referrer.chunk_type == SYM_STORYLINE` with `!events.is_empty()`, default `text_utf16_len` to `Some(0)` so non-empty `$142 style_events` (`length > 0`) on any storyline struct lacking `$145 content` are rejected with `ValidationError::IllegalField { field_id: SYM_STYLE_EVENTS, .. }` (after `offset >= 0` and `length > 0` checks run so existing `zero_len_ev`/`neg_off_ev`/`neg_len_ev` tests in `validator/tests.rs` retain their exact `field_id: 144`/`143` error contracts).

2. **Enforce strict PID monotonicity/non-overlap & required `$174`/`$144` on `$265` in [`src/validator/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L939-L1076):**
   - Track `let mut prev_pid: Option<usize> = None;` and `let mut prev_pid_end: Option<usize> = None;`.
   - Require `pid_u > prev` when `prev_pid` is `Some(prev)` (`pid_u <= prev` fails with `ValidationError::IllegalField { chunk_type: SYM_POSITION_ID_MAP, field_id: SYM_PID, .. }`) AND require `pid_u >= prev_end` when `prev_pid_end` is `Some(prev_end)` (rejecting overlapping section ranges such as `[0..10)` followed by `pid: 5`).
   - Preserve evaluation order so `SYM_EID` validation (`L1032-1057`) runs **before** requiring `SYM_LENGTH` (`L996-1030`), keeping existing test `pid_map_dangling_eid` (`validator/tests.rs:2762-2791`) failing on `field_id: SYM_EID` and `pid_map_missing_len` (`validator/tests.rs:3363-3440`) failing on `field_id: SYM_LENGTH`.
   - After `SYM_EID` validation, require both:
     - `SYM_SECTION_NAME` (`$174`): must be present as `IonValue::Symbol(sec_sym)` (`*sec_sym != 0`).
     - `SYM_LENGTH` (`$144`): must be present as `IonValue::Int(len)` with `*len >= 1` (`usize::try_from(*len)` and `lu > 0`, matching `locators.rs:96` where every section has `sec_len >= 1`), updating `prev_pid_end = pid_u.checked_add(lu)` and checking duplicate `sec_sym` in `sec_lengths`.

3. **Reject orphan `$609` and require `$174` on `$609` ([`src/validator/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L706-L782), [`L1091-L1108`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1091-L1108)):**
   - In `validate_position_maps` (`SYM_SECTION_POSITION_ID_MAP`, `L1091`): replace `if let Some((_, sec_name_val)) = ...` with `match fields.iter().find(|(k, _)| *k == SYM_SECTION_NAME).map(|(_, v)| v)` so `None` returns `ValidationError::IllegalField { chunk_type: SYM_SECTION_POSITION_ID_MAP, eid: ent.entity_id, field_id: SYM_SECTION_NAME, field_name: "section_name".to_string(), reason: ... }`.
   - In `validate_container` (`L706-780`): collect `section_id_set: HashSet<u32>` and iterate all `self.entities` with `e.chunk_type == SYM_SECTION_POSITION_ID_MAP`; if `!section_id_set.contains(&e.entity_id)`, return `ValidationError::MissingRequiredEntity { chunk_type: SYM_SECTION, name: format!("section ({})", self.resolve_symbol_name(e.entity_id)) }`. (Check both when `section_ids.is_empty()` and when `!section_ids.is_empty()`.)

4. **Verify `$173 style_name == ent.entity_id` on `$157 style` ([`src/validator/walk.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/walk.rs#L42-L58)):**
   - Check at root struct (`depth == 0` or unwrapped root `Annotated` — track `at_entity_root = depth == 0` or unwrap `Annotated` at `depth == 0` without incrementing depth for root check, or validate in `validate_style_entity` from `validate_internal`!):
     - First check for illegal `$4 name` (`IllegalStyleNameField`, preserving `test_validator_catches_illegal_name_field_in_style`).
     - Then at the root struct of `SYM_STYLE`, require `(SYM_STYLE_NAME, IonValue::Symbol(s))` with `*s == referrer.entity_id`, returning `ValidationError::IllegalField { chunk_type: SYM_STYLE, eid: referrer.entity_id, field_id: SYM_STYLE_NAME, field_name: "style_name".to_string(), reason: ... }` on missing/mismatched `$173`.
   - Nested sub-structs inside a style (e.g., `{ $307: 1.4d0, $306: $308 }` for `font_size`/`margin_*`) have `depth > 0` and are unaffected.

5. **Tighten `validate_external_resource_entity` for empty payloads & `$162` MIME / non-raster `$417` ([`src/validator/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/validator/mod.rs#L1649-L1812)):**
   - Capture `let mime_str = match fields.iter().find(|(k, _)| *k == SYM_MIME)...` (`L1649`).
   - Validate `matches!(fmt_sym, SYM_JPG | SYM_PNG | SYM_GIF)` magic bytes and dimensions against `raw_417` **first** (preserving `test_validator_rejects_truncated_raster_raw_media_with_or_without_dims` error field contracts on `SYM_RESOURCE_WIDTH` / `SYM_FORMAT`).
   - Also explicitly reject `raw_417.data.is_empty()` inside `validate_external_resource_entity` (defense-in-depth if invoked directly) on `SYM_FORMAT`.
   - Normalize `let mime_lc = mime_str.trim().to_ascii_lowercase();`:
     - If `matches!(fmt_sym, SYM_JPG | SYM_PNG | SYM_GIF)`: verify `mime_lc` matches the declared raster format (`SYM_JPG` -> `"image/jpeg"` | `"image/jpg"`, `SYM_PNG` -> `"image/png"`, `SYM_GIF` -> `"image/gif"`), returning `IllegalField { field_id: SYM_MIME, .. }` on mismatch. *(Checked after `get_image_dimensions` so truncated raster tests still fail on `SYM_RESOURCE_WIDTH` / `SYM_FORMAT`.)*
     - Else (non-JPG/PNG/GIF `$161` format): allow only recognized non-raster external resource MIME types:
       - Fonts: `mime_lc.starts_with("font/") || matches!(mime_lc.as_str(), "application/font-sfnt" | "application/font-woff" | "application/vnd.ms-opentype" | "application/x-font-ttf" | "application/x-font-otf")` (rejecting empty `$417` payloads).
       - SVG: `mime_lc == "image/svg+xml"` (if `raw_417` is present, verify it is non-empty and contains `"<svg"` ASCII case-insensitively).
       - Any other `$162 mime` (e.g., `"application/octet-stream"`, `"image/webp"`, `"text/plain"`, `"unknown/x"`) -> return `ValidationError::IllegalField { chunk_type: SYM_EXTERNAL_RESOURCE, eid: ent.entity_id, field_id: SYM_MIME, field_name: "mime".to_string(), reason: ... }`.
   - Note: `packager/resources.rs` only emits `SYM_JPG`/`SYM_PNG`/`SYM_GIF` with `"image/jpeg"`, `"image/png"`, `"image/gif"`, so all packager outputs pass cleanly, while valid standalone font (`font/*`) and SVG (`image/svg+xml`) fixtures also pass.

### Acceptance Tests (`src/validator/tests.rs`)
- Nonzero `offset` on `$271 image` or `$260 section` EID in `$550`, `$266`, `$246` -> rejected (`SYM_OFFSET`).
- Non-empty `$142 style_events` on `$271 image` or element without `$145` -> rejected (`SYM_STYLE_EVENTS`).
- `$271 image` / section root with `offset: 0` in `$550` / `$266` / `$246` -> passes.
- `$265` duplicate PID (`pid: 0` then `pid: 0`), overlapping PID (`pid: 0, len: 10` then `pid: 5, len: 5`), missing `$174`, and missing `$144` -> rejected.
- Orphan `$609` without matching `$260`, and `$609` omitting `$174` -> rejected.
- `$157 style` missing `$173` or having mismatched `$173` -> rejected (while `$4 name` still returns `IllegalStyleNameField`).
- `$164`/`$417` with unrecognized `$162 mime` (`"application/x-unknown"`) or corrupt SVG (`"image/svg+xml"` with non-SVG bytes) -> rejected; valid `font/ttf` and `<svg>` `"image/svg+xml"` pass.

---

## P2-4: Sanitize Pipeline Logs & Gate Ancestor Kindle Root Discovery

### Location & Current Behavior
- **Files:** [`src/pipeline.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L233-L271), [`src/pipeline.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L570-L612), [`src/pipeline.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L980-L1067), [`src/sync/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/mod.rs#L70-L85)
- **Defects:**
  1. `append_conversion_log_at` / `log_pipeline_event` (`pipeline.rs:233-271`) writes `message` verbatim to `conversion.log`. Crafted EPUB `dc:language`, paths, or error strings containing `\n`, `\r`, `\t`, `\x1b`, or C0/C1 control bytes can inject forged log lines or ANSI terminal escapes.
  2. Ancestor Kindle root auto-discovery (`pipeline.rs:586-610`) promotes any ancestor directory containing lowercase `documents/` + (`system/` or `.system/`) into `target_root`, even on the unmounted local host filesystem, triggering `.sdr` / `amazon-cover-bug` writes on host disks.

### Required Design

1. **Sanitize all log output in [`src/pipeline.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L233-L271):**
   Add `fn sanitize_log_message(message: &str) -> String`:
   ```rust
   fn sanitize_log_message(message: &str) -> String {
       let mut out = String::with_capacity(message.len());
       for ch in message.chars() {
           match ch {
               '\n' => out.push_str("\\n"),
               '\r' => out.push_str("\\r"),
               '\t' => out.push_str("\\t"),
               '\x1b' => out.push_str("\\x1b"),
               c if c.is_control() || matches!(c, '\u{2028}' | '\u{2029}') => {
                   use std::fmt::Write;
                   let _ = write!(out, "\\u{{{:x}}}", c as u32);
               }
               c => out.push(c),
           }
       }
       out
   }
   ```
   Call `let safe_message = sanitize_log_message(message);` inside `append_conversion_log_at` before `writeln!(file, "[{}] {}", ts, safe_message)`. Because printable ASCII (`\`, `"`, `=`, spaces) is untouched, Windows paths and existing `log_text.contains(...)` assertions remain unaffected while multi-line/ANSI injection is impossible.

2. **Gate ancestor Kindle root auto-discovery on mounted Kindle root or explicit env opt-in ([`src/sync/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/mod.rs), [`src/pipeline.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L570-L612)):**
   - Expose `pub fn is_mounted_kindle_root(path: &Path) -> bool { device::is_mounted_kindle_root(path) }` on `KindleSync` (`src/sync/mod.rs`) to preserve the `KindleSync` facade boundary.
   - Add a private helper in `src/pipeline.rs`:
     ```rust
     fn matches_env_kindle_root(candidate: &Path) -> bool {
         let Some(env_val) = std::env::var_os("KINDLE_ROOT")
             .or_else(|| std::env::var_os("KINDLE_MOUNT_PATH"))
             .filter(|v| !v.is_empty())
         else {
             return false;
         };
         let env_path = PathBuf::from(env_val);
         if env_path == candidate {
             return true;
         }
         match (std::fs::canonicalize(&env_path), std::fs::canonicalize(candidate)) {
             (Ok(a), Ok(b)) => a == b,
             _ => false,
         }
     }
     ```
   - In `ConversionPipeline::run_with_log_path` (`L604-608`), gate ancestor discovery:
     ```rust
     if has_exact_lowercase_documents
         && (is_real_dir(parent.join("system")) || is_real_dir(parent.join(".system")))
         && (KindleSync::is_mounted_kindle_root(parent) || matches_env_kindle_root(parent))
     {
         return Some(parent.to_path_buf());
     }
     ```
   - **Why this satisfies all contracts:**
     - Real mounted Kindles (USB UMS / GVFS MTP) satisfy `KindleSync::is_mounted_kindle_root(parent) == true` -> auto-discovery works seamlessly.
     - Unmounted host directories containing `documents/` + `.system/` (or `system/`) satisfy `is_mounted_kindle_root == false` and `matches_env_kindle_root == false` -> NEVER promoted to `target_root`.
     - Explicit `KINDLE_ROOT` / `KINDLE_MOUNT_PATH` opt-ins satisfy `matches_env_kindle_root == true` -> relative output paths inside the overridden Kindle root still match `parent` cleanly.
   - **Update `test_pipeline_relative_output_path_discovers_ancestor_kindle_root` (`src/pipeline.rs:980-1067`) & `test_auto_deploy_ignores_home_documents_and_dot_system_on_same_filesystem` (`src/pipeline.rs:1270-1346`):**
     - In `test_pipeline_relative_output_path_discovers_ancestor_kindle_root`: test (1) `auto_deploy: false` does not sync; (2) `auto_deploy: true, device_root: None` WITHOUT `KINDLE_ROOT` on an unmounted host `mock_kindle/documents/` + `system/` does **not** treat the unmounted host dir as a Kindle root (if no real Kindle is attached); and (3) `auto_deploy: true, device_root: None` WITH `KINDLE_ROOT=&kindle_root` on the child process discovers `kindle_root`, sets `skip_local_sdr = true`, and syncs relative output `rel_book_sync.kfx`.
     - Add a log-sanitization test verifying `dc:language` containing `"\nSYNC ok\r\n\x1b[31m"` is escaped in `conversion.log` and emits strictly 1 line per event.

---

## P2-5: Harden Linux `xdg-open` Invocation & Upgrade CI GUI Tests

### Location & Current Behavior
- **Files:** [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L317-L371), [`.github/workflows/ci.yml`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L98-L99), [`.github/workflows/ci.yml`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L138)
- **Defects:**
  1. `build_file_manager_command` (`actions.rs:317-349`) passes relative paths if called directly and `spawn_file_manager` (`L351-371`) only checks `dir.is_dir()` (following symlinks!) without checking `symlink_metadata`, symlink ancestors, or canonicalizing, and spawns an unbounded detached `std::thread::spawn` reaper per launch.
  2. Note on `xdg-open --`: upstream `xdg-open` (POSIX `/bin/sh` script in `xdg-utils`) does **not** accept `--` as an option terminator on many Linux distributions (`xdg-open: unexpected option '--'`), whereas requiring canonicalized absolute paths (`dir.is_absolute()`, starting with `/` on Unix) makes option-flag (`-...`) and URL-scheme (`http://`) injection impossible while preserving `xdg-open` compatibility!
  3. `.github/workflows/ci.yml:98-99` runs `cargo check --locked --no-default-features --features gui` without executing the 56 non-graphical `kfx-studio` unit tests under isolated `--features gui`.

### Required Design

1. **Harden `build_file_manager_command` & `spawn_file_manager` in [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L317-L371):**
   - In `build_file_manager_command(dir: &Path)`:
     - Keep empty, leading `'-'`, and NUL checks.
     - Add `if !dir.is_absolute() { return Err("Refusing to open non-absolute folder path.".to_string()); }` (all Unix valid paths start with `'/'`, eliminating `xdg-open` option flags and URI-scheme ambiguity without breaking `xdg-open` via unsupported `--`; macOS `open --` and Windows `explorer` continue unchanged).
   - In `spawn_file_manager(dir: &Path)`:
     - Verify `dir` with `std::fs::symlink_metadata(dir)`: reject if `meta.file_type().is_symlink() || !meta.file_type().is_dir()`.
     - Reject symlink ancestors (`kfx_converter` or local helper matching `reject_symlink_ancestors_chain` — or `let canon = std::fs::canonicalize(dir)?;` and verify `canon == dir` / re-check `symlink_metadata(&canon)` is `!is_symlink() && is_dir()` and `!canon.to_string_lossy().starts_with('-')`, passing `&canon` to `build_file_manager_command(&canon)`).
     - Replace unbounded `std::thread::spawn(move || { let _ = child.wait(); })` with a bounded non-blocking child pool:
       ```rust
       const MAX_PENDING_FILE_MANAGER_CHILDREN: usize = 16;
       static FILE_MANAGER_CHILDREN: std::sync::Mutex<Vec<std::process::Child>> =
           std::sync::Mutex::new(Vec::new());
       ```
       Before pushing the newly spawned `Child`, acquire `FILE_MANAGER_CHILDREN`, call `children.retain_mut(|c| matches!(c.try_wait(), Ok(None)))` to reap all exited processes non-blockingly, and if `children.len() < MAX_PENDING_FILE_MANAGER_CHILDREN`, push `child` (if full, drop the oldest exited/handle or return a busy error rather than spawning unbounded OS threads).

2. **Upgrade CI GUI Verification in [`.github/workflows/ci.yml`](file:///home/drew/github/hwanjongyu/kfx_converter/.github/workflows/ci.yml#L98-L99):**
   - Replace lines 98–99:
     ```yaml
      - name: Verify GUI-only feature build and tests
        run: cargo test --locked --no-default-features --features gui --bin kfx-studio --verbose
     ```
     *(Verified on `HEAD`: `cargo test --locked --no-default-features --features gui --bin kfx-studio` compiles cleanly and discovers 56 non-graphical GPUI state/action unit tests without requiring an X11/Wayland display server.)*
   - For line 138 (`--fail-under-lines 60`): raise to `--fail-under-lines 70` **only** after verifying the live `cargo llvm-cov report --summary-only` baseline in CI is safely above 70%; otherwise document the measured floor in CI summary comments.

### Acceptance Tests (`src/ui/app/actions.rs`)
- `build_file_manager_command(Path::new("relative/dir"))` returns `Err(...)`.
- `spawn_file_manager` rejects a symlink pointing to a valid temp directory (without spawning `xdg-open`/`open`/`explorer`).

---

## P2-6: Replace Positional Style SID Assertions with Symbol Table Lookups

### Location & Current Behavior
- **File:** [`src/packager/tests/styles_and_metadata.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L148-L157), [`L347-L350`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L347-L350), [`L466-L481`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L466-L481), [`L539-L549`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L539-L549), [`L1154`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L1154)
- **Defect:** Four tests compute raw style symbol IDs via hardcoded arithmetic (`852 + 5`, `852 + 10`, `852 + 17`, `852 + 20`, `852 + 23`, `852 + 26`, `852 + 27`, `852 + 28`, `852 + 29`, `852 + 31`, `852 + 33`, `852 + 37`) and `L1154` asserts `syms.get_id("style_link") == Some(890)`, coupling test correctness to the exact interning order in `build_styles` (`src/packager/styles.rs:126-171`).

### Required Design
1. In `src/packager/tests/styles_and_metadata.rs`:
   - Reuse the existing `decode_local_symbols_from_kfx_bytes(&raw)` helper (`styles_and_metadata.rs:1152`) on the packaged `buffer.into_inner()` bytes in all four tests (`L137`, `L336`, `L452`, `L520`).
   - Replace every positional `852 + N` expression with symbolic lookup:
     - `L149-150`: `syms.get_id("style_align_center").unwrap()`, `syms.get_id("style_italic").unwrap()`, `syms.get_id("style_dropcap").unwrap()`, `syms.get_id("style_h1_center").unwrap()`, `syms.get_id("style_font_size_xs").unwrap()`, `syms.get_id("style_font_size_lg").unwrap()`.
     - `L349`: `let style_ruby_id = syms.get_id("style_ruby").expect("style_ruby in symbol table");` and look up `e.entity_id == style_ruby_id`.
     - `L469-480`: look up `style_dropcap_l2`, `style_dropcap_l2_c2`, and `style_hanging_indent` via `syms.get_id(...)`.
     - `L539-540`: `let sm_sym = syms.get_id("style_font_size_sm").unwrap();` and `let xl_sym = syms.get_id("style_font_size_xl").unwrap();`.
     - `L1154`: assert `syms.get_id("style_link").is_some()` (removing the positional `890` pin while retaining symbolic lookup of `style_p_first_justify`, `style_blockquote_normal_justify`, `style_blockquote_justify`, `style_blockquote_normal`).
2. Keep `src/packager/styles.rs` interning order intact (no production wire-format change), and soften the stale comment at `styles.rs:165-166` to note that downstream consumers resolve styles symbolically via `$ion_symbol_table`.

---

## P2-7: Consolidate Duplicated Resource Lookup, Catalog & Display Helpers

### Location & Current Behavior
- **Files:** [`src/ir.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1176-L1236) vs [`L1505-L1575`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1505-L1575), [`src/sync/catalog.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L17-L42) vs [`L260-L320`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L260-L320), [`src/util.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs), [`src/lib.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/lib.rs), [`src/ui/state.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L531-L537) vs [`L990-L1010`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L990-L1010)

### Required Design

1. **Unify `BookIR::resolve_resource_key` with `ResourceKeyIndex` in [`src/ir.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1183-L1236):**
   - Extract a shared tie-breaking helper or unify both on one canonical normalization & resolution rule:
     - Keep `ResourceKeyIndex::build` + `ResourceKeyIndex::resolve` for O(1) repeated lookups in `KfxPackager`.
     - Add a shared `fn resource_key_candidates(norm_key: &str) -> (String, Option<String>)` (producing `(lc_norm, lc_file)`) and have `BookIR::resolve_resource_key` reuse the exact same normalized/lowercase/filename precedence and lexicographical tie-breaking (or delegate single-shot callers cleanly via a shared `resolve_resource_key_scan` / `ResourceKeyIndex::resolve_single(resources, resource_id)` without allocating full `HashMap`s on 1-off queries while sharing identical candidate/tie-breaker helpers).
     - Preserve existing parity test `test_resource_key_index_matches_linear_resolution` (`src/ir.rs:3315-3330`).

2. **Reuse `format_size_bytes` and `derive_title_author_from_rel` in `scan_dir_recursive` ([`src/sync/catalog.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L250-L320)):**
   - Replace the inline byte-size `if/else` and inline `strip_prefix(doc_path)` title/author derivation in `scan_dir_recursive` (`L280-319`) with calls to `derive_title_author_from_rel(&rel_parts, &file_stem)` (matching the GIO branch at `L147`) and `format_size_bytes(bytes)` (now backed by `crate::util::format_file_size`).
   - Note edge case: when `path.strip_prefix(doc_path)` fails (`Err`), keep the fallback `(file_stem.to_string(), "Unknown".to_string())` (which `derive_title_author_from_rel(&[], &file_stem)` would only hit if `file_stem` lacked `" - "` — so check `if let Ok(rel) = path.strip_prefix(doc_path) { ... derive_title_author_from_rel(...) } else { (file_stem.to_string(), "Unknown".to_string()) }` to preserve exact behavior!).

3. **Share `format_file_size` and `format_relative_time` via Level-0 [`src/util.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs) & [`src/lib.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/lib.rs):**
   - Add to `src/util.rs`:
     ```rust
     pub fn format_file_size(bytes: u64) -> String {
         if bytes >= 1024 * 1024 {
             format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
         } else {
             format!("{} KB", bytes / 1024)
         }
     }

     pub fn format_relative_time(time: std::time::SystemTime) -> (u64, String) {
         let ts = time
             .duration_since(std::time::UNIX_EPOCH)
             .map(|d| d.as_secs())
             .unwrap_or(0);
         let secs = time.elapsed().unwrap_or_default().as_secs();
         let label = if secs < 60 {
             "Just now".into()
         } else if secs < 3600 {
             format!("{}m ago", secs / 60)
         } else if secs < 86400 {
             format!("{}h ago", secs / 3600)
         } else {
             format!("{}d ago", secs / 86400)
         };
         (ts, label)
     }
     ```
   - Re-export `pub use util::{format_file_size, format_relative_time};` in `src/lib.rs` (since `kfx-studio` is a separate binary target importing `kfx_converter`).
   - Call `crate::util::{format_file_size, format_relative_time}` in `src/sync/catalog.rs` and `kfx_converter::{format_file_size, format_relative_time}` in `src/ui/state.rs` (keeping `pub fn format_file_size` in `src/ui/state.rs` as a thin delegation if internal UI modules import `crate::state::format_file_size`, or updating `actions.rs` / `state.rs` seamlessly).

---

## P2-8: Extract Oversized Inline `#[cfg(test)]` Modules

### Location & Current Behavior
Five source files exceed 1,100–2,600+ lines of inline `#[cfg(test)] mod tests` alongside production code:
1. [`src/epub/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L640-L3378) (937 prod / 2,441+ test lines)
2. [`src/enhancements/word_wise.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L902-L3142) (900 prod / 2,240 test lines)
3. [`src/ir.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ir.rs#L1577-L3656) (1,575 prod / 2,080 test lines)
4. [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L2149-L4138) (2,148 prod / 1,989 test lines)
5. [`src/ui/state.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L1093-L2273) (1,092 prod / 1,181 test lines)

*(Note: `src/sync/device.rs` intentionally retains its inline `#[cfg(test)]` block because its test at `L1724` scans `include_str!("device.rs")` around `#[cfg(test)]`.)*

### Required Design
Extract each inline `mod tests { ... }` verbatim into a sibling test file using Rust's standard module-relative `#[path]` / submodule convention so **zero** `pub` / `pub(crate)` visibility widening is required (`mod tests` remains a direct child of the parent module):

| Parent Module | Test Attribute Replacement | Extracted Test File |
|---------------|----------------------------|---------------------|
| `src/epub/mod.rs` | `#[cfg(test)] mod tests;` | `src/epub/tests.rs` |
| `src/enhancements/word_wise.rs` | `#[cfg(test)] #[path = "word_wise_tests.rs"] mod tests;` | `src/enhancements/word_wise_tests.rs` |
| `src/ir.rs` | `#[cfg(test)] #[path = "ir_tests.rs"] mod tests;` | `src/ir_tests.rs` |
| `src/ui/app/actions.rs` | `#[cfg(test)] #[path = "actions_tests.rs"] mod tests;` | `src/ui/app/actions_tests.rs` |
| `src/ui/state.rs` | `#[cfg(test)] #[path = "state_tests.rs"] mod tests;` | `src/ui/state_tests.rs` |

- Verify all `use super::*;` and `use super::super::*;` imports resolve identically (since `mod tests` stays at the exact same module path, e.g., `app::actions::tests`).
- Verify total test count remains **551/551** (plus newly added P2 tests) under `cargo test --locked --all-features` and **56** under `--no-default-features --features gui --bin kfx-studio`.

---

## P2-9: Route Library `eprintln!` Warnings Through Pipeline Diagnostics & Optimize Sync Sleeps

### Location & Current Behavior
- **Files:**
  - [`src/pipeline.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/pipeline.rs#L380-L397) (`ConversionReport`)
  - [`src/epub/archive.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/archive.rs#L276-L294) (`read_entry_string_lossy_fallback_counted`)
  - [`src/epub/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L88-L133), [`L416-L490`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L416-L490)
  - [`src/packager/core.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/core.rs#L15-L174) (`KfxPackager`)
  - [`src/packager/resources.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/resources.rs#L57-L126) (`resolve_raster_payload`)
  - [`src/main.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/main.rs#L280-L315)
  - [`src/ui/state.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L814-L827) (`ConversionResult`, `convert_epub_file`)
  - [`src/sync/transfer.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L228), [`L355`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L355), [`L405`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L405)

### Required Design

1. **Plumb recoverable library warnings through `ConversionReport::warnings`:**
   - **`src/epub/archive.rs`:** Add `warnings: Option<&mut Vec<String>>` parameter to `read_entry_string_lossy_fallback_counted` (keeping public `read_entry_string_lossy_fallback` passing `None`). When `Err(e)` triggers Windows-1252 fallback, push the warning string into `warnings` if `Some(w)`, falling back to `eprintln!` only when `None`.
   - **`src/epub/mod.rs`:** Define `pub struct EpubReadOutcome { pub book: BookIR, pub warnings: Vec<String> }` (re-exported in `src/lib.rs`) and `EpubReader::read_from_file_with_warnings<P: AsRef<Path>>(path: P) -> Result<EpubReadOutcome, EpubError>`. Thread `let mut warnings = Vec::new();` into `read_from_archive_inner`, passing `Some(&mut warnings)` to both `read_entry_string_lossy_fallback_counted` and `xhtml::parse_xhtml_core` (via a `warnings: Option<&mut Vec<String>>` parameter on `parse_xhtml_with_css_context_and_cache` or `parse_xhtml_with_css_context_cache_and_warnings`). Keep `EpubReader::read_from_file` delegating to `read_from_file_with_warnings(path).map(|o| o.book)` for backwards compatibility without breaking any `BookIR { ... }` struct literals.
   - **`src/packager/core.rs` & `src/packager/resources.rs`:** Add `pub(crate) warnings: Vec<String>` to `KfxPackager` (cleared in `package()`, exposed via `pub fn warnings(&self) -> &[String]` and `pub fn take_warnings(&mut self) -> Vec<String>`). Pass `&mut self.warnings` into `resolve_raster_payload` in `build_resources`, pushing empty/oversized/limit-exceeded/corrupt-image fallback warnings into `warnings` instead of calling `eprintln!`.
   - **`src/pipeline.rs`:** Add `pub warnings: Vec<String>` to `ConversionReport`. In `ConversionPipeline::run_with_log_path`:
     1. Call `EpubReader::read_from_file_with_warnings(&input_path)?`, capturing `mut warnings = epub_outcome.warnings`.
     2. After `packager.package_to_file(&output_path)?`, append `warnings.extend(packager.take_warnings())`.
     3. Also record cover thumbnail failure warning in `warnings` (alongside `log_pipeline_event`).
     4. Log every warning to `conversion.log` via `log_pipeline_event(log_path, &format!("WARN {}", w))` and return `warnings` in `ConversionReport`.
   - **Frontend surfacing:**
     - `src/main.rs`: print `for w in &report.warnings { eprintln!("Warning: {}", w); }` after conversion succeeds.
     - `src/ui/state.rs`: add `pub warnings: Vec<String>` to `ConversionResult` (populating from `report.warnings` in `convert_epub_file`, and `warnings: Vec::new()` in test fixtures); surface a concise warning summary in `status_message` only when no higher-priority `word_wise_error` / `sdr_error` / `sync_error` occurred (and all warnings remain persisted in `conversion.log` for Windows GUI builds where stderr is detached).
   - **Device eject (`src/sync/device.rs:108,126,636,662`):** Keep `KindleSync::eject_device(&Path) -> Result<(), SyncError>` signature stable and document these 4 hardware-driver fallback `eprintln!` diagnostics (or optionally add `KindleSync::eject_device_with_warnings` if UI/CLI later wishes to display non-fatal eject notes).

2. **Eliminate redundant blocking sleeps in [`src/sync/transfer.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L228), [`L355`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L355), [`L405`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L405):**
   - Currently `sync_to_device` calls `copy_file_unlocked` (`L228`), which sleeps `200ms` (`L405`), and then `sync_to_device` flushes via `syncfs`/`F_FULLFSYNC` and sleeps **another** `200ms` (`L355`) while holding `DEVICE_SYNC_LOCK` (`400ms` per book).
   - Refactor `copy_file_unlocked` to `copy_file_unlocked_with_settle(src: &Path, dst: &Path, settle: bool)`:
     - `sync_to_device` (`L228`) calls `copy_file_unlocked_with_settle(kfx_source, &dest_kfx_path, false)?` (deferring any hardware settle until after `.sdr`, thumbnails, and `syncfs`/`F_FULLFSYNC` finish).
     - `pub fn copy_file` / `pub(crate) fn copy_file_unlocked` passes `settle = !is_mtp_path(dst)`.
   - At `L355` in `sync_to_device`: gate the single post-`syncfs` settle delay on `!is_mtp_path(device_root) && crate::sync::device::is_mounted_kindle_root(device_root)`:
     - Real mounted UMS Kindle roots perform **one** `200ms` post-`syncfs` settle (saving 200ms per book).
     - MTP/GVFS transfers (`gio copy` already synchronous) and unmounted host test directories (`!is_mounted_kindle_root`) pay **0ms** sleep overhead.

---

## P2-10: Synchronize Technical Documentation with Current Implementation

### Files & Exact Updates Required

1. **[`docs/CLI_GUIDE.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/CLI_GUIDE.md):**
   - `L108`: update banner version from `v0.1.1` to `v0.1.3` (matching `Cargo.toml:3`).
   - `L116-119`: replace impossible `--inspect` example (`[0] ID: 852, Type: bcContId ($409)` / `[1] ID: 853, Type: book_metadata ($490)`) with accurate chunk output (`bcContId` is a `ContainerInfo` field, not a chunk; singletons like `$585 content_features`, `$490 book_metadata`, `$258 metadata`, `$538 document_data`, `$389 book_navigation`, `$419 container_entity_map` use `ID: 348`, while non-singleton chunks like `$260 section`, `$259 storyline`, `$145 content` use `ID: 852+`).

2. **[`docs/FORMAT_SPEC.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/FORMAT_SPEC.md):**
   - `L163` & `L173`: clarify `$175` (`resource_name`) in both `$259 storyline` (`$271 image`) and `$164 external_resource` is an **Ion Symbol** (`IonValue::Symbol(res_sym_id)`), not a String.
   - `L184`: document `res_N` deterministic collision remapping (`allocate_resource_symbols` in `src/packager/resources.rs`) when OPF IDs collide with reserved packager namespaces (`style_*`, `c_*`, `story_*`, `resource/*`, `content_<digits>`, `a_<digits>`, `note_<digits>`).
   - `L370`: change `(UTF-8 / Unicode scalar)` to **UTF-16 code units** (`ch.len_utf16()`, matching `src/ir.rs`, `src/packager/storylines.rs`, and `src/validator/mod.rs`).

3. **[`docs/YELLOWJACKET.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/YELLOWJACKET.md):**
   - `L150-151`: update `$550` / `$621` location calibration description from "350 raw characters per location" to **350 PIDs per location** (where section root = +1 PID, image block = +1 PID, and text block = `utf16_len.max(1)` PIDs, matching `src/packager/locators.rs:115-150`).
   - `L179` & `L195`: state explicitly that `$175 resource_name` is an **Ion Symbol** referencing `$164` (`validator/walk.rs:105-114` rejects non-Symbol values).
   - `L250`: remove `$13` (`$361 bold`) from `style_dropcap` (regular dropcaps omit `font_weight`; bold dropcaps use dedicated `style_dropcap_l2_bold` / `style_dropcap_l2_c2_bold` / `style_dropcap_l3_bold` / `style_dropcap_l3_c2_bold` styles, matching `src/packager/styles.rs`).
   - `L294`: update `$155 /* id */: $note-fn1` to `$note_1` (`note_{idx}` allocated by `allocate_unique_symbol(symbols, "note", &mut note_idx)` in `src/packager/storylines.rs:2137-2139`).

4. **[`docs/WORD_WISE.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/WORD_WISE.md):**
   - `L250`: update removed `src/packager/tests.rs#L4927-L5009` link to [`src/packager/tests/styles_and_metadata.rs#L999-L1082`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/tests/styles_and_metadata.rs#L999-L1082).
   - `L254` & `L258`: replace deprecated `rusqlite::DatabaseName::Main` with `rusqlite::MAIN_DB`, update `normalize_sqlite_header` line reference to `src/enhancements/word_wise.rs#L786-L815`, and update test link to `src/enhancements/word_wise_tests.rs` (post-P2-8 extraction).

5. **[`docs/ARCHITECTURE.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/ARCHITECTURE.md):**
   - Document Level-0/1 shared modules extracted in `HEAD` (`src/util.rs`, `src/storage.rs`, `src/media.rs`, `src/sdr_fs.rs`), clarify `src/enhancements/cover.rs` re-exports `src/media.rs`, update `locators.rs` `$550` description from `350 chars/location` to `350 PIDs/location`, update `styles.rs` note (removing positional `SID 890` reliance), and list the extracted sibling test modules (`src/epub/tests.rs`, `src/enhancements/word_wise_tests.rs`, `src/ir_tests.rs`, `src/ui/app/actions_tests.rs`, `src/ui/state_tests.rs`).

---

## Verification Plan

After Phase 2 implementation, verify all checks pass with zero regressions:
1. `cargo fmt -- --check`
2. `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
3. `cargo test --locked --all-features` (all unit + integration tests pass, including new P2-1..P2-9 regression tests)
4. `cargo test --locked --lib --no-default-features`
5. `cargo test --locked --no-default-features --features cli`
6. `cargo test --locked --no-default-features --features gui --bin kfx-studio` (56+ tests pass)
7. `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features`
8. Static verification that `Cargo.toml`, `Cargo.lock`, and `docs/specs/spec-fix-p2-dec8-review.md` have zero diff (`git diff -- Cargo.toml Cargo.lock docs/specs/spec-fix-p2-dec8-review.md`).
