//! Navigation container ($391) and book navigation ($389) entity generation for KFX.

use super::{KfxPackager, SINGLETON_ID, SectionPackData, symbols::LocalSymbols};
use crate::ion::IonValue;
use crate::symbols::KfxSymbol;
use std::collections::HashMap;

/// Pre-built O(1) lookup index for `resolve_target_internal`, preserving deterministic
/// first-section priority tie-breaking across raw IDs, names, normalized paths,
/// `_pN` part suffixes, and case-insensitive filenames.
#[derive(Debug, Default)]
pub(crate) struct SectionTargetIndex {
    section_count: usize,
    first_sec_sym: Option<u32>,
    last_sec_sym: Option<u32>,
    exact_raw_or_name: HashMap<String, usize>,
    exact_norm_raw: HashMap<String, usize>,
    stripped_raw_or_name: HashMap<String, usize>,
    stripped_norm_raw: HashMap<String, usize>,
    lc_file_name: HashMap<String, usize>,
    lc_stripped_file_name: HashMap<String, usize>,
    norm_raw_ids: Vec<String>,
    siblings_by_stripped_raw: HashMap<String, Vec<usize>>,
    siblings_by_stripped_norm: HashMap<String, Vec<usize>>,
    siblings_by_lc_stripped_file: HashMap<String, Vec<usize>>,
}

impl SectionTargetIndex {
    pub(crate) fn build(section_data: &[SectionPackData]) -> Self {
        let mut idx = Self {
            section_count: section_data.len(),
            first_sec_sym: section_data.first().map(|s| s.sec_sym_id),
            last_sec_sym: section_data.last().map(|s| s.sec_sym_id),
            exact_raw_or_name: HashMap::with_capacity(section_data.len() * 2),
            exact_norm_raw: HashMap::with_capacity(section_data.len()),
            stripped_raw_or_name: HashMap::with_capacity(section_data.len() * 2),
            stripped_norm_raw: HashMap::with_capacity(section_data.len()),
            lc_file_name: HashMap::with_capacity(section_data.len()),
            lc_stripped_file_name: HashMap::with_capacity(section_data.len()),
            norm_raw_ids: Vec::with_capacity(section_data.len()),
            siblings_by_stripped_raw: HashMap::with_capacity(section_data.len()),
            siblings_by_stripped_norm: HashMap::with_capacity(section_data.len()),
            siblings_by_lc_stripped_file: HashMap::with_capacity(section_data.len()),
        };

        for (i, sec) in section_data.iter().enumerate() {
            let norm_raw = KfxPackager::normalize_ir_path(&sec.raw_id);
            let stripped_raw = strip_part_suffix(&sec.raw_id);
            let stripped_name = strip_part_suffix(&sec.name);
            let stripped_norm = strip_part_suffix(&norm_raw);

            idx.exact_raw_or_name.entry(sec.raw_id.clone()).or_insert(i);
            idx.exact_raw_or_name.entry(sec.name.clone()).or_insert(i);
            if !norm_raw.is_empty() {
                idx.exact_norm_raw.entry(norm_raw.clone()).or_insert(i);
            }

            idx.stripped_raw_or_name
                .entry(stripped_raw.to_string())
                .or_insert(i);
            idx.stripped_raw_or_name
                .entry(stripped_name.to_string())
                .or_insert(i);
            if !stripped_norm.is_empty() {
                idx.stripped_norm_raw
                    .entry(stripped_norm.to_string())
                    .or_insert(i);
            }

            idx.siblings_by_stripped_raw
                .entry(stripped_raw.to_string())
                .or_default()
                .push(i);
            idx.siblings_by_stripped_norm
                .entry(stripped_norm.to_string())
                .or_default()
                .push(i);

            if let Some(fname) = std::path::Path::new(&norm_raw)
                .file_name()
                .and_then(|n| n.to_str())
                && !fname.is_empty()
            {
                let lc_fname = fname.to_ascii_lowercase();
                let lc_stripped = strip_part_suffix(fname).to_ascii_lowercase();
                idx.lc_file_name.entry(lc_fname).or_insert(i);
                idx.lc_stripped_file_name
                    .entry(lc_stripped.clone())
                    .or_insert(i);
                idx.siblings_by_lc_stripped_file
                    .entry(lc_stripped)
                    .or_default()
                    .push(i);
            }

            idx.norm_raw_ids.push(norm_raw);
        }

        idx
    }

    pub(crate) fn matches(&self, section_data: &[SectionPackData]) -> bool {
        self.section_count == section_data.len()
            && self.first_sec_sym == section_data.first().map(|s| s.sec_sym_id)
            && self.last_sec_sym == section_data.last().map(|s| s.sec_sym_id)
    }

    #[inline]
    pub(crate) fn norm_raw_id(&self, idx: usize) -> &str {
        self.norm_raw_ids.get(idx).map(String::as_str).unwrap_or("")
    }

    pub(crate) fn sibling_indices_stripped(
        &self,
        stripped_raw: &str,
        stripped_norm: &str,
    ) -> (&[usize], &[usize]) {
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
}

#[inline]
fn min_opt(a: Option<usize>, b: Option<usize>) -> Option<usize> {
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (Some(x), None) | (None, Some(x)) => Some(x),
        (None, None) => None,
    }
}

/// Strips trailing `_p<digits>` fragmentation suffix added by `BookIR::fragment_large_sections`.
pub(crate) fn strip_part_suffix(s: &str) -> &str {
    if let Some((base, digits)) = s.rsplit_once("_p")
        && !base.is_empty()
        && !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit())
    {
        return base;
    }
    s
}

/// Allocates `base` if unoccupied in `symbols`, otherwise `"{base}_2"`, `"{base}_3"`, ...
fn allocate_preferred_symbol(symbols: &mut LocalSymbols, base: &str) -> u32 {
    if symbols.get_id(base).is_none() {
        return symbols.intern(base);
    }
    let mut suffix = 2usize;
    loop {
        let cand = format!("{}_{}", base, suffix);
        suffix += 1;
        if symbols.get_id(&cand).is_none() {
            break symbols.intern(&cand);
        }
    }
}

/// Resolution policy controlling fallback semantics for internal target resolution.
#[derive(Debug, Clone, Copy)]
pub(crate) enum TargetResolveMode<'a> {
    /// Existing TOC / page-list behavior: fall back to section 0 if target section is missing.
    NavigationFallbackFirstSection,
    /// Strict hyperlink resolution: when section part is empty (`#anchor`), resolve against
    /// `source_raw_id` (and its sibling `_p*` parts) before `global_anchor_targets`; never fall back to Cover.
    HyperlinkStrict { source_raw_id: &'a str },
}

impl<'a> KfxPackager<'a> {
    fn resolve_nav_target(
        &self,
        section_data: &[SectionPackData],
        raw_section: &str,
        raw_anchor: Option<&str>,
    ) -> Option<(u32, usize, usize)> {
        self.resolve_target_internal(
            section_data,
            raw_section,
            raw_anchor,
            TargetResolveMode::NavigationFallbackFirstSection,
        )
    }

    /// Resolves an internal section/anchor target to `(target_eid, target_pid, char_offset)`
    /// according to `mode`.
    pub(crate) fn resolve_target_internal(
        &self,
        section_data: &[SectionPackData],
        raw_target: &str,
        raw_anchor: Option<&str>,
        mode: TargetResolveMode<'_>,
    ) -> Option<(u32, usize, usize)> {
        if section_data.is_empty() {
            return None;
        }

        let (sec_part_raw, embedded_anchor) = match raw_target.split_once('#') {
            Some((s, a)) => (s, Some(a)),
            None => (raw_target, None),
        };
        let sec_part = sec_part_raw.trim();
        let eff_anchor = raw_anchor.or(embedded_anchor).and_then(|a| {
            let decoded = crate::util::decode_percent(a.trim().trim_start_matches('#'));
            let trimmed = decoded.trim().to_string();
            if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            }
        });

        let owned_index;
        let index: &SectionTargetIndex = if self.section_target_index.matches(section_data) {
            &self.section_target_index
        } else {
            owned_index = SectionTargetIndex::build(section_data);
            &owned_index
        };

        if sec_part.is_empty()
            && let TargetResolveMode::HyperlinkStrict { source_raw_id } = mode
        {
            let anchor = eff_anchor.as_ref()?;
            let norm_source = Self::normalize_ir_path(source_raw_id);
            if let Some(&target) = self
                .anchor_targets
                .get(&(source_raw_id.to_string(), anchor.clone()))
                .or_else(|| self.anchor_targets.get(&(norm_source, anchor.clone())))
            {
                return Some(target);
            }

            let base_sec = strip_part_suffix(source_raw_id);
            if let Some(siblings) = index.siblings_by_stripped_raw.get(base_sec) {
                for &idx in siblings {
                    let sec = &section_data[idx];
                    if let Some(&target) = self
                        .anchor_targets
                        .get(&(sec.raw_id.clone(), anchor.clone()))
                    {
                        return Some(target);
                    }
                }
            }

            return self.global_anchor_targets.get(anchor).copied();
        }

        let norm_sec = Self::normalize_ir_path(sec_part);
        let stripped_sec_part = strip_part_suffix(sec_part);
        let stripped_norm_sec = strip_part_suffix(&norm_sec);
        let sec_file = std::path::Path::new(&norm_sec)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        let stripped_sec_file = strip_part_suffix(sec_file);

        let matched_idx = min_opt(
            index.exact_raw_or_name.get(sec_part).copied(),
            (!norm_sec.is_empty())
                .then(|| index.exact_norm_raw.get(&norm_sec).copied())
                .flatten(),
        )
        .or_else(|| {
            min_opt(
                index.stripped_raw_or_name.get(stripped_sec_part).copied(),
                (!stripped_norm_sec.is_empty())
                    .then(|| index.stripped_norm_raw.get(stripped_norm_sec).copied())
                    .flatten(),
            )
        })
        .or_else(|| {
            if sec_file.is_empty() {
                None
            } else {
                index
                    .lc_file_name
                    .get(&sec_file.to_ascii_lowercase())
                    .copied()
                    .or_else(|| {
                        index
                            .lc_stripped_file_name
                            .get(&stripped_sec_file.to_ascii_lowercase())
                            .copied()
                    })
            }
        });
        let matched_sec = matched_idx.map(|i| &section_data[i]);

        if matches!(mode, TargetResolveMode::HyperlinkStrict { .. }) && matched_sec.is_none() {
            return None;
        }

        if let Some(ref anchor) = eff_anchor {
            if let Some(idx) = matched_idx
                && let Some(target) =
                    self.lookup_section_anchor(&section_data[idx], &index.norm_raw_ids[idx], anchor)
            {
                return Some(target);
            }

            if let Some(&target) = self
                .anchor_targets
                .get(&(sec_part.to_string(), anchor.clone()))
                .or_else(|| self.anchor_targets.get(&(norm_sec.clone(), anchor.clone())))
            {
                return Some(target);
            }

            let (list_a, list_b) =
                index.sibling_indices_stripped(stripped_sec_part, stripped_norm_sec);
            let mut ia = 0usize;
            let mut ib = 0usize;
            while ia < list_a.len() || ib < list_b.len() {
                let idx = match (list_a.get(ia).copied(), list_b.get(ib).copied()) {
                    (Some(a), Some(b)) if a < b => {
                        ia += 1;
                        a
                    }
                    (Some(a), Some(b)) if b < a => {
                        ib += 1;
                        b
                    }
                    (Some(a), Some(_)) => {
                        ia += 1;
                        ib += 1;
                        a
                    }
                    (Some(a), None) => {
                        ia += 1;
                        a
                    }
                    (None, Some(b)) => {
                        ib += 1;
                        b
                    }
                    (None, None) => break,
                };
                if let Some(target) =
                    self.lookup_section_anchor(&section_data[idx], &index.norm_raw_ids[idx], anchor)
                {
                    return Some(target);
                }
            }

            if !stripped_sec_file.is_empty()
                && let Some(siblings) = index
                    .siblings_by_lc_stripped_file
                    .get(&stripped_sec_file.to_ascii_lowercase())
            {
                for &idx in siblings {
                    if let Some(target) = self.lookup_section_anchor(
                        &section_data[idx],
                        &index.norm_raw_ids[idx],
                        anchor,
                    ) {
                        return Some(target);
                    }
                }
            }

            if let Some(&target) = self
                .anchor_targets
                .get(&("endnotes".to_string(), anchor.clone()))
            {
                return Some(target);
            }

            if matches!(mode, TargetResolveMode::NavigationFallbackFirstSection)
                && let Some(&target) = self.global_anchor_targets.get(anchor)
            {
                return Some(target);
            }
        }

        let fallback_sec = match mode {
            TargetResolveMode::HyperlinkStrict { .. } => matched_sec?,
            TargetResolveMode::NavigationFallbackFirstSection => {
                matched_sec.or_else(|| section_data.first())?
            }
        };
        let sec_start_pid = self
            .section_pid_starts
            .get(&fallback_sec.sec_sym_id)
            .copied()
            .unwrap_or(0);
        if let Some(&(first_eid, _)) = fallback_sec.block_info.first() {
            Some((first_eid, sec_start_pid + 1, 0))
        } else {
            Some((fallback_sec.sec_eid, sec_start_pid, 0))
        }
    }

    fn make_nav_unit(
        label: String,
        target_eid: u32,
        target_off: usize,
        landmark_type: Option<u32>,
        children: Vec<IonValue>,
    ) -> IonValue {
        let mut fields = Vec::with_capacity(4);
        if let Some(lm_sym) = landmark_type {
            fields.push((KfxSymbol::LandmarkType as u32, IonValue::Symbol(lm_sym)));
        }
        fields.push((
            KfxSymbol::Representation as u32,
            IonValue::Struct(vec![(KfxSymbol::Label as u32, IonValue::String(label))]),
        ));
        fields.push((
            KfxSymbol::TargetPosition as u32,
            IonValue::Struct(vec![
                (KfxSymbol::Id as u32, IonValue::Int(target_eid as i64)),
                (KfxSymbol::Offset as u32, IonValue::Int(target_off as i64)),
            ]),
        ));
        if !children.is_empty() {
            fields.push((KfxSymbol::Entries as u32, IonValue::List(children)));
        }
        IonValue::Annotated(
            vec![KfxSymbol::NavUnit as u32],
            Box::new(IonValue::Struct(fields)),
        )
    }

    fn emit_nav_container(
        &mut self,
        symbols: &mut LocalSymbols,
        base_name: &str,
        nav_type: u32,
        entries: Vec<IonValue>,
    ) -> u32 {
        let container_sym = allocate_preferred_symbol(symbols, base_name);
        let container_val = IonValue::Struct(vec![
            (KfxSymbol::NavType as u32, IonValue::Symbol(nav_type)),
            (
                KfxSymbol::NavContainerName as u32,
                IonValue::Symbol(container_sym),
            ),
            (KfxSymbol::Entries as u32, IonValue::List(entries)),
        ]);
        self.push_ion_entity(
            KfxSymbol::NavContainer as u32,
            container_sym,
            &container_val,
        );
        container_sym
    }

    fn build_toc_entries_recursive(
        &self,
        items: &[crate::ir::TocItem],
        section_data: &[SectionPackData],
        depth: usize,
    ) -> Vec<IonValue> {
        if depth > 64 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(items.len());
        for item in items {
            let Some((target_eid, _target_pid, target_off)) = self.resolve_nav_target(
                section_data,
                &item.target_section,
                item.target_anchor.as_deref(),
            ) else {
                continue;
            };
            let children = if item.children.is_empty() {
                Vec::new()
            } else {
                self.build_toc_entries_recursive(&item.children, section_data, depth + 1)
            };
            out.push(Self::make_nav_unit(
                item.title.clone(),
                target_eid,
                target_off,
                None,
                children,
            ));
        }
        out
    }

    pub(crate) fn build_navigation(
        &mut self,
        symbols: &mut LocalSymbols,
        section_data: &[SectionPackData],
    ) {
        let has_cover_resource = self.has_cover_resource();
        if section_data.is_empty()
            || (self.toc.is_empty()
                && self.page_list.is_empty()
                && self.book.landmarks.is_empty()
                && !has_cover_resource)
        {
            return;
        }

        let mut nav_container_syms = Vec::new();

        // 1. Primary TOC navigation container ($391) - Must be index 0 per Kindle Yellowjacket navigation spec
        if !self.toc.is_empty() {
            let entries = self.build_toc_entries_recursive(&self.toc, section_data, 0);
            if !entries.is_empty() {
                let sym =
                    self.emit_nav_container(symbols, "toc_nav", KfxSymbol::Toc as u32, entries);
                nav_container_syms.push(IonValue::Symbol(sym));
            }
        }

        // 2. Landmarks container ($236) - Emit real BookIR.landmarks mapped to verified Yellowjacket
        // landmark symbols (deduplicated by landmark symbol ID), falling back to synthetic
        // cover_page ($233) / index ($403) when no real landmarks resolve.
        fn map_landmark_symbol(raw_type: &str) -> Option<u32> {
            let sym = match raw_type.trim().to_ascii_lowercase().as_str() {
                "cover" | "cover-page" | "coverpage" => KfxSymbol::CoverPage,
                "toc" | "table-of-contents" => KfxSymbol::Toc,
                "srl" | "start" | "text" => KfxSymbol::Srl,
                "titlepage" | "title-page" => KfxSymbol::Titlepage,
                "acknowledgements" | "acknowledgments" => KfxSymbol::Acknowledgements,
                "preface" | "foreword" => KfxSymbol::Preface,
                "loi" | "list-of-illustrations" => KfxSymbol::Loi,
                "lot" | "list-of-tables" => KfxSymbol::Lot,
                "bibliography" => KfxSymbol::Bibliography,
                "index" => KfxSymbol::Index,
                "glossary" => KfxSymbol::Glossary,
                "frontmatter" => KfxSymbol::Frontmatter,
                "bodymatter" => KfxSymbol::Bodymatter,
                "backmatter" => KfxSymbol::Backmatter,
                "erl" | "end" => KfxSymbol::Erl,
                _ => return None,
            };
            Some(sym as u32)
        }

        let mut landmark_entries = Vec::new();
        let mut seen_landmark_syms = std::collections::HashSet::new();
        for lm in &self.book.landmarks {
            let Some(lm_sym) = map_landmark_symbol(&lm.landmark_type) else {
                continue;
            };
            if !seen_landmark_syms.insert(lm_sym) {
                continue;
            }
            let Some((target_eid, _target_pid, target_off)) = self.resolve_nav_target(
                section_data,
                &lm.target_section_id,
                lm.target_anchor.as_deref(),
            ) else {
                seen_landmark_syms.remove(&lm_sym);
                continue;
            };
            let label = if lm.title.trim().is_empty() {
                lm.landmark_type.clone()
            } else {
                lm.title.trim().to_string()
            };
            landmark_entries.push(Self::make_nav_unit(
                label,
                target_eid,
                target_off,
                Some(lm_sym),
                Vec::new(),
            ));
        }

        if landmark_entries.is_empty() {
            let sec_target = |s: &SectionPackData| {
                s.block_info
                    .first()
                    .map(|&(eid, _)| eid)
                    .unwrap_or(s.sec_eid)
            };
            if has_cover_resource && let Some(first_sec) = section_data.first() {
                landmark_entries.push(Self::make_nav_unit(
                    "Cover".to_string(),
                    sec_target(first_sec),
                    0,
                    Some(KfxSymbol::CoverPage as u32),
                    Vec::new(),
                ));
            }
            if let Some(index_sec) = section_data.iter().find(|s| {
                s.raw_id.eq_ignore_ascii_case("index")
                    || s.raw_id.to_ascii_lowercase().ends_with("/index")
            }) {
                landmark_entries.push(Self::make_nav_unit(
                    "Index".to_string(),
                    sec_target(index_sec),
                    0,
                    Some(KfxSymbol::Index as u32),
                    Vec::new(),
                ));
            }
        }

        if !landmark_entries.is_empty() {
            let sym = self.emit_nav_container(
                symbols,
                "landmarks_nav",
                KfxSymbol::Landmarks as u32,
                landmark_entries,
            );
            nav_container_syms.push(IonValue::Symbol(sym));
        }

        if !self.page_list.is_empty() {
            let page_entries: Vec<IonValue> = self
                .page_list
                .iter()
                .filter_map(|page| {
                    let (target_eid, _target_pid, target_off) = self.resolve_nav_target(
                        section_data,
                        &page.target_section,
                        page.target_anchor.as_deref(),
                    )?;
                    Some(Self::make_nav_unit(
                        page.page_number.clone(),
                        target_eid,
                        target_off,
                        None,
                        Vec::new(),
                    ))
                })
                .collect();

            if !page_entries.is_empty() {
                let sym = self.emit_nav_container(
                    symbols,
                    "page_list_nav",
                    KfxSymbol::PageList as u32,
                    page_entries,
                );
                nav_container_syms.push(IonValue::Symbol(sym));
            }
        }

        if nav_container_syms.is_empty() {
            return;
        }

        // Build book_navigation ($389) as singleton list of reading orders referencing container symbols
        let book_nav_val = IonValue::List(vec![IonValue::Struct(vec![
            (
                KfxSymbol::ReadingOrderName as u32,
                IonValue::Symbol(KfxSymbol::Default as u32),
            ),
            (
                KfxSymbol::NavContainers as u32,
                IonValue::List(nav_container_syms),
            ),
        ])]);
        self.push_ion_entity(
            KfxSymbol::BookNavigation as u32,
            SINGLETON_ID,
            &book_nav_val,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::BookIR;

    #[test]
    fn test_section_target_index_parity() {
        let section_data = vec![
            SectionPackData {
                raw_id: "OEBPS/Text/Ch1.xhtml_p1".to_string(),
                name: "sec_1".to_string(),
                sec_sym_id: 900,
                story_sym_id: 910,
                sec_eid: 1000,
                block_info: vec![(1001, 10)],
                outbound_anchors: Vec::new(),
                used_resources: Vec::new(),
            },
            SectionPackData {
                raw_id: "OEBPS/Text/Ch1.xhtml_p2".to_string(),
                name: "sec_2".to_string(),
                sec_sym_id: 901,
                story_sym_id: 911,
                sec_eid: 1010,
                block_info: vec![(1011, 10)],
                outbound_anchors: Vec::new(),
                used_resources: Vec::new(),
            },
            SectionPackData {
                raw_id: "OEBPS/Text/My%20Chapter.xhtml".to_string(),
                name: "OEBPS/Text/Ch1.xhtml_p1".to_string(), // collides intentionally to test first-index tie-breaking
                sec_sym_id: 902,
                story_sym_id: 912,
                sec_eid: 1020,
                block_info: vec![(1021, 5)],
                outbound_anchors: Vec::new(),
                used_resources: Vec::new(),
            },
        ];

        let book = BookIR::default();
        let mut packager = KfxPackager::new(&book, "EBOK");
        packager.section_pid_starts.insert(900, 0);
        packager.section_pid_starts.insert(901, 11);
        packager.section_pid_starts.insert(902, 22);
        packager.anchor_targets.insert(
            ("OEBPS/Text/Ch1.xhtml_p2".to_string(), "p2_a".to_string()),
            (1011, 12, 3),
        );
        packager.anchor_targets.insert(
            ("OEBPS/Text/My Chapter.xhtml".to_string(), "mc".to_string()),
            (1021, 23, 1),
        );
        packager
            .global_anchor_targets
            .insert("glob".to_string(), (1001, 1, 0));

        // Populate index once
        packager.section_target_index = SectionTargetIndex::build(&section_data);

        // Verify indexed lookups match expected targets & tie-breaking
        assert_eq!(
            packager.resolve_target_internal(
                &section_data,
                "OEBPS/Text/Ch1.xhtml_p1",
                None,
                TargetResolveMode::NavigationFallbackFirstSection
            ),
            Some((1001, 1, 0))
        );
        assert_eq!(
            packager.resolve_target_internal(
                &section_data,
                "OEBPS/Text/Ch1.xhtml#p2_a",
                None,
                TargetResolveMode::HyperlinkStrict {
                    source_raw_id: "OEBPS/Text/Ch1.xhtml_p1"
                }
            ),
            Some((1011, 12, 3))
        );
        assert_eq!(
            packager.resolve_target_internal(
                &section_data,
                "#p2_a",
                None,
                TargetResolveMode::HyperlinkStrict {
                    source_raw_id: "OEBPS/Text/Ch1.xhtml_p1"
                }
            ),
            Some((1011, 12, 3))
        );
        assert_eq!(
            packager.resolve_target_internal(
                &section_data,
                "my chapter.xhtml#mc",
                None,
                TargetResolveMode::HyperlinkStrict {
                    source_raw_id: "OEBPS/Text/Ch1.xhtml_p1"
                }
            ),
            Some((1021, 23, 1))
        );
        assert_eq!(
            packager.resolve_target_internal(
                &section_data,
                "missing.xhtml",
                None,
                TargetResolveMode::HyperlinkStrict {
                    source_raw_id: "OEBPS/Text/Ch1.xhtml_p1"
                }
            ),
            None
        );
    }
}
