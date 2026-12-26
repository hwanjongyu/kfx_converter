//! Lightweight EPUB CSS Stylesheet Parser & Resolver
//!
//! Publisher EPUBs (InDesign, Calibre, Sigil) place nearly all typography in external
//! `.css` files referenced by class names. This module extracts simple selector rules
//! (`tag`, `.class`, `tag.class`, `.a.b`) and resolves the cascaded declarations for an
//! element so that `EpubReader::sanitize_css_style` can translate them into IR tokens.
//!
//! Supported pseudo-selectors: `::first-letter`, `:link`, and `:visited` on simple
//! selectors. Intentionally unsupported (skipped, never mis-applied): descendant/child/
//! sibling combinators, attribute selectors, and all other pseudo-classes/elements;
//! `@`-rule wrappers are unwrapped and their inner simple rules kept.

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub trait StyleKeyRef {
    fn tag(&self) -> &str;
    fn class(&self) -> Option<&str>;
}

impl std::hash::Hash for dyn StyleKeyRef + '_ {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.tag().hash(state);
        self.class().hash(state);
    }
}

impl PartialEq for dyn StyleKeyRef + '_ {
    fn eq(&self, other: &Self) -> bool {
        self.tag() == other.tag() && self.class() == other.class()
    }
}

impl Eq for dyn StyleKeyRef + '_ {}

#[derive(Debug, Clone, Hash, PartialEq, Eq)]
pub struct OwnedStyleKey(pub String, pub Option<String>);

impl StyleKeyRef for OwnedStyleKey {
    fn tag(&self) -> &str {
        &self.0
    }
    fn class(&self) -> Option<&str> {
        self.1.as_deref()
    }
}

impl<'a> std::borrow::Borrow<dyn StyleKeyRef + 'a> for OwnedStyleKey {
    fn borrow(&self) -> &(dyn StyleKeyRef + 'a) {
        self
    }
}

pub struct BorrowedStyleKey<'a>(pub &'a str, pub Option<&'a str>);

impl StyleKeyRef for BorrowedStyleKey<'_> {
    fn tag(&self) -> &str {
        self.0
    }
    fn class(&self) -> Option<&str> {
        self.1
    }
}

pub const MAX_STYLE_CACHE_ENTRIES: usize = 16_384;

type StyleTokenCache = HashMap<OwnedStyleKey, Vec<String>>;
type StyleDeclCache = HashMap<OwnedStyleKey, String>;
type StyleParsedDeclCache = HashMap<OwnedStyleKey, Arc<[(Cow<'static, str>, String)]>>;

/// Element-level CSS style cache to avoid redundant cascade evaluations,
/// regex matching, and string allocations on recurring HTML elements.
#[derive(Debug, Clone, Default)]
pub struct ElementStyleCache {
    style_cache: RefCell<StyleTokenCache>,
    first_letter_cache: RefCell<StyleTokenCache>,
    decl_cache: RefCell<StyleDeclCache>,
    parsed_decl_cache: RefCell<StyleParsedDeclCache>,
    link_unvisited_cache: RefCell<StyleTokenCache>,
    link_visited_cache: RefCell<StyleTokenCache>,
}

impl ElementStyleCache {
    pub fn new() -> Self {
        Self::default()
    }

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

    /// Resolves or retrieves cached element style tokens for `(tag, class_attr)` with zero-allocation lookups.
    pub fn get_or_resolve_style<F>(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        resolve: F,
    ) -> Vec<String>
    where
        F: FnOnce(&str, Option<&str>) -> Vec<String>,
    {
        Self::get_or_resolve_capped(&self.style_cache, tag, class_attr, resolve)
    }

    /// Resolves or retrieves cached `::first-letter` style tokens for `(tag, class_attr)` with zero-allocation lookups.
    pub fn get_or_resolve_first_letter<F>(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        resolve: F,
    ) -> Vec<String>
    where
        F: FnOnce(&str, Option<&str>) -> Vec<String>,
    {
        Self::get_or_resolve_capped(&self.first_letter_cache, tag, class_attr, resolve)
    }

    /// Resolves or retrieves cached stylesheet declaration strings for `(tag, class_attr)`
    /// before merging with an element's inline `style="..."` attribute.
    pub fn get_or_resolve_declarations<F>(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        resolve: F,
    ) -> String
    where
        F: FnOnce(&str, Option<&str>) -> String,
    {
        Self::get_or_resolve_capped(&self.decl_cache, tag, class_attr, resolve)
    }

    /// Resolves or retrieves cached pre-tokenized declaration slices for `(tag, class_attr)`
    /// before merging with an element's inline `style="..."` attribute.
    pub fn get_or_resolve_decls<F>(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        resolve: F,
    ) -> Arc<[(Cow<'static, str>, String)]>
    where
        F: FnOnce(&str, Option<&str>) -> Vec<(Cow<'static, str>, String)>,
    {
        Self::get_or_resolve_capped(&self.parsed_decl_cache, tag, class_attr, |t, c| {
            resolve(t, c).into()
        })
    }

    /// Resolves or retrieves cached `:link` style tokens for `(tag, class_attr)` with zero-allocation lookups.
    pub fn get_or_resolve_link_unvisited<F>(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        resolve: F,
    ) -> Vec<String>
    where
        F: FnOnce(&str, Option<&str>) -> Vec<String>,
    {
        Self::get_or_resolve_capped(&self.link_unvisited_cache, tag, class_attr, resolve)
    }

    /// Resolves or retrieves cached `:visited` style tokens for `(tag, class_attr)` with zero-allocation lookups.
    pub fn get_or_resolve_link_visited<F>(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        resolve: F,
    ) -> Vec<String>
    where
        F: FnOnce(&str, Option<&str>) -> Vec<String>,
    {
        Self::get_or_resolve_capped(&self.link_visited_cache, tag, class_attr, resolve)
    }

    /// Clears the cached entries.
    pub fn clear(&self) {
        self.style_cache.borrow_mut().clear();
        self.first_letter_cache.borrow_mut().clear();
        self.decl_cache.borrow_mut().clear();
        self.parsed_decl_cache.borrow_mut().clear();
        self.link_unvisited_cache.borrow_mut().clear();
        self.link_visited_cache.borrow_mut().clear();
    }
}

/// Interns common CSS property names as static string slices to avoid heap churn.
#[inline]
pub fn intern_css_property(prop: &str) -> Cow<'static, str> {
    match prop {
        "font-style" => Cow::Borrowed("font-style"),
        "font-weight" => Cow::Borrowed("font-weight"),
        "font-size" => Cow::Borrowed("font-size"),
        "font-family" => Cow::Borrowed("font-family"),
        "font-variant" => Cow::Borrowed("font-variant"),
        "font-variant-caps" => Cow::Borrowed("font-variant-caps"),
        "float" => Cow::Borrowed("float"),
        "text-align" => Cow::Borrowed("text-align"),
        "text-indent" => Cow::Borrowed("text-indent"),
        "text-decoration" => Cow::Borrowed("text-decoration"),
        "text-decoration-line" => Cow::Borrowed("text-decoration-line"),
        "text-transform" => Cow::Borrowed("text-transform"),
        "vertical-align" => Cow::Borrowed("vertical-align"),
        "line-height" => Cow::Borrowed("line-height"),
        "letter-spacing" => Cow::Borrowed("letter-spacing"),
        "color" => Cow::Borrowed("color"),
        "background-color" => Cow::Borrowed("background-color"),
        "margin" => Cow::Borrowed("margin"),
        "margin-left" => Cow::Borrowed("margin-left"),
        "margin-right" => Cow::Borrowed("margin-right"),
        "margin-top" => Cow::Borrowed("margin-top"),
        "margin-bottom" => Cow::Borrowed("margin-bottom"),
        "padding" => Cow::Borrowed("padding"),
        "padding-left" => Cow::Borrowed("padding-left"),
        "padding-right" => Cow::Borrowed("padding-right"),
        "padding-top" => Cow::Borrowed("padding-top"),
        "padding-bottom" => Cow::Borrowed("padding-bottom"),
        "page-break-before" => Cow::Borrowed("page-break-before"),
        "break-before" => Cow::Borrowed("break-before"),
        "page-break-after" => Cow::Borrowed("page-break-after"),
        "break-after" => Cow::Borrowed("break-after"),
        "page-break-inside" => Cow::Borrowed("page-break-inside"),
        "break-inside" => Cow::Borrowed("break-inside"),
        "writing-mode" => Cow::Borrowed("writing-mode"),
        "-epub-writing-mode" => Cow::Borrowed("-epub-writing-mode"),
        "-webkit-writing-mode" => Cow::Borrowed("-webkit-writing-mode"),
        "direction" => Cow::Borrowed("direction"),
        "ruby-position" => Cow::Borrowed("ruby-position"),
        "-epub-ruby-position" => Cow::Borrowed("-epub-ruby-position"),
        "-webkit-ruby-position" => Cow::Borrowed("-webkit-ruby-position"),
        "display" => Cow::Borrowed("display"),
        "width" => Cow::Borrowed("width"),
        "height" => Cow::Borrowed("height"),
        "initial-letter" => Cow::Borrowed("initial-letter"),
        _ => Cow::Owned(prop.to_string()),
    }
}

/// Pseudo-element or link-state pseudo-class attached to a [`CssRule`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectorPseudo {
    None,
    FirstLetter,
    Link,
    Visited,
}

/// Maximum compound selector segments in a bounded combinator chain (e.g. `div.a > p.b span em`).
const MAX_SELECTOR_SEGMENTS: usize = 4;

/// A lightweight ancestor element descriptor passed when matching CSS descendant/child combinators.
#[derive(Debug, Clone)]
pub struct AncestorElem {
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectorCombinator {
    Descendant,
    Child,
}

#[derive(Debug, Clone)]
struct SimpleSelectorPart {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
}

impl SimpleSelectorPart {
    fn specificity(&self) -> (usize, usize, usize) {
        (
            usize::from(self.id.is_some()),
            self.classes.len(),
            usize::from(self.tag.is_some()),
        )
    }

    fn matches_ancestor(&self, elem: &AncestorElem) -> bool {
        self.tag
            .as_deref()
            .is_none_or(|t| t.eq_ignore_ascii_case(&elem.tag))
            && self.id.as_deref().is_none_or(|rid| {
                elem.id
                    .as_deref()
                    .is_some_and(|eid| eid.eq_ignore_ascii_case(rid))
            })
            && (self.classes.is_empty()
                || (!elem.classes.is_empty()
                    && self
                        .classes
                        .iter()
                        .all(|c| elem.classes.iter().any(|ec| ec.eq_ignore_ascii_case(c)))))
    }
}

/// A single selector rule (compound simple selector with optional `#id` and bounded ` ` / `>` ancestors).
#[derive(Debug, Clone)]
struct CssRule {
    /// Lowercased tag name, or `None` for class-only / id-only selectors (`.foo`, `#bar`) and `*`.
    tag: Option<String>,
    /// Optional lowercased ID name (without `#`) that must match the element's `id` attribute.
    id: Option<String>,
    /// Lowercased class names that must ALL be present on the element.
    classes: Vec<String>,
    /// Ancestor constraints stored right-to-left (index 0 is directly to the left of target).
    ancestors: Vec<(SelectorCombinator, SimpleSelectorPart)>,
    /// Ordered `(property, value, important)` declarations (lowercased property), shared across
    /// comma-separated selectors to avoid allocation amplification.
    decls: Arc<[(Cow<'static, str>, String, bool)]>,
    /// Source order, used as tiebreaker after specificity.
    order: usize,
    /// Pseudo-element / link-state pseudo-class matched by this rule.
    pseudo: SelectorPseudo,
}

impl CssRule {
    /// Simplified CSS specificity: `(id count, class count, tag count)` summed across all segments.
    fn specificity(&self) -> (usize, usize, usize) {
        let mut ids = usize::from(self.id.is_some());
        let mut classes = self.classes.len();
        let mut tags = usize::from(self.tag.is_some());
        for (_, part) in &self.ancestors {
            let (pi, pc, pt) = part.specificity();
            ids += pi;
            classes += pc;
            tags += pt;
        }
        (ids, classes, tags)
    }

    fn matches_ancestors(&self, ancestor_stack: &[AncestorElem]) -> bool {
        if self.ancestors.is_empty() {
            return true;
        }
        let mut cursor = ancestor_stack.len();
        for (comb, part) in &self.ancestors {
            match comb {
                SelectorCombinator::Child => {
                    if cursor == 0 || !part.matches_ancestor(&ancestor_stack[cursor - 1]) {
                        return false;
                    }
                    cursor -= 1;
                }
                SelectorCombinator::Descendant => {
                    let mut found = None;
                    for idx in (0..cursor).rev() {
                        if part.matches_ancestor(&ancestor_stack[idx]) {
                            found = Some(idx);
                            break;
                        }
                    }
                    match found {
                        Some(idx) => cursor = idx,
                        None => return false,
                    }
                }
            }
        }
        true
    }
}

type MatchedRule<'a> = ((usize, usize, usize), u8, usize, &'a CssRule);

#[derive(Debug, Clone, Default)]
pub struct CssStylesheet {
    rules: Vec<CssRule>,
    has_first_letter: bool,
    has_link_pseudo: bool,
    has_font_face: bool,
    has_id_selectors: bool,
    has_combinators: bool,
    has_universal_combinator_target: bool,
    combinator_target_tags: HashSet<String>,
    combinator_target_classes: HashSet<String>,
    combinator_target_ids: HashSet<String>,
    total_parsed_decls: usize,
    by_id: HashMap<String, Vec<usize>>,
    by_class: HashMap<String, Vec<usize>>,
    by_tag: HashMap<String, Vec<usize>>,
    universal: Vec<usize>,
}

enum ElementClasses<'a> {
    Empty,
    Inline([&'a str; 8], usize),
    Heap(Vec<&'a str>),
}

impl<'a> ElementClasses<'a> {
    fn from_attr(class_attr: Option<&'a str>) -> Self {
        let Some(attr) = class_attr else {
            return Self::Empty;
        };
        let mut arr = [""; 8];
        let mut len = 0usize;
        let mut heap: Option<Vec<&'a str>> = None;
        for token in attr.split_whitespace() {
            if let Some(vec) = heap.as_mut() {
                vec.push(token);
            } else if len < arr.len() {
                arr[len] = token;
                len += 1;
            } else {
                let mut vec = Vec::with_capacity(16);
                vec.extend_from_slice(&arr);
                vec.push(token);
                heap = Some(vec);
            }
        }
        if let Some(vec) = heap {
            Self::Heap(vec)
        } else if len == 0 {
            Self::Empty
        } else {
            Self::Inline(arr, len)
        }
    }

    #[inline]
    fn as_slice(&self) -> &[&'a str] {
        match self {
            Self::Empty => &[],
            Self::Inline(arr, len) => &arr[..*len],
            Self::Heap(vec) => vec.as_slice(),
        }
    }
}

/// Upper bound on accepted rules to guard against pathological stylesheets.
pub const MAX_CSS_RULES: usize = 50_000;
/// Upper bound on declarations accepted per CSS rule to prevent allocation amplification.
pub const MAX_DECLARATIONS_PER_RULE: usize = 256;
/// Upper bound on total parsed declarations across all distinct rule blocks in a stylesheet.
pub const MAX_CSS_TOTAL_DECLARATIONS: usize = 200_000;
/// Upper bound on nested `@media` / `@supports` recursion depth.
const MAX_CSS_NESTING_DEPTH: usize = 32;

#[inline]
fn to_ascii_lowercase_cow(s: &str) -> Cow<'_, str> {
    if s.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(s.to_ascii_lowercase())
    } else {
        Cow::Borrowed(s)
    }
}

impl CssStylesheet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// Parses CSS text and appends its rules (later sources win on equal specificity).
    pub fn add_css(&mut self, css: &str) {
        if self.rules.len() >= MAX_CSS_RULES
            || self.total_parsed_decls >= MAX_CSS_TOTAL_DECLARATIONS
        {
            return;
        }
        let css = css.trim_start_matches('\u{FEFF}');
        let cleaned = strip_comments(css);
        self.add_cleaned_css_with_depth(&cleaned, 0);
    }

    fn add_cleaned_css_with_depth(&mut self, cleaned: &str, depth: usize) {
        if depth > MAX_CSS_NESTING_DEPTH
            || self.rules.len() >= MAX_CSS_RULES
            || self.total_parsed_decls >= MAX_CSS_TOTAL_DECLARATIONS
        {
            return;
        }
        let bytes = cleaned.as_bytes();
        let mut i = 0usize;

        while i < bytes.len() {
            if self.rules.len() >= MAX_CSS_RULES
                || self.total_parsed_decls >= MAX_CSS_TOTAL_DECLARATIONS
            {
                break;
            }
            while i < bytes.len()
                && (bytes[i].is_ascii_whitespace() || bytes[i] == b';' || bytes[i] == b'}')
            {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }

            if bytes[i] == b'@' {
                // Scan at-rule prelude until top-level `;` or `{`
                let Some((term_pos, term_byte)) = scan_at_prelude(bytes, i) else {
                    break;
                };
                if term_byte == b';' {
                    i = term_pos + 1;
                    continue;
                }
                let prelude = cleaned[i..term_pos].trim();
                let body_start = term_pos + 1;
                let (body_end, next_i) = scan_balanced_block(bytes, body_start);
                i = next_i;

                let after_at = &prelude[1..];
                let kw_end = after_at
                    .find(|c: char| c.is_ascii_whitespace() || c == '(' || c == ':')
                    .unwrap_or(after_at.len());
                let at_kw = after_at[..kw_end].to_ascii_lowercase();
                let inner_css = &cleaned[body_start..body_end];

                match at_kw.as_str() {
                    "media" => {
                        let query_list = after_at[kw_end..].trim();
                        if is_supported_media_query_list(query_list) {
                            self.add_cleaned_css_with_depth(inner_css, depth + 1);
                        }
                    }
                    "supports" => {
                        self.add_cleaned_css_with_depth(inner_css, depth + 1);
                    }
                    "font-face" => {
                        self.has_font_face = true;
                    }
                    _ => {
                        // @page, @keyframes, @-webkit-keyframes, etc.
                    }
                }
                continue;
            }

            // Normal rule: scan selector up to `{` (resyncing on stray top-level `;`)
            let Some((brace_pos, found_brace)) = scan_selector_end(bytes, i) else {
                break;
            };
            if !found_brace {
                i = brace_pos + 1;
                continue;
            }
            let sel_part = cleaned[i..brace_pos].trim();
            let body_start = brace_pos + 1;
            let (body_end, next_i) = scan_balanced_block(bytes, body_start);
            i = next_i;

            if sel_part.is_empty() {
                continue;
            }
            let remaining = MAX_CSS_TOTAL_DECLARATIONS.saturating_sub(self.total_parsed_decls);
            if remaining == 0 {
                break;
            }
            let body = &cleaned[body_start..body_end];
            let parsed = parse_declarations_limited(body, MAX_DECLARATIONS_PER_RULE.min(remaining));
            if parsed.is_empty() {
                continue;
            }
            let decls: Arc<[(Cow<'static, str>, String, bool)]> = Arc::from(parsed);
            self.total_parsed_decls += decls.len();

            for raw_sel in sel_part.split(',') {
                if self.rules.len() >= MAX_CSS_RULES {
                    break;
                }
                let s = raw_sel.trim();
                let (target_sel, pseudo) = if s.len() >= 14
                    && s.as_bytes()[s.len() - 14..].eq_ignore_ascii_case(b"::first-letter")
                {
                    (s[..s.len() - 14].trim(), SelectorPseudo::FirstLetter)
                } else if s.len() >= 13
                    && s.as_bytes()[s.len() - 13..].eq_ignore_ascii_case(b":first-letter")
                {
                    (s[..s.len() - 13].trim(), SelectorPseudo::FirstLetter)
                } else if s.len() >= 5 && s.as_bytes()[s.len() - 5..].eq_ignore_ascii_case(b":link")
                {
                    (s[..s.len() - 5].trim(), SelectorPseudo::Link)
                } else if s.len() >= 8
                    && s.as_bytes()[s.len() - 8..].eq_ignore_ascii_case(b":visited")
                {
                    (s[..s.len() - 8].trim(), SelectorPseudo::Visited)
                } else {
                    (s, SelectorPseudo::None)
                };
                let parsed_sel = if matches!(pseudo, SelectorPseudo::Link | SelectorPseudo::Visited)
                    && target_sel.is_empty()
                {
                    Some((
                        SimpleSelectorPart {
                            tag: Some("a".to_string()),
                            id: None,
                            classes: Vec::new(),
                        },
                        Vec::new(),
                    ))
                } else {
                    parse_complex_selector(target_sel)
                };
                if let Some((target, ancestors)) = parsed_sel {
                    let SimpleSelectorPart { tag, id, classes } = target;
                    match pseudo {
                        SelectorPseudo::FirstLetter => self.has_first_letter = true,
                        SelectorPseudo::Link | SelectorPseudo::Visited => {
                            self.has_link_pseudo = true
                        }
                        SelectorPseudo::None => {}
                    }
                    if !ancestors.is_empty() {
                        self.has_combinators = true;
                        if let Some(ref tag_name) = tag {
                            self.combinator_target_tags.insert(tag_name.clone());
                        } else if !classes.is_empty() {
                            self.combinator_target_classes.insert(classes[0].clone());
                        } else if let Some(ref id_name) = id {
                            self.combinator_target_ids.insert(id_name.clone());
                        } else {
                            self.has_universal_combinator_target = true;
                        }
                    }
                    let idx = self.rules.len();
                    if let Some(ref id_name) = id {
                        self.has_id_selectors = true;
                        self.by_id.entry(id_name.clone()).or_default().push(idx);
                    } else if !classes.is_empty() {
                        self.by_class
                            .entry(classes[0].clone())
                            .or_default()
                            .push(idx);
                    } else if let Some(ref tag_name) = tag {
                        self.by_tag.entry(tag_name.clone()).or_default().push(idx);
                    } else {
                        self.universal.push(idx);
                    }
                    self.rules.push(CssRule {
                        tag,
                        id,
                        classes,
                        ancestors,
                        decls: Arc::clone(&decls),
                        order: idx,
                        pseudo,
                    });
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn collect_matching_rules<'a>(
        &'a self,
        tag: &str,
        class_slice: &[&str],
        id_attr: Option<&str>,
        ancestors: &[AncestorElem],
        pseudo: SelectorPseudo,
        tier: u8,
        out: &mut Vec<MatchedRule<'a>>,
    ) {
        if self.rules.is_empty()
            || (pseudo == SelectorPseudo::FirstLetter && !self.has_first_letter)
            || (matches!(pseudo, SelectorPseudo::Link | SelectorPseudo::Visited)
                && !self.has_link_pseudo)
        {
            return;
        }
        let mut check_bucket = |indices: &[usize]| {
            for &idx in indices {
                let r = &self.rules[idx];
                if r.pseudo == pseudo
                    && r.tag.as_deref().is_none_or(|t| t.eq_ignore_ascii_case(tag))
                    && r.id
                        .as_deref()
                        .is_none_or(|rid| id_attr.is_some_and(|eid| eid.eq_ignore_ascii_case(rid)))
                    && (r.classes.is_empty()
                        || (!class_slice.is_empty()
                            && r.classes.iter().all(|c| {
                                class_slice.iter().any(|cls| cls.eq_ignore_ascii_case(c))
                            })))
                    && r.matches_ancestors(ancestors)
                {
                    out.push((r.specificity(), tier, r.order, r));
                }
            }
        };

        if !self.universal.is_empty() {
            check_bucket(&self.universal);
        }
        let tag_lc = to_ascii_lowercase_cow(tag);
        if let Some(bucket) = self.by_tag.get(tag_lc.as_ref()) {
            check_bucket(bucket);
        }
        if let Some(id) = id_attr
            && self.has_id_selectors
        {
            let id_lc = to_ascii_lowercase_cow(id);
            if let Some(bucket) = self.by_id.get(id_lc.as_ref()) {
                check_bucket(bucket);
            }
        }
        if !class_slice.is_empty() && !self.by_class.is_empty() {
            if class_slice.len() <= 16 {
                for (pos, &cls) in class_slice.iter().enumerate() {
                    if class_slice[..pos]
                        .iter()
                        .any(|prev| prev.eq_ignore_ascii_case(cls))
                    {
                        continue;
                    }
                    let cls_lc = to_ascii_lowercase_cow(cls);
                    if let Some(bucket) = self.by_class.get(cls_lc.as_ref()) {
                        check_bucket(bucket);
                    }
                }
            } else {
                let mut seen: HashSet<Cow<'_, str>> = HashSet::with_capacity(class_slice.len());
                for &cls in class_slice {
                    let cls_lc = to_ascii_lowercase_cow(cls);
                    if seen.insert(cls_lc.clone())
                        && let Some(bucket) = self.by_class.get(cls_lc.as_ref())
                    {
                        check_bucket(bucket);
                    }
                }
            }
        }
    }

    fn resolve_declarations(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        pseudo: SelectorPseudo,
    ) -> String {
        CssCascade::new(self, None).resolve_layered(tag, class_attr, None, pseudo)
    }

    /// Returns `true` if this stylesheet contains any `:link` or `:visited` rules.
    pub fn has_link_pseudo(&self) -> bool {
        self.has_link_pseudo
    }

    /// Returns `true` if this stylesheet contained one or more `@font-face` rules.
    pub fn has_font_face(&self) -> bool {
        self.has_font_face
    }

    /// Returns `true` if this stylesheet contains any `#id` selector rules.
    pub fn has_any_id_selectors(&self) -> bool {
        self.has_id_selectors
    }

    /// Returns `true` if this stylesheet contains a rule targeting `#id` (case-insensitive ASCII).
    pub fn has_id_selector(&self, id: &str) -> bool {
        self.has_id_selectors && self.by_id.contains_key(to_ascii_lowercase_cow(id).as_ref())
    }

    /// Returns `true` if this stylesheet contains any descendant (` `) or child (`>`) combinator rules.
    pub fn has_any_combinators(&self) -> bool {
        self.has_combinators
    }

    /// Returns `true` if any combinator rule in this stylesheet could target `(tag, class_attr, id_attr)`.
    pub fn has_combinator_target(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> bool {
        if !self.has_combinators {
            return false;
        }
        if self.has_universal_combinator_target {
            return true;
        }
        let tag_lc = to_ascii_lowercase_cow(tag);
        if self.combinator_target_tags.contains(tag_lc.as_ref()) {
            return true;
        }
        if !self.combinator_target_classes.is_empty()
            && let Some(attr) = class_attr
            && attr.split_whitespace().any(|cls| {
                self.combinator_target_classes
                    .contains(to_ascii_lowercase_cow(cls).as_ref())
            })
        {
            return true;
        }
        if !self.combinator_target_ids.is_empty()
            && let Some(id) = id_attr
            && self
                .combinator_target_ids
                .contains(to_ascii_lowercase_cow(id).as_ref())
        {
            return true;
        }
        false
    }

    /// Returns the cascaded declarations for an element as a `prop: value; ...` string,
    /// ordered so that later declarations override earlier ones (last-wins).
    pub fn declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_declarations(tag, class_attr, SelectorPseudo::None)
    }

    /// Returns the cascaded declarations for an element's `::first-letter` pseudo-element.
    pub fn first_letter_declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_declarations(tag, class_attr, SelectorPseudo::FirstLetter)
    }

    /// Returns the cascaded `:link` declarations for an element.
    pub fn link_unvisited_declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_declarations(tag, class_attr, SelectorPseudo::Link)
    }

    /// Returns the cascaded `:visited` declarations for an element.
    pub fn link_visited_declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_declarations(tag, class_attr, SelectorPseudo::Visited)
    }
}

/// Zero-clone two-tier stylesheet cascade combining a base stylesheet (external CSS)
/// with an optional overlay stylesheet (chapter-local `<style>` blocks).
#[derive(Debug, Clone, Copy)]
pub struct CssCascade<'a> {
    base: &'a CssStylesheet,
    overlay: Option<&'a CssStylesheet>,
}

impl<'a> CssCascade<'a> {
    pub fn new(base: &'a CssStylesheet, overlay: Option<&'a CssStylesheet>) -> Self {
        Self { base, overlay }
    }

    /// Returns `true` if either `base` or `overlay` contains any `:link` or `:visited` rules.
    pub fn has_link_pseudo(&self) -> bool {
        self.base.has_link_pseudo || self.overlay.is_some_and(|ov| ov.has_link_pseudo)
    }

    /// Returns `true` if either `base` or `overlay` contains any `@font-face` rules.
    pub fn has_font_face(&self) -> bool {
        self.base.has_font_face || self.overlay.is_some_and(|ov| ov.has_font_face)
    }

    /// Returns `true` if either `base` or `overlay` contains any `#id` selectors.
    pub fn has_any_id_selectors(&self) -> bool {
        self.base.has_id_selectors || self.overlay.is_some_and(|ov| ov.has_id_selectors)
    }

    /// Returns `true` if either `base` or `overlay` contains a rule targeting `#id`.
    pub fn has_matching_id_selector(&self, id: &str) -> bool {
        self.base.has_id_selector(id) || self.overlay.is_some_and(|ov| ov.has_id_selector(id))
    }

    /// Returns `true` if either `base` or `overlay` contains any combinator rules.
    pub fn has_any_combinators(&self) -> bool {
        self.base.has_combinators || self.overlay.is_some_and(|ov| ov.has_combinators)
    }

    /// Returns `true` if any combinator rule across `base`/`overlay` could target `(tag, class_attr, id_attr)`.
    /// Used to bypass `ElementStyleCache` so elements under different parent contexts never collide.
    pub fn has_matching_combinator_target(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> bool {
        self.base.has_combinator_target(tag, class_attr, id_attr)
            || self
                .overlay
                .is_some_and(|ov| ov.has_combinator_target(tag, class_attr, id_attr))
    }

    fn collect_sorted_matched_rules(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        ancestors: &[AncestorElem],
        pseudo: SelectorPseudo,
    ) -> Vec<MatchedRule<'a>> {
        let is_empty_for_pseudo = |sheet: &CssStylesheet| {
            sheet.rules.is_empty()
                || (pseudo == SelectorPseudo::FirstLetter && !sheet.has_first_letter)
                || (matches!(pseudo, SelectorPseudo::Link | SelectorPseudo::Visited)
                    && !sheet.has_link_pseudo)
        };
        let base_empty = is_empty_for_pseudo(self.base);
        let overlay_empty = self.overlay.is_none_or(is_empty_for_pseudo);
        if base_empty && overlay_empty {
            return Vec::new();
        }

        let classes = ElementClasses::from_attr(class_attr);
        let class_slice = classes.as_slice();
        let mut matched: Vec<MatchedRule<'a>> = Vec::new();
        if !base_empty {
            self.base.collect_matching_rules(
                tag,
                class_slice,
                id_attr,
                ancestors,
                pseudo,
                0,
                &mut matched,
            );
        }
        if !overlay_empty && let Some(ov) = self.overlay {
            ov.collect_matching_rules(
                tag,
                class_slice,
                id_attr,
                ancestors,
                pseudo,
                1,
                &mut matched,
            );
        }
        if matched.len() > 1 {
            matched.sort_by_key(|(spec, tier, order, _)| (*spec, *tier, *order));
            matched.dedup_by_key(|(_, tier, order, _)| (*tier, *order));
        }
        matched
    }

    fn resolve_layered(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        pseudo: SelectorPseudo,
    ) -> String {
        let matched = self.collect_sorted_matched_rules(tag, class_attr, id_attr, &[], pseudo);
        if matched.is_empty() {
            return String::new();
        }

        let total_len: usize = matched
            .iter()
            .flat_map(|(_, _, _, r)| r.decls.iter())
            .map(|(p, v, _)| p.len() + v.len() + 2)
            .sum();
        let mut out = String::with_capacity(total_len);
        // Emit all normal declarations sorted by (specificity, tier, order), then all !important
        // declarations sorted by (specificity, tier, order) so !important wins in last-wins cascade.
        for (_, _, _, r) in &matched {
            for (p, v, imp) in r.decls.iter() {
                if !*imp {
                    out.push_str(p);
                    out.push(':');
                    out.push_str(v);
                    out.push(';');
                }
            }
        }
        for (_, _, _, r) in &matched {
            for (p, v, imp) in r.decls.iter() {
                if *imp {
                    out.push_str(p);
                    out.push(':');
                    out.push_str(v);
                    out.push(';');
                }
            }
        }
        out
    }

    fn resolve_decls_layered(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        pseudo: SelectorPseudo,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered_with_ancestors(tag, class_attr, id_attr, &[], pseudo)
    }

    fn resolve_decls_layered_with_ancestors(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        ancestors: &[AncestorElem],
        pseudo: SelectorPseudo,
    ) -> Vec<(Cow<'static, str>, String)> {
        let matched =
            self.collect_sorted_matched_rules(tag, class_attr, id_attr, ancestors, pseudo);
        if matched.is_empty() {
            return Vec::new();
        }
        let total_decls: usize = matched.iter().map(|(_, _, _, r)| r.decls.len()).sum();
        let mut out = Vec::with_capacity(total_decls);
        for (_, _, _, r) in &matched {
            for (p, v, imp) in r.decls.iter() {
                if !*imp {
                    out.push((p.clone(), v.clone()));
                }
            }
        }
        for (_, _, _, r) in &matched {
            for (p, v, imp) in r.decls.iter() {
                if *imp {
                    out.push((p.clone(), v.clone()));
                }
            }
        }
        out
    }

    /// Returns cascaded declarations for an element across `base` and optional `overlay`.
    pub fn declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_layered(tag, class_attr, None, SelectorPseudo::None)
    }

    /// Returns cascaded declarations for an element including optional `#id` selector matching.
    pub fn declarations_for_with_id(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> String {
        self.resolve_layered(tag, class_attr, id_attr, SelectorPseudo::None)
    }

    /// Returns cascaded `::first-letter` declarations across `base` and optional `overlay`.
    pub fn first_letter_declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_layered(tag, class_attr, None, SelectorPseudo::FirstLetter)
    }

    /// Returns cascaded `:link` declarations across `base` and optional `overlay`.
    pub fn link_unvisited_declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_layered(tag, class_attr, None, SelectorPseudo::Link)
    }

    /// Returns cascaded `:visited` declarations across `base` and optional `overlay`.
    pub fn link_visited_declarations_for(&self, tag: &str, class_attr: Option<&str>) -> String {
        self.resolve_layered(tag, class_attr, None, SelectorPseudo::Visited)
    }

    /// Returns pre-tokenized cascaded declarations for an element without string re-serialization.
    pub fn decls_for(
        &self,
        tag: &str,
        class_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, None, SelectorPseudo::None)
    }

    /// Returns pre-tokenized cascaded declarations including optional `#id` selector matching.
    pub fn decls_for_with_id(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, id_attr, SelectorPseudo::None)
    }

    /// Returns pre-tokenized cascaded declarations including optional `#id` and ancestor combinators.
    pub fn decls_for_with_context(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        ancestors: &[AncestorElem],
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered_with_ancestors(
            tag,
            class_attr,
            id_attr,
            ancestors,
            SelectorPseudo::None,
        )
    }

    /// Returns pre-tokenized cascaded `::first-letter` declarations without string re-serialization.
    pub fn first_letter_decls_for(
        &self,
        tag: &str,
        class_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, None, SelectorPseudo::FirstLetter)
    }

    /// Returns pre-tokenized cascaded `::first-letter` declarations including optional `#id`.
    pub fn first_letter_decls_for_with_id(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, id_attr, SelectorPseudo::FirstLetter)
    }

    /// Returns pre-tokenized cascaded `::first-letter` declarations including `#id` and ancestors.
    pub fn first_letter_decls_for_with_context(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        ancestors: &[AncestorElem],
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered_with_ancestors(
            tag,
            class_attr,
            id_attr,
            ancestors,
            SelectorPseudo::FirstLetter,
        )
    }

    /// Returns pre-tokenized cascaded `:link` declarations without string re-serialization.
    pub fn link_unvisited_decls_for(
        &self,
        tag: &str,
        class_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, None, SelectorPseudo::Link)
    }

    /// Returns pre-tokenized cascaded `:link` declarations including optional `#id`.
    pub fn link_unvisited_decls_for_with_id(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, id_attr, SelectorPseudo::Link)
    }

    /// Returns pre-tokenized cascaded `:link` declarations including `#id` and ancestors.
    pub fn link_unvisited_decls_for_with_context(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        ancestors: &[AncestorElem],
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered_with_ancestors(
            tag,
            class_attr,
            id_attr,
            ancestors,
            SelectorPseudo::Link,
        )
    }

    /// Returns pre-tokenized cascaded `:visited` declarations without string re-serialization.
    pub fn link_visited_decls_for(
        &self,
        tag: &str,
        class_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, None, SelectorPseudo::Visited)
    }

    /// Returns pre-tokenized cascaded `:visited` declarations including optional `#id`.
    pub fn link_visited_decls_for_with_id(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered(tag, class_attr, id_attr, SelectorPseudo::Visited)
    }

    /// Returns pre-tokenized cascaded `:visited` declarations including `#id` and ancestors.
    pub fn link_visited_decls_for_with_context(
        &self,
        tag: &str,
        class_attr: Option<&str>,
        id_attr: Option<&str>,
        ancestors: &[AncestorElem],
    ) -> Vec<(Cow<'static, str>, String)> {
        self.resolve_decls_layered_with_ancestors(
            tag,
            class_attr,
            id_attr,
            ancestors,
            SelectorPseudo::Visited,
        )
    }
}

#[inline]
fn advance_escaped(bytes: &[u8], pos: usize) -> usize {
    let mut next = pos + 1;
    if next < bytes.len() {
        next += 1;
        while next < bytes.len() && (bytes[next] & 0xC0) == 0x80 {
            next += 1;
        }
    }
    next
}

fn scan_at_prelude(bytes: &[u8], start: usize) -> Option<(usize, u8)> {
    let mut i = start;
    let mut quote: Option<u8> = None;
    let mut paren_depth: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i = advance_escaped(bytes, i);
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b';' | b'{' if paren_depth == 0 => return Some((i, b)),
            _ => {}
        }
        i += 1;
    }
    None
}

fn scan_selector_end(bytes: &[u8], start: usize) -> Option<(usize, bool)> {
    let mut i = start;
    let mut quote: Option<u8> = None;
    let mut bracket_depth: usize = 0;
    let mut paren_depth: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i = advance_escaped(bytes, i);
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b'{' if bracket_depth == 0 && paren_depth == 0 => return Some((i, true)),
            b';' if bracket_depth == 0 && paren_depth == 0 => return Some((i, false)),
            _ => {}
        }
        i += 1;
    }
    None
}

fn scan_balanced_block(bytes: &[u8], body_start: usize) -> (usize, usize) {
    let mut i = body_start;
    let mut depth: usize = 1;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i = advance_escaped(bytes, i);
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    return (i, i + 1);
                }
            }
            _ => {}
        }
        i += 1;
    }
    (bytes.len(), bytes.len())
}

fn is_supported_media_query_list(query_list: &str) -> bool {
    let trimmed = query_list.trim();
    if trimmed.is_empty() {
        return true;
    }
    for query in split_top_level_commas(trimmed) {
        if is_supported_single_media_query(query) {
            return true;
        }
    }
    false
}

fn split_top_level_commas(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let bytes = s.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut paren_depth: usize = 0;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i = advance_escaped(bytes, i);
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b'(' => paren_depth += 1,
            b')' => paren_depth = paren_depth.saturating_sub(1),
            b',' if paren_depth == 0 => {
                parts.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    parts.push(&s[start..]);
    parts
}

fn parse_css_px_approx(val: &str) -> Option<f32> {
    let v = val.trim();
    if v == "0" {
        return Some(0.0);
    }
    if let Some(num) = v.strip_suffix("px") {
        return num.trim().parse::<f32>().ok();
    }
    if let Some(num) = v.strip_suffix("rem").or_else(|| v.strip_suffix("em")) {
        return num.trim().parse::<f32>().ok().map(|n| n * 16.0);
    }
    if let Some(num) = v.strip_suffix("pt") {
        return num.trim().parse::<f32>().ok().map(|n| n * (96.0 / 72.0));
    }
    None
}

fn is_supported_media_feature(expr: &str) -> bool {
    let inner = expr.trim();
    if let Some((name, val)) = inner.split_once(':') {
        let name = name.trim();
        let val = val.trim();
        match name {
            "prefers-color-scheme" => return val != "dark",
            "inverted-colors" => return val != "inverted",
            "min-width" | "min-device-width" => {
                if let Some(px) = parse_css_px_approx(val) {
                    return px < 1200.0;
                }
            }
            "max-width" | "max-device-width" => {
                if let Some(px) = parse_css_px_approx(val) {
                    return px >= 200.0;
                }
            }
            _ => {}
        }
    }
    true
}

fn is_supported_single_media_query(query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    if q == "not"
        || q.strip_prefix("not")
            .is_some_and(|r| r.starts_with(|c: char| c.is_ascii_whitespace() || c == '('))
    {
        return false;
    }
    let rest = if let Some(after_only) = q.strip_prefix("only")
        && after_only.starts_with(|c: char| c.is_ascii_whitespace() || c == '(')
    {
        after_only.trim_start()
    } else {
        q.as_str()
    };
    if !rest.starts_with('(') {
        let media_type = rest
            .split(|c: char| c.is_ascii_whitespace() || c == '(')
            .next()
            .unwrap_or("");
        if !matches!(media_type, "all" | "screen" | "amzn-kf8" | "amzn-et") {
            return false;
        }
    }

    // Check every parenthesized media feature condition `(feature: value)`.
    let bytes = rest.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'(' {
            let start = i + 1;
            let mut depth = 1usize;
            i += 1;
            while i < bytes.len() && depth > 0 {
                match bytes[i] {
                    b'(' => depth += 1,
                    b')' => depth -= 1,
                    _ => {}
                }
                i += 1;
            }
            let end = if depth == 0 { i - 1 } else { i };
            if !is_supported_media_feature(&rest[start..end]) {
                return false;
            }
            continue;
        }
        i += 1;
    }
    true
}

fn strip_comments(css: &str) -> Cow<'_, str> {
    if !css.contains("/*") {
        return Cow::Borrowed(css);
    }
    let mut out = String::with_capacity(css.len());
    let bytes = css.as_bytes();
    let mut copy_from = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i = advance_escaped(bytes, i);
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        if b == b'"' || b == b'\'' {
            quote = Some(b);
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            out.push_str(&css[copy_from..i]);
            if let Some(end_rel) = css[i + 2..].find("*/") {
                i = i + 2 + end_rel + 2;
                copy_from = i;
            } else {
                copy_from = bytes.len();
                break;
            }
            continue;
        }
        i += 1;
    }
    if copy_from < bytes.len() {
        out.push_str(&css[copy_from..]);
    }
    Cow::Owned(out)
}

pub(crate) fn split_declarations_quote_aware(body: &str) -> Vec<&str> {
    let mut decls = Vec::new();
    let bytes = body.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i = advance_escaped(bytes, i);
                continue;
            }
            if b == q {
                quote = None;
            }
            i += 1;
            continue;
        }
        match b {
            b'"' | b'\'' => quote = Some(b),
            b';' => {
                decls.push(&body[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        i += 1;
    }
    if start < bytes.len() {
        decls.push(&body[start..]);
    }
    decls
}

pub(crate) fn split_css_important(val: &str) -> (&str, bool) {
    let trimmed = val.trim();
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 9 && bytes[bytes.len() - 9..].eq_ignore_ascii_case(b"important") {
        let before_imp = trimmed[..bytes.len() - 9].trim_end();
        if let Some(before_bang) = before_imp.strip_suffix('!') {
            return (before_bang.trim(), true);
        }
    }
    (trimmed, false)
}

pub(crate) fn strip_css_important(val: &str) -> &str {
    split_css_important(val).0
}

fn parse_declarations_limited(
    body: &str,
    max_decls: usize,
) -> Vec<(Cow<'static, str>, String, bool)> {
    split_declarations_quote_aware(body)
        .into_iter()
        .filter_map(|d| {
            let (p, v) = d.split_once(':')?;
            let p_trim = p.trim();
            if p_trim.is_empty() {
                return None;
            }
            let prop_interned = if p_trim.bytes().any(|b| b.is_ascii_uppercase()) {
                let p_lc = p_trim.to_ascii_lowercase();
                intern_css_property(&p_lc)
            } else {
                intern_css_property(p_trim)
            };
            let (val_stripped, important) = split_css_important(v);
            let v = val_stripped.to_string();
            if v.is_empty() {
                None
            } else {
                Some((prop_interned, v, important))
            }
        })
        .take(max_decls)
        .collect()
}

#[cfg(test)]
fn parse_declarations(body: &str) -> Vec<(Cow<'static, str>, String, bool)> {
    parse_declarations_limited(body, MAX_DECLARATIONS_PER_RULE)
}

/// Parses a simple selector or bounded descendant (` `) / child (`>`) combinator chain
/// (at most `MAX_SELECTOR_SEGMENTS` compound segments). Rejects `+`, `~`, `:`, `[`, `(`, and
/// malformed combinator syntax. Returns `(target_part, ancestors_right_to_left)`.
fn parse_complex_selector(
    sel: &str,
) -> Option<(
    SimpleSelectorPart,
    Vec<(SelectorCombinator, SimpleSelectorPart)>,
)> {
    let trimmed = sel.trim();
    if trimmed.is_empty()
        || trimmed
            .chars()
            .any(|c| matches!(c, '+' | '~' | ':' | '[' | '('))
    {
        return None;
    }
    if !trimmed.contains(|c: char| c.is_whitespace() || c == '>') {
        let (tag, id, classes) = parse_simple_selector(trimmed)?;
        return Some((SimpleSelectorPart { tag, id, classes }, Vec::new()));
    }

    let mut segments: Vec<SimpleSelectorPart> = Vec::new();
    let mut combinators: Vec<SelectorCombinator> = Vec::new();
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;

    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() || bytes[i] == b'>' {
            return None;
        }
        let seg_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
            i += 1;
        }
        let (tag, id, classes) = parse_simple_selector(&trimmed[seg_start..i])?;
        segments.push(SimpleSelectorPart { tag, id, classes });
        if segments.len() > MAX_SELECTOR_SEGMENTS {
            return None;
        }

        let mut saw_ws = false;
        let mut saw_gt = false;
        while i < bytes.len() && (bytes[i].is_ascii_whitespace() || bytes[i] == b'>') {
            if bytes[i] == b'>' {
                if saw_gt {
                    return None;
                }
                saw_gt = true;
            } else {
                saw_ws = true;
            }
            i += 1;
        }
        if i >= bytes.len() {
            if saw_gt {
                return None;
            }
            break;
        }
        if saw_gt {
            combinators.push(SelectorCombinator::Child);
        } else if saw_ws {
            combinators.push(SelectorCombinator::Descendant);
        } else {
            return None;
        }
    }

    let target = segments.pop()?;
    if segments.len() != combinators.len() {
        return None;
    }
    let mut ancestors = Vec::with_capacity(segments.len());
    while let (Some(comb), Some(part)) = (combinators.pop(), segments.pop()) {
        ancestors.push((comb, part));
    }
    Some((target, ancestors))
}

/// Accepts compound simple selectors: `tag`, `*`, `#id`, `.a`, `tag#id`, `#id.a`, `tag.a`, `.a.b`, `tag.a.b`, `tag#id.a.b`, etc.
fn parse_simple_selector(sel: &str) -> Option<(Option<String>, Option<String>, Vec<String>)> {
    if sel.is_empty()
        || sel
            .chars()
            .any(|c| c.is_whitespace() || matches!(c, '>' | '+' | '~' | ':' | '[' | '('))
    {
        return None;
    }
    let bytes = sel.as_bytes();
    let mut tag: Option<String> = None;
    let mut id: Option<String> = None;
    let mut classes: Vec<String> = Vec::new();
    let mut i = 0usize;

    // Optional leading tag name or `*`
    if bytes[i] != b'.' && bytes[i] != b'#' {
        let start = i;
        while i < bytes.len() && bytes[i] != b'.' && bytes[i] != b'#' {
            i += 1;
        }
        let raw_tag = sel[start..i].to_ascii_lowercase();
        if raw_tag.is_empty() {
            return None;
        }
        if raw_tag != "*" {
            tag = Some(raw_tag);
        }
    }

    while i < bytes.len() {
        let sigil = bytes[i];
        i += 1;
        let start = i;
        while i < bytes.len() && bytes[i] != b'.' && bytes[i] != b'#' {
            i += 1;
        }
        if start == i {
            return None;
        }
        let ident = sel[start..i].to_ascii_lowercase();
        match sigil {
            b'.' => classes.push(ident),
            b'#' => {
                if id.is_some() {
                    return None;
                }
                id = Some(ident);
            }
            _ => return None,
        }
    }

    Some((tag, id, classes))
}

/// Finds an ASCII tag prefix (e.g. `b"<style"` or `b"</style"`) case-insensitively
/// while verifying a valid tag boundary (`>`, whitespace, or `/` on opening tags).
fn find_ascii_tag_ignore_case(
    bytes: &[u8],
    mut from: usize,
    tag_prefix_lower: &[u8],
) -> Option<usize> {
    let len = tag_prefix_lower.len();
    let allow_slash = tag_prefix_lower == b"<style";
    while from + len < bytes.len() {
        let rel = bytes[from..].iter().position(|&b| b == b'<')?;
        let idx = from + rel;
        if idx + len >= bytes.len() {
            return None;
        }
        if bytes[idx..idx + len].eq_ignore_ascii_case(tag_prefix_lower) {
            let next = bytes[idx + len];
            if next == b'>' || next.is_ascii_whitespace() || (allow_slash && next == b'/') {
                return Some(idx);
            }
        }
        from = idx + 1;
    }
    None
}

fn push_css_without_cdata(out: &mut String, raw: &str) {
    if !raw.contains("<![CDATA[") && !raw.contains("]]>") {
        out.push_str(raw);
        return;
    }
    let mut rest = raw;
    while !rest.is_empty() {
        let next_open = rest.find("<![CDATA[");
        let next_close = rest.find("]]>");
        match (next_open, next_close) {
            (Some(a), Some(b)) if a < b => {
                out.push_str(&rest[..a]);
                rest = &rest[a + "<![CDATA[".len()..];
            }
            (_, Some(b)) => {
                out.push_str(&rest[..b]);
                rest = &rest[b + "]]>".len()..];
            }
            (Some(a), None) => {
                out.push_str(&rest[..a]);
                rest = &rest[a + "<![CDATA[".len()..];
            }
            (None, None) => {
                out.push_str(rest);
                break;
            }
        }
    }
}

/// Extracts the text of all inline `<style>` blocks from an XHTML document,
/// skipping HTML `<!-- ... -->` comments and avoiding heap allocation when absent.
pub fn extract_inline_style_blocks(xhtml: &str) -> String {
    let bytes = xhtml.as_bytes();
    let mut out = String::new();
    let mut pos = 0usize;
    let open_len = b"<style".len();
    while pos < bytes.len() {
        let Some(rel) = bytes[pos..].iter().position(|&b| b == b'<') else {
            break;
        };
        let idx = pos + rel;
        if bytes[idx..].starts_with(b"<!--") {
            if let Some(end_rel) = xhtml[idx + 4..].find("-->") {
                pos = idx + 4 + end_rel + 3;
            } else {
                break;
            }
            continue;
        }
        if idx + open_len < bytes.len()
            && bytes[idx..idx + open_len].eq_ignore_ascii_case(b"<style")
        {
            let next = bytes[idx + open_len];
            if next == b'>' || next.is_ascii_whitespace() || next == b'/' {
                let after_tag = idx + open_len;
                let Some(gt_rel) = bytes[after_tag..].iter().position(|&b| b == b'>') else {
                    break;
                };
                let gt_pos = after_tag + gt_rel;
                let content_start = gt_pos + 1;
                if bytes[gt_pos - 1] == b'/' {
                    pos = content_start;
                    continue;
                }
                let Some(end_idx) = find_ascii_tag_ignore_case(bytes, content_start, b"</style")
                else {
                    break;
                };
                push_css_without_cdata(&mut out, &xhtml[content_start..end_idx]);
                out.push('\n');
                let close_after = end_idx + b"</style".len();
                pos = if let Some(close_gt_rel) =
                    bytes[close_after..].iter().position(|&b| b == b'>')
                {
                    close_after + close_gt_rel + 1
                } else {
                    close_after
                };
                continue;
            }
        }
        pos = idx + 1;
    }
    out
}

/// Extracts `href` targets of `<link rel="stylesheet">` elements inside an XHTML document's `<head>`,
/// skipping HTML comments and stopping immediately at `</head>` or `<body>`.
pub fn extract_linked_stylesheets(xhtml: &str) -> Vec<String> {
    let mut reader = quick_xml::Reader::from_str(xhtml);
    reader.config_mut().check_end_names = false;
    let mut buf = Vec::new();
    let mut hrefs = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(quick_xml::events::Event::Start(ref e)) => {
                let name = e.local_name();
                if name.as_ref().eq_ignore_ascii_case("body") {
                    break;
                }
                if name.as_ref().eq_ignore_ascii_case("link")
                    && let Some(href) = extract_stylesheet_link_href(e)
                {
                    hrefs.push(href);
                }
            }
            Ok(quick_xml::events::Event::Empty(ref e)) => {
                if e.local_name().as_ref().eq_ignore_ascii_case("link")
                    && let Some(href) = extract_stylesheet_link_href(e)
                {
                    hrefs.push(href);
                }
            }
            Ok(quick_xml::events::Event::End(ref e)) => {
                if e.local_name().as_ref().eq_ignore_ascii_case("head") {
                    break;
                }
            }
            Ok(quick_xml::events::Event::Eof) | Err(_) => break,
            _ => {}
        }
        buf.clear();
    }

    hrefs
}

fn extract_stylesheet_link_href(e: &quick_xml::events::BytesStart<'_>) -> Option<String> {
    let mut is_stylesheet = false;
    let mut href: Option<String> = None;

    for attr in e.attributes().flatten() {
        let key = attr.key.as_ref();
        if key.eq_ignore_ascii_case("rel") {
            let val = crate::util::unescape_attr_value(&attr);
            if val
                .split_whitespace()
                .any(|tok| tok.eq_ignore_ascii_case("stylesheet"))
            {
                is_stylesheet = true;
            }
        } else if key.eq_ignore_ascii_case("href") {
            let val = crate::util::unescape_attr_value(&attr);
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                href = Some(trimmed.to_string());
            }
        }
    }

    if is_stylesheet { href } else { None }
}

/// Converts a CSS `font-size` value into a ratio relative to the parent (1.0 = normal).
pub fn font_size_ratio(v: &str) -> Option<f64> {
    let v = v.trim().to_ascii_lowercase();
    let keyword = match v.as_str() {
        "xx-small" => Some(0.6),
        "x-small" => Some(0.75),
        "small" | "smaller" => Some(0.85),
        "medium" | "inherit" | "initial" | "normal" => Some(1.0),
        "large" | "larger" => Some(1.2),
        "x-large" => Some(1.5),
        "xx-large" => Some(2.0),
        _ => None,
    };
    if keyword.is_some() {
        return keyword;
    }
    let num_end = v
        .find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-'))
        .unwrap_or(v.len());
    let num: f64 = v[..num_end].parse().ok()?;
    let ratio = match v[num_end..].trim() {
        "em" | "rem" | "" => num,
        "%" => num / 100.0,
        "pt" => num / 12.0,
        "px" => num / 16.0,
        _ => return None,
    };
    if ratio.is_finite() && ratio > 0.0 {
        Some(ratio)
    } else {
        None
    }
}

/// Buckets a font-size ratio into a standardized IR token (None = body size).
pub fn font_size_token(ratio: f64) -> Option<&'static str> {
    if ratio < 0.71 {
        Some("font_size_xs")
    } else if ratio < 0.88 {
        Some("font_size_sm")
    } else if ratio <= 1.05 {
        None
    } else if ratio < 1.3 {
        Some("font_size_lg")
    } else if ratio < 1.75 {
        Some("font_size_xl")
    } else {
        Some("font_size_xxl")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGINALS_CSS: &str = r#"
        body, div, p, h1 { margin:0; padding:0; }
        p.x03-Chapter-Subtitle {
            font-family: serif; /*"Linotype Syntax Serif Com Light"*/
            font-size:1.083em;
            font-style:italic;
            text-align:center;
        }
        p.x03-Chapter-Epigraph-Source { font-size:0.667em; font-style:italic; text-align:center; }
        ._idGenDropcap-1 { float:left; font-size:3.058em; }
        div.chapter p { font-style: italic; }
        p:first-letter { font-size: 3em; }
        @media amzn-kf8 { p.x04-Body-Text { text-align: justify; } }
    "#;

    #[test]
    fn test_css_parser_extracts_rules_and_properties() {
        let mut sheet = CssStylesheet::new();
        sheet.add_css(ORIGINALS_CSS);
        let d = sheet.declarations_for("p", Some("x03-Chapter-Subtitle"));
        assert!(d.contains("font-style:italic"));
        assert!(d.contains("text-align:center"));
        assert!(d.contains("font-size:1.083em"));
        // Descendant selector + pseudo must not leak onto plain <p>
        let plain = sheet.declarations_for("p", None);
        assert!(!plain.contains("italic"));
        assert!(!plain.contains("3em"));
        // First-letter pseudo-element is resolved via first_letter_declarations_for
        let fl = sheet.first_letter_declarations_for("p", None);
        assert!(fl.contains("font-size:3em"));
        // @media inner rule is kept
        assert!(
            sheet
                .declarations_for("p", Some("x04-Body-Text"))
                .contains("justify")
        );
        // Class-only selector matches any tag, case-insensitive
        assert!(
            sheet
                .declarations_for("span", Some("_idGenDropcap-1"))
                .contains("float:left")
        );
        // Tag+class must not match a different tag
        assert!(
            !sheet
                .declarations_for("div", Some("x03-Chapter-Subtitle"))
                .contains("italic")
        );
    }

    #[test]
    fn test_specificity_last_wins_ordering() {
        let mut sheet = CssStylesheet::new();
        sheet.add_css(
            "p.a { text-align: center; } p { text-align: left; } .a { font-style: normal; }",
        );
        let d = sheet.declarations_for("p", Some("a"));
        // p (0,1) < .a (1,0) < p.a (1,1)
        assert!(d.find("text-align:left").unwrap() < d.find("text-align:center").unwrap());
    }

    #[test]
    fn test_font_size_ratio_and_buckets() {
        assert_eq!(font_size_ratio("0.75em"), Some(0.75));
        assert_eq!(font_size_ratio("150%"), Some(1.5));
        assert_eq!(font_size_ratio("9pt"), Some(0.75));
        assert_eq!(font_size_token(0.667), Some("font_size_xs"));
        assert_eq!(font_size_token(0.75), Some("font_size_sm"));
        assert_eq!(font_size_token(0.938), None);
        assert_eq!(font_size_token(1.083), Some("font_size_lg"));
        assert_eq!(font_size_token(1.5), Some("font_size_xl"));
        assert_eq!(font_size_token(2.2), Some("font_size_xxl"));
    }

    #[test]
    fn test_extract_inline_style_blocks() {
        let x = "<html><head><style type=\"text/css\">p.c{text-align:center}</style></head><body/></html>";
        assert_eq!(
            extract_inline_style_blocks(x).trim(),
            "p.c{text-align:center}"
        );
    }

    #[test]
    fn test_element_style_cache_memoization() {
        let cache = ElementStyleCache::new();
        let mut calls = 0;

        let tokens1 = cache.get_or_resolve_style("p", Some("calibre1"), |_t, _c| {
            calls += 1;
            vec!["align_center".to_string()]
        });
        assert_eq!(tokens1, vec!["align_center".to_string()]);
        assert_eq!(calls, 1);

        // Second call should hit cache and NOT invoke the resolve closure
        let tokens2 = cache.get_or_resolve_style("p", Some("calibre1"), |_t, _c| {
            calls += 1;
            vec!["different".to_string()]
        });
        assert_eq!(tokens2, vec!["align_center".to_string()]);
        assert_eq!(calls, 1);

        // Different tag/class should resolve
        let tokens3 = cache.get_or_resolve_style("h1", None, |_t, _c| {
            calls += 1;
            vec!["bold".to_string()]
        });
        assert_eq!(tokens3, vec!["bold".to_string()]);
        assert_eq!(calls, 2);

        // First letter cache
        let mut fl_calls = 0;
        let fl1 = cache.get_or_resolve_first_letter("p", Some("intro"), |_t, _c| {
            fl_calls += 1;
            vec!["dropcap".to_string()]
        });
        assert_eq!(fl1, vec!["dropcap".to_string()]);
        assert_eq!(fl_calls, 1);

        let fl2 = cache.get_or_resolve_first_letter("p", Some("intro"), |_t, _c| {
            fl_calls += 1;
            vec!["other".to_string()]
        });
        assert_eq!(fl2, vec!["dropcap".to_string()]);
        assert_eq!(fl_calls, 1);
    }

    #[test]
    fn test_intern_css_property() {
        use std::borrow::Cow;

        // Standard properties should be Borrowed static slices
        let p1 = intern_css_property("font-size");
        assert!(matches!(p1, Cow::Borrowed("font-size")));

        let p2 = intern_css_property("text-align");
        assert!(matches!(p2, Cow::Borrowed("text-align")));

        let p3 = intern_css_property("margin-left");
        assert!(matches!(p3, Cow::Borrowed("margin-left")));

        // Unknown / vendor-specific property should be Owned
        let p4 = intern_css_property("-epub-hyphens");
        assert!(matches!(p4, Cow::Owned(_)));
        assert_eq!(p4.as_ref(), "-epub-hyphens");

        // Verify parse_declarations produces borrowed keys for standard CSS
        let decls = parse_declarations("font-size: 1.2em; -custom-prop: test; color: #111;");
        assert_eq!(decls.len(), 3);
        assert!(matches!(decls[0].0, Cow::Borrowed("font-size")));
        assert!(matches!(decls[1].0, Cow::Owned(_)));
        assert!(matches!(decls[2].0, Cow::Borrowed("color")));
    }

    #[test]
    fn test_css_comma_selector_bomb_respects_max_rules() {
        let selector_count = MAX_CSS_RULES + 5_000;
        let decl_count = MAX_DECLARATIONS_PER_RULE + 50;

        let selectors: String = (0..selector_count)
            .map(|i| format!(".c{}", i))
            .collect::<Vec<_>>()
            .join(",");
        let decls: String = (0..decl_count)
            .map(|i| format!("margin-top: {}px", i))
            .collect::<Vec<_>>()
            .join("; ");

        let css = format!(
            "{} {{ {} }} p.after {{ color: #123456; }}",
            selectors, decls
        );

        let mut sheet = CssStylesheet::new();
        sheet.add_css(&css);

        assert_eq!(
            sheet.rules.len(),
            MAX_CSS_RULES,
            "Comma-separated selector bomb must be capped at MAX_CSS_RULES"
        );
        assert!(
            sheet
                .rules
                .iter()
                .all(|r| r.decls.len() == MAX_DECLARATIONS_PER_RULE),
            "Every rule must cap declarations at MAX_DECLARATIONS_PER_RULE"
        );
    }

    #[test]
    fn test_css_bom_semicolon_at_rules_and_media_filtering() {
        let css = "\u{FEFF}@charset \"UTF-8\";\n\
            p.first-after-charset { font-weight: bold; }\n\
            @import url(\"fonts.css;v=1\");\n\
            @namespace epub \"http://www.idpf.org/2007/ops\";\n\
            p.after-import { font-style: italic; }\n\
            @font-face { font-family: \"Custom; /*not comment*/\"; src: url(a.ttf); }\n\
            @keyframes fade { 0% { opacity: 0; } 100% { opacity: 1; } }\n\
            @media print { p.print-only { font-style: italic; } }\n\
            @media speech, aural { p.speech-only { font-weight: bold; } }\n\
            @media screen { p.screen-rule { text-align: center; } }\n\
            @media (min-width: 1px) { p.feature-rule { text-align: justify; } }\n\
            @media print, amzn-et { p.et-rule { font-weight: bold; } }\n\
            @supports (display: grid) { p.supports-rule { text-align: right; } }\n\
            p.after-blocks { color: #123456; }\n";

        let mut sheet = CssStylesheet::new();
        sheet.add_css(css);

        assert!(
            sheet
                .declarations_for("p", Some("first-after-charset"))
                .contains("font-weight:bold")
        );
        assert!(
            sheet
                .declarations_for("p", Some("after-import"))
                .contains("font-style:italic")
        );
        assert!(
            sheet.declarations_for("p", Some("print-only")).is_empty(),
            "print-only media rules must be dropped"
        );
        assert!(
            sheet.declarations_for("p", Some("speech-only")).is_empty(),
            "speech/aural-only media rules must be dropped"
        );
        assert!(
            sheet
                .declarations_for("p", Some("screen-rule"))
                .contains("text-align:center")
        );
        assert!(
            sheet
                .declarations_for("p", Some("feature-rule"))
                .contains("text-align:justify")
        );
        assert!(
            sheet
                .declarations_for("p", Some("et-rule"))
                .contains("font-weight:bold")
        );
        assert!(
            sheet
                .declarations_for("p", Some("supports-rule"))
                .contains("text-align:right")
        );
        assert!(
            sheet
                .declarations_for("p", Some("after-blocks"))
                .contains("color:#123456")
        );
    }

    #[test]
    fn test_css_quote_aware_comment_stripping() {
        let css =
            r#"p.q { font-family: "Foo /* kept */ Bar"; /* real comment */ font-weight: bold; }"#;
        let mut sheet = CssStylesheet::new();
        sheet.add_css(css);
        let d = sheet.declarations_for("p", Some("q"));
        assert!(d.contains("/* kept */"), "decls: {}", d);
        assert!(d.contains("font-weight:bold"), "decls: {}", d);
    }

    #[test]
    fn test_extract_inline_style_blocks_case_insensitive_and_no_alloc_when_absent() {
        let no_style = "<html><head><stylesheet/><title>한국어 테스트</title></head><body><p>Body</p></body></html>";
        let empty = extract_inline_style_blocks(no_style);
        assert!(empty.is_empty());
        assert_eq!(
            empty.capacity(),
            0,
            "Absent <style> tags must return empty String with zero heap allocation"
        );

        let mixed = concat!(
            "<html><head>",
            "<stylesheet>ignored</stylesheet>",
            "<style/>",
            "<STYLE Type=\"text/css\">p.A{color:#111;}</StYlE>",
            "<style\nmedia=\"screen\">/* 한글 */ p.B{font-style:italic;}</STYLE >",
            "</head><body><p>Hi</p></body></html>"
        );
        let extracted = extract_inline_style_blocks(mixed);
        assert_eq!(
            extracted,
            "p.A{color:#111;}\n/* 한글 */ p.B{font-style:italic;}\n"
        );
    }

    #[test]
    fn test_css_first_letter_fast_path_and_case_insensitive_classes() {
        let mut no_fl_sheet = CssStylesheet::new();
        no_fl_sheet.add_css("p.Intro { font-weight: bold; } .a.b { font-style: italic; }");
        assert!(!no_fl_sheet.has_first_letter);
        assert!(
            no_fl_sheet
                .first_letter_declarations_for("P", Some("Intro"))
                .is_empty()
        );
        assert_eq!(
            no_fl_sheet.declarations_for("P", Some("c1 c2 c3 c4 c5 c6 c7 c8 A b INTRO")),
            "font-weight:bold;font-style:italic;"
        );

        let mut fl_sheet = CssStylesheet::new();
        fl_sheet.add_css("P.Drop::first-letter { font-size: 3em; float: left; }");
        assert!(fl_sheet.has_first_letter);
        assert!(fl_sheet.declarations_for("p", Some("drop")).is_empty());
        assert_eq!(
            fl_sheet.first_letter_declarations_for("p", Some("DROP")),
            "font-size:3em;float:left;"
        );
    }

    #[test]
    fn test_p2_16_separate_rule_bomb_hits_total_declaration_budget() {
        // 1,000 distinct rule blocks × 256 declarations = 256,000 > MAX_CSS_TOTAL_DECLARATIONS (200,000)
        let decl_body: String = (0..MAX_DECLARATIONS_PER_RULE)
            .map(|i| format!("margin-top: {}px", i))
            .collect::<Vec<_>>()
            .join("; ");
        let mut css = String::new();
        for i in 0..1_000 {
            css.push_str(&format!(".r{} {{ {} }}\n", i, decl_body));
        }

        let mut sheet = CssStylesheet::new();
        sheet.add_css(&css);

        assert_eq!(sheet.total_parsed_decls, MAX_CSS_TOTAL_DECLARATIONS);
        assert!(sheet.rules.len() < 1_000);
        // Rule 0 resolves quickly via secondary class bucket index
        assert!(
            sheet
                .declarations_for("p", Some("r0"))
                .contains("margin-top:0px")
        );
    }

    #[test]
    fn test_p2_16_layered_css_cascade_matches_cloned_cascade() {
        let base_css = r#"
            * { color: #222222; }
            p { text-align: left; font-style: normal; }
            .lead { font-style: italic; }
            p.lead { text-align: justify; }
            p.lead.special { font-weight: bold; }
            p.drop::first-letter { font-size: 2.5em; float: left; }
        "#;
        let overlay_css = r#"
            @media screen {
                @supports (display: grid) {
                    /* nested comment stripped once */
                    p.lead { text-align: center ! IMPORTANT; }
                    p.drop::first-letter { font-size: 3em ! important; }
                }
            }
        "#;

        let mut base = CssStylesheet::new();
        base.add_css(base_css);

        let mut overlay = CssStylesheet::new();
        overlay.add_css(overlay_css);

        let mut cloned = base.clone();
        cloned.add_css(overlay_css);

        let cascade = CssCascade::new(&base, Some(&overlay));

        for (tag, cls) in [
            ("p", None),
            ("p", Some("lead")),
            ("P", Some("LEAD lead special")),
            ("div", Some("lead")),
            ("span", None),
        ] {
            assert_eq!(
                cascade.declarations_for(tag, cls),
                cloned.declarations_for(tag, cls),
                "Cascade mismatch for ({}, {:?})",
                tag,
                cls
            );
            assert_eq!(
                cascade.first_letter_declarations_for(tag, cls),
                cloned.first_letter_declarations_for(tag, cls),
                "First-letter cascade mismatch for ({}, {:?})",
                tag,
                cls
            );
        }

        let cache = ElementStyleCache::new();
        let mut calls = 0usize;
        let d1 = cache.get_or_resolve_declarations("p", Some("lead"), |t, c| {
            calls += 1;
            cascade.declarations_for(t, c)
        });
        let d2 = cache.get_or_resolve_declarations("p", Some("lead"), |t, c| {
            calls += 1;
            cascade.declarations_for(t, c)
        });
        assert_eq!(d1, d2);
        assert_eq!(calls, 1);
        cache.clear();
        let _ = cache.get_or_resolve_declarations("p", Some("lead"), |t, c| {
            calls += 1;
            cascade.declarations_for(t, c)
        });
        assert_eq!(calls, 2);
    }

    #[test]
    fn test_p2_16_extract_inline_style_blocks_skips_html_comments_zero_alloc() {
        let commented_only =
            "<html><head><!-- <style>p{color:red;}</style> --></head><body><p>Hi</p></body></html>";
        let empty = extract_inline_style_blocks(commented_only);
        assert!(empty.is_empty());
        assert_eq!(
            empty.capacity(),
            0,
            "Commented-out <style> must return empty String with zero heap allocation"
        );

        let mixed = concat!(
            "<html><head>",
            "<!-- <style>p.dead{color:red;}</style> -->",
            "<style>p.live{font-weight:bold;}</style>",
            "<!-- unclosed comment <style>p.never{color:blue;}</style>",
        );
        assert_eq!(
            extract_inline_style_blocks(mixed),
            "p.live{font-weight:bold;}\n"
        );
    }

    #[test]
    fn test_p2_16_extract_linked_stylesheets_head_only_and_skips_comments() {
        let xhtml = r#"<?xml version="1.0"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head>
  <meta charset="utf-8">
  <!-- <link rel="stylesheet" href="../Styles/commented.css"/> -->
  <link rel="icon" href="favicon.ico"/>
  <link rel="alternate StyleSheet" href="../Styles/base%201.css?v=2"/>
  <LINK REL="stylesheet" HREF="../Styles/a&amp;b.css">
</head>
<body>
  <link rel="stylesheet" href="../Styles/in-body.css"/>
  <p>Body</p>
</body>
</html>"#;
        let links = extract_linked_stylesheets(xhtml);
        assert_eq!(
            links,
            vec![
                "../Styles/base%201.css?v=2".to_string(),
                "../Styles/a&b.css".to_string()
            ]
        );
    }

    #[test]
    fn test_stage3c_css_link_and_visited_pseudo_parsing_and_cascade() {
        let mut base = CssStylesheet::new();
        assert!(!base.has_link_pseudo());

        base.add_css(
            r#"
            a:link { color: #0044aa; text-decoration: none; }
            A:VISITED { color: purple; font-style: italic; }
            .ext:link { font-weight: bold; }
            a.btn:visited { text-decoration: underline; }
            :link { letter-spacing: 1px; }
            :visited { font-weight: normal; }
            a:hover { color: red; }
            a:active { color: green; }
            a:focus { color: orange; }
            a:link:hover { color: brown; }
            a:hover:link { color: teal; }
            a::link { color: crimson; }
            .한글a { color: navy; }
            "#,
        );
        assert!(base.has_link_pseudo());

        // Unsupported pseudos and `::link` must not match `a` in any mode
        for decls in [
            base.declarations_for("a", None),
            base.link_unvisited_declarations_for("a", None),
            base.link_visited_declarations_for("a", None),
        ] {
            for forbidden in ["red", "green", "orange", "brown", "teal", "crimson"] {
                assert!(
                    !decls.contains(forbidden),
                    "Unsupported pseudo leaked '{}': {}",
                    forbidden,
                    decls
                );
            }
        }

        // Unvisited `a` receives `:link` (bare -> `a`) + `a:link` without `:visited` leaking
        let a_unvisited = base.link_unvisited_declarations_for("a", None);
        assert!(a_unvisited.contains("color:#0044aa"), "{}", a_unvisited);
        assert!(
            a_unvisited.contains("text-decoration:none"),
            "{}",
            a_unvisited
        );
        assert!(
            a_unvisited.contains("letter-spacing:1px"),
            "{}",
            a_unvisited
        );
        assert!(!a_unvisited.contains("purple"), "{}", a_unvisited);

        // Bare `:link` / `:visited` must target `a`, never `<p>`
        assert!(base.link_unvisited_declarations_for("p", None).is_empty());
        assert!(base.link_visited_declarations_for("p", None).is_empty());
        // Normal `declarations_for("a", ...)` must not include `:link`/`:visited` rules
        assert!(base.declarations_for("a", None).is_empty());

        // Class + tag specificity on `:link` / `:visited`
        let ext_unvisited = base.link_unvisited_declarations_for("a", Some("ext"));
        assert!(
            ext_unvisited.contains("font-weight:bold"),
            "{}",
            ext_unvisited
        );
        assert!(ext_unvisited.contains("color:#0044aa"), "{}", ext_unvisited);

        let btn_visited = base.link_visited_declarations_for("a", Some("btn"));
        assert!(btn_visited.contains("color:purple"), "{}", btn_visited);
        assert!(
            btn_visited.contains("text-decoration:underline"),
            "{}",
            btn_visited
        );
        assert!(
            btn_visited.contains("font-weight:normal"),
            "{}",
            btn_visited
        );

        // CssCascade: overlay-only `:link`/`:visited` sets `has_link_pseudo()` and overrides base
        let plain_base = CssStylesheet::new();
        let mut overlay = CssStylesheet::new();
        overlay.add_css(
            "a:link { color: #336699; } A.btn:VISITED { color: darkgreen; font-weight: bold; }",
        );
        let overlay_only = CssCascade::new(&plain_base, Some(&overlay));
        assert!(overlay_only.has_link_pseudo());
        assert!(!CssCascade::new(&plain_base, None).has_link_pseudo());

        let layered = CssCascade::new(&base, Some(&overlay));
        assert!(layered.has_link_pseudo());
        let layered_unvisited = layered.link_unvisited_declarations_for("a", None);
        assert!(
            layered_unvisited.find("color:#0044aa").unwrap()
                < layered_unvisited.find("color:#336699").unwrap(),
            "{}",
            layered_unvisited
        );
        let layered_visited = layered.link_visited_declarations_for("a", Some("btn"));
        assert!(
            layered_visited.find("color:purple").unwrap()
                < layered_visited.find("color:darkgreen").unwrap(),
            "{}",
            layered_visited
        );
    }

    #[test]
    fn test_cdata_first_letter_case_important_and_media_features() {
        let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml"><head>
<style type="text/css"><![CDATA[ p.a { font-style: italic; } ]]><![CDATA[ p.b { font-weight: bold; } ]]></style>
</head><body></body></html>"#;
        let extracted = extract_inline_style_blocks(xhtml);
        assert!(
            !extracted.contains("<![CDATA[") && !extracted.contains("]]>"),
            "CDATA markers must be stripped: {}",
            extracted
        );

        let mut sheet = CssStylesheet::new();
        sheet.add_css(&extracted);
        assert!(
            sheet
                .declarations_for("p", Some("a"))
                .contains("font-style:italic")
        );
        assert!(
            sheet
                .declarations_for("p", Some("b"))
                .contains("font-weight:bold")
        );

        // Case-insensitive ::FIRST-LETTER / :FIRST-LETTER
        let mut fl_sheet = CssStylesheet::new();
        fl_sheet.add_css(
            "P::FIRST-LETTER { font-weight: bold; } DIV.drop:First-Letter { font-style: italic; }",
        );
        assert!(
            fl_sheet
                .first_letter_declarations_for("p", None)
                .contains("font-weight:bold")
        );
        assert!(
            fl_sheet
                .first_letter_declarations_for("div", Some("drop"))
                .contains("font-style:italic")
        );

        // !important beats higher-specificity normal rule in last-wins cascade
        let mut imp_sheet = CssStylesheet::new();
        imp_sheet.add_css(
            "p { text-align: center !important; } p.lead.special { text-align: right; font-weight: bold; }",
        );
        let resolved = imp_sheet.declarations_for("p", Some("lead special"));
        let center_pos = resolved.find("text-align:center").unwrap();
        let right_pos = resolved.find("text-align:right").unwrap();
        assert!(
            right_pos < center_pos,
            "!important rule must emit after higher-specificity normal rule: {}",
            resolved
        );

        // @media filtering: reject dark mode, negated queries, oversized min-width, tiny max-width
        let mut media_sheet = CssStylesheet::new();
        media_sheet.add_css(
            "@media (prefers-color-scheme: dark) { p.dark { color: #ffffff; } } \
             @media screen and (prefers-color-scheme: dark) { p.screen-dark { color: #eeeeee; } } \
             @media not screen { p.not-screen { font-weight: bold; } } \
             @media (min-width: 1200px) { p.wide { text-align: right; } } \
             @media (max-width: 150px) { p.tiny { text-align: center; } } \
             @media only screen and (min-width: 600px) { p.kindle-ok { text-align: justify; } }",
        );
        assert!(media_sheet.declarations_for("p", Some("dark")).is_empty());
        assert!(
            media_sheet
                .declarations_for("p", Some("screen-dark"))
                .is_empty()
        );
        assert!(
            media_sheet
                .declarations_for("p", Some("not-screen"))
                .is_empty()
        );
        assert!(media_sheet.declarations_for("p", Some("wide")).is_empty());
        assert!(media_sheet.declarations_for("p", Some("tiny")).is_empty());
        assert!(
            media_sheet
                .declarations_for("p", Some("kindle-ok"))
                .contains("text-align:justify")
        );
    }

    #[test]
    fn test_element_style_cache_cap_and_link_pseudo_caching() {
        let cache = ElementStyleCache::new();
        let total = MAX_STYLE_CACHE_ENTRIES + 64;

        for i in 0..total {
            let cls = format!("c{i}");
            let expected_tok = format!("tok_{i}");
            let res_style =
                cache.get_or_resolve_style("p", Some(&cls), |_, _| vec![expected_tok.clone()]);
            assert_eq!(res_style, vec![expected_tok.clone()]);

            let res_fl = cache
                .get_or_resolve_first_letter("p", Some(&cls), |_, _| vec![expected_tok.clone()]);
            assert_eq!(res_fl, vec![expected_tok.clone()]);

            let res_decl =
                cache.get_or_resolve_declarations("p", Some(&cls), |_, _| expected_tok.clone());
            assert_eq!(res_decl, expected_tok);

            let res_parsed = cache.get_or_resolve_decls("p", Some(&cls), |_, _| {
                vec![(Cow::Borrowed("color"), expected_tok.clone())]
            });
            assert_eq!(res_parsed.len(), 1);
            assert_eq!(res_parsed[0].1, expected_tok);

            let res_unvis = cache
                .get_or_resolve_link_unvisited("a", Some(&cls), |_, _| vec![expected_tok.clone()]);
            assert_eq!(res_unvis, vec![expected_tok.clone()]);

            let res_vis = cache
                .get_or_resolve_link_visited("a", Some(&cls), |_, _| vec![expected_tok.clone()]);
            assert_eq!(res_vis, vec![expected_tok.clone()]);
        }

        assert_eq!(cache.style_cache.borrow().len(), MAX_STYLE_CACHE_ENTRIES);
        assert_eq!(
            cache.first_letter_cache.borrow().len(),
            MAX_STYLE_CACHE_ENTRIES
        );
        assert_eq!(cache.decl_cache.borrow().len(), MAX_STYLE_CACHE_ENTRIES);
        assert_eq!(
            cache.parsed_decl_cache.borrow().len(),
            MAX_STYLE_CACHE_ENTRIES
        );
        assert_eq!(
            cache.link_unvisited_cache.borrow().len(),
            MAX_STYLE_CACHE_ENTRIES
        );
        assert_eq!(
            cache.link_visited_cache.borrow().len(),
            MAX_STYLE_CACHE_ENTRIES
        );

        // Verify memoization & clear() for :link and :visited caches
        cache.clear();
        assert_eq!(cache.link_unvisited_cache.borrow().len(), 0);
        assert_eq!(cache.link_visited_cache.borrow().len(), 0);

        let mut unvis_calls = 0usize;
        let u1 = cache.get_or_resolve_link_unvisited("a", Some("ext"), |_, _| {
            unvis_calls += 1;
            vec!["link_unvisited_color_blue".to_string()]
        });
        let u2 = cache.get_or_resolve_link_unvisited("a", Some("ext"), |_, _| {
            unvis_calls += 1;
            vec!["should_not_run".to_string()]
        });
        assert_eq!(u1, vec!["link_unvisited_color_blue".to_string()]);
        assert_eq!(u2, u1);
        assert_eq!(unvis_calls, 1);

        let mut vis_calls = 0usize;
        let v1 = cache.get_or_resolve_link_visited("a", Some("ext"), |_, _| {
            vis_calls += 1;
            vec!["link_visited_color_purple".to_string()]
        });
        let v2 = cache.get_or_resolve_link_visited("a", Some("ext"), |_, _| {
            vis_calls += 1;
            vec!["should_not_run".to_string()]
        });
        assert_eq!(v1, vec!["link_visited_color_purple".to_string()]);
        assert_eq!(v2, v1);
        assert_eq!(vis_calls, 1);

        cache.clear();
        let u3 = cache.get_or_resolve_link_unvisited("a", Some("ext"), |_, _| {
            unvis_calls += 1;
            vec!["recomputed".to_string()]
        });
        let v3 = cache.get_or_resolve_link_visited("a", Some("ext"), |_, _| {
            vis_calls += 1;
            vec!["recomputed_visited".to_string()]
        });
        assert_eq!(u3, vec!["recomputed".to_string()]);
        assert_eq!(v3, vec!["recomputed_visited".to_string()]);
        assert_eq!(unvis_calls, 2);
        assert_eq!(vis_calls, 2);
    }

    #[test]
    fn test_m2_id_selectors_combinators_and_font_face_detection() {
        let mut sheet = CssStylesheet::new();
        sheet.add_css(
            "@font-face { font-family: 'Custom'; src: url(a.woff2); }\n\
             p { text-align: left; }\n\
             div.chapter p { text-align: justify; }\n\
             div.chapter > p { font-style: italic; }\n\
             div.chapter > p.lead { font-weight: bold; }\n\
             #special { color: #0044aa; }\n\
             p#special { text-align: right; }\n\
             div .note { text-transform: lowercase; }\n\
             a b c d e { color: #112233; }\n\
             div > > p { color: #223344; }\n\
             div > { color: #334455; }\n\
             > p { color: #445566; }\n\
             p + p { color: #556677; }\n\
             p ~ p { color: #667788; }\n",
        );

        assert!(sheet.has_font_face());
        assert!(sheet.has_any_id_selectors());
        assert!(sheet.has_id_selector("SPECIAL"));
        assert!(!sheet.has_id_selector("other"));
        assert!(sheet.has_any_combinators());
        assert!(sheet.has_combinator_target("p", None, None));
        assert!(sheet.has_combinator_target("span", Some("note"), None));
        assert!(!sheet.has_combinator_target("span", Some("plain"), None));

        let cascade = CssCascade::new(&sheet, None);
        // `#id` specificity beats tag & class
        let id_decls = cascade.declarations_for_with_id("p", None, Some("special"));
        assert!(id_decls.contains("color:#0044aa"), "{id_decls}");
        assert!(id_decls.contains("text-align:right"), "{id_decls}");
        assert!(
            !cascade
                .declarations_for_with_id("p", None, Some("other"))
                .contains("color:#0044aa")
        );

        let anc_chapter = vec![AncestorElem {
            tag: "div".to_string(),
            id: None,
            classes: vec!["chapter".to_string()],
        }];
        let anc_nested = vec![
            AncestorElem {
                tag: "div".to_string(),
                id: None,
                classes: vec!["chapter".to_string()],
            },
            AncestorElem {
                tag: "div".to_string(),
                id: None,
                classes: Vec::new(),
            },
        ];

        // Direct child matches `div.chapter > p.lead` and `div.chapter p`
        let direct = cascade.decls_for_with_context("p", Some("lead"), None, &anc_chapter);
        assert!(
            direct
                .iter()
                .any(|(k, v)| k == "font-style" && v == "italic"),
            "{direct:?}"
        );
        assert!(
            direct
                .iter()
                .any(|(k, v)| k == "font-weight" && v == "bold"),
            "{direct:?}"
        );
        assert!(
            direct
                .iter()
                .any(|(k, v)| k == "text-align" && v == "justify"),
            "{direct:?}"
        );

        // Nested descendant matches `div.chapter p` but NOT `div.chapter > p`
        let nested = cascade.decls_for_with_context("p", None, None, &anc_nested);
        assert!(
            nested
                .iter()
                .any(|(k, v)| k == "text-align" && v == "justify"),
            "{nested:?}"
        );
        assert!(!nested.iter().any(|(k, _)| k == "font-style"), "{nested:?}");

        // Overlong (> MAX_SELECTOR_SEGMENTS=4) and malformed combinators are rejected
        assert!(!sheet.has_combinator_target("e", None, None));
        assert!(!nested.iter().any(|(k, _)| k == "color"));
    }
}
