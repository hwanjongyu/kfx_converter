use quick_xml::Reader as XmlReader;
use quick_xml::events::{BytesEnd, BytesStart, Event};
use std::collections::{HashMap, VecDeque};
use std::path::Path;

use super::helpers::{
    AnchorScope, BoundedTagStack, FootnoteElementRole, StyleFrameKind, TableFrame,
    cell_has_trailing_non_whitespace, classify_footnote_element, detect_pagebreak_marker,
    extract_math_alttext, is_anchor_target_tag, is_epub_case_tag, is_epub_default_tag,
    is_epub_switch_tag, is_html_void_tag, is_non_body_nav, is_silent_ignore_tag,
    is_unsupported_media_tag, merge_blockquote_and_center_tokens, push_unique_tokens,
    resolve_active_span_attrs, trim_cell_spans,
};
use super::{
    MAX_LIST_DEPTH, MAX_TABLE_DEPTH, MAX_TAG_STACK_DEPTH, XhtmlLinkContext, finish_paragraph_spans,
    normalize_span_href, sanitize_css_style,
};
use crate::css::{AncestorElem, CssCascade, ElementStyleCache};
use crate::epub::archive::decode_percent;
use crate::epub::css_style::{sanitize_css_decls, sanitize_link_state_decls};
use crate::epub::ruby::RubyState;
use crate::ir::{Block, TextSpan};

pub(super) struct XhtmlParser<'a, 'w> {
    href_to_id: &'a HashMap<String, String>,
    href_lc_to_id: Option<&'a HashMap<String, String>>,
    css: &'a CssCascade<'a>,
    style_cache: &'a ElementStyleCache,
    link_ctx: Option<&'a XhtmlLinkContext<'a>>,
    warnings: Option<&'w mut Vec<String>>,

    blocks: Vec<Block>,
    footnotes: HashMap<String, String>,

    // Depth-bounded tag-name stacks (capped at MAX_TAG_STACK_DEPTH)
    ignore_stack: BoundedTagStack<Vec<u8>>,
    switch_stack: BoundedTagStack<Vec<u8>>,
    svg_stack: BoundedTagStack<Vec<u8>>,
    svg_href_stack: BoundedTagStack<(Vec<u8>, Option<String>)>,
    svg_had_raster_stack: Vec<bool>,
    warned_inline_svg: bool,
    warned_mathml: bool,
    warned_media_element: bool,
    footnote_wrapper_stack: BoundedTagStack<Vec<u8>>,
    footnote_stack: BoundedTagStack<Vec<u8>>,
    backlink_stack: BoundedTagStack<Vec<u8>>,
    current_footnote_id: Option<String>,
    current_footnote_text: String,

    // Ruby (Furigana) state
    ruby: RubyState,

    // Style & Inline stack (bounded at MAX_TAG_STACK_DEPTH)
    style_stack: Vec<StyleFrameKind>,
    style_overflow_depth: usize,
    pending_anchors: VecDeque<String>,
    block_anchor_marks: Vec<(AnchorScope, usize)>,

    current_span_text: String,
    current_spans: Vec<TextSpan>,

    // Block state
    blockquote_stack: BoundedTagStack<(Vec<u8>, Vec<String>)>,
    center_stack: BoundedTagStack<Vec<u8>>,
    pre_stack: BoundedTagStack<Vec<u8>>,
    dt_stack: BoundedTagStack<Vec<u8>>,
    dd_stack: BoundedTagStack<Vec<u8>>,
    figcaption_stack: BoundedTagStack<(Vec<u8>, Vec<String>)>,
    summary_stack: BoundedTagStack<(Vec<u8>, Vec<String>)>,
    doc_writing_mode: Option<String>,
    doc_direction: Option<String>,
    ancestor_stack: Vec<AncestorElem>,
    in_p: bool,
    p_style: Option<String>,
    p_has_dropcap: bool,
    p_dropcap_l2: bool,
    in_heading: bool,
    heading_level: u8,
    heading_style: Option<String>,
    pending_page_break: bool,
    pagebreak_markers: Vec<(String, String)>,
    first_paragraph_seen: bool,

    // Depth-bounded table stack
    table_stack: Vec<TableFrame>,
    table_overflow_depth: usize,

    // List state
    list_stack: Vec<(bool, Vec<Vec<Block>>, Vec<Block>)>,
    current_list_item_blocks: Vec<Block>,
    in_li: bool,
    list_overflow_depth: usize,
    next_block_seq: usize,
}

impl<'a, 'w> XhtmlParser<'a, 'w> {
    pub(super) fn new(
        href_to_id: &'a HashMap<String, String>,
        href_lc_to_id: Option<&'a HashMap<String, String>>,
        css: &'a CssCascade<'a>,
        style_cache: &'a ElementStyleCache,
        link_ctx: Option<&'a XhtmlLinkContext<'a>>,
        warnings: Option<&'w mut Vec<String>>,
    ) -> Self {
        Self {
            href_to_id,
            href_lc_to_id,
            css,
            style_cache,
            link_ctx,
            warnings,
            blocks: Vec::new(),
            footnotes: HashMap::new(),
            ignore_stack: BoundedTagStack::new(),
            switch_stack: BoundedTagStack::new(),
            svg_stack: BoundedTagStack::new(),
            svg_href_stack: BoundedTagStack::new(),
            svg_had_raster_stack: Vec::new(),
            warned_inline_svg: false,
            warned_mathml: false,
            warned_media_element: false,
            footnote_wrapper_stack: BoundedTagStack::new(),
            footnote_stack: BoundedTagStack::new(),
            backlink_stack: BoundedTagStack::new(),
            current_footnote_id: None,
            current_footnote_text: String::new(),
            ruby: RubyState::new(),
            style_stack: Vec::new(),
            style_overflow_depth: 0,
            pending_anchors: VecDeque::new(),
            block_anchor_marks: Vec::new(),
            current_span_text: String::new(),
            current_spans: Vec::new(),
            blockquote_stack: BoundedTagStack::new(),
            center_stack: BoundedTagStack::new(),
            pre_stack: BoundedTagStack::new(),
            dt_stack: BoundedTagStack::new(),
            dd_stack: BoundedTagStack::new(),
            figcaption_stack: BoundedTagStack::new(),
            summary_stack: BoundedTagStack::new(),
            doc_writing_mode: None,
            doc_direction: None,
            ancestor_stack: Vec::new(),
            in_p: false,
            p_style: None,
            p_has_dropcap: false,
            p_dropcap_l2: false,
            in_heading: false,
            heading_level: 1,
            heading_style: None,
            pending_page_break: false,
            pagebreak_markers: Vec::new(),
            first_paragraph_seen: false,
            table_stack: Vec::new(),
            table_overflow_depth: 0,
            list_stack: Vec::new(),
            current_list_item_blocks: Vec::new(),
            in_li: false,
            list_overflow_depth: 0,
            next_block_seq: 0,
        }
    }

    fn emit_warning(&mut self, msg: String) {
        if let Some(collector) = self.warnings.as_deref_mut() {
            collector.push(msg);
        }
    }

    fn push_svg_frame(&mut self, tag: Vec<u8>) {
        self.svg_stack.push(tag);
        let target_len = self.svg_stack.as_slice().len();
        if self.svg_had_raster_stack.len() < target_len {
            self.svg_had_raster_stack.push(false);
        }
    }

    fn warn_inline_svg_once(&mut self) {
        if !self.warned_inline_svg {
            self.warned_inline_svg = true;
            self.emit_warning(
                "INLINE_SVG_SKIPPED: inline <svg> without raster <image> skipped".to_string(),
            );
        }
    }

    fn warn_mathml_once(&mut self) {
        if !self.warned_mathml {
            self.warned_mathml = true;
            self.emit_warning(
                "MATHML_UNSUPPORTED: inline <math> is not natively supported in reflowable KFX"
                    .to_string(),
            );
        }
    }

    fn warn_media_element_once(&mut self, tag: &[u8]) {
        if !self.warned_media_element {
            self.warned_media_element = true;
            let tag_name = String::from_utf8_lossy(tag);
            self.emit_warning(format!(
                "MEDIA_ELEMENT_UNSUPPORTED: embedded media element <{}> is not supported in reflowable KFX",
                tag_name
            ));
        }
    }

    fn alloc_synthetic_id(&mut self, kind: &str) -> String {
        self.next_block_seq += 1;
        format!(
            "{}{}_{}",
            crate::ir::SYNTHETIC_BLOCK_ID_PREFIX,
            kind,
            self.next_block_seq
        )
    }

    #[cfg(test)]
    #[allow(dead_code)]
    pub(super) fn parse(self, xhtml: &str) -> (Vec<Block>, HashMap<String, String>) {
        let (blocks, footnotes, _, _) = self.parse_with_doc_meta(xhtml);
        (blocks, footnotes)
    }

    pub(super) fn parse_with_doc_meta(mut self, xhtml: &str) -> super::XhtmlFullParseOutput {
        let mut xml_reader = XmlReader::from_str(xhtml);
        xml_reader.config_mut().check_end_names = false;
        let mut buf = Vec::new();

        loop {
            let ev = xml_reader.read_event_into(&mut buf);
            let empty_or_void = match &ev {
                Ok(Event::Empty(e)) => Some(e),
                Ok(Event::Start(e)) if is_html_void_tag(e.local_name().as_ref().as_bytes()) => {
                    Some(e)
                }
                _ => None,
            };

            if let Some(e) = empty_or_void {
                self.handle_void_or_empty(e);
                buf.clear();
                continue;
            }

            match ev {
                Ok(Event::Start(ref e)) => self.handle_start(e),
                Ok(Event::Text(ref e)) => {
                    if self.ignore_stack.is_empty() && self.svg_stack.is_empty() {
                        let text = crate::epub::unescape_xml_or_html(e);
                        self.handle_text_chunk(&text);
                    }
                }
                Ok(Event::GeneralRef(ref e)) => {
                    if self.ignore_stack.is_empty() && self.svg_stack.is_empty() {
                        let text = crate::epub::decode_general_ref(e);
                        self.handle_text_chunk(&text);
                    }
                }
                Ok(Event::CData(ref e)) => {
                    if self.ignore_stack.is_empty() && self.svg_stack.is_empty() {
                        let text = e.html_content();
                        self.handle_text_chunk(&text);
                    }
                }
                Ok(Event::End(ref e)) => self.handle_end(e),
                Ok(Event::Eof) => {
                    self.finish_eof(None);
                    break;
                }
                Err(err) => {
                    self.finish_eof(Some((xml_reader.error_position(), err)));
                    break;
                }
                _ => {}
            }
            buf.clear();
        }

        let doc_meta = super::XhtmlDocMeta {
            writing_mode: self.doc_writing_mode,
            direction: self.doc_direction,
            has_font_face: false,
        };
        (
            self.blocks,
            self.footnotes,
            self.pagebreak_markers,
            doc_meta,
        )
    }

    /// Lowercases an XHTML tag name without heap allocation on lowercase or <=32-byte tags.
    #[inline]
    fn lower_tag_bytes<'t>(
        raw: &'t [u8],
        stack: &'t mut [u8; 32],
        heap: &'t mut Vec<u8>,
    ) -> &'t [u8] {
        if !raw.iter().any(u8::is_ascii_uppercase) {
            return raw;
        }
        if raw.len() <= stack.len() {
            for (dst, &src) in stack[..raw.len()].iter_mut().zip(raw.iter()) {
                *dst = src.to_ascii_lowercase();
            }
            &stack[..raw.len()]
        } else {
            heap.clear();
            heap.extend(raw.iter().map(u8::to_ascii_lowercase));
            heap.as_slice()
        }
    }

    /// Resolves cascaded stylesheet declarations + inline `style` attribute into IR tokens,
    /// bypassing `ElementStyleCache` whenever `id_attr` matches an `#id` selector OR any bounded
    /// combinator rule (` `, `>`) could target this element.
    fn element_style_tokens_from_attrs(
        &self,
        tag: &[u8],
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        inline_style: Option<&str>,
    ) -> Vec<String> {
        let tag_str = String::from_utf8_lossy(tag);
        let bypass_cache = id_attr.is_some_and(|id| self.css.has_matching_id_selector(id))
            || self
                .css
                .has_matching_combinator_target(&tag_str, class_attr, id_attr);
        if bypass_cache {
            let decls = self.css.decls_for_with_context(
                &tag_str,
                class_attr,
                id_attr,
                &self.ancestor_stack,
            );
            return if decls.is_empty() && inline_style.is_none() {
                Vec::new()
            } else {
                sanitize_css_decls(&decls, inline_style)
            };
        }
        if let Some(inline) = inline_style {
            let decls = self
                .style_cache
                .get_or_resolve_decls(&tag_str, class_attr, |t, c| self.css.decls_for(t, c));
            sanitize_css_decls(&decls, Some(inline))
        } else {
            self.style_cache
                .get_or_resolve_style(&tag_str, class_attr, |t, c| {
                    let decls = self.css.decls_for(t, c);
                    if decls.is_empty() {
                        Vec::new()
                    } else {
                        sanitize_css_decls(&decls, None)
                    }
                })
        }
    }

    fn element_style_tokens(&self, tag: &[u8], e: &BytesStart<'_>) -> Vec<String> {
        let mut class_attr: Option<String> = None;
        let mut id_attr: Option<String> = None;
        let mut inline_style: Option<String> = None;
        let check_id = self.css.has_any_id_selectors() || self.css.has_any_combinators();
        for attr in e.attributes().flatten() {
            match attr.key.as_ref() {
                "class" => class_attr = Some(crate::epub::unescape_attr_value(&attr)),
                "id" if check_id => {
                    let v = crate::epub::unescape_attr_value(&attr).trim().to_string();
                    if !v.is_empty() {
                        id_attr = Some(v);
                    }
                }
                "style" => inline_style = Some(crate::epub::unescape_attr_value(&attr)),
                _ => {}
            }
        }
        self.element_style_tokens_from_attrs(
            tag,
            class_attr.as_deref(),
            id_attr.as_deref(),
            inline_style.as_deref(),
        )
    }

    /// Resolves cascaded stylesheet declarations for `::first-letter` pseudo-elements,
    /// bypassing `ElementStyleCache` whenever `id_attr` matches an `#id` selector or a
    /// combinator rule could target this element.
    fn element_first_letter_tokens_from_attrs(
        &self,
        tag: &[u8],
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> Vec<String> {
        let tag_str = String::from_utf8_lossy(tag);
        let bypass_cache = id_attr.is_some_and(|id| self.css.has_matching_id_selector(id))
            || self
                .css
                .has_matching_combinator_target(&tag_str, class_attr, id_attr);
        if bypass_cache {
            let decls = self.css.first_letter_decls_for_with_context(
                &tag_str,
                class_attr,
                id_attr,
                &self.ancestor_stack,
            );
            return if decls.is_empty() {
                Vec::new()
            } else {
                sanitize_css_decls(&decls, None)
            };
        }
        self.style_cache
            .get_or_resolve_first_letter(&tag_str, class_attr, |t, c| {
                let decls = self.css.first_letter_decls_for(t, c);
                if decls.is_empty() {
                    Vec::new()
                } else {
                    sanitize_css_decls(&decls, None)
                }
            })
    }

    fn push_style_frame(&mut self, frame: StyleFrameKind) {
        if self.style_stack.len() < MAX_TAG_STACK_DEPTH && self.style_overflow_depth == 0 {
            self.style_stack.push(frame);
        } else {
            self.style_overflow_depth += 1;
        }
    }

    fn pop_block_boundary(&mut self, target_tag: &[u8]) {
        if let Some(pos) = self.style_stack.iter().rposition(|f| match f {
            StyleFrameKind::BlockBoundary { tag } => tag.as_slice() == target_tag,
            _ => false,
        }) {
            self.style_stack.truncate(pos);
            self.style_overflow_depth = 0;
        }
    }

    #[inline]
    fn in_table_cell(&self) -> bool {
        self.table_stack.last().is_some_and(|f| f.in_cell)
    }

    #[inline]
    fn in_table_caption(&self) -> bool {
        self.table_overflow_depth == 0 && self.table_stack.last().is_some_and(|f| f.in_caption)
    }

    fn active_span_targets(&mut self, inside_cell: bool) -> (&mut String, &mut Vec<TextSpan>) {
        if inside_cell {
            if let Some(top) = self.table_stack.last_mut() {
                return (&mut top.current_cell_text, &mut top.current_cell_spans);
            }
        } else if self.table_overflow_depth == 0
            && let Some(top) = self.table_stack.last_mut()
            && top.in_caption
        {
            return (&mut top.caption_text, &mut top.caption_spans);
        }
        (&mut self.current_span_text, &mut self.current_spans)
    }

    fn flush_current_span(&mut self) {
        Self::flush_span_into(
            &mut self.current_span_text,
            &mut self.current_spans,
            &mut self.style_stack,
            &mut self.pending_anchors,
        );
    }

    fn flush_span_into(
        text: &mut String,
        spans: &mut Vec<TextSpan>,
        style_stack: &mut [StyleFrameKind],
        pending_anchors: &mut VecDeque<String>,
    ) {
        if !text.is_empty() {
            let attrs = resolve_active_span_attrs(style_stack);
            if attrs.anchor.is_some() {
                for frame in style_stack.iter_mut().rev() {
                    if let StyleFrameKind::Inline {
                        tag, emitted_span, ..
                    } = frame
                        && tag.as_slice() == b"a"
                    {
                        *emitted_span = true;
                        break;
                    }
                }
                while let Some(pa) = pending_anchors.pop_front() {
                    spans.push(TextSpan {
                        text: String::new(),
                        style: None,
                        anchor_id: Some(pa),
                        href: None,
                        ruby: None,
                    });
                }
                spans.push(TextSpan {
                    text: std::mem::take(text),
                    style: attrs.style,
                    anchor_id: attrs.anchor,
                    href: attrs.href,
                    ruby: None,
                });
            } else {
                while pending_anchors.len() > 1 {
                    if let Some(pa) = pending_anchors.pop_front() {
                        spans.push(TextSpan {
                            text: String::new(),
                            style: None,
                            anchor_id: Some(pa),
                            href: None,
                            ruby: None,
                        });
                    }
                }
                let last_pending = pending_anchors.pop_front();
                spans.push(TextSpan {
                    text: std::mem::take(text),
                    style: attrs.style,
                    anchor_id: last_pending,
                    href: attrs.href,
                    ruby: None,
                });
            }
        }
    }

    fn drain_block_anchors_for_scope(&mut self, expected: AnchorScope) {
        let mark_opt = if self
            .block_anchor_marks
            .last()
            .is_some_and(|(scope, _)| *scope == expected)
        {
            self.block_anchor_marks.pop().map(|(_, m)| m)
        } else {
            None
        };
        if let Some(mark) = mark_opt
            && self.pending_anchors.len() > mark
        {
            let mut rest = self.pending_anchors.split_off(mark);
            while let Some(pa) = rest.pop_front() {
                self.current_spans.push(TextSpan {
                    text: String::new(),
                    style: None,
                    anchor_id: Some(pa),
                    href: None,
                    ruby: None,
                });
            }
        }
    }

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

    fn flush_open_paragraph(&mut self) {
        if self.in_p {
            self.flush_open_ruby(false);
            self.flush_current_span();
            self.drain_block_anchors_for_scope(AnchorScope::Paragraph);
            if !self.current_spans.is_empty() {
                finish_paragraph_spans(
                    &mut self.current_spans,
                    self.p_has_dropcap,
                    self.p_dropcap_l2,
                );
                let p_id = self.alloc_synthetic_id("p");
                let p_block = Block::Paragraph {
                    id: p_id,
                    spans: std::mem::take(&mut self.current_spans),
                    style: self.p_style.take(),
                };
                if self.in_li {
                    self.current_list_item_blocks.push(p_block);
                } else {
                    self.blocks.push(p_block);
                }
            } else {
                self.p_style.take();
            }
            self.in_p = false;
            self.p_has_dropcap = false;
            self.p_dropcap_l2 = false;
        }
    }

    fn flush_open_heading(&mut self) {
        if self.in_heading {
            self.flush_open_ruby(false);
            self.flush_current_span();
            self.drain_block_anchors_for_scope(AnchorScope::Heading);
            if !self.current_spans.is_empty() {
                let h_id = self.alloc_synthetic_id("h");
                let h_block = Block::Heading {
                    id: h_id,
                    level: self.heading_level,
                    spans: std::mem::take(&mut self.current_spans),
                    style: self.heading_style.take(),
                };
                if self.in_li {
                    self.current_list_item_blocks.push(h_block);
                } else {
                    self.blocks.push(h_block);
                }
            } else {
                self.heading_style.take();
            }
            self.in_heading = false;
        }
    }

    fn flush_open_list_item(&mut self) {
        self.flush_open_paragraph();
        self.flush_open_heading();
        if !self.in_li {
            return;
        }
        self.in_li = false;
        self.flush_open_ruby(false);
        self.flush_current_span();
        self.drain_block_anchors_for_scope(AnchorScope::ListItem);
        if !self.current_spans.is_empty() {
            if self
                .current_spans
                .iter()
                .any(|s| !s.text.trim().is_empty() || s.anchor_id.is_some())
            {
                let li_id = self.alloc_synthetic_id("li");
                self.current_list_item_blocks.push(Block::Paragraph {
                    id: li_id,
                    spans: std::mem::take(&mut self.current_spans),
                    style: None,
                });
            } else {
                self.current_spans.clear();
            }
        }
        if self.list_overflow_depth == 0 {
            if let Some((_, items, _)) = self.list_stack.last_mut() {
                items.push(std::mem::take(&mut self.current_list_item_blocks));
            } else {
                // Stray <li> outside <ul>/<ol>: preserve item blocks directly in document flow.
                self.blocks.append(&mut self.current_list_item_blocks);
            }
        }
        self.pop_block_boundary(b"li");
    }

    fn finish_open_caption_frame(
        frame: &mut TableFrame,
        style_stack: &mut Vec<StyleFrameKind>,
        style_overflow_depth: &mut usize,
        pending_anchors: &mut VecDeque<String>,
    ) {
        if !frame.in_caption {
            return;
        }
        Self::flush_span_into(
            &mut frame.caption_text,
            &mut frame.caption_spans,
            style_stack,
            pending_anchors,
        );
        if let Some(mark) = frame.caption_anchor_mark.take()
            && pending_anchors.len() > mark
        {
            let mut rest = pending_anchors.split_off(mark);
            while let Some(pa) = rest.pop_front() {
                frame.caption_spans.push(TextSpan {
                    text: String::new(),
                    style: None,
                    anchor_id: Some(pa),
                    href: None,
                    ruby: None,
                });
            }
        }
        if let Some(pos) = style_stack.iter().rposition(
            |f| matches!(f, StyleFrameKind::BlockBoundary { tag } if tag.as_slice() == b"caption"),
        ) {
            style_stack.truncate(pos);
            *style_overflow_depth = 0;
        }
        trim_cell_spans(&mut frame.caption_spans);
        frame.caption_text.clear();
        frame.in_caption = false;
    }

    fn finish_open_cell_frame(
        frame: &mut TableFrame,
        style_stack: &mut Vec<StyleFrameKind>,
        style_overflow_depth: &mut usize,
        pending_anchors: &mut VecDeque<String>,
    ) {
        Self::flush_span_into(
            &mut frame.current_cell_text,
            &mut frame.current_cell_spans,
            style_stack,
            pending_anchors,
        );
        if let Some(mark) = frame.cell_anchor_mark.take()
            && pending_anchors.len() > mark
        {
            let mut rest = pending_anchors.split_off(mark);
            while let Some(pa) = rest.pop_front() {
                frame.current_cell_spans.push(TextSpan {
                    text: String::new(),
                    style: None,
                    anchor_id: Some(pa),
                    href: None,
                    ruby: None,
                });
            }
        }
        if let Some(pos) = style_stack.iter().rposition(|f| {
            matches!(
                f,
                StyleFrameKind::BlockBoundary { tag }
                    if tag.as_slice() == b"td" || tag.as_slice() == b"th"
            )
        }) {
            style_stack.truncate(pos);
            *style_overflow_depth = 0;
        }
        trim_cell_spans(&mut frame.current_cell_spans);
        let cell_plain: String = frame
            .current_cell_spans
            .iter()
            .map(|s| s.text.as_str())
            .collect();
        frame.current_row.push(cell_plain);
        frame
            .current_row_spans
            .push(std::mem::take(&mut frame.current_cell_spans));
        frame.current_cell_text.clear();
        frame.in_cell = false;
        frame.cell_anchor_mark = None;
    }

    fn finalize_table_frame(&mut self) {
        if let Some((in_caption, in_cell)) =
            self.table_stack.last().map(|f| (f.in_caption, f.in_cell))
        {
            if in_caption {
                self.flush_open_ruby(false);
            }
            if in_cell {
                self.flush_open_ruby(true);
            }
        }
        if let Some(mut frame) = self.table_stack.pop() {
            if frame.in_caption {
                Self::finish_open_caption_frame(
                    &mut frame,
                    &mut self.style_stack,
                    &mut self.style_overflow_depth,
                    &mut self.pending_anchors,
                );
            }
            if frame.in_cell {
                Self::finish_open_cell_frame(
                    &mut frame,
                    &mut self.style_stack,
                    &mut self.style_overflow_depth,
                    &mut self.pending_anchors,
                );
            }
            if !frame.current_row.is_empty() {
                frame.rows.push(std::mem::take(&mut frame.current_row));
                frame
                    .row_spans
                    .push(std::mem::take(&mut frame.current_row_spans));
            }
            // Anchor containment: attach remaining table/row/cell IDs to last cell if non-empty,
            // or discard so they never leak out of the table.
            let mark = frame.anchor_mark.min(self.pending_anchors.len());
            if self.pending_anchors.len() > mark {
                let mut rest = self.pending_anchors.split_off(mark);
                if let Some(last_cell) = frame.row_spans.last_mut().and_then(|r| r.last_mut()) {
                    while let Some(pa) = rest.pop_front() {
                        last_cell.push(TextSpan {
                            text: String::new(),
                            style: None,
                            anchor_id: Some(pa),
                            href: None,
                            ruby: None,
                        });
                    }
                }
            }
            frame.row_anchor_mark = None;
            self.pending_anchors.truncate(mark);

            let has_caption = frame
                .caption_spans
                .iter()
                .any(|s| !s.text.trim().is_empty() || s.anchor_id.is_some());

            if let Some(parent) = self.table_stack.last_mut() {
                if parent.in_cell {
                    Self::flush_span_into(
                        &mut parent.current_cell_text,
                        &mut parent.current_cell_spans,
                        &mut self.style_stack,
                        &mut self.pending_anchors,
                    );
                    if let Some(child_id) = frame.id {
                        parent.current_cell_spans.push(TextSpan {
                            text: String::new(),
                            style: None,
                            anchor_id: Some(child_id),
                            href: None,
                            ruby: None,
                        });
                    }
                    if has_caption {
                        if cell_has_trailing_non_whitespace(
                            &parent.current_cell_spans,
                            &parent.current_cell_text,
                        ) {
                            parent.current_cell_spans.push(TextSpan {
                                text: " ".to_string(),
                                style: None,
                                anchor_id: None,
                                href: None,
                                ruby: None,
                            });
                        }
                        parent.current_cell_spans.extend(frame.caption_spans);
                    }
                    let has_non_empty_text = frame
                        .row_spans
                        .iter()
                        .any(|r| r.iter().any(|c| c.iter().any(|s| !s.text.is_empty())));
                    if has_non_empty_text
                        && cell_has_trailing_non_whitespace(
                            &parent.current_cell_spans,
                            &parent.current_cell_text,
                        )
                    {
                        parent.current_cell_spans.push(TextSpan {
                            text: " ".to_string(),
                            style: None,
                            anchor_id: None,
                            href: None,
                            ruby: None,
                        });
                    }
                    let mut emitted_non_empty_row = false;
                    for row in frame.row_spans {
                        let row_has_text = row.iter().any(|c| c.iter().any(|s| !s.text.is_empty()));
                        if row_has_text && emitted_non_empty_row {
                            parent.current_cell_spans.push(TextSpan {
                                text: "\n".to_string(),
                                style: None,
                                anchor_id: None,
                                href: None,
                                ruby: None,
                            });
                        }
                        let mut emitted_non_empty_cell = false;
                        for cell in row {
                            let cell_has_text = cell.iter().any(|s| !s.text.is_empty());
                            if cell_has_text && emitted_non_empty_cell {
                                parent.current_cell_spans.push(TextSpan {
                                    text: " ".to_string(),
                                    style: None,
                                    anchor_id: None,
                                    href: None,
                                    ruby: None,
                                });
                            }
                            parent.current_cell_spans.extend(cell);
                            if cell_has_text {
                                emitted_non_empty_cell = true;
                            }
                        }
                        if row_has_text {
                            emitted_non_empty_row = true;
                        }
                    }
                    if emitted_non_empty_row
                        && cell_has_trailing_non_whitespace(
                            &parent.current_cell_spans,
                            &parent.current_cell_text,
                        )
                    {
                        parent.current_cell_spans.push(TextSpan {
                            text: " ".to_string(),
                            style: None,
                            anchor_id: None,
                            href: None,
                            ruby: None,
                        });
                    }
                } else {
                    parent.rows.extend(frame.rows);
                    parent.row_spans.extend(frame.row_spans);
                }
            } else {
                if has_caption {
                    let cap_block = Block::Paragraph {
                        id: self.alloc_synthetic_id("p"),
                        spans: frame.caption_spans,
                        style: None,
                    };
                    if self.in_li {
                        self.current_list_item_blocks.push(cap_block);
                    } else {
                        self.blocks.push(cap_block);
                    }
                }
                if !frame.rows.is_empty() {
                    let table_id = match frame.id {
                        Some(id) => id,
                        None => self.alloc_synthetic_id("table"),
                    };
                    let tbl = Block::Table {
                        id: table_id,
                        rows: frame.rows,
                        cell_spans: frame.row_spans,
                    };
                    if self.in_li {
                        self.current_list_item_blocks.push(tbl);
                    } else {
                        self.blocks.push(tbl);
                    }
                }
            }
        }
    }

    fn parse_image_block(
        &mut self,
        e: &BytesStart<'_>,
        explicit_id: Option<String>,
        link_href: Option<String>,
    ) -> Option<Block> {
        let mut src = String::new();
        let mut alt = None;
        for attr in e.attributes().flatten() {
            let key = attr.key.as_ref();
            if key == "src" || key == "xlink:href" || key == "href" {
                let val = crate::epub::unescape_attr_value(&attr);
                if src.is_empty() || key == "src" || key == "xlink:href" {
                    src = val;
                }
            } else if key == "alt" {
                alt = Some(crate::epub::unescape_attr_value(&attr));
            }
        }
        if !src.is_empty() {
            let img_id = match explicit_id {
                Some(id) => id,
                None => self.alloc_synthetic_id("img"),
            };
            let clean_query_src = src.split(['?', '#']).next().unwrap_or(&src).trim();
            let decoded_raw_src = decode_percent(clean_query_src);
            let resolved_archive_path = self.link_ctx.map(|ctx| {
                crate::util::resolve_zip_path(ctx.current_chapter_dir, &decoded_raw_src)
            });

            let mut clean_src = clean_query_src;
            while let Some(stripped) = clean_src
                .strip_prefix("../")
                .or_else(|| clean_src.strip_prefix("./"))
            {
                clean_src = stripped;
            }
            let decoded_src = decode_percent(clean_src);
            let file_name = Path::new(clean_query_src)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| clean_query_src.to_string());
            let decoded_file_name = decode_percent(&file_name);

            let resolved_hit = resolved_archive_path.as_deref().and_then(|resolved| {
                self.href_to_id.get(resolved).or_else(|| {
                    self.href_lc_to_id
                        .and_then(|m| m.get(&resolved.to_lowercase()))
                })
            });

            let res_id = resolved_hit
                .or_else(|| self.href_to_id.get(&src))
                .or_else(|| self.href_to_id.get(clean_query_src))
                .or_else(|| self.href_to_id.get(clean_src))
                .or_else(|| self.href_to_id.get(&decoded_src))
                .or_else(|| self.href_to_id.get(&decoded_raw_src))
                .or_else(|| self.href_to_id.get(&file_name))
                .or_else(|| self.href_to_id.get(&decoded_file_name))
                .cloned()
                .unwrap_or(file_name);

            Some(Block::Image {
                id: img_id,
                resource_id: res_id,
                alt,
                width: None,
                height: None,
                href: link_href,
            })
        } else {
            None
        }
    }

    fn extract_id_attr(e: &BytesStart<'_>) -> Option<String> {
        for attr in e.attributes().flatten() {
            if attr.key.as_ref() == "id" {
                let v = crate::epub::unescape_attr_value(&attr).trim().to_string();
                if !v.is_empty() {
                    return Some(v);
                }
            }
        }
        None
    }

    fn push_pending_anchor(&mut self, id: Option<String>) {
        Self::push_pending_anchor_into(&mut self.pending_anchors, id);
    }

    fn push_pending_anchor_into(pending_anchors: &mut VecDeque<String>, id: Option<String>) {
        if let Some(id_val) = id
            && !pending_anchors.iter().any(|existing| existing == &id_val)
        {
            pending_anchors.push_back(id_val);
        }
    }

    fn finalize_footnote(&mut self) {
        if self.footnote_stack.is_empty() {
            if let Some(fn_id) = self.current_footnote_id.take() {
                let mut cleaned = self.current_footnote_text.trim().to_string();
                while let Some(last_ch) = cleaned.chars().last() {
                    if last_ch == '↩'
                        || last_ch == '⮐'
                        || last_ch == '↵'
                        || last_ch == '^'
                        || last_ch == '↑'
                        || last_ch.is_whitespace()
                    {
                        cleaned.pop();
                    } else {
                        break;
                    }
                }
                let cleaned = cleaned.trim().to_string();
                if !cleaned.is_empty() {
                    self.footnotes.insert(fn_id, cleaned);
                }
            }
            self.current_footnote_text.clear();
        }
    }

    fn handle_void_or_empty(&mut self, e: &BytesStart<'_>) {
        if !self.ignore_stack.is_empty() {
            return;
        }
        let tag_raw = e.local_name();
        let mut tag_stack = [0u8; 32];
        let mut tag_heap = Vec::new();
        let local_bytes =
            Self::lower_tag_bytes(tag_raw.as_ref().as_bytes(), &mut tag_stack, &mut tag_heap);
        let inside_cell = self.in_table_cell();

        if !self.svg_stack.is_empty() {
            if matches!(local_bytes, b"image" | b"img") {
                self.handle_void_img(e, inside_cell);
            }
            return;
        }

        match local_bytes {
            b"svg" => {
                self.warn_inline_svg_once();
            }
            b"math" => {
                if let Some(alt) = extract_math_alttext(e) {
                    self.handle_text_chunk(&alt);
                }
                self.warn_mathml_once();
            }
            _ if is_unsupported_media_tag(local_bytes) => {
                self.warn_media_element_once(local_bytes);
            }
            _ if is_silent_ignore_tag(local_bytes) => {}
            b"td" | b"th" => {
                if self.table_overflow_depth == 0
                    && self.table_stack.last().is_some_and(|t| t.in_cell)
                {
                    self.flush_open_ruby(true);
                }
                if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                {
                    if top.in_cell {
                        Self::finish_open_cell_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                    let cell_mark = top
                        .row_anchor_mark
                        .take()
                        .map(|rm| rm.min(self.pending_anchors.len()))
                        .unwrap_or(self.pending_anchors.len());
                    Self::push_pending_anchor_into(
                        &mut self.pending_anchors,
                        Self::extract_id_attr(e),
                    );
                    let mut empty_cell_spans = Vec::new();
                    if self.pending_anchors.len() > cell_mark {
                        let mut rest = self.pending_anchors.split_off(cell_mark);
                        while let Some(pa) = rest.pop_front() {
                            empty_cell_spans.push(TextSpan {
                                text: String::new(),
                                style: None,
                                anchor_id: Some(pa),
                                href: None,
                                ruby: None,
                            });
                        }
                    }
                    top.current_row.push(String::new());
                    top.current_row_spans.push(empty_cell_spans);
                }
            }
            b"hr" | b"div" | b"section" => {
                if !inside_cell || self.table_overflow_depth == 0 {
                    if is_anchor_target_tag(local_bytes) {
                        let own_id = Self::extract_id_attr(e);
                        if let Some(ref anchor) = own_id
                            && let Some(label_attr) = detect_pagebreak_marker(e)
                        {
                            let label = if label_attr.is_empty() {
                                anchor.clone()
                            } else {
                                label_attr
                            };
                            self.pagebreak_markers.push((label, anchor.clone()));
                        }
                        Self::push_pending_anchor_into(&mut self.pending_anchors, own_id);
                    }
                    if inside_cell {
                        if local_bytes == b"hr"
                            && let Some(top) = self.table_stack.last_mut()
                        {
                            Self::flush_span_into(
                                &mut top.current_cell_text,
                                &mut top.current_cell_spans,
                                &mut self.style_stack,
                                &mut self.pending_anchors,
                            );
                            if cell_has_trailing_non_whitespace(
                                &top.current_cell_spans,
                                &top.current_cell_text,
                            ) {
                                top.current_cell_spans.push(TextSpan {
                                    text: " ".to_string(),
                                    style: None,
                                    anchor_id: None,
                                    href: None,
                                    ruby: None,
                                });
                            }
                            top.current_cell_text.push_str("---");
                        }
                    } else {
                        let mut is_page_break = false;
                        for attr in e.attributes().flatten() {
                            if attr.key.as_ref() == "class" {
                                let val =
                                    crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                                if val.contains("pagebreak") || val.contains("page-break") {
                                    is_page_break = true;
                                }
                            } else if attr.key.as_ref() == "style" {
                                let val = crate::epub::unescape_attr_value(&attr);
                                let tokens = sanitize_css_style(&val);
                                if tokens
                                    .iter()
                                    .any(|t| t == "page_break_before" || t == "page_break_after")
                                {
                                    is_page_break = true;
                                }
                            }
                        }
                        if is_page_break {
                            self.pending_page_break = true;
                        } else if local_bytes == b"hr" {
                            self.flush_open_paragraph();
                            self.flush_open_heading();
                            if self.in_li {
                                self.current_list_item_blocks.push(Block::HorizontalRule);
                            } else {
                                self.blocks.push(Block::HorizontalRule);
                            }
                        }
                    }
                }
            }
            b"br" => {
                if !self.footnote_stack.is_empty()
                    && self.backlink_stack.is_empty()
                    && !self.current_footnote_text.is_empty()
                    && !self.current_footnote_text.ends_with(char::is_whitespace)
                {
                    self.current_footnote_text.push(' ');
                }
                if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                    && top.in_cell
                {
                    top.current_cell_text.push('\n');
                } else if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                    && top.in_caption
                {
                    top.caption_text.push('\n');
                } else if !inside_cell {
                    self.current_span_text.push('\n');
                }
            }
            b"a" => {
                if !inside_cell || self.table_overflow_depth == 0 {
                    let mut anchor = None;
                    let mut raw_href = None;
                    let mut raw_xlink_href = None;
                    for attr in e.attributes().flatten() {
                        let key = attr.key.as_ref();
                        if key == "id" || key == "name" {
                            let v = crate::epub::unescape_attr_value(&attr).trim().to_string();
                            if !v.is_empty() {
                                anchor = Some(v);
                            }
                        } else if key == "href" {
                            let v = crate::epub::unescape_attr_value(&attr);
                            if !v.is_empty() {
                                raw_href = Some(v);
                            }
                        } else if key == "xlink:href" {
                            let v = crate::epub::unescape_attr_value(&attr);
                            if !v.is_empty() {
                                raw_xlink_href = Some(v);
                            }
                        }
                    }
                    if anchor.is_some() {
                        let norm_href = raw_href
                            .or(raw_xlink_href)
                            .and_then(|h| normalize_span_href(&h, self.link_ctx));
                        let mut style_stack = std::mem::take(&mut self.style_stack);
                        let mut pending_anchors = std::mem::take(&mut self.pending_anchors);
                        {
                            let (target_text, target_spans) = self.active_span_targets(inside_cell);
                            Self::flush_span_into(
                                target_text,
                                target_spans,
                                &mut style_stack,
                                &mut pending_anchors,
                            );
                            target_spans.push(TextSpan {
                                text: String::new(),
                                style: None,
                                anchor_id: anchor,
                                href: norm_href,
                                ruby: None,
                            });
                        }
                        self.style_stack = style_stack;
                        self.pending_anchors = pending_anchors;
                    }
                }
            }
            b"img" | b"image" => self.handle_void_img(e, inside_cell),
            _ => {
                if (!inside_cell || self.table_overflow_depth == 0)
                    && is_anchor_target_tag(local_bytes)
                {
                    let own_id = Self::extract_id_attr(e);
                    if let Some(ref anchor) = own_id
                        && let Some(label_attr) = detect_pagebreak_marker(e)
                    {
                        let label = if label_attr.is_empty() {
                            anchor.clone()
                        } else {
                            label_attr
                        };
                        self.pagebreak_markers.push((label, anchor.clone()));
                    }
                    Self::push_pending_anchor_into(&mut self.pending_anchors, own_id);
                }
            }
        }
    }

    fn handle_void_img(&mut self, e: &BytesStart<'_>, inside_cell: bool) {
        if inside_cell {
            if !self.svg_stack.is_empty()
                && e.attributes().flatten().any(|attr| {
                    matches!(attr.key.as_ref(), "src" | "xlink:href" | "href")
                        && !crate::epub::unescape_attr_value(&attr).trim().is_empty()
                })
                && let Some(had_raster) = self.svg_had_raster_stack.last_mut()
            {
                *had_raster = true;
            }
            if self.table_overflow_depth == 0 {
                let mut alt_trimmed: Option<String> = None;
                for attr in e.attributes().flatten() {
                    if attr.key.as_ref() == "alt" {
                        let alt_val = crate::epub::unescape_attr_value(&attr);
                        let trimmed = alt_val.trim();
                        if !trimmed.is_empty() {
                            alt_trimmed = Some(trimmed.to_string());
                        }
                    }
                }
                let img_id = Self::extract_id_attr(e);
                self.flush_open_ruby(true);
                if let Some(top) = self.table_stack.last_mut() {
                    Self::flush_span_into(
                        &mut top.current_cell_text,
                        &mut top.current_cell_spans,
                        &mut self.style_stack,
                        &mut self.pending_anchors,
                    );
                    if let Some(alt_text) = alt_trimmed {
                        if cell_has_trailing_non_whitespace(
                            &top.current_cell_spans,
                            &top.current_cell_text,
                        ) {
                            top.current_cell_spans.push(TextSpan {
                                text: " ".to_string(),
                                style: None,
                                anchor_id: None,
                                href: None,
                                ruby: None,
                            });
                        }
                        let attrs = resolve_active_span_attrs(&self.style_stack);
                        if attrs.anchor.is_some() {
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
                        }
                        if let Some(id_val) = img_id
                            && !self
                                .pending_anchors
                                .iter()
                                .any(|existing| existing == &id_val)
                        {
                            self.pending_anchors.push_back(id_val);
                        }
                        let anchor_id = if attrs.anchor.is_some() {
                            while let Some(pa) = self.pending_anchors.pop_front() {
                                top.current_cell_spans.push(TextSpan {
                                    text: String::new(),
                                    style: None,
                                    anchor_id: Some(pa),
                                    href: None,
                                    ruby: None,
                                });
                            }
                            attrs.anchor
                        } else {
                            while self.pending_anchors.len() > 1 {
                                if let Some(pa) = self.pending_anchors.pop_front() {
                                    top.current_cell_spans.push(TextSpan {
                                        text: String::new(),
                                        style: None,
                                        anchor_id: Some(pa),
                                        href: None,
                                        ruby: None,
                                    });
                                }
                            }
                            self.pending_anchors.pop_front()
                        };
                        top.current_cell_spans.push(TextSpan {
                            text: alt_text,
                            style: attrs.style,
                            anchor_id,
                            href: attrs.href,
                            ruby: None,
                        });
                    } else if let Some(id_val) = img_id
                        && !self
                            .pending_anchors
                            .iter()
                            .any(|existing| existing == &id_val)
                    {
                        self.pending_anchors.push_back(id_val);
                    }
                }
            }
            return;
        }

        let img_own_id = Self::extract_id_attr(e);
        let attrs = resolve_active_span_attrs(&self.style_stack);
        let effective_href = if !self.svg_stack.is_empty() {
            self.svg_href_stack
                .as_slice()
                .iter()
                .rev()
                .find_map(|(_, h)| h.clone())
                .or(attrs.href)
        } else {
            attrs.href
        };
        if let Some(mut img_block) = self.parse_image_block(e, Some(String::new()), effective_href)
        {
            if !self.svg_stack.is_empty()
                && let Some(had_raster) = self.svg_had_raster_stack.last_mut()
            {
                *had_raster = true;
            }
            self.flush_open_ruby(false);
            if self.in_heading {
                self.flush_current_span();
                if !self.current_spans.is_empty() {
                    let h_id = self.alloc_synthetic_id("h");
                    let h_block = Block::Heading {
                        id: h_id,
                        level: self.heading_level,
                        spans: std::mem::take(&mut self.current_spans),
                        style: self.heading_style.clone(),
                    };
                    if self.in_li {
                        self.current_list_item_blocks.push(h_block);
                    } else {
                        self.blocks.push(h_block);
                    }
                    strip_one_shot_start_tokens(&mut self.heading_style);
                }
            } else if self.in_p || self.in_li {
                self.flush_current_span();
                if !self.current_spans.is_empty() {
                    finish_paragraph_spans(
                        &mut self.current_spans,
                        self.p_has_dropcap,
                        self.p_dropcap_l2,
                    );
                    let p_id = self.alloc_synthetic_id("p");
                    let p_block = Block::Paragraph {
                        id: p_id,
                        spans: std::mem::take(&mut self.current_spans),
                        style: self.p_style.clone(),
                    };
                    if self.in_li {
                        self.current_list_item_blocks.push(p_block);
                    } else {
                        self.blocks.push(p_block);
                    }
                    strip_one_shot_start_tokens(&mut self.p_style);
                }
                self.p_has_dropcap = false;
                self.p_dropcap_l2 = false;
            }

            let resolved_img_id = if let Some(own_id) = img_own_id {
                own_id
            } else if let Some(a_id) = self.style_stack.iter_mut().rev().find_map(|frame| {
                if let StyleFrameKind::Inline {
                    tag,
                    anchor,
                    emitted_span,
                    ..
                } = frame
                    && tag.as_slice() == b"a"
                    && anchor.is_some()
                    && !*emitted_span
                {
                    *emitted_span = true;
                    anchor.clone()
                } else {
                    None
                }
            }) {
                a_id
            } else if let Some(pa) = self.pending_anchors.pop_back() {
                pa
            } else {
                self.alloc_synthetic_id("img")
            };

            if !self.pending_anchors.is_empty() {
                let marker_spans: Vec<TextSpan> = self
                    .pending_anchors
                    .drain(..)
                    .map(|pa| TextSpan {
                        text: String::new(),
                        style: None,
                        anchor_id: Some(pa),
                        href: None,
                        ruby: None,
                    })
                    .collect();
                let marker_id = self.alloc_synthetic_id("p");
                let marker_block = Block::Paragraph {
                    id: marker_id,
                    spans: marker_spans,
                    style: None,
                };
                if self.in_li {
                    self.current_list_item_blocks.push(marker_block);
                } else {
                    self.blocks.push(marker_block);
                }
            }

            if let Block::Image { ref mut id, .. } = img_block {
                *id = resolved_img_id;
            }
            if self.in_li {
                self.current_list_item_blocks.push(img_block);
            } else {
                self.blocks.push(img_block);
            }
        } else {
            self.push_pending_anchor(img_own_id);
        }
    }

    fn handle_start(&mut self, e: &BytesStart<'_>) {
        let tag_raw = e.local_name();
        let mut tag_stack = [0u8; 32];
        let mut tag_heap = Vec::new();
        let local_bytes =
            Self::lower_tag_bytes(tag_raw.as_ref().as_bytes(), &mut tag_stack, &mut tag_heap);

        if !self.ignore_stack.is_empty() {
            self.ignore_stack.push(local_bytes.to_vec());
            return;
        }
        if !self.svg_stack.is_empty() {
            match local_bytes {
                b"svg" => self.push_svg_frame(local_bytes.to_vec()),
                b"script" | b"style" | b"noscript" => {
                    self.ignore_stack.push(local_bytes.to_vec());
                }
                b"a" => {
                    let mut raw_href: Option<String> = None;
                    let mut raw_xlink_href: Option<String> = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            "href" => raw_href = Some(crate::epub::unescape_attr_value(&attr)),
                            "xlink:href" => {
                                raw_xlink_href = Some(crate::epub::unescape_attr_value(&attr));
                            }
                            _ => {}
                        }
                    }
                    let norm_href = raw_href
                        .or(raw_xlink_href)
                        .and_then(|v| normalize_span_href(&v, self.link_ctx));
                    self.svg_href_stack.push((local_bytes.to_vec(), norm_href));
                }
                _ => {}
            }
            return;
        }
        if is_silent_ignore_tag(local_bytes) || is_non_body_nav(local_bytes, e) {
            self.ignore_stack.push(local_bytes.to_vec());
            return;
        }
        if local_bytes == b"svg" {
            self.push_svg_frame(local_bytes.to_vec());
            return;
        }
        if local_bytes == b"math" {
            if let Some(alt) = extract_math_alttext(e) {
                self.handle_text_chunk(&alt);
            }
            self.warn_mathml_once();
            self.ignore_stack.push(local_bytes.to_vec());
            return;
        }
        if is_unsupported_media_tag(local_bytes) {
            self.warn_media_element_once(local_bytes);
            self.ignore_stack.push(local_bytes.to_vec());
            return;
        }
        if is_epub_switch_tag(local_bytes) {
            self.switch_stack.push(local_bytes.to_vec());
            return;
        }
        if is_epub_case_tag(local_bytes) && !self.switch_stack.is_empty() {
            self.ignore_stack.push(local_bytes.to_vec());
            return;
        }
        if is_epub_default_tag(local_bytes) && !self.switch_stack.is_empty() {
            return;
        }

        // Capture document-level RTL / writing-mode from <html> / <body> (first non-empty wins).
        if matches!(local_bytes, b"html" | b"body") {
            if self.doc_direction.is_none() {
                for attr in e.attributes().flatten() {
                    if attr.key.as_ref().eq_ignore_ascii_case("dir") {
                        let d = crate::epub::unescape_attr_value(&attr)
                            .trim()
                            .to_ascii_lowercase();
                        if matches!(d.as_str(), "rtl" | "ltr") {
                            self.doc_direction = Some(d);
                            break;
                        }
                    }
                }
            }
            if self.doc_writing_mode.is_none() || self.doc_direction.is_none() {
                let tokens = self.element_style_tokens(local_bytes, e);
                for tok in &tokens {
                    if self.doc_writing_mode.is_none() {
                        match tok.as_str() {
                            "writing_mode_vertical_rl" => {
                                self.doc_writing_mode = Some("vertical-rl".to_string());
                            }
                            "writing_mode_vertical_lr" => {
                                self.doc_writing_mode = Some("vertical-lr".to_string());
                            }
                            "writing_mode_horizontal_tb" => {
                                self.doc_writing_mode = Some("horizontal-tb".to_string());
                            }
                            _ => {}
                        }
                    }
                    if self.doc_direction.is_none() {
                        match tok.as_str() {
                            "dir_rtl" => self.doc_direction = Some("rtl".to_string()),
                            "dir_ltr" => self.doc_direction = Some("ltr".to_string()),
                            _ => {}
                        }
                    }
                }
            }
        }

        // Footnote & backlink tracking (explicit tag stacks)
        if !self.footnote_wrapper_stack.is_empty() {
            self.footnote_wrapper_stack.push(local_bytes.to_vec());
        }

        let role =
            classify_footnote_element(local_bytes, e, !self.footnote_wrapper_stack.is_empty());

        if !self.footnote_stack.is_empty() {
            self.footnote_stack.push(local_bytes.to_vec());
            if matches!(role, FootnoteElementRole::Backlink) || !self.backlink_stack.is_empty() {
                self.backlink_stack.push(local_bytes.to_vec());
            }
        } else {
            match role {
                FootnoteElementRole::PluralWrapper => {
                    if self.footnote_wrapper_stack.is_empty() {
                        self.footnote_wrapper_stack.push(local_bytes.to_vec());
                    }
                }
                FootnoteElementRole::SingularNote(fn_id) => {
                    self.footnote_stack.push(local_bytes.to_vec());
                    self.current_footnote_id = Some(fn_id);
                    self.current_footnote_text.clear();
                }
                FootnoteElementRole::Backlink => {
                    self.backlink_stack.push(local_bytes.to_vec());
                }
                FootnoteElementRole::None => {}
            }
        }

        // Capture non-<a> id anchor BEFORE flushing or starting element
        let element_anchor_id = if is_anchor_target_tag(local_bytes) {
            Self::extract_id_attr(e)
        } else {
            None
        };
        if let Some(ref anchor) = element_anchor_id
            && let Some(label_attr) = detect_pagebreak_marker(e)
        {
            let label = if label_attr.is_empty() {
                anchor.clone()
            } else {
                label_attr
            };
            self.pagebreak_markers.push((label, anchor.clone()));
        }
        let inside_cell = self.in_table_cell();

        match local_bytes {
            b"table" | b"tr" | b"th" | b"td" | b"caption" => {
                self.handle_start_table_tag(local_bytes, element_anchor_id);
            }
            _ if inside_cell && self.table_overflow_depth > 0 => {
                // Ignore elements inside overflow-depth nested tables
            }
            b"ruby" | b"rb" | b"rt" | b"rtc" | b"rp" | b"b" | b"strong" | b"i" | b"em" | b"u"
            | b"del" | b"s" | b"strike" | b"sup" | b"sub" | b"code" | b"tt" | b"kbd" | b"samp"
            | b"a" | b"span" | b"abbr" | b"acronym" | b"bdi" | b"bdo" => {
                self.handle_start_inline_tag(local_bytes, e, element_anchor_id, inside_cell);
            }
            _ if inside_cell => {
                self.handle_start_inside_cell_non_inline(local_bytes, element_anchor_id);
            }
            b"div" | b"section" | b"article" | b"main" | b"aside" | b"figure" | b"figcaption"
            | b"details" | b"summary" | b"pre" | b"dl" | b"dt" | b"dd" | b"blockquote" | b"p"
            | b"center" | b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6" => {
                self.handle_start_block_tag(local_bytes, e, element_anchor_id);
            }
            b"ul" | b"ol" | b"li" => {
                self.handle_start_list_tag(local_bytes, element_anchor_id);
            }
            _ => {
                self.push_pending_anchor(element_anchor_id);
            }
        }
        if self.css.has_any_combinators()
            && !is_html_void_tag(local_bytes)
            && self.ancestor_stack.len() < MAX_TAG_STACK_DEPTH
        {
            let mut id_attr = None;
            let mut classes = Vec::new();
            for attr in e.attributes().flatten() {
                match attr.key.as_ref() {
                    "id" => {
                        let v = crate::epub::unescape_attr_value(&attr).trim().to_string();
                        if !v.is_empty() {
                            id_attr = Some(v);
                        }
                    }
                    "class" => {
                        let v = crate::epub::unescape_attr_value(&attr);
                        classes = v
                            .split_whitespace()
                            .map(|c| c.to_ascii_lowercase())
                            .collect();
                    }
                    _ => {}
                }
            }
            self.ancestor_stack.push(AncestorElem {
                tag: String::from_utf8_lossy(local_bytes).into_owned(),
                id: id_attr,
                classes,
            });
        }
    }

    fn handle_start_table_tag(&mut self, local_bytes: &[u8], element_anchor_id: Option<String>) {
        match local_bytes {
            b"table" => {
                if self.table_stack.is_empty() {
                    self.flush_open_paragraph();
                    self.flush_open_heading();
                    if self.in_li {
                        self.flush_open_ruby(false);
                        self.flush_current_span();
                        if self
                            .current_spans
                            .iter()
                            .any(|s| !s.text.trim().is_empty() || s.anchor_id.is_some())
                        {
                            let li_id = self.alloc_synthetic_id("li");
                            self.current_list_item_blocks.push(Block::Paragraph {
                                id: li_id,
                                spans: std::mem::take(&mut self.current_spans),
                                style: None,
                            });
                        } else {
                            self.current_spans.clear();
                        }
                    }
                } else if self.table_overflow_depth == 0
                    && self.table_stack.last().is_some_and(|p| p.in_cell)
                {
                    self.flush_open_ruby(true);
                    if let Some(parent) = self.table_stack.last_mut()
                        && parent.in_cell
                    {
                        Self::flush_span_into(
                            &mut parent.current_cell_text,
                            &mut parent.current_cell_spans,
                            &mut self.style_stack,
                            &mut self.pending_anchors,
                        );
                        if let Some(mark) = parent.cell_anchor_mark
                            && self.pending_anchors.len() > mark
                        {
                            let mut rest = self.pending_anchors.split_off(mark);
                            while let Some(pa) = rest.pop_front() {
                                parent.current_cell_spans.push(TextSpan {
                                    text: String::new(),
                                    style: None,
                                    anchor_id: Some(pa),
                                    href: None,
                                    ruby: None,
                                });
                            }
                        }
                    }
                }
                if self.table_stack.len() >= MAX_TABLE_DEPTH {
                    self.table_overflow_depth += 1;
                } else {
                    self.table_stack.push(TableFrame {
                        id: element_anchor_id,
                        anchor_mark: self.pending_anchors.len(),
                        row_anchor_mark: None,
                        cell_anchor_mark: None,
                        caption_anchor_mark: None,
                        in_caption: false,
                        caption_text: String::new(),
                        caption_spans: Vec::new(),
                        rows: Vec::new(),
                        row_spans: Vec::new(),
                        current_row: Vec::new(),
                        current_row_spans: Vec::new(),
                        current_cell_text: String::new(),
                        current_cell_spans: Vec::new(),
                        in_cell: false,
                    });
                }
            }
            b"caption" => {
                if self.table_overflow_depth == 0
                    && let Some((in_cell, in_caption)) =
                        self.table_stack.last().map(|t| (t.in_cell, t.in_caption))
                {
                    if in_cell {
                        self.flush_open_ruby(true);
                    }
                    if in_caption {
                        self.flush_open_ruby(false);
                    }
                }
                if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                {
                    if top.in_cell {
                        Self::finish_open_cell_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                    if top.in_caption {
                        Self::finish_open_caption_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                    top.in_caption = true;
                    top.caption_anchor_mark = Some(self.pending_anchors.len());
                    top.caption_text.clear();
                    self.push_pending_anchor(element_anchor_id);
                    self.push_style_frame(StyleFrameKind::BlockBoundary {
                        tag: local_bytes.to_vec(),
                    });
                }
            }
            b"tr" => {
                if self.table_overflow_depth == 0
                    && let Some((in_caption, in_cell)) =
                        self.table_stack.last().map(|t| (t.in_caption, t.in_cell))
                {
                    if in_caption {
                        self.flush_open_ruby(false);
                    }
                    if in_cell {
                        self.flush_open_ruby(true);
                    }
                }
                if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                {
                    if top.in_caption {
                        Self::finish_open_caption_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                    if top.in_cell {
                        Self::finish_open_cell_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                    if !top.current_row.is_empty() {
                        top.rows.push(std::mem::take(&mut top.current_row));
                        top.row_spans
                            .push(std::mem::take(&mut top.current_row_spans));
                    }
                    top.row_anchor_mark = Some(self.pending_anchors.len());
                    self.push_pending_anchor(element_anchor_id);
                }
            }
            b"th" | b"td" if self.table_overflow_depth == 0 && !self.table_stack.is_empty() => {
                if let Some((in_caption, in_cell)) =
                    self.table_stack.last().map(|t| (t.in_caption, t.in_cell))
                {
                    if in_caption {
                        self.flush_open_ruby(false);
                    }
                    if in_cell {
                        self.flush_open_ruby(true);
                    }
                }
                if let Some(top) = self.table_stack.last_mut() {
                    if top.in_caption {
                        Self::finish_open_caption_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                    if top.in_cell {
                        Self::finish_open_cell_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                }
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
                let pending_len = self.pending_anchors.len();
                if let Some(top) = self.table_stack.last_mut() {
                    top.cell_anchor_mark = Some(
                        top.row_anchor_mark
                            .take()
                            .map(|rm| rm.min(pending_len))
                            .unwrap_or(pending_len),
                    );
                }
                self.push_pending_anchor(element_anchor_id);
                if let Some(top) = self.table_stack.last_mut() {
                    top.in_cell = true;
                    top.current_cell_text.clear();
                    top.current_cell_spans.clear();
                }
            }
            _ => {}
        }
    }

    fn handle_start_inline_tag(
        &mut self,
        local_bytes: &[u8],
        e: &BytesStart<'_>,
        element_anchor_id: Option<String>,
        inside_cell: bool,
    ) {
        match local_bytes {
            b"ruby" => {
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
                let mut pending_anchors = std::mem::take(&mut self.pending_anchors);
                {
                    let (target_text, target_spans) = self.active_span_targets(inside_cell);
                    Self::flush_span_into(
                        target_text,
                        target_spans,
                        &mut style_stack,
                        &mut pending_anchors,
                    );
                }
                self.style_stack = style_stack;
                self.pending_anchors = pending_anchors;
                self.ruby.start_ruby();
            }
            b"rb" | b"rt" | b"rtc" | b"rp" => {
                self.ruby.on_start_tag(local_bytes);
            }
            b"b" | b"strong" | b"i" | b"em" | b"u" | b"del" | b"s" | b"strike" | b"sup"
            | b"sub" | b"code" | b"tt" | b"kbd" | b"samp" => {
                let mut style_stack = std::mem::take(&mut self.style_stack);
                let mut pending_anchors = std::mem::take(&mut self.pending_anchors);
                {
                    let (target_text, target_spans) = self.active_span_targets(inside_cell);
                    Self::flush_span_into(
                        target_text,
                        target_spans,
                        &mut style_stack,
                        &mut pending_anchors,
                    );
                }
                self.style_stack = style_stack;
                self.pending_anchors = pending_anchors;
                self.push_pending_anchor(element_anchor_id);
                let css_tokens = self.element_style_tokens(local_bytes, e);
                self.push_style_frame(StyleFrameKind::Inline {
                    tag: local_bytes.to_vec(),
                    bold: matches!(local_bytes, b"b" | b"strong"),
                    italic: matches!(local_bytes, b"i" | b"em"),
                    underline: local_bytes == b"u",
                    strike: matches!(local_bytes, b"del" | b"s" | b"strike"),
                    sup: local_bytes == b"sup",
                    sub: local_bytes == b"sub",
                    code: matches!(local_bytes, b"code" | b"tt" | b"kbd" | b"samp"),
                    css_tokens,
                    href: None,
                    anchor: None,
                    is_noteref: false,
                    emitted_span: false,
                });
            }
            b"a" => {
                let mut style_stack = std::mem::take(&mut self.style_stack);
                let mut pending_anchors = std::mem::take(&mut self.pending_anchors);
                {
                    let (target_text, target_spans) = self.active_span_targets(inside_cell);
                    Self::flush_span_into(
                        target_text,
                        target_spans,
                        &mut style_stack,
                        &mut pending_anchors,
                    );
                }
                self.style_stack = style_stack;
                self.pending_anchors = pending_anchors;
                let mut raw_href: Option<String> = None;
                let mut raw_xlink_href: Option<String> = None;
                let mut anchor = None;
                let mut css_id_attr: Option<String> = None;
                let mut is_noteref = false;
                let mut is_backlink_a = false;
                let mut class_attr: Option<String> = None;
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    if key == "href" {
                        raw_href = Some(crate::epub::unescape_attr_value(&attr));
                    } else if key == "xlink:href" {
                        raw_xlink_href = Some(crate::epub::unescape_attr_value(&attr));
                    } else if key == "id" || key == "name" {
                        let v = crate::epub::unescape_attr_value(&attr).trim().to_string();
                        if !v.is_empty() {
                            if key == "id" {
                                css_id_attr = Some(v.clone());
                            }
                            anchor = Some(v);
                        }
                    } else if key == "class" {
                        let raw_cls = crate::epub::unescape_attr_value(&attr);
                        let val = raw_cls.to_ascii_lowercase();
                        if val.contains("backlink")
                            || val.contains("footnote-back")
                            || val.contains("footnote_back")
                        {
                            is_backlink_a = true;
                        } else if val.contains("noteref")
                            || val.contains("footnote-ref")
                            || val.contains("footnote_ref")
                            || val.contains("fnref")
                        {
                            is_noteref = true;
                        }
                        class_attr = Some(raw_cls);
                    } else if key == "epub:type" || key == "role" {
                        let val = crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                        if val.contains("backlink")
                            || val.contains("footnote-back")
                            || val.contains("footnote_back")
                        {
                            is_backlink_a = true;
                        } else if val.contains("noteref")
                            || val.contains("footnote-ref")
                            || val.contains("footnote_ref")
                            || val.contains("fnref")
                        {
                            is_noteref = true;
                        }
                    }
                }
                let href = raw_href
                    .or(raw_xlink_href)
                    .and_then(|v| normalize_span_href(&v, self.link_ctx));
                let mut css_tokens = self.element_style_tokens(local_bytes, e);
                if href.is_some() && self.css.has_link_pseudo() {
                    let id_opt = css_id_attr.as_deref();
                    let bypass_link_cache = id_opt
                        .is_some_and(|id| self.css.has_matching_id_selector(id))
                        || self.css.has_matching_combinator_target(
                            "a",
                            class_attr.as_deref(),
                            id_opt,
                        );
                    let unvisited = if bypass_link_cache {
                        let decls = self.css.link_unvisited_decls_for_with_context(
                            "a",
                            class_attr.as_deref(),
                            id_opt,
                            &self.ancestor_stack,
                        );
                        if decls.is_empty() {
                            Vec::new()
                        } else {
                            sanitize_link_state_decls(&decls, "link_unvisited_")
                        }
                    } else {
                        self.style_cache.get_or_resolve_link_unvisited(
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
                        )
                    };
                    if !unvisited.is_empty() {
                        push_unique_tokens(&mut css_tokens, unvisited);
                    }
                    let visited = if bypass_link_cache {
                        let decls = self.css.link_visited_decls_for_with_context(
                            "a",
                            class_attr.as_deref(),
                            id_opt,
                            &self.ancestor_stack,
                        );
                        if decls.is_empty() {
                            Vec::new()
                        } else {
                            sanitize_link_state_decls(&decls, "link_visited_")
                        }
                    } else {
                        self.style_cache.get_or_resolve_link_visited(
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
                        )
                    };
                    if !visited.is_empty() {
                        push_unique_tokens(&mut css_tokens, visited);
                    }
                }
                self.push_style_frame(StyleFrameKind::Inline {
                    tag: local_bytes.to_vec(),
                    bold: false,
                    italic: false,
                    underline: false,
                    strike: false,
                    sup: false,
                    sub: false,
                    code: false,
                    css_tokens,
                    href,
                    anchor,
                    is_noteref: is_noteref && !is_backlink_a,
                    emitted_span: false,
                });
            }
            b"span" | b"abbr" | b"acronym" | b"bdi" | b"bdo" => {
                let mut style_stack = std::mem::take(&mut self.style_stack);
                let mut pending_anchors = std::mem::take(&mut self.pending_anchors);
                {
                    let (target_text, target_spans) = self.active_span_targets(inside_cell);
                    Self::flush_span_into(
                        target_text,
                        target_spans,
                        &mut style_stack,
                        &mut pending_anchors,
                    );
                }
                self.style_stack = style_stack;
                self.pending_anchors = pending_anchors;
                self.push_pending_anchor(element_anchor_id);
                let mut span_tokens = Vec::new();
                if local_bytes == b"abbr" || local_bytes == b"acronym" {
                    span_tokens.push("small_caps".to_string());
                }
                for attr in e.attributes().flatten() {
                    if attr.key.as_ref() == "class" {
                        let val = crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                        for cls in val.split_whitespace() {
                            if cls == "small-caps" || cls == "smallcaps" {
                                push_unique_tokens(
                                    &mut span_tokens,
                                    vec!["small_caps".to_string()],
                                );
                            } else if cls == "dropcap"
                                || cls == "drop-cap"
                                || cls == "drop_cap"
                                || cls == "initial"
                                || cls == "first-letter"
                                || cls == "initial-letter"
                                || cls == "dc"
                                || cls.contains("dropcap")
                                || cls.contains("drop-cap")
                            {
                                // `contains` covers InDesign-generated classes such as `_idGenDropcap-1`
                                push_unique_tokens(&mut span_tokens, vec!["dropcap".to_string()]);
                            } else if cls == "uppercase"
                                || cls == "all-caps"
                                || cls == "allcaps"
                                || cls == "caps"
                            {
                                push_unique_tokens(&mut span_tokens, vec!["uppercase".to_string()]);
                            }
                        }
                    }
                }
                // Apply cascaded stylesheet + inline style last so inline overrides win.
                push_unique_tokens(&mut span_tokens, self.element_style_tokens(local_bytes, e));
                self.push_style_frame(StyleFrameKind::Inline {
                    tag: local_bytes.to_vec(),
                    bold: false,
                    italic: false,
                    underline: false,
                    strike: false,
                    sup: false,
                    sub: false,
                    code: false,
                    css_tokens: span_tokens,
                    href: None,
                    anchor: None,
                    is_noteref: false,
                    emitted_span: false,
                });
            }
            _ => {}
        }
    }

    fn handle_start_inside_cell_non_inline(
        &mut self,
        local_bytes: &[u8],
        element_anchor_id: Option<String>,
    ) {
        // Inside <td>/<th>, block/list tags must not mutate outer parser state.
        if matches!(
            local_bytes,
            b"div"
                | b"section"
                | b"article"
                | b"main"
                | b"aside"
                | b"figure"
                | b"figcaption"
                | b"details"
                | b"summary"
                | b"pre"
                | b"dl"
                | b"dt"
                | b"dd"
                | b"blockquote"
                | b"center"
                | b"p"
                | b"h1"
                | b"h2"
                | b"h3"
                | b"h4"
                | b"h5"
                | b"h6"
                | b"ul"
                | b"ol"
                | b"li"
        ) {
            self.flush_open_ruby(true);
            if let Some(top) = self.table_stack.last_mut() {
                Self::flush_span_into(
                    &mut top.current_cell_text,
                    &mut top.current_cell_spans,
                    &mut self.style_stack,
                    &mut self.pending_anchors,
                );
                if matches!(
                    local_bytes,
                    b"p" | b"div"
                        | b"pre"
                        | b"dt"
                        | b"dd"
                        | b"summary"
                        | b"figcaption"
                        | b"li"
                        | b"h1"
                        | b"h2"
                        | b"h3"
                        | b"h4"
                        | b"h5"
                        | b"h6"
                ) && cell_has_trailing_non_whitespace(
                    &top.current_cell_spans,
                    &top.current_cell_text,
                ) {
                    top.current_cell_spans.push(TextSpan {
                        text: " ".to_string(),
                        style: None,
                        anchor_id: None,
                        href: None,
                        ruby: None,
                    });
                }
            }
            self.push_pending_anchor(element_anchor_id);
            self.push_style_frame(StyleFrameKind::BlockBoundary {
                tag: local_bytes.to_vec(),
            });
        } else {
            self.push_pending_anchor(element_anchor_id);
        }
    }

    fn handle_start_block_tag(
        &mut self,
        local_bytes: &[u8],
        e: &BytesStart<'_>,
        element_anchor_id: Option<String>,
    ) {
        match local_bytes {
            b"div" | b"section" | b"article" | b"main" | b"aside" | b"figure" | b"dl"
            | b"details" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_pending_anchor(element_anchor_id);
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    if key == "class" {
                        let val = crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                        if val.contains("pagebreak") || val.contains("page-break") {
                            self.pending_page_break = true;
                        }
                    } else if key == "style" {
                        let val = crate::epub::unescape_attr_value(&attr);
                        let tokens = sanitize_css_style(&val);
                        if tokens.iter().any(|t| t == "page_break_before") {
                            self.pending_page_break = true;
                        }
                    }
                }
            }
            b"pre" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
                if self.block_anchor_marks.len() < MAX_TAG_STACK_DEPTH {
                    self.block_anchor_marks
                        .push((AnchorScope::Paragraph, self.pending_anchors.len()));
                }
                self.push_pending_anchor(element_anchor_id);
                self.pre_stack.push(local_bytes.to_vec());
                let mut pre_tokens = vec![
                    "pre".to_string(),
                    "code".to_string(),
                    "indent_none".to_string(),
                ];
                merge_blockquote_and_center_tokens(
                    &mut pre_tokens,
                    self.blockquote_stack.as_slice(),
                    self.center_stack.as_slice(),
                );
                push_unique_tokens(&mut pre_tokens, self.element_style_tokens(local_bytes, e));
                if self.pending_page_break {
                    push_unique_tokens(&mut pre_tokens, vec!["page_break_before".to_string()]);
                    self.pending_page_break = false;
                }
                self.in_p = true;
                self.p_has_dropcap = false;
                self.p_dropcap_l2 = false;
                self.p_style = Some(pre_tokens.join(" "));
                self.current_span_text.clear();
                self.current_spans.clear();
            }
            b"dt" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
                if self.block_anchor_marks.len() < MAX_TAG_STACK_DEPTH {
                    self.block_anchor_marks
                        .push((AnchorScope::Paragraph, self.pending_anchors.len()));
                }
                self.push_pending_anchor(element_anchor_id);
                self.dt_stack.push(local_bytes.to_vec());
                let mut dt_tokens = vec!["bold".to_string(), "indent_none".to_string()];
                push_unique_tokens(&mut dt_tokens, self.element_style_tokens(local_bytes, e));
                if self.pending_page_break {
                    push_unique_tokens(&mut dt_tokens, vec!["page_break_before".to_string()]);
                    self.pending_page_break = false;
                }
                self.in_p = true;
                self.p_has_dropcap = false;
                self.p_dropcap_l2 = false;
                self.p_style = Some(dt_tokens.join(" "));
                self.current_span_text.clear();
                self.current_spans.clear();
            }
            b"dd" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
                if self.block_anchor_marks.len() < MAX_TAG_STACK_DEPTH {
                    self.block_anchor_marks
                        .push((AnchorScope::Paragraph, self.pending_anchors.len()));
                }
                self.push_pending_anchor(element_anchor_id);
                self.dd_stack.push(local_bytes.to_vec());
                let mut dd_tokens = vec![
                    "dd".to_string(),
                    "indented_block".to_string(),
                    "indent_none".to_string(),
                ];
                push_unique_tokens(&mut dd_tokens, self.element_style_tokens(local_bytes, e));
                if self.pending_page_break {
                    push_unique_tokens(&mut dd_tokens, vec!["page_break_before".to_string()]);
                    self.pending_page_break = false;
                }
                self.in_p = true;
                self.p_has_dropcap = false;
                self.p_dropcap_l2 = false;
                self.p_style = Some(dd_tokens.join(" "));
                self.current_span_text.clear();
                self.current_spans.clear();
            }
            b"figcaption" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_pending_anchor(element_anchor_id);
                let mut fc_tokens = vec![
                    "figcaption".to_string(),
                    "italic".to_string(),
                    "font_size_sm".to_string(),
                    "indent_none".to_string(),
                ];
                push_unique_tokens(&mut fc_tokens, self.element_style_tokens(local_bytes, e));
                self.figcaption_stack
                    .push((local_bytes.to_vec(), fc_tokens));
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
            }
            b"summary" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_pending_anchor(element_anchor_id);
                let mut sum_tokens = vec!["bold".to_string(), "indent_none".to_string()];
                push_unique_tokens(&mut sum_tokens, self.element_style_tokens(local_bytes, e));
                self.summary_stack.push((local_bytes.to_vec(), sum_tokens));
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
            }
            b"blockquote" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_pending_anchor(element_anchor_id);
                let mut bq_tokens = vec!["blockquote".to_string()];
                push_unique_tokens(&mut bq_tokens, self.element_style_tokens(local_bytes, e));
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    if key == "class" {
                        let val = crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                        if val.contains("pagebreak") || val.contains("page-break") {
                            push_unique_tokens(
                                &mut bq_tokens,
                                vec!["page_break_before".to_string()],
                            );
                        }
                    } else if key == "align" {
                        let val = crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                        let tok = match val.as_str() {
                            "left" => Some("align_left"),
                            "center" => Some("align_center"),
                            "right" => Some("align_right"),
                            "justify" => Some("align_justify"),
                            _ => None,
                        };
                        if let Some(t) = tok {
                            push_unique_tokens(&mut bq_tokens, vec![t.to_string()]);
                        }
                    }
                }
                self.blockquote_stack
                    .push((local_bytes.to_vec(), bq_tokens));
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
            }
            b"p" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.pop_block_boundary(b"p");
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });

                if self.block_anchor_marks.len() < MAX_TAG_STACK_DEPTH {
                    self.block_anchor_marks
                        .push((AnchorScope::Paragraph, self.pending_anchors.len()));
                }
                let p_id_for_css =
                    if self.css.has_any_id_selectors() || self.css.has_any_combinators() {
                        element_anchor_id.clone()
                    } else {
                        None
                    };
                self.push_pending_anchor(element_anchor_id);

                self.in_p = true;
                self.p_has_dropcap = false;
                self.p_dropcap_l2 = false;
                let mut p_tokens = Vec::new();
                merge_blockquote_and_center_tokens(
                    &mut p_tokens,
                    self.blockquote_stack.as_slice(),
                    self.center_stack.as_slice(),
                );
                self.apply_semantic_block_context_tokens(&mut p_tokens);
                if self.blockquote_stack.is_empty()
                    && self.center_stack.is_empty()
                    && self.figcaption_stack.is_empty()
                    && self.summary_stack.is_empty()
                    && self.dt_stack.is_empty()
                    && self.dd_stack.is_empty()
                    && self.pre_stack.is_empty()
                    && !self.in_li
                    && !self.first_paragraph_seen
                {
                    self.first_paragraph_seen = true;
                    p_tokens.push("p_first".to_string());
                }
                // Single-pass extraction for stylesheet (class/tag rules), ::first-letter,
                // inline style, class flags, and align attributes preserving exact duplicate-attr precedence.
                let mut first_class_attr: Option<String> = None;
                let mut last_class_attr: Option<String> = None;
                let mut inline_style: Option<String> = None;
                let mut attr_tokens: Vec<&'static str> = Vec::new();
                let mut class_has_dropcap = false;
                for attr in e.attributes().flatten() {
                    match attr.key.as_ref() {
                        "class" => {
                            let val = crate::epub::unescape_attr_value(&attr);
                            let val_lc_owned;
                            let val_lc: &str = if val.bytes().any(|b| b.is_ascii_uppercase()) {
                                val_lc_owned = val.to_ascii_lowercase();
                                val_lc_owned.as_str()
                            } else {
                                val.as_str()
                            };
                            if val_lc.contains("pagebreak") || val_lc.contains("page-break") {
                                attr_tokens.push("page_break_before");
                            }
                            if val_lc.contains("small-caps") || val_lc.contains("smallcaps") {
                                attr_tokens.push("small_caps");
                            }
                            for cls in val_lc.split_whitespace() {
                                if cls == "dropcap"
                                    || cls == "drop-cap"
                                    || cls == "initial"
                                    || cls == "first-letter"
                                    || cls == "has-dropcap"
                                    || cls == "has-drop-cap"
                                    || cls == "dc"
                                {
                                    class_has_dropcap = true;
                                }
                            }
                            if let Some(prev) = last_class_attr.replace(val)
                                && first_class_attr.is_none()
                            {
                                first_class_attr = Some(prev);
                            }
                        }
                        "style" => {
                            inline_style = Some(crate::epub::unescape_attr_value(&attr));
                        }
                        "align" => {
                            let val = crate::epub::unescape_attr_value(&attr);
                            let tok = if val.eq_ignore_ascii_case("left") {
                                Some("align_left")
                            } else if val.eq_ignore_ascii_case("center") {
                                Some("align_center")
                            } else if val.eq_ignore_ascii_case("right") {
                                Some("align_right")
                            } else if val.eq_ignore_ascii_case("justify") {
                                Some("align_justify")
                            } else {
                                None
                            };
                            if let Some(t) = tok {
                                attr_tokens.push(t);
                            }
                        }
                        _ => {}
                    }
                }
                let resolved = self.element_style_tokens_from_attrs(
                    local_bytes,
                    last_class_attr.as_deref(),
                    p_id_for_css.as_deref(),
                    inline_style.as_deref(),
                );
                if resolved.iter().any(|t| t == "dropcap") {
                    self.p_has_dropcap = true;
                }
                if resolved.iter().any(|t| t == "dropcap_l2") {
                    self.p_dropcap_l2 = true;
                }
                let first_class = first_class_attr.as_deref().or(last_class_attr.as_deref());
                let fl_tokens = self.element_first_letter_tokens_from_attrs(
                    local_bytes,
                    first_class,
                    p_id_for_css.as_deref(),
                );
                if fl_tokens.iter().any(|t| t == "dropcap") {
                    self.p_has_dropcap = true;
                }
                if fl_tokens.iter().any(|t| t == "dropcap_l2") {
                    self.p_dropcap_l2 = true;
                }
                push_unique_tokens(&mut p_tokens, resolved);
                if class_has_dropcap {
                    self.p_has_dropcap = true;
                }
                if !attr_tokens.is_empty() {
                    for tok in attr_tokens {
                        push_unique_tokens(&mut p_tokens, vec![tok.to_string()]);
                    }
                }
                if self.pending_page_break {
                    push_unique_tokens(&mut p_tokens, vec!["page_break_before".to_string()]);
                    self.pending_page_break = false;
                }
                self.p_style = if p_tokens.is_empty() {
                    None
                } else {
                    Some(p_tokens.join(" "))
                };
                self.current_span_text.clear();
                self.current_spans.clear();
            }
            b"center" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.center_stack.push(local_bytes.to_vec());
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });

                self.in_p = true;
                self.p_has_dropcap = false;
                self.p_dropcap_l2 = false;
                let mut c_tokens = Vec::new();
                merge_blockquote_and_center_tokens(
                    &mut c_tokens,
                    self.blockquote_stack.as_slice(),
                    self.center_stack.as_slice(),
                );
                push_unique_tokens(&mut c_tokens, self.element_style_tokens(local_bytes, e));
                if self.pending_page_break {
                    push_unique_tokens(&mut c_tokens, vec!["page_break_before".to_string()]);
                    self.pending_page_break = false;
                }
                self.p_style = Some(c_tokens.join(" "));
                self.current_span_text.clear();
                self.current_spans.clear();
            }
            b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
                if self.block_anchor_marks.len() < MAX_TAG_STACK_DEPTH {
                    self.block_anchor_marks
                        .push((AnchorScope::Heading, self.pending_anchors.len()));
                }
                self.push_pending_anchor(element_anchor_id);

                self.in_heading = true;
                self.heading_level = local_bytes[1].saturating_sub(b'0');
                let mut h_tokens = self.element_style_tokens(local_bytes, e);
                for attr in e.attributes().flatten() {
                    let key = attr.key.as_ref();
                    if key == "class" {
                        let val = crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                        if val.contains("pagebreak") || val.contains("page-break") {
                            push_unique_tokens(
                                &mut h_tokens,
                                vec!["page_break_before".to_string()],
                            );
                        }
                        if val.contains("small-caps") || val.contains("smallcaps") {
                            push_unique_tokens(&mut h_tokens, vec!["small_caps".to_string()]);
                        }
                        if val.contains("uppercase") || val.contains("all-caps") {
                            push_unique_tokens(&mut h_tokens, vec!["uppercase".to_string()]);
                        }
                    } else if key == "align" {
                        let val = crate::epub::unescape_attr_value(&attr).to_ascii_lowercase();
                        let tok = match val.as_str() {
                            "left" => Some("align_left"),
                            "center" => Some("align_center"),
                            "right" => Some("align_right"),
                            "justify" => Some("align_justify"),
                            _ => None,
                        };
                        if let Some(t) = tok {
                            push_unique_tokens(&mut h_tokens, vec![t.to_string()]);
                        }
                    }
                }
                if self.pending_page_break {
                    push_unique_tokens(&mut h_tokens, vec!["page_break_before".to_string()]);
                    self.pending_page_break = false;
                }
                self.heading_style = if h_tokens.is_empty() {
                    None
                } else {
                    Some(h_tokens.join(" "))
                };
                self.current_span_text.clear();
                self.current_spans.clear();
            }
            _ => {}
        }
    }

    fn handle_start_list_tag(&mut self, local_bytes: &[u8], element_anchor_id: Option<String>) {
        match local_bytes {
            b"dt" | b"dd" => {
                self.push_pending_anchor(element_anchor_id);
            }
            b"ul" | b"ol" => {
                self.flush_open_paragraph();
                self.flush_open_heading();
                self.flush_open_ruby(false);
                if self.in_li {
                    self.flush_current_span();
                    if self
                        .current_spans
                        .iter()
                        .any(|s| !s.text.trim().is_empty() || s.anchor_id.is_some())
                    {
                        let li_id = self.alloc_synthetic_id("li");
                        self.current_list_item_blocks.push(Block::Paragraph {
                            id: li_id,
                            spans: std::mem::take(&mut self.current_spans),
                            style: None,
                        });
                    } else {
                        self.current_spans.clear();
                    }
                }
                self.push_pending_anchor(element_anchor_id);
                if self.list_stack.len() >= MAX_LIST_DEPTH {
                    self.list_overflow_depth += 1;
                } else {
                    self.list_stack.push((
                        local_bytes == b"ol",
                        Vec::new(),
                        std::mem::take(&mut self.current_list_item_blocks),
                    ));
                    self.in_li = false;
                }
            }
            b"li" => {
                if self.in_li && self.list_overflow_depth == 0 {
                    self.flush_open_list_item();
                }
                self.push_style_frame(StyleFrameKind::BlockBoundary {
                    tag: local_bytes.to_vec(),
                });
                if self.block_anchor_marks.len() < MAX_TAG_STACK_DEPTH {
                    self.block_anchor_marks
                        .push((AnchorScope::ListItem, self.pending_anchors.len()));
                }
                self.push_pending_anchor(element_anchor_id);

                if self.list_overflow_depth > 0 {
                    self.flush_open_ruby(false);
                    self.flush_current_span();
                    if self
                        .current_spans
                        .iter()
                        .any(|s| !s.text.trim().is_empty() || s.anchor_id.is_some())
                    {
                        let li_id = self.alloc_synthetic_id("li");
                        self.current_list_item_blocks.push(Block::Paragraph {
                            id: li_id,
                            spans: std::mem::take(&mut self.current_spans),
                            style: None,
                        });
                    } else {
                        self.current_spans.clear();
                    }
                    self.current_span_text.clear();
                    self.in_li = true;
                } else {
                    self.in_li = true;
                    self.current_list_item_blocks.clear();
                    self.current_span_text.clear();
                    self.current_spans.clear();
                }
            }
            _ => {}
        }
    }

    fn handle_text_chunk(&mut self, text: &str) {
        if self.ruby.in_ruby {
            if !self.ruby.in_rp
                && !self.ruby.in_rt
                && !self.footnote_stack.is_empty()
                && self.backlink_stack.is_empty()
            {
                self.current_footnote_text.push_str(text);
            }
            self.ruby.handle_text(text);
        } else {
            if !self.footnote_stack.is_empty() && self.backlink_stack.is_empty() {
                self.current_footnote_text.push_str(text);
            }
            if self.table_overflow_depth > 0 {
                // Ignore text inside overflow-depth nested tables
            } else if let Some(top) = self.table_stack.last_mut()
                && top.in_cell
            {
                top.current_cell_text.push_str(text);
            } else if let Some(top) = self.table_stack.last_mut()
                && top.in_caption
            {
                top.caption_text.push_str(text);
            } else if self.in_p || self.in_heading || self.in_li {
                self.current_span_text.push_str(text);
            } else if !text.trim().is_empty() {
                // Implicit paragraph for text directly in <div>, <section>, <blockquote>, <body>, etc.
                self.open_implicit_paragraph();
                self.current_span_text.push_str(text);
            }
        }
    }

    fn handle_end(&mut self, e: &BytesEnd<'_>) {
        let tag_raw = e.local_name();
        let mut tag_stack = [0u8; 32];
        let mut tag_heap = Vec::new();
        let local_bytes =
            Self::lower_tag_bytes(tag_raw.as_ref().as_bytes(), &mut tag_stack, &mut tag_heap);

        // Ignore stray closing tags for HTML5 void elements
        if is_html_void_tag(local_bytes) {
            return;
        }

        if !self.ignore_stack.is_empty() {
            let popped = self
                .ignore_stack
                .pop_matching(|t| t.as_slice() == local_bytes);
            // Recover cleanly from malformed `<switch><case>...unclosed...</switch>`.
            if !popped
                && is_epub_switch_tag(local_bytes)
                && !self.switch_stack.is_empty()
                && self
                    .ignore_stack
                    .as_slice()
                    .first()
                    .is_some_and(|t| is_epub_case_tag(t.as_slice()))
            {
                self.ignore_stack.clear();
                self.switch_stack
                    .pop_matching(|t| is_epub_switch_tag(t.as_slice()));
            }
            return;
        }
        if !self.svg_stack.is_empty() {
            if local_bytes == b"svg" {
                let popped = self.svg_stack.pop_matching(|t| t.as_slice() == local_bytes);
                if popped {
                    let target_len = self.svg_stack.as_slice().len();
                    while self.svg_had_raster_stack.len() > target_len {
                        if !self.svg_had_raster_stack.pop().unwrap_or(false) {
                            self.warn_inline_svg_once();
                        }
                    }
                }
                if self.svg_stack.is_empty() {
                    self.svg_href_stack.clear();
                    self.svg_had_raster_stack.clear();
                }
            } else if local_bytes == b"a" {
                self.svg_href_stack
                    .pop_matching(|(t, _)| t.as_slice() == local_bytes);
            }
            return;
        }
        if is_epub_switch_tag(local_bytes) {
            self.switch_stack
                .pop_matching(|t| is_epub_switch_tag(t.as_slice()));
            return;
        }
        if (is_epub_case_tag(local_bytes) || is_epub_default_tag(local_bytes))
            && !self.switch_stack.is_empty()
        {
            return;
        }

        if !self.backlink_stack.is_empty() {
            self.backlink_stack
                .pop_matching(|t| t.as_slice() == local_bytes);
        }
        if !self.footnote_stack.is_empty()
            && self
                .footnote_stack
                .pop_matching(|t| t.as_slice() == local_bytes)
        {
            if matches!(local_bytes, b"p" | b"div" | b"li")
                && !self.footnote_stack.is_empty()
                && self.backlink_stack.is_empty()
                && !self.current_footnote_text.is_empty()
                && !self.current_footnote_text.ends_with(char::is_whitespace)
            {
                self.current_footnote_text.push(' ');
            }
            self.finalize_footnote();
        }
        if !self.footnote_wrapper_stack.is_empty() {
            self.footnote_wrapper_stack
                .pop_matching(|t| t.as_slice() == local_bytes);
        }

        let inside_cell = self.in_table_cell();
        match local_bytes {
            b"th" | b"td" | b"tr" | b"table" | b"caption" => {
                self.handle_end_table_or_list(local_bytes);
            }
            _ if inside_cell && self.table_overflow_depth > 0 => {
                // Ignore closing tags inside overflow-depth nested tables
            }
            b"rt" | b"rtc" | b"rp" | b"rb" | b"ruby" | b"b" | b"strong" | b"i" | b"em" | b"u"
            | b"del" | b"s" | b"strike" | b"sup" | b"sub" | b"code" | b"tt" | b"kbd" | b"samp"
            | b"span" | b"abbr" | b"acronym" | b"bdi" | b"bdo" | b"a" => {
                self.handle_end_inline_or_block(local_bytes, inside_cell);
            }
            _ if inside_cell => {
                if matches!(
                    local_bytes,
                    b"div"
                        | b"section"
                        | b"article"
                        | b"main"
                        | b"aside"
                        | b"figure"
                        | b"figcaption"
                        | b"details"
                        | b"summary"
                        | b"pre"
                        | b"dl"
                        | b"dt"
                        | b"dd"
                        | b"blockquote"
                        | b"center"
                        | b"p"
                        | b"h1"
                        | b"h2"
                        | b"h3"
                        | b"h4"
                        | b"h5"
                        | b"h6"
                        | b"ul"
                        | b"ol"
                        | b"li"
                ) {
                    self.flush_open_ruby(true);
                    if let Some(top) = self.table_stack.last_mut() {
                        Self::flush_span_into(
                            &mut top.current_cell_text,
                            &mut top.current_cell_spans,
                            &mut self.style_stack,
                            &mut self.pending_anchors,
                        );
                        let trailing_ws = matches!(
                            local_bytes,
                            b"p" | b"div"
                                | b"pre"
                                | b"dt"
                                | b"dd"
                                | b"summary"
                                | b"figcaption"
                                | b"li"
                                | b"h1"
                                | b"h2"
                                | b"h3"
                                | b"h4"
                                | b"h5"
                                | b"h6"
                        ) && cell_has_trailing_non_whitespace(
                            &top.current_cell_spans,
                            &top.current_cell_text,
                        );
                        if trailing_ws {
                            top.current_cell_spans.push(TextSpan {
                                text: " ".to_string(),
                                style: None,
                                anchor_id: None,
                                href: None,
                                ruby: None,
                            });
                        }
                    }
                    self.pop_block_boundary(local_bytes);
                }
            }
            b"p" | b"blockquote" | b"center" | b"div" | b"section" | b"article" | b"main"
            | b"aside" | b"figure" | b"figcaption" | b"details" | b"summary" | b"pre" | b"dl"
            | b"dt" | b"dd" | b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6" => {
                self.handle_end_inline_or_block(local_bytes, inside_cell);
            }
            b"li" | b"ul" | b"ol" => {
                self.handle_end_table_or_list(local_bytes);
            }
            _ => {}
        }
        if !self.ancestor_stack.is_empty()
            && let Some(pos) = self
                .ancestor_stack
                .iter()
                .rposition(|a| a.tag.as_bytes() == local_bytes)
        {
            self.ancestor_stack.truncate(pos);
        }
    }

    fn handle_end_table_or_list(&mut self, local_bytes: &[u8]) {
        match local_bytes {
            b"th" | b"td" => {
                if self.table_overflow_depth == 0
                    && self.table_stack.last().is_some_and(|t| t.in_cell)
                {
                    self.flush_open_ruby(true);
                }
                if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                    && top.in_cell
                {
                    Self::finish_open_cell_frame(
                        top,
                        &mut self.style_stack,
                        &mut self.style_overflow_depth,
                        &mut self.pending_anchors,
                    );
                }
            }
            b"tr" => {
                if self.table_overflow_depth == 0
                    && self.table_stack.last().is_some_and(|t| t.in_cell)
                {
                    self.flush_open_ruby(true);
                }
                if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                {
                    if top.in_cell {
                        Self::finish_open_cell_frame(
                            top,
                            &mut self.style_stack,
                            &mut self.style_overflow_depth,
                            &mut self.pending_anchors,
                        );
                    }
                    if !top.current_row.is_empty() {
                        top.rows.push(std::mem::take(&mut top.current_row));
                        top.row_spans
                            .push(std::mem::take(&mut top.current_row_spans));
                    }
                }
            }
            b"caption" => {
                if self.table_overflow_depth == 0
                    && self.table_stack.last().is_some_and(|t| t.in_caption)
                {
                    self.flush_open_ruby(false);
                }
                if self.table_overflow_depth == 0
                    && let Some(top) = self.table_stack.last_mut()
                    && top.in_caption
                {
                    Self::finish_open_caption_frame(
                        top,
                        &mut self.style_stack,
                        &mut self.style_overflow_depth,
                        &mut self.pending_anchors,
                    );
                }
            }
            b"table" => {
                if self.table_overflow_depth > 0 {
                    self.table_overflow_depth -= 1;
                } else {
                    self.finalize_table_frame();
                }
            }
            b"li" => {
                self.flush_open_list_item();
            }
            b"ul" | b"ol" => {
                if self.list_overflow_depth == 0 && self.in_li {
                    self.flush_open_list_item();
                }
                if self.list_overflow_depth > 0 {
                    self.list_overflow_depth -= 1;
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
                self.in_li = !self.list_stack.is_empty() || self.list_overflow_depth > 0;
            }
            _ => {}
        }
    }

    fn handle_end_inline_or_block(&mut self, local_bytes: &[u8], inside_cell: bool) {
        match local_bytes {
            b"rt" | b"rtc" | b"rp" | b"rb" => {
                self.ruby.on_end_tag(local_bytes);
            }
            b"ruby" => {
                self.flush_open_ruby(inside_cell);
            }
            b"b" | b"strong" | b"i" | b"em" | b"u" | b"del" | b"s" | b"strike" | b"sup"
            | b"sub" | b"code" | b"tt" | b"kbd" | b"samp" | b"span" | b"abbr" | b"acronym"
            | b"bdi" | b"bdo" | b"a" => {
                if self.style_overflow_depth > 0 {
                    self.style_overflow_depth -= 1;
                } else {
                    // Only flush & pop if matching inline tag exists before any BlockBoundary
                    let mut match_pos = None;
                    for (idx, frame) in self.style_stack.iter().enumerate().rev() {
                        match frame {
                            StyleFrameKind::BlockBoundary { .. } => break,
                            StyleFrameKind::Inline { tag, .. } if tag.as_slice() == local_bytes => {
                                match_pos = Some(idx);
                                break;
                            }
                            _ => {}
                        }
                    }
                    if let Some(pos) = match_pos {
                        let mut style_stack = std::mem::take(&mut self.style_stack);
                        let mut pending_anchors = std::mem::take(&mut self.pending_anchors);
                        {
                            let (target_text, target_spans) = self.active_span_targets(inside_cell);
                            Self::flush_span_into(
                                target_text,
                                target_spans,
                                &mut style_stack,
                                &mut pending_anchors,
                            );
                            // If closing <a> without having emitted any span inside, emit anchor marker
                            if local_bytes == b"a"
                                && let StyleFrameKind::Inline {
                                    anchor: Some(a_id),
                                    href,
                                    emitted_span: false,
                                    ..
                                } = &style_stack[pos]
                            {
                                target_spans.push(TextSpan {
                                    text: String::new(),
                                    style: None,
                                    anchor_id: Some(a_id.clone()),
                                    href: href.clone(),
                                    ruby: None,
                                });
                            }
                            style_stack.truncate(pos);
                        }
                        self.style_stack = style_stack;
                        self.pending_anchors = pending_anchors;
                    }
                }
            }
            b"p" | b"div" | b"section" | b"article" | b"main" | b"aside" | b"figure" | b"dl"
            | b"details" => {
                self.flush_open_paragraph();
                self.pop_block_boundary(local_bytes);
            }
            b"pre" => {
                self.flush_open_paragraph();
                self.pre_stack.pop_matching(|t| t.as_slice() == local_bytes);
                self.pop_block_boundary(local_bytes);
            }
            b"dt" => {
                self.flush_open_paragraph();
                self.dt_stack.pop_matching(|t| t.as_slice() == local_bytes);
                self.pop_block_boundary(local_bytes);
            }
            b"dd" => {
                self.flush_open_paragraph();
                self.dd_stack.pop_matching(|t| t.as_slice() == local_bytes);
                self.pop_block_boundary(local_bytes);
            }
            b"figcaption" => {
                self.flush_open_paragraph();
                self.figcaption_stack
                    .pop_matching(|(t, _)| t.as_slice() == local_bytes);
                self.pop_block_boundary(local_bytes);
            }
            b"summary" => {
                self.flush_open_paragraph();
                self.summary_stack
                    .pop_matching(|(t, _)| t.as_slice() == local_bytes);
                self.pop_block_boundary(local_bytes);
            }
            b"blockquote" => {
                self.flush_open_paragraph();
                self.blockquote_stack
                    .pop_matching(|(t, _)| t.as_slice() == local_bytes);
                self.pop_block_boundary(local_bytes);
            }
            b"center" => {
                self.flush_open_paragraph();
                self.center_stack
                    .pop_matching(|t| t.as_slice() == local_bytes);
                self.pop_block_boundary(local_bytes);
            }
            b"h1" | b"h2" | b"h3" | b"h4" | b"h5" | b"h6" => {
                self.flush_open_heading();
                self.pop_block_boundary(local_bytes);
            }
            _ => {}
        }
    }

    fn finish_eof(&mut self, parse_err: Option<(u64, quick_xml::Error)>) {
        if let Some((pos, err)) = parse_err {
            let warning = format!("XHTML parse error at byte offset {}: {}", pos, err);
            if let Some(collector) = self.warnings.as_deref_mut() {
                collector.push(warning);
            } else {
                eprintln!("[WARN] {}", warning);
            }
        }
        self.flush_open_ruby(self.in_table_cell());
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
        if !self.pending_anchors.is_empty() {
            let marker_spans: Vec<TextSpan> = self
                .pending_anchors
                .drain(..)
                .map(|pa| TextSpan {
                    text: String::new(),
                    style: None,
                    anchor_id: Some(pa),
                    href: None,
                    ruby: None,
                })
                .collect();
            let marker_id = self.alloc_synthetic_id("p");
            let marker_block = Block::Paragraph {
                id: marker_id,
                spans: marker_spans,
                style: None,
            };
            if self.in_li {
                self.current_list_item_blocks.push(marker_block);
            } else {
                self.blocks.push(marker_block);
            }
        }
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
        if !self.svg_stack.is_empty() {
            self.svg_stack.clear();
            self.svg_href_stack.clear();
            if self.svg_had_raster_stack.is_empty()
                || self.svg_had_raster_stack.iter().any(|&had| !had)
            {
                self.warn_inline_svg_once();
            }
            self.svg_had_raster_stack.clear();
        }
        if !self.footnote_stack.is_empty() {
            self.footnote_stack.clear();
            self.finalize_footnote();
        }
    }

    fn apply_semantic_block_context_tokens(&self, tokens: &mut Vec<String>) {
        if !self.pre_stack.is_empty() {
            push_unique_tokens(
                tokens,
                vec![
                    "pre".to_string(),
                    "code".to_string(),
                    "indent_none".to_string(),
                ],
            );
        }
        if !self.dt_stack.is_empty() {
            push_unique_tokens(tokens, vec!["bold".to_string(), "indent_none".to_string()]);
        }
        if !self.dd_stack.is_empty() {
            push_unique_tokens(
                tokens,
                vec![
                    "dd".to_string(),
                    "indented_block".to_string(),
                    "indent_none".to_string(),
                ],
            );
        }
        for (_, fc_tokens) in self.figcaption_stack.as_slice() {
            push_unique_tokens(tokens, fc_tokens.clone());
        }
        for (_, sum_tokens) in self.summary_stack.as_slice() {
            push_unique_tokens(tokens, sum_tokens.clone());
        }
    }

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
        self.apply_semantic_block_context_tokens(&mut imp_tokens);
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
}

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
