//! Intermediate Representation (IR) Data Models
//! Decouples input formats (EPUB) from output formats (KFX).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::Path;

/// Returns the length of `s` measured in UTF-16 code units (BMP = 1, non-BMP = 2),
/// matching Amazon Yellowjacket / KFX `$143`/`$144`/`$265` and Word Wise PID indexing.
#[inline]
pub fn str_utf16_len(s: &str) -> usize {
    s.encode_utf16().count()
}

/// Amazon Kindle Content Definition Environment (CDE) content type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ContentType {
    /// Commercial e-book (`"EBOK"`): enables lockscreen cover art and full book metadata.
    #[default]
    Ebok,
    /// Personal document (`"PDOC"`).
    Pdoc,
}

impl ContentType {
    /// Returns the canonical uppercase Kindle CDE string (`"EBOK"` or `"PDOC"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ebok => "EBOK",
            Self::Pdoc => "PDOC",
        }
    }

    /// Parses `raw` ASCII case-insensitively (trimmed), defaulting unrecognized input to `Ebok`.
    pub fn from_lossy(raw: &str) -> Self {
        if raw.trim().eq_ignore_ascii_case("PDOC") {
            Self::Pdoc
        } else {
            Self::Ebok
        }
    }

    /// Strictly parses `"EBOK"` or `"PDOC"` (ASCII case-insensitive, trimmed).
    pub fn parse_strict(raw: &str) -> Result<Self, String> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("EBOK") {
            Ok(Self::Ebok)
        } else if trimmed.eq_ignore_ascii_case("PDOC") {
            Ok(Self::Pdoc)
        } else {
            Err(format!(
                "Invalid KFX content type {:?}: expected \"EBOK\" or \"PDOC\"",
                raw
            ))
        }
    }
}

impl std::fmt::Display for ContentType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl std::str::FromStr for ContentType {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_strict(s)
    }
}

impl AsRef<str> for ContentType {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl From<ContentType> for String {
    fn from(value: ContentType) -> Self {
        value.as_str().to_string()
    }
}

#[derive(Debug, Clone, Default)]
pub struct BookMetadata {
    pub title: String,
    pub creators: Vec<String>,
    pub publisher: Option<String>,
    pub language: String,
    pub identifier: String,
    pub date: Option<String>,
    pub description: Option<String>,
    pub cover_image_id: Option<String>,
    pub modified: Option<String>,
    pub page_progression_direction: Option<String>,
    pub rendition_layout: Option<String>,
    pub writing_mode: Option<String>,
    pub direction: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct TextSpan {
    pub text: String,
    pub style: Option<String>,
    pub anchor_id: Option<String>,
    pub href: Option<String>,
    pub ruby: Option<String>,
}

impl TextSpan {
    pub fn resolved_styles(&self) -> SpanStyles {
        SpanStyles::from_tokens(self.style.as_deref().unwrap_or_default())
    }

    pub fn with_resolved_styles(mut self, styles: &SpanStyles) -> Self {
        let tokens = styles.to_tokens();
        self.style = if tokens.is_empty() {
            None
        } else {
            Some(tokens)
        };
        self
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TextFormatFlags {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub code: bool,
    pub superscript: bool,
    pub subscript: bool,
    pub small_caps: bool,
    pub uppercase: bool,
    pub lowercase: bool,
    pub noteref: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DropCapStyle {
    #[default]
    None,
    StandardSingleChar,
    StandardTwoChar,
    Line2SingleChar,
    Line2TwoChar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlignment {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FontSizeBucket {
    #[default]
    Normal,
    ExtraSmall,
    Small,
    Large,
    ExtraLarge,
    ExtraExtraLarge,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpanStyles {
    pub format: TextFormatFlags,
    pub explicit_normal_weight: bool,
    pub explicit_normal_style: bool,
    pub font_size: FontSizeBucket,
    pub dropcap: DropCapStyle,
    pub custom_classes: Vec<String>,
}

impl SpanStyles {
    pub fn from_tokens(tokens: &str) -> Self {
        let mut styles = Self::default();
        let has_tok = |tok: &str| tokens.split_whitespace().any(|t| t == tok);
        let is_l2 = has_tok("dropcap_l2");
        let is_c2 = has_tok("dropcap_2");
        let is_dc = has_tok("dropcap");

        if is_dc || is_c2 {
            styles.dropcap = match (is_l2, is_c2) {
                (true, true) => DropCapStyle::Line2TwoChar,
                (true, false) => DropCapStyle::Line2SingleChar,
                (false, true) => DropCapStyle::StandardTwoChar,
                (false, false) => DropCapStyle::StandardSingleChar,
            };
        }

        for tok in tokens.split_whitespace() {
            match tok {
                "bold" => {
                    styles.format.bold = true;
                    styles.explicit_normal_weight = false;
                }
                "font_weight_normal" => {
                    styles.format.bold = false;
                    styles.explicit_normal_weight = true;
                }
                "italic" => {
                    styles.format.italic = true;
                    styles.explicit_normal_style = false;
                }
                "font_style_normal" => {
                    styles.format.italic = false;
                    styles.explicit_normal_style = true;
                }
                "underline" => styles.format.underline = true,
                "strike" | "strikethrough" => styles.format.strikethrough = true,
                "code" => styles.format.code = true,
                "sup" | "superscript" => styles.format.superscript = true,
                "sub" | "subscript" => styles.format.subscript = true,
                "small_caps" => styles.format.small_caps = true,
                "uppercase" => styles.format.uppercase = true,
                "lowercase" => styles.format.lowercase = true,
                "noteref" => styles.format.noteref = true,
                "font_size_xs" => styles.font_size = FontSizeBucket::ExtraSmall,
                "font_size_sm" => styles.font_size = FontSizeBucket::Small,
                "font_size_lg" => styles.font_size = FontSizeBucket::Large,
                "font_size_xl" => styles.font_size = FontSizeBucket::ExtraLarge,
                "font_size_xxl" => styles.font_size = FontSizeBucket::ExtraExtraLarge,
                t if !matches!(t, "dropcap" | "dropcap_2" | "dropcap_l2")
                    && !styles.custom_classes.iter().any(|c| c == t) =>
                {
                    styles.custom_classes.push(t.to_string());
                }
                _ => {}
            }
        }
        styles
    }

    pub fn to_tokens(&self) -> String {
        let mut tokens = Vec::new();
        match self.dropcap {
            DropCapStyle::None => {}
            DropCapStyle::StandardSingleChar => tokens.push("dropcap"),
            DropCapStyle::StandardTwoChar => tokens.push("dropcap_2"),
            DropCapStyle::Line2SingleChar => {
                tokens.push("dropcap_l2");
                tokens.push("dropcap");
            }
            DropCapStyle::Line2TwoChar => {
                tokens.push("dropcap_l2");
                tokens.push("dropcap_2");
            }
        }
        if self.format.bold {
            tokens.push("bold");
        } else if self.explicit_normal_weight {
            tokens.push("font_weight_normal");
        }
        if self.format.italic {
            tokens.push("italic");
        } else if self.explicit_normal_style {
            tokens.push("font_style_normal");
        }
        if self.format.underline {
            tokens.push("underline");
        }
        if self.format.strikethrough {
            tokens.push("strike");
        }
        if self.format.code {
            tokens.push("code");
        }
        if self.format.superscript {
            tokens.push("sup");
        }
        if self.format.subscript {
            tokens.push("sub");
        }
        if self.format.small_caps {
            tokens.push("small_caps");
        }
        if self.format.uppercase {
            tokens.push("uppercase");
        }
        if self.format.lowercase {
            tokens.push("lowercase");
        }
        if self.format.noteref {
            tokens.push("noteref");
        }
        match self.font_size {
            FontSizeBucket::Normal => {}
            FontSizeBucket::ExtraSmall => tokens.push("font_size_xs"),
            FontSizeBucket::Small => tokens.push("font_size_sm"),
            FontSizeBucket::Large => tokens.push("font_size_lg"),
            FontSizeBucket::ExtraLarge => tokens.push("font_size_xl"),
            FontSizeBucket::ExtraExtraLarge => tokens.push("font_size_xxl"),
        }
        for c in &self.custom_classes {
            tokens.push(c);
        }
        tokens.join(" ")
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BlockStyle {
    pub alignment: TextAlignment,
    pub explicit_align_left: bool,
    pub is_first_paragraph: bool,
    pub is_hanging_indent: bool,
    pub is_blockquote: bool,
    pub page_break_before: bool,
    pub custom_classes: Vec<String>,
}

impl BlockStyle {
    pub fn from_tokens(tokens: &str) -> Self {
        let mut style = Self::default();
        for tok in tokens.split_whitespace() {
            match tok {
                "align_left" => {
                    style.alignment = TextAlignment::Left;
                    style.explicit_align_left = true;
                }
                "align_center" => {
                    style.alignment = TextAlignment::Center;
                    style.explicit_align_left = false;
                }
                "align_right" => {
                    style.alignment = TextAlignment::Right;
                    style.explicit_align_left = false;
                }
                "align_justify" => {
                    style.alignment = TextAlignment::Justify;
                    style.explicit_align_left = false;
                }
                "p_first" | "indent_none" => style.is_first_paragraph = true,
                "hanging_indent" => style.is_hanging_indent = true,
                "blockquote" | "indented_block" => style.is_blockquote = true,
                "page_break_before" => style.page_break_before = true,
                t if !style.custom_classes.iter().any(|c| c == t) => {
                    style.custom_classes.push(t.to_string());
                }
                _ => {}
            }
        }
        style
    }

    pub fn to_tokens(&self) -> String {
        let mut tokens = Vec::new();
        match self.alignment {
            TextAlignment::Left if self.explicit_align_left => tokens.push("align_left"),
            TextAlignment::Left => {}
            TextAlignment::Center => tokens.push("align_center"),
            TextAlignment::Right => tokens.push("align_right"),
            TextAlignment::Justify => tokens.push("align_justify"),
        }
        if self.is_first_paragraph {
            tokens.push("p_first");
        }
        if self.is_hanging_indent {
            tokens.push("hanging_indent");
        }
        if self.is_blockquote {
            tokens.push("blockquote");
        }
        if self.page_break_before {
            tokens.push("page_break_before");
        }
        for c in &self.custom_classes {
            tokens.push(c);
        }
        tokens.join(" ")
    }
}

#[derive(Debug)]
pub enum Block {
    Paragraph {
        id: String,
        spans: Vec<TextSpan>,
        style: Option<String>,
    },
    Heading {
        id: String,
        level: u8,
        spans: Vec<TextSpan>,
        style: Option<String>,
    },
    Image {
        id: String,
        resource_id: String,
        alt: Option<String>,
        width: Option<u32>,
        height: Option<u32>,
        href: Option<String>,
    },
    HorizontalRule,
    Table {
        id: String,
        rows: Vec<Vec<String>>,
        cell_spans: Vec<Vec<Vec<TextSpan>>>,
    },
    List {
        id: String,
        ordered: bool,
        items: Vec<Vec<Block>>,
    },
}

#[derive(Debug, Clone)]
pub struct Section {
    pub id: String,
    pub title: String,
    pub blocks: Vec<Block>,
    pub linear: bool,
}

impl Section {
    /// Returns `true` iff this section at `section_index` is the dedicated cover section.
    pub fn is_cover_section(&self, section_index: usize) -> bool {
        (section_index == 0)
            && (self.id.to_lowercase().contains("cover")
                || (self.blocks.iter().any(|b| matches!(b, Block::Image { .. }))
                    && self.blocks.iter().all(|b| match b {
                        Block::Image { .. } => true,
                        Block::Paragraph { spans, .. } => {
                            spans.iter().all(|s| s.text.trim().is_empty())
                        }
                        _ => false,
                    })))
    }
}

#[derive(Debug)]
pub struct TocItem {
    pub title: String,
    pub target_section: String,
    pub target_anchor: Option<String>,
    pub children: Vec<TocItem>,
}

#[derive(Debug, Clone)]
pub struct PageEntry {
    pub page_number: String,
    pub target_section: String,
    pub target_anchor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LandmarkItem {
    pub landmark_type: String,
    pub title: String,
    pub target_section_id: String,
    pub target_anchor: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ResourceAsset {
    pub id: String,
    pub mime_type: String,
    pub data: Vec<u8>,
}

impl ResourceAsset {
    /// Returns `true` iff `mime_type` is a supported raster image MIME type
    /// (`image/*` excluding vector `image/svg+xml`). Excludes `font/*` and other non-raster assets.
    pub fn is_supported_raster_mime(mime_type: &str) -> bool {
        let mime = mime_type
            .split(';')
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        mime.starts_with("image/") && !mime.contains("svg")
    }

    /// Returns `true` iff this asset is a supported raster image MIME type
    /// (`image/*` excluding vector `image/svg+xml`). Excludes `font/*` and other non-raster assets.
    pub fn is_supported_raster_image(&self) -> bool {
        Self::is_supported_raster_mime(&self.mime_type)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BookIR {
    pub metadata: BookMetadata,
    pub sections: Vec<Section>,
    pub resources: HashMap<String, ResourceAsset>,
    pub toc: Vec<TocItem>,
    pub page_list: Vec<PageEntry>,
    pub landmarks: Vec<LandmarkItem>,
    pub footnotes: HashMap<String, String>,
}

impl Block {
    /// Returns the resolved strongly-typed style for this block.
    pub fn resolved_style(&self) -> BlockStyle {
        let st = match self {
            Block::Paragraph { style, .. } | Block::Heading { style, .. } => {
                style.as_deref().unwrap_or_default()
            }
            _ => "",
        };
        BlockStyle::from_tokens(st)
    }

    /// Sets the strongly-typed style for this block.
    pub fn with_resolved_style(mut self, style: &BlockStyle) -> Self {
        let tokens = style.to_tokens();
        let opt = if tokens.is_empty() {
            None
        } else {
            Some(tokens)
        };
        match &mut self {
            Block::Paragraph { style, .. } | Block::Heading { style, .. } => *style = opt,
            _ => {}
        }
        self
    }

    /// Extracts plain text representation of this block.
    pub fn plain_text(&self) -> String {
        enum Frame<'a> {
            Block(&'a Block),
            Sep,
        }
        let mut out = String::new();
        let mut stack = vec![Frame::Block(self)];
        while let Some(frame) = stack.pop() {
            match frame {
                Frame::Sep => out.push('\n'),
                Frame::Block(block) => match block {
                    Block::Paragraph { spans, .. } | Block::Heading { spans, .. } => {
                        for s in spans {
                            out.push_str(&s.text);
                        }
                    }
                    Block::Table { rows, .. } => {
                        for (r_idx, r) in rows.iter().enumerate() {
                            if r_idx > 0 {
                                out.push('\n');
                            }
                            for (c_idx, cell) in r.iter().enumerate() {
                                if c_idx > 0 {
                                    out.push('\t');
                                }
                                out.push_str(cell);
                            }
                        }
                    }
                    Block::List { items, .. } => {
                        let children: Vec<&Block> = items.iter().flat_map(|it| it.iter()).collect();
                        for i in (0..children.len()).rev() {
                            stack.push(Frame::Block(children[i]));
                            if i > 0 {
                                stack.push(Frame::Sep);
                            }
                        }
                    }
                    Block::Image { alt, .. } => {
                        if let Some(a) = alt {
                            out.push_str(a);
                        }
                    }
                    Block::HorizontalRule => out.push_str("---"),
                },
            }
        }
        out
    }

    /// Returns `true` iff this block is a `Block::Image` or (iteratively) contains one
    /// nested inside `Block::List`.
    pub fn contains_image(&self) -> bool {
        let mut stack = vec![self];
        while let Some(block) = stack.pop() {
            match block {
                Block::Image { .. } => return true,
                Block::List { items, .. } => {
                    for item in items.iter().rev() {
                        for child in item.iter().rev() {
                            stack.push(child);
                        }
                    }
                }
                _ => {}
            }
        }
        false
    }

    /// Returns the fallback display text for an unresolved `Block::Image`.
    pub fn image_fallback_text(alt: Option<&str>) -> &str {
        alt.map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("[Image]")
    }

    /// Returns the Yellowjacket PID span (in UTF-16 code units, minimum 1) occupied by this block.
    pub fn yellowjacket_pid_len(&self, has_resolved_resource: bool) -> usize {
        match self {
            Block::Image { alt, .. } => {
                if has_resolved_resource {
                    // Resolved `$271 image` elements occupy 1 PID in Yellowjacket (`$584 alt_text` is metadata).
                    1
                } else {
                    // Unresolved images emit a `$269 text` fallback whose PID length equals its UTF-16 text length.
                    str_utf16_len(Self::image_fallback_text(alt.as_deref())).max(1)
                }
            }
            _ => str_utf16_len(&self.plain_text()).max(1),
        }
    }

    /// Returns the total character count of text content in this block,
    /// including `\n`/`\t` separators so `block.char_count() == block.plain_text().chars().count()`.
    pub fn char_count(&self) -> usize {
        let mut total = 0usize;
        let mut stack = vec![self];
        while let Some(block) = stack.pop() {
            match block {
                Block::Paragraph { spans, .. } | Block::Heading { spans, .. } => {
                    total += spans.iter().map(|s| s.text.chars().count()).sum::<usize>();
                }
                Block::Table { rows, .. } => {
                    total += rows.len().saturating_sub(1);
                    for r in rows {
                        total += r.len().saturating_sub(1);
                        for c in r {
                            total += c.chars().count();
                        }
                    }
                }
                Block::List { items, .. } => {
                    let mut child_count = 0usize;
                    for item in items.iter().rev() {
                        for b in item.iter().rev() {
                            stack.push(b);
                            child_count += 1;
                        }
                    }
                    total += child_count.saturating_sub(1);
                }
                Block::Image { alt, .. } => {
                    total += alt.as_ref().map(|a| a.chars().count()).unwrap_or(0);
                }
                Block::HorizontalRule => total += 3,
            }
        }
        total
    }

    pub fn has_page_break_before(&self) -> bool {
        match self {
            Block::Paragraph {
                style: Some(st), ..
            }
            | Block::Heading {
                style: Some(st), ..
            } => st.split_whitespace().any(|t| t == "page_break_before"),
            _ => false,
        }
    }

    pub fn has_page_break_after(&self) -> bool {
        match self {
            Block::Paragraph {
                style: Some(st), ..
            }
            | Block::Heading {
                style: Some(st), ..
            } => st.split_whitespace().any(|t| t == "page_break_after"),
            _ => false,
        }
    }
}

impl Drop for Block {
    /// Iteratively tears down arbitrarily deep `Block::List` trees in O(1) call-stack space.
    fn drop(&mut self) {
        let Block::List { items, .. } = self else {
            return;
        };
        let mut stack: Vec<Vec<Block>> = std::mem::take(items);
        while let Some(mut item_blocks) = stack.pop() {
            while let Some(mut block) = item_blocks.pop() {
                if let Block::List {
                    items: child_items, ..
                } = &mut block
                {
                    let taken = std::mem::take(child_items);
                    stack.extend(taken);
                }
            }
        }
    }
}

impl Clone for Block {
    /// Iteratively clones arbitrarily deep `Block::List` trees in O(1) call-stack space.
    fn clone(&self) -> Self {
        let clone_non_list = |b: &Block| -> Option<Block> {
            match b {
                Block::Paragraph { id, spans, style } => Some(Block::Paragraph {
                    id: id.clone(),
                    spans: spans.clone(),
                    style: style.clone(),
                }),
                Block::Heading {
                    id,
                    level,
                    spans,
                    style,
                } => Some(Block::Heading {
                    id: id.clone(),
                    level: *level,
                    spans: spans.clone(),
                    style: style.clone(),
                }),
                Block::Image {
                    id,
                    resource_id,
                    alt,
                    width,
                    height,
                    href,
                } => Some(Block::Image {
                    id: id.clone(),
                    resource_id: resource_id.clone(),
                    alt: alt.clone(),
                    width: *width,
                    height: *height,
                    href: href.clone(),
                }),
                Block::HorizontalRule => Some(Block::HorizontalRule),
                Block::Table {
                    id,
                    rows,
                    cell_spans,
                } => Some(Block::Table {
                    id: id.clone(),
                    rows: rows.clone(),
                    cell_spans: cell_spans.clone(),
                }),
                Block::List { .. } => None,
            }
        };

        if let Some(cloned) = clone_non_list(self) {
            return cloned;
        }

        let mut visit: Vec<(&Block, Option<(usize, usize)>)> = vec![(self, None)];
        let mut nodes: Vec<(Block, Option<(usize, usize)>)> = Vec::new();

        while let Some((src, parent_opt)) = visit.pop() {
            if let Some(cloned) = clone_non_list(src) {
                nodes.push((cloned, parent_opt));
                continue;
            }
            if let Block::List { id, ordered, items } = src {
                let my_idx = nodes.len();
                let shell_items = items
                    .iter()
                    .map(|item| Vec::with_capacity(item.len()))
                    .collect();
                nodes.push((
                    Block::List {
                        id: id.clone(),
                        ordered: *ordered,
                        items: shell_items,
                    },
                    parent_opt,
                ));
                // Push forward so `visit.pop()` + `nodes.pop()` re-attaches items in exact forward order.
                for (item_idx, item) in items.iter().enumerate() {
                    for child in item {
                        visit.push((child, Some((my_idx, item_idx))));
                    }
                }
            }
        }

        while let Some((node, parent_opt)) = nodes.pop() {
            if let Some((parent_idx, item_idx)) = parent_opt {
                if let Some((Block::List { items, .. }, _)) = nodes.get_mut(parent_idx)
                    && let Some(slot) = items.get_mut(item_idx)
                {
                    slot.push(node);
                }
            } else {
                return node;
            }
        }

        Block::HorizontalRule
    }
}

impl Drop for TocItem {
    /// Iteratively tears down arbitrarily deep `TocItem::children` trees in O(1) call-stack space.
    fn drop(&mut self) {
        let mut stack: Vec<TocItem> = std::mem::take(&mut self.children);
        while let Some(mut item) = stack.pop() {
            stack.extend(std::mem::take(&mut item.children));
        }
    }
}

impl Clone for TocItem {
    /// Iteratively clones arbitrarily deep `TocItem::children` trees in O(1) call-stack space.
    fn clone(&self) -> Self {
        if self.children.is_empty() {
            return Self {
                title: self.title.clone(),
                target_section: self.target_section.clone(),
                target_anchor: self.target_anchor.clone(),
                children: Vec::new(),
            };
        }

        let mut visit: Vec<(&TocItem, Option<usize>)> = vec![(self, None)];
        let mut nodes: Vec<(TocItem, Option<usize>)> = Vec::new();

        while let Some((src, parent_opt)) = visit.pop() {
            let my_idx = nodes.len();
            nodes.push((
                Self {
                    title: src.title.clone(),
                    target_section: src.target_section.clone(),
                    target_anchor: src.target_anchor.clone(),
                    children: Vec::with_capacity(src.children.len()),
                },
                parent_opt,
            ));
            // Push forward so `visit.pop()` + `nodes.pop()` restores exact original child order.
            for child in &src.children {
                visit.push((child, Some(my_idx)));
            }
        }

        while let Some((node, parent_opt)) = nodes.pop() {
            if let Some(parent_idx) = parent_opt {
                if let Some((parent, _)) = nodes.get_mut(parent_idx) {
                    parent.children.push(node);
                }
            } else {
                return node;
            }
        }

        Self {
            title: self.title.clone(),
            target_section: self.target_section.clone(),
            target_anchor: self.target_anchor.clone(),
            children: Vec::new(),
        }
    }
}

/// Standard EPUB Section Preservation Thresholds:
/// Preserves native EPUB XHTML file boundaries without artificial mid-chapter page breaks.
/// Set to 1,000,000 chars / 10,000 blocks so chapters remain single continuous flow documents,
/// while explicit CSS forced page breaks (`page_break_before`/`page_break_after`) are still respected.
pub const DEFAULT_MAX_SECTION_CHARS: usize = 1_000_000;
pub const DEFAULT_MAX_SECTION_BLOCKS: usize = 10_000;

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

impl BookIR {
    /// Fragments sections exceeding character or block limits into smaller sequential sections.
    /// This prevents Kindle reader KPPMainApp (Hermes JS/KUX) from hitting the 240MB pmond memory ceiling.
    /// Also rewrites `toc` and `page_list` targets so navigation remains intact after fragmentation.
    pub fn fragment_large_sections(&mut self, max_chars: usize, max_blocks: usize) {
        let mut per_section: Vec<(bool, Vec<usize>)> = Vec::with_capacity(self.sections.len());
        let mut any_fragmented = false;

        for section in &self.sections {
            if section.blocks.is_empty() {
                per_section.push((false, Vec::new()));
                continue;
            }
            let mut block_chars = Vec::with_capacity(section.blocks.len());
            let mut total_chars = 0usize;
            let mut has_forced_break = false;
            for b in &section.blocks {
                let c = b.char_count();
                total_chars = total_chars.saturating_add(c);
                block_chars.push(c);
                if b.has_page_break_before() || b.has_page_break_after() {
                    has_forced_break = true;
                }
            }
            let needs_split =
                has_forced_break || total_chars > max_chars || section.blocks.len() > max_blocks;
            if needs_split {
                any_fragmented = true;
            }
            per_section.push((needs_split, block_chars));
        }

        if !any_fragmented {
            return;
        }

        let mut new_sections = Vec::new();
        let mut sec_orig_ids: Vec<String> = Vec::new();
        let mut section_first_part_map: HashMap<String, String> = HashMap::new();
        let mut anchor_part_map: HashMap<(String, String), String> = HashMap::new();
        let mut used_ids: HashSet<String> = self.sections.iter().map(|s| s.id.clone()).collect();
        let mut actually_split = false;

        for (section, (needs_split, cached_chars)) in std::mem::take(&mut self.sections)
            .into_iter()
            .zip(per_section)
        {
            if !needs_split {
                sec_orig_ids.push(section.id.clone());
                new_sections.push(section);
                continue;
            }

            let mut current_blocks = Vec::new();
            let mut current_chars = 0;
            let mut part_idx = 1;
            let mut first_part_id: Option<String> = None;
            let orig_id = section.id.clone();
            let orig_title = section.title.clone();
            let orig_linear = section.linear;

            for (block, block_chars) in section.blocks.into_iter().zip(cached_chars) {
                let is_forced_break = block.has_page_break_before()
                    || (!current_blocks.is_empty()
                        && current_blocks
                            .last()
                            .is_some_and(|b: &Block| b.has_page_break_after()));

                if !current_blocks.is_empty()
                    && (is_forced_break
                        || current_chars + block_chars > max_chars
                        || current_blocks.len() >= max_blocks)
                {
                    let part_id = allocate_unique_section_id(
                        &format!("{}_p{}", orig_id, part_idx),
                        &mut used_ids,
                    );
                    if first_part_id.is_none() {
                        first_part_id = Some(part_id.clone());
                    }
                    for b in &current_blocks {
                        for anchor in collect_block_anchors(b, true) {
                            anchor_part_map
                                .entry((orig_id.clone(), anchor))
                                .or_insert_with(|| part_id.clone());
                        }
                    }
                    sec_orig_ids.push(orig_id.clone());
                    new_sections.push(Section {
                        id: part_id,
                        title: if part_idx == 1 {
                            orig_title.clone()
                        } else {
                            format!("{} (part {})", orig_title, part_idx)
                        },
                        blocks: std::mem::take(&mut current_blocks),
                        linear: orig_linear,
                    });
                    part_idx += 1;
                    current_chars = 0;
                }
                current_chars += block_chars;
                current_blocks.push(block);
            }

            if !current_blocks.is_empty() {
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
                let final_title = if part_idx == 1 {
                    orig_title
                } else {
                    format!("{} (part {})", orig_title, part_idx)
                };
                if part_idx > 1 {
                    for b in &current_blocks {
                        for anchor in collect_block_anchors(b, true) {
                            anchor_part_map
                                .entry((orig_id.clone(), anchor))
                                .or_insert_with(|| final_id.clone());
                        }
                    }
                }
                sec_orig_ids.push(orig_id.clone());
                new_sections.push(Section {
                    id: final_id,
                    title: final_title,
                    blocks: current_blocks,
                    linear: orig_linear,
                });
            }

            if part_idx > 1
                && let Some(first_id) = first_part_id
            {
                actually_split = true;
                section_first_part_map.entry(orig_id).or_insert(first_id);
            }
        }
        self.sections = new_sections;

        if !actually_split {
            return;
        }

        // Update TOC references
        fn update_toc_items(
            items: &mut [TocItem],
            anchor_map: &HashMap<(String, String), String>,
            section_map: &HashMap<String, String>,
        ) {
            let mut stack: Vec<&mut TocItem> = items.iter_mut().rev().collect();
            while let Some(item) = stack.pop() {
                if let Some(ref anchor) = item.target_anchor {
                    if let Some(part_id) =
                        anchor_map.get(&(item.target_section.clone(), anchor.clone()))
                    {
                        item.target_section = part_id.clone();
                    } else if let Some(first_part) = section_map.get(&item.target_section) {
                        item.target_section = first_part.clone();
                    }
                } else if let Some(first_part) = section_map.get(&item.target_section) {
                    item.target_section = first_part.clone();
                }
                for child in item.children.iter_mut().rev() {
                    stack.push(child);
                }
            }
        }
        update_toc_items(&mut self.toc, &anchor_part_map, &section_first_part_map);

        // Update Page List references
        for page in &mut self.page_list {
            if let Some(ref anchor) = page.target_anchor {
                if let Some(part_id) =
                    anchor_part_map.get(&(page.target_section.clone(), anchor.clone()))
                {
                    page.target_section = part_id.clone();
                } else if let Some(first_part) = section_first_part_map.get(&page.target_section) {
                    page.target_section = first_part.clone();
                }
            } else if let Some(first_part) = section_first_part_map.get(&page.target_section) {
                page.target_section = first_part.clone();
            }
        }

        // Update Landmark references
        for lm in &mut self.landmarks {
            if let Some(ref anchor) = lm.target_anchor {
                if let Some(part_id) =
                    anchor_part_map.get(&(lm.target_section_id.clone(), anchor.clone()))
                {
                    lm.target_section_id = part_id.clone();
                } else if let Some(first_part) = section_first_part_map.get(&lm.target_section_id) {
                    lm.target_section_id = first_part.clone();
                }
            } else if let Some(first_part) = section_first_part_map.get(&lm.target_section_id) {
                lm.target_section_id = first_part.clone();
            }
        }

        // Iteratively remap internal TextSpan.href and Block::Image.href targets across fragmented sections
        if !anchor_part_map.is_empty() || !section_first_part_map.is_empty() {
            let remap_spans = |spans: &mut [TextSpan], current_sec_id: &str, orig_id: &str| {
                for span in spans {
                    let Some(ref raw_href) = span.href else {
                        continue;
                    };
                    if let Some(rewritten) = remap_internal_href(
                        raw_href,
                        current_sec_id,
                        orig_id,
                        &anchor_part_map,
                        &section_first_part_map,
                    ) {
                        span.href = Some(rewritten);
                    }
                }
            };

            for (sec, orig_id) in self.sections.iter_mut().zip(sec_orig_ids.iter()) {
                let current_sec_id = sec.id.clone();
                let mut stack: Vec<&mut Block> = sec.blocks.iter_mut().rev().collect();
                while let Some(block) = stack.pop() {
                    match block {
                        Block::Paragraph { spans, .. } | Block::Heading { spans, .. } => {
                            remap_spans(spans, &current_sec_id, orig_id);
                        }
                        Block::Table { cell_spans, .. } => {
                            for row in cell_spans {
                                for cell in row {
                                    remap_spans(cell, &current_sec_id, orig_id);
                                }
                            }
                        }
                        Block::Image {
                            href: Some(raw_href),
                            ..
                        } => {
                            if let Some(rewritten) = remap_internal_href(
                                raw_href,
                                &current_sec_id,
                                orig_id,
                                &anchor_part_map,
                                &section_first_part_map,
                            ) {
                                *raw_href = rewritten;
                            }
                        }
                        Block::List { items, .. } => {
                            for item in items.iter_mut().rev() {
                                for child in item.iter_mut().rev() {
                                    stack.push(child);
                                }
                            }
                        }
                        Block::Image { href: None, .. } | Block::HorizontalRule => {}
                    }
                }
            }
        }
    }

    /// Resolves the cover image resource ID using a robust 5-tier fallback hierarchy:
    /// 1. Explicit metadata cover_image_id (verified to exist in resources as a supported raster image)
    /// 2. First image block in the first section (cover page)
    /// 3. Any raster image resource with a key containing "cover" (case-insensitive)
    /// 4. Any raster image resource with a key containing "thumb" (case-insensitive)
    /// 5. First available raster image resource in the book
    ///
    /// Guarantees that any returned ID points to an existing supported raster image resource in `self.resources`.
    pub fn resolve_cover_resource_id(&self) -> Option<String> {
        // 1. Explicit metadata cover_image_id
        if let Some(id) = self
            .metadata
            .cover_image_id
            .as_deref()
            .filter(|id| !id.trim().is_empty())
            && let Some(resolved) = self.resolve_resource_key(id)
        {
            return Some(resolved);
        }

        // 2. First image block in the first section
        if let Some(first_sec) = self.sections.first()
            && let Some(resolved) = first_sec.blocks.iter().find_map(|b| match b {
                Block::Image { resource_id, .. } => self.resolve_resource_key(resource_id),
                _ => None,
            })
        {
            return Some(resolved);
        }

        // Tiers 3..5: deterministic lexicographically smallest key matching cover / thumb / any raster
        let mut best_cover: Option<&String> = None;
        let mut best_thumb: Option<&String> = None;
        let mut best_any: Option<&String> = None;

        for (k, v) in &self.resources {
            if !v.is_supported_raster_image() {
                continue;
            }
            if best_any.is_none_or(|b| k < b) {
                best_any = Some(k);
            }
            let lc = k.to_lowercase();
            if lc.contains("cover") && best_cover.is_none_or(|b| k < b) {
                best_cover = Some(k);
            } else if lc.contains("thumb") && best_thumb.is_none_or(|b| k < b) {
                best_thumb = Some(k);
            }
        }

        best_cover.or(best_thumb).or(best_any).cloned()
    }

    fn normalize_resource_path(raw: &str) -> String {
        let decoded = crate::util::decode_percent(raw.trim());
        crate::util::resolve_zip_path("", &decoded)
    }

    /// Resolves a `Block::Image.resource_id` against `self.resources`, filtering strictly to
    /// supported raster images (`ResourceAsset::is_supported_raster_image`).
    pub fn resolve_resource_key(&self, resource_id: &str) -> Option<String> {
        ResourceKeyIndex::resolve_single(&self.resources, resource_id)
    }

    fn first_section_contains_cover(&self, cover_res_id: &str) -> bool {
        self.sections
            .first()
            .map(|s| {
                s.blocks.iter().any(|b| match b {
                    Block::Image { resource_id, .. } => {
                        self.resolve_resource_key(resource_id).as_deref() == Some(cover_res_id)
                    }
                    _ => false,
                })
            })
            .unwrap_or(false)
    }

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

    fn build_synthetic_cover_section(&self, cover_res_id: String) -> Section {
        Section {
            id: self.allocate_cover_section_id(),
            title: "Cover".to_string(),
            blocks: vec![Block::Image {
                id: "cover_img_block".to_string(),
                resource_id: cover_res_id,
                alt: Some("Cover".to_string()),
                width: None,
                height: None,
                href: None,
            }],
            linear: true,
        }
    }

    /// Returns a borrow of `self.sections` (zero-copy when already normalized with a cover section
    /// or when no cover resource exists), or an owned `Vec<Section>` with the synthetic cover
    /// section prepended at index 0.
    pub fn sections_with_cover(&self) -> Cow<'_, [Section]> {
        if let Some(cover_res_id) = self.resolve_cover_resource_id()
            && !self.first_section_contains_cover(&cover_res_id)
        {
            let mut sections = Vec::with_capacity(self.sections.len() + 1);
            sections.push(self.build_synthetic_cover_section(cover_res_id));
            sections.extend(self.sections.iter().cloned());
            return Cow::Owned(sections);
        }
        Cow::Borrowed(&self.sections)
    }

    /// Normalizes the intermediate representation by fragmenting oversized sections
    /// and ensuring a dedicated cover section exists at index 0 if a cover image is present.
    /// This guarantees deterministic section ordering and PID alignment across packager and Word Wise.
    pub fn normalize(&mut self) {
        self.fragment_large_sections(DEFAULT_MAX_SECTION_CHARS, DEFAULT_MAX_SECTION_BLOCKS);
        self.ensure_cover_section();
    }

    /// Ensures that if a cover image resource exists, the book has a dedicated cover section at index 0.
    /// This guarantees that section indexing and Yellowjacket PID maps ($265) are deterministic
    /// across both `KfxPackager` and `WordWiseBuilder`.
    pub fn ensure_cover_section(&mut self) {
        if let Some(cover_res_id) = self.resolve_cover_resource_id()
            && !self.first_section_contains_cover(&cover_res_id)
        {
            let cover_section = self.build_synthetic_cover_section(cover_res_id);
            self.sections.insert(0, cover_section);
        }
    }
}

/// Classification of a raw URI or href against the security scheme allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UriKind {
    /// Allowlisted external URI normalized with lowercase scheme (`http://`, `https://`, `mailto:`).
    External(String),
    /// Disallowed URI scheme or protocol-relative URI (`javascript:`, `data:`, `//...`, etc.).
    Blocked,
    /// Relative EPUB archive path or fragment without an explicit URI scheme.
    InternalOrRelative,
}

/// Strips Unicode control characters (ASCII C0 and Unicode C1) and trims surrounding whitespace from a raw href.
pub(crate) fn sanitize_href_whitespace(raw: &str) -> String {
    let stripped: String = raw.chars().filter(|ch| !ch.is_control()).collect();
    stripped.trim().to_string()
}

/// Classifies a raw href/URI into an allowlisted external URI, blocked scheme, or internal link.
///
/// Only `http://`, `https://`, and `mailto:` (with non-empty host/recipient) are permitted
/// as external URIs. All other explicit schemes (including `javascript:`, `data:`, `vbscript:`,
/// `file:`, `about:`, `blob:`, `ftp:`) and protocol-relative `//...` URIs are rejected.
pub(crate) fn classify_uri(raw: &str) -> Option<UriKind> {
    let cleaned = sanitize_href_whitespace(raw);
    if cleaned.is_empty() {
        return None;
    }
    if cleaned.starts_with("//") {
        return Some(UriKind::Blocked);
    }

    if let Some(delim_idx) = cleaned.find([':', '/', '?', '#'])
        && cleaned.as_bytes()[delim_idx] == b':'
    {
        let scheme = &cleaned[..delim_idx];
        let rest = &cleaned[delim_idx + 1..];
        if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") {
            let Some(after_slashes) = rest.strip_prefix("//") else {
                return Some(UriKind::Blocked);
            };
            let authority = after_slashes.split(['/', '?', '#']).next().unwrap_or("");
            if authority.trim().is_empty() || authority.chars().any(char::is_whitespace) {
                return Some(UriKind::Blocked);
            }
            return Some(UriKind::External(format!(
                "{}://{}",
                scheme.to_ascii_lowercase(),
                after_slashes
            )));
        }
        if scheme.eq_ignore_ascii_case("mailto") {
            let recipient = rest.trim();
            if recipient.is_empty() || recipient.chars().any(char::is_whitespace) {
                return Some(UriKind::Blocked);
            }
            return Some(UriKind::External(format!("mailto:{}", recipient)));
        }
        return Some(UriKind::Blocked);
    }

    Some(UriKind::InternalOrRelative)
}

/// Returns `true` iff `uri` is a clean, non-empty, allowlisted external URI (`http://`, `https://`, `mailto:`).
pub(crate) fn is_allowlisted_external_uri(uri: &str) -> bool {
    !uri.is_empty()
        && uri.trim() == uri
        && !uri.chars().any(char::is_control)
        && matches!(classify_uri(uri), Some(UriKind::External(_)))
}

fn remap_internal_href(
    raw_href: &str,
    current_sec_id: &str,
    orig_id: &str,
    anchor_part_map: &HashMap<(String, String), String>,
    section_first_part_map: &HashMap<String, String>,
) -> Option<String> {
    if !matches!(classify_uri(raw_href), Some(UriKind::InternalOrRelative)) {
        return None;
    }

    let (sec_part, frag_part) = match raw_href.split_once('#') {
        Some((s, a)) => (s.trim(), Some(a.trim().trim_start_matches('#'))),
        None => (raw_href.trim(), None),
    };
    let eff_anchor = frag_part.filter(|a| !a.is_empty());

    if sec_part.is_empty() {
        if let Some(anchor) = eff_anchor
            && let Some(part_id) = anchor_part_map.get(&(orig_id.to_string(), anchor.to_string()))
            && part_id != current_sec_id
        {
            return Some(format!("{}#{}", part_id, anchor));
        }
        return None;
    }

    if let Some(anchor) = eff_anchor {
        if let Some(part_id) = anchor_part_map.get(&(sec_part.to_string(), anchor.to_string())) {
            let rewritten = format!("{}#{}", part_id, anchor);
            if rewritten != raw_href {
                return Some(rewritten);
            }
            return None;
        }
        if let Some(first_part) = section_first_part_map.get(sec_part) {
            let rewritten = format!("{}#{}", first_part, anchor);
            if rewritten != raw_href {
                return Some(rewritten);
            }
        }
        return None;
    }

    section_first_part_map.get(sec_part).cloned()
}

pub(crate) const SYNTHETIC_BLOCK_ID_PREFIX: &str = "__kfx_auto_";

/// Returns `true` when `id` is an auto-generated block sequence ID rather than an author anchor.
#[inline]
pub(crate) fn is_synthetic_block_id(id: &str) -> bool {
    id.starts_with(SYNTHETIC_BLOCK_ID_PREFIX)
}

fn push_clean_span_anchors(spans: &[TextSpan], anchors: &mut Vec<String>) {
    for s in spans {
        if let Some(ref anchor) = s.anchor_id {
            let clean = anchor.trim().trim_start_matches('#');
            if !clean.is_empty() {
                anchors.push(clean.to_string());
            }
        }
    }
}

fn collect_block_anchors(block: &Block, include_block_ids: bool) -> Vec<String> {
    let mut anchors = Vec::new();
    let mut stack = vec![block];
    while let Some(current) = stack.pop() {
        match current {
            Block::Paragraph { id, spans, .. } | Block::Heading { id, spans, .. } => {
                if include_block_ids && !id.is_empty() && !is_synthetic_block_id(id) {
                    anchors.push(id.clone());
                }
                push_clean_span_anchors(spans, &mut anchors);
            }
            Block::Table { id, cell_spans, .. } => {
                if include_block_ids && !id.is_empty() && !is_synthetic_block_id(id) {
                    anchors.push(id.clone());
                }
                for row in cell_spans {
                    for cell in row {
                        push_clean_span_anchors(cell, &mut anchors);
                    }
                }
            }
            Block::List { id, items, .. } => {
                if include_block_ids && !id.is_empty() && !is_synthetic_block_id(id) {
                    anchors.push(id.clone());
                }
                for item in items.iter().rev() {
                    for child in item.iter().rev() {
                        stack.push(child);
                    }
                }
            }
            Block::Image { id, .. } => {
                if include_block_ids && !id.is_empty() && !is_synthetic_block_id(id) {
                    anchors.push(id.clone());
                }
            }
            Block::HorizontalRule => {}
        }
    }
    anchors
}

#[cfg_attr(not(test), allow(dead_code))]
fn extract_anchors_from_block(block: &Block) -> Vec<String> {
    collect_block_anchors(block, false)
}

fn resource_key_candidates(norm_key: &str) -> (String, Option<String>) {
    let lc_norm = norm_key.to_ascii_lowercase();
    let lc_file = Path::new(norm_key)
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|f| !f.is_empty())
        .map(str::to_ascii_lowercase);
    (lc_norm, lc_file)
}

fn update_lex_min<'a>(slot: &mut Option<&'a String>, candidate: &'a String) {
    if slot.is_none_or(|best| candidate < best) {
        *slot = Some(candidate);
    }
}

/// Pre-built O(1) lookup index for resolving `Block::Image.resource_id` against `BookIR::resources`
/// while preserving deterministic lexicographical canonical tie-breaking.
#[derive(Debug, Default)]
pub(crate) struct ResourceKeyIndex {
    exact_supported: std::collections::HashSet<String>,
    by_norm: HashMap<String, String>,
    by_lc_norm: HashMap<String, String>,
    by_lc_file: HashMap<String, String>,
}

impl ResourceKeyIndex {
    pub(crate) fn build(resources: &HashMap<String, ResourceAsset>) -> Self {
        let mut keys: Vec<&String> = resources
            .iter()
            .filter_map(|(k, v)| v.is_supported_raster_image().then_some(k))
            .collect();
        keys.sort();

        let mut index = Self {
            exact_supported: std::collections::HashSet::with_capacity(keys.len()),
            by_norm: HashMap::with_capacity(keys.len()),
            by_lc_norm: HashMap::with_capacity(keys.len()),
            by_lc_file: HashMap::with_capacity(keys.len()),
        };

        for key in keys {
            index.exact_supported.insert(key.clone());
            let norm_key = BookIR::normalize_resource_path(key);
            if !norm_key.is_empty() {
                let (lc_norm, lc_file) = resource_key_candidates(&norm_key);
                if let Some(lc_file) = lc_file {
                    index
                        .by_lc_file
                        .entry(lc_file)
                        .or_insert_with(|| key.clone());
                }
                index.by_norm.entry(norm_key).or_insert_with(|| key.clone());
                index
                    .by_lc_norm
                    .entry(lc_norm)
                    .or_insert_with(|| key.clone());
            }
        }
        index
    }

    pub(crate) fn resolve(&self, resource_id: &str) -> Option<String> {
        if self.exact_supported.contains(resource_id) {
            return Some(resource_id.to_string());
        }
        let norm_target = BookIR::normalize_resource_path(resource_id);
        if norm_target.is_empty() {
            return None;
        }
        if let Some(k) = self.by_norm.get(&norm_target) {
            return Some(k.clone());
        }
        let (lc_norm, lc_file) = resource_key_candidates(&norm_target);
        if let Some(k) = self.by_lc_norm.get(&lc_norm) {
            return Some(k.clone());
        }
        if let Some(lc_file) = lc_file
            && let Some(k) = self.by_lc_file.get(&lc_file)
        {
            return Some(k.clone());
        }
        None
    }

    /// Single-shot resolution using the exact same canonical precedence and lexicographical
    /// tie-breaking as [`Self::build`] + [`Self::resolve`] without allocating index maps.
    pub(crate) fn resolve_single(
        resources: &HashMap<String, ResourceAsset>,
        resource_id: &str,
    ) -> Option<String> {
        if resources
            .get(resource_id)
            .is_some_and(ResourceAsset::is_supported_raster_image)
        {
            return Some(resource_id.to_string());
        }
        let norm_target = BookIR::normalize_resource_path(resource_id);
        if norm_target.is_empty() {
            return None;
        }
        let (lc_target, lc_target_file) = resource_key_candidates(&norm_target);

        let mut best_exact_norm: Option<&String> = None;
        let mut best_lc_norm: Option<&String> = None;
        let mut best_lc_file: Option<&String> = None;

        for (key, asset) in resources {
            if !asset.is_supported_raster_image() {
                continue;
            }
            let norm_key = BookIR::normalize_resource_path(key);
            if norm_key.is_empty() {
                continue;
            }
            if norm_key == norm_target {
                update_lex_min(&mut best_exact_norm, key);
                continue;
            }
            let (lc_key, lc_key_file) = resource_key_candidates(&norm_key);
            if lc_key == lc_target {
                update_lex_min(&mut best_lc_norm, key);
                continue;
            }
            if let (Some(tf), Some(kf)) = (&lc_target_file, &lc_key_file)
                && kf == tf
            {
                update_lex_min(&mut best_lc_file, key);
            }
        }

        best_exact_norm.or(best_lc_norm).or(best_lc_file).cloned()
    }
}

#[cfg(test)]
#[path = "ir_tests.rs"]
mod tests;
