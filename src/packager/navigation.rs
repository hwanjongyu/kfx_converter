//! Navigation container ($391) and book navigation ($389) entity generation for KFX.

use super::{KfxPackager, SINGLETON_ID, SectionPackData, symbols::LocalSymbols};
use crate::container::KfxEntity;
use crate::ion::{IonValue, IonWriter};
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
            if let Some(idx) = matched_idx {
                let sec = &section_data[idx];
                if let Some(&target) = self
                    .anchor_targets
                    .get(&(sec.raw_id.clone(), anchor.clone()))
                    .or_else(|| self.anchor_targets.get(&(sec.name.clone(), anchor.clone())))
                    .or_else(|| {
                        self.anchor_targets
                            .get(&(index.norm_raw_ids[idx].clone(), anchor.clone()))
                    })
                {
                    return Some(target);
                }
            }

            if let Some(&target) = self
                .anchor_targets
                .get(&(sec_part.to_string(), anchor.clone()))
                .or_else(|| self.anchor_targets.get(&(norm_sec.clone(), anchor.clone())))
            {
                return Some(target);
            }

            let list_a = index
                .siblings_by_stripped_raw
                .get(stripped_sec_part)
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            let list_b = if !stripped_norm_sec.is_empty() {
                index
                    .siblings_by_stripped_norm
                    .get(stripped_norm_sec)
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
            } else {
                &[]
            };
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
                let sec = &section_data[idx];
                if let Some(&target) = self
                    .anchor_targets
                    .get(&(sec.raw_id.clone(), anchor.clone()))
                    .or_else(|| self.anchor_targets.get(&(sec.name.clone(), anchor.clone())))
                    .or_else(|| {
                        self.anchor_targets
                            .get(&(index.norm_raw_ids[idx].clone(), anchor.clone()))
                    })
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
                    let sec = &section_data[idx];
                    if let Some(&target) = self
                        .anchor_targets
                        .get(&(sec.raw_id.clone(), anchor.clone()))
                        .or_else(|| self.anchor_targets.get(&(sec.name.clone(), anchor.clone())))
                        .or_else(|| {
                            self.anchor_targets
                                .get(&(index.norm_raw_ids[idx].clone(), anchor.clone()))
                        })
                    {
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

    #[allow(clippy::too_many_arguments)]
    fn build_toc_entries_recursive(
        &self,
        items: &[crate::ir::TocItem],
        section_data: &[SectionPackData],
        sym_nav_unit: u32,
        sym_representation: u32,
        sym_label: u32,
        sym_target_position: u32,
        sym_id: u32,
        sym_offset: u32,
        sym_entries: u32,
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

            let mut fields = vec![
                (
                    sym_representation,
                    IonValue::Struct(vec![(sym_label, IonValue::String(item.title.clone()))]),
                ),
                (
                    sym_target_position,
                    IonValue::Struct(vec![
                        (sym_id, IonValue::Int(target_eid as i64)),
                        (sym_offset, IonValue::Int(target_off as i64)),
                    ]),
                ),
            ];

            if !item.children.is_empty() {
                let child_entries = self.build_toc_entries_recursive(
                    &item.children,
                    section_data,
                    sym_nav_unit,
                    sym_representation,
                    sym_label,
                    sym_target_position,
                    sym_id,
                    sym_offset,
                    sym_entries,
                    depth + 1,
                );
                if !child_entries.is_empty() {
                    fields.push((sym_entries, IonValue::List(child_entries)));
                }
            }

            out.push(IonValue::Annotated(
                vec![sym_nav_unit],
                Box::new(IonValue::Struct(fields)),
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

        let sym_book_navigation = KfxSymbol::BookNavigation as u32;
        let sym_nav_container = KfxSymbol::NavContainer as u32;
        let sym_nav_unit = KfxSymbol::NavUnit as u32;
        let sym_toc = KfxSymbol::Toc as u32;
        let sym_page_list = KfxSymbol::PageList as u32;
        let sym_landmarks = KfxSymbol::Landmarks as u32;
        let sym_landmark_type = KfxSymbol::LandmarkType as u32;
        let sym_cover_page = KfxSymbol::CoverPage as u32;
        let sym_index = KfxSymbol::Index as u32;
        let sym_nav_type = KfxSymbol::NavType as u32;
        let sym_nav_container_name = KfxSymbol::NavContainerName as u32;
        let sym_nav_containers = KfxSymbol::NavContainers as u32;
        let sym_entries = KfxSymbol::Entries as u32;
        let sym_representation = KfxSymbol::Representation as u32;
        let sym_label = KfxSymbol::Label as u32;
        let sym_target_position = KfxSymbol::TargetPosition as u32;
        let sym_id = KfxSymbol::Id as u32;
        let sym_offset = KfxSymbol::Offset as u32;

        let sym_reading_order_name = KfxSymbol::ReadingOrderName as u32;
        let sym_default = KfxSymbol::Default as u32;

        let mut nav_container_syms = Vec::new();

        // 1. Primary TOC navigation container ($391) - Must be index 0 per Kindle Yellowjacket navigation spec
        if !self.toc.is_empty() {
            let entries = self.build_toc_entries_recursive(
                &self.toc,
                section_data,
                sym_nav_unit,
                sym_representation,
                sym_label,
                sym_target_position,
                sym_id,
                sym_offset,
                sym_entries,
                0,
            );

            if !entries.is_empty() {
                let container_sym = allocate_preferred_symbol(symbols, "toc_nav");
                let container_val = IonValue::Struct(vec![
                    (sym_nav_type, IonValue::Symbol(sym_toc)),
                    (sym_nav_container_name, IonValue::Symbol(container_sym)),
                    (sym_entries, IonValue::List(entries)),
                ]);

                let mut container_writer = IonWriter::new();
                container_writer.write_bvm();
                container_writer.write_value(&container_val);
                self.entities.push(KfxEntity {
                    entity_id: container_sym,
                    chunk_type: sym_nav_container,
                    data: container_writer.into_bytes(),
                });
                nav_container_syms.push(IonValue::Symbol(container_sym));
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
            landmark_entries.push(IonValue::Annotated(
                vec![sym_nav_unit],
                Box::new(IonValue::Struct(vec![
                    (sym_landmark_type, IonValue::Symbol(lm_sym)),
                    (
                        sym_representation,
                        IonValue::Struct(vec![(sym_label, IonValue::String(label))]),
                    ),
                    (
                        sym_target_position,
                        IonValue::Struct(vec![
                            (sym_id, IonValue::Int(target_eid as i64)),
                            (sym_offset, IonValue::Int(target_off as i64)),
                        ]),
                    ),
                ])),
            ));
        }

        if landmark_entries.is_empty() {
            if has_cover_resource && let Some(first_sec) = section_data.first() {
                let target_pos = first_sec
                    .block_info
                    .first()
                    .map(|&(eid, _)| eid)
                    .unwrap_or(first_sec.sec_eid);

                landmark_entries.push(IonValue::Annotated(
                    vec![sym_nav_unit],
                    Box::new(IonValue::Struct(vec![
                        (sym_landmark_type, IonValue::Symbol(sym_cover_page)),
                        (
                            sym_representation,
                            IonValue::Struct(vec![(
                                sym_label,
                                IonValue::String("Cover".to_string()),
                            )]),
                        ),
                        (
                            sym_target_position,
                            IonValue::Struct(vec![
                                (sym_id, IonValue::Int(target_pos as i64)),
                                (sym_offset, IonValue::Int(0)),
                            ]),
                        ),
                    ])),
                ));
            }

            if let Some(index_sec) = section_data.iter().find(|s| {
                s.raw_id.eq_ignore_ascii_case("index")
                    || s.raw_id.to_ascii_lowercase().ends_with("/index")
            }) {
                let target_pos = index_sec
                    .block_info
                    .first()
                    .map(|&(eid, _)| eid)
                    .unwrap_or(index_sec.sec_eid);
                landmark_entries.push(IonValue::Annotated(
                    vec![sym_nav_unit],
                    Box::new(IonValue::Struct(vec![
                        (sym_landmark_type, IonValue::Symbol(sym_index)),
                        (
                            sym_representation,
                            IonValue::Struct(vec![(
                                sym_label,
                                IonValue::String("Index".to_string()),
                            )]),
                        ),
                        (
                            sym_target_position,
                            IonValue::Struct(vec![
                                (sym_id, IonValue::Int(target_pos as i64)),
                                (sym_offset, IonValue::Int(0)),
                            ]),
                        ),
                    ])),
                ));
            }
        }

        if !landmark_entries.is_empty() {
            let landmarks_sym = allocate_preferred_symbol(symbols, "landmarks_nav");
            let landmarks_val = IonValue::Struct(vec![
                (sym_nav_type, IonValue::Symbol(sym_landmarks)),
                (sym_nav_container_name, IonValue::Symbol(landmarks_sym)),
                (sym_entries, IonValue::List(landmark_entries)),
            ]);

            let mut landmarks_writer = IonWriter::new();
            landmarks_writer.write_bvm();
            landmarks_writer.write_value(&landmarks_val);
            self.entities.push(KfxEntity {
                entity_id: landmarks_sym,
                chunk_type: sym_nav_container,
                data: landmarks_writer.into_bytes(),
            });
            nav_container_syms.push(IonValue::Symbol(landmarks_sym));
        }

        if !self.page_list.is_empty() {
            let mut page_entries = Vec::new();

            for page in &self.page_list {
                let Some((target_eid, _target_pid, target_off)) = self.resolve_nav_target(
                    section_data,
                    &page.target_section,
                    page.target_anchor.as_deref(),
                ) else {
                    continue;
                };

                let entry_val = IonValue::Annotated(
                    vec![sym_nav_unit],
                    Box::new(IonValue::Struct(vec![
                        (
                            sym_representation,
                            IonValue::Struct(vec![(
                                sym_label,
                                IonValue::String(page.page_number.clone()),
                            )]),
                        ),
                        (
                            sym_target_position,
                            IonValue::Struct(vec![
                                (sym_id, IonValue::Int(target_eid as i64)),
                                (sym_offset, IonValue::Int(target_off as i64)),
                            ]),
                        ),
                    ])),
                );
                page_entries.push(entry_val);
            }

            if !page_entries.is_empty() {
                let page_container_sym = allocate_preferred_symbol(symbols, "page_list_nav");
                let page_container_val = IonValue::Struct(vec![
                    (sym_nav_type, IonValue::Symbol(sym_page_list)),
                    (sym_nav_container_name, IonValue::Symbol(page_container_sym)),
                    (sym_entries, IonValue::List(page_entries)),
                ]);

                let mut page_writer = IonWriter::new();
                page_writer.write_bvm();
                page_writer.write_value(&page_container_val);
                self.entities.push(KfxEntity {
                    entity_id: page_container_sym,
                    chunk_type: sym_nav_container,
                    data: page_writer.into_bytes(),
                });
                nav_container_syms.push(IonValue::Symbol(page_container_sym));
            }
        }

        if nav_container_syms.is_empty() {
            return;
        }

        // Build book_navigation ($389) as singleton list of reading orders referencing container symbols
        let nav_order = IonValue::Struct(vec![
            (sym_reading_order_name, IonValue::Symbol(sym_default)),
            (sym_nav_containers, IonValue::List(nav_container_syms)),
        ]);
        let book_nav_val = IonValue::List(vec![nav_order]);

        let mut nav_writer = IonWriter::new();
        nav_writer.write_bvm();
        nav_writer.write_value(&book_nav_val);
        self.entities.push(KfxEntity {
            entity_id: SINGLETON_ID,
            chunk_type: sym_book_navigation,
            data: nav_writer.into_bytes(),
        });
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
