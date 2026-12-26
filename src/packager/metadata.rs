//! Book metadata ($490), format capabilities ($593), content features ($585),
//! reading orders ($258), and document data ($538) entity generation for KFX.

use super::{
    FIRST_LOCAL_SYMBOL_ID, KfxPackager, SINGLETON_ID, SectionPackData, symbols::LocalSymbols,
};
use crate::ion::{IonValue, IonWriter};
use crate::symbols::*;

fn kv_str(key: &str, val: impl Into<String>) -> IonValue {
    IonValue::Struct(vec![
        (KfxSymbol::Key as u32, IonValue::String(key.to_string())),
        (KfxSymbol::Value as u32, IonValue::String(val.into())),
    ])
}

fn kv_bool(key: &str, val: bool) -> IonValue {
    IonValue::Struct(vec![
        (KfxSymbol::Key as u32, IonValue::String(key.to_string())),
        (KfxSymbol::Value as u32, IonValue::Bool(val)),
    ])
}

fn make_feature(ns: &str, key: &str, major: i64, minor: i64) -> IonValue {
    IonValue::Struct(vec![
        (
            KfxSymbol::Namespace as u32,
            IonValue::String(ns.to_string()),
        ),
        (KfxSymbol::Key as u32, IonValue::String(key.to_string())),
        (
            KfxSymbol::VersionInfo as u32,
            IonValue::Struct(vec![(
                KfxSymbol::Version as u32,
                IonValue::Struct(vec![
                    (KfxSymbol::MajorVersion as u32, IonValue::Int(major)),
                    (KfxSymbol::MinorVersion as u32, IonValue::Int(minor)),
                ]),
            )]),
        ),
    ])
}

fn make_reading_order(section_data: &[SectionPackData]) -> IonValue {
    let section_sym_vals = section_data
        .iter()
        .map(|s| IonValue::Symbol(s.sec_sym_id))
        .collect();
    IonValue::Struct(vec![
        (
            KfxSymbol::ReadingOrderName as u32,
            IonValue::Symbol(KfxSymbol::Default as u32),
        ),
        (KfxSymbol::Sections as u32, IonValue::List(section_sym_vals)),
    ])
}

/// Iteratively checks whether decoded storyline Ion values contain any native
/// `$278 table` or `$279 table_row` structure (`$159 type: $278 | $279`).
fn storyline_contains_native_table(
    values: &[IonValue],
    sym_type: u32,
    sym_table: u32,
    sym_table_row: u32,
) -> bool {
    let mut stack: Vec<&IonValue> = values.iter().collect();
    while let Some(val) = stack.pop() {
        match val {
            IonValue::Struct(fields) => {
                for (k, v) in fields {
                    if *k == sym_type
                        && matches!(
                            v,
                            IonValue::Symbol(s) if *s == sym_table || *s == sym_table_row
                        )
                    {
                        return true;
                    }
                    stack.push(v);
                }
            }
            IonValue::List(items) => {
                stack.extend(items.iter());
            }
            IonValue::Annotated(_, inner) => {
                stack.push(inner.as_ref());
            }
            _ => {}
        }
    }
    false
}

impl<'a> KfxPackager<'a> {
    pub(crate) fn build_format_capabilities(&self) -> Vec<u8> {
        let sym_fcap = SYM_FORMAT_CAPABILITIES; // 593
        let sym_key = KfxSymbol::Key as u32;
        let sym_version = KfxSymbol::Version as u32;

        let caps = IonValue::List(vec![
            IonValue::Struct(vec![
                (sym_key, IonValue::String("kfxgen.textBlock".to_string())),
                (sym_version, IonValue::Int(1)),
            ]),
            IonValue::Struct(vec![
                (sym_key, IonValue::String("kfxgen.positionMaps".to_string())),
                (sym_version, IonValue::Int(2)),
            ]),
        ]);

        let annotated_caps = IonValue::Annotated(vec![sym_fcap], Box::new(caps));
        let mut writer = IonWriter::new();
        writer.write_bvm();
        writer.write_value(&annotated_caps);
        writer.into_bytes()
    }

    pub(crate) fn build_content_features(&mut self, section_data: &[SectionPackData]) {
        const YJ_NS: &str = "com.amazon.yjconversion";
        let mut feature_list = vec![
            make_feature("SDK.Marker", "CanonicalFormat", 2, 0),
            make_feature(YJ_NS, "reflow-style", 6, 0),
        ];

        // 1. reflow-section-size: Required by Kindle when section PID count exceeds 65536
        let max_section_pids = section_data
            .iter()
            .map(|s| {
                1 + s
                    .block_info
                    .iter()
                    .map(|(_, len)| (*len).max(1))
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0);

        if max_section_pids > 65536 {
            let size = (((max_section_pids - 65536) / 16384) + 2).min(256) as i64;
            feature_list.push(make_feature(YJ_NS, "reflow-section-size", size, 0));
        }

        // 2. yj_jpg_rst_marker_present: Required when emitted JPEG images ($417) have restart markers.
        // Falls back to raw resources only if build_content_features is invoked standalone before build_resources.
        let sym_raw_media = KfxSymbol::Bcrawmedia as u32;
        let has_rst = |data: &[u8]| {
            data.windows(2)
                .any(|w| w[0] == 0xff && (0xd0..=0xd7).contains(&w[1]))
        };
        let has_emitted_417 = self.entities.iter().any(|e| e.chunk_type == sym_raw_media);
        let has_rst_marker = if has_emitted_417 {
            self.entities.iter().any(|e| {
                e.chunk_type == sym_raw_media
                    && e.data.starts_with(b"\xFF\xD8\xFF")
                    && has_rst(&e.data)
            })
        } else {
            self.book
                .resources
                .values()
                .any(|res| res.mime_type.starts_with("image/jpeg") && has_rst(&res.data))
        };
        if has_rst_marker {
            feature_list.push(make_feature(YJ_NS, "yj_jpg_rst_marker_present", 1, 0));
        }

        // 3. yj_table and yj_table_viewer: Required ONLY when native $278/$279 table structures
        // are actually emitted (flattened $269 text tables must not trigger yj_table negotiation).
        let sym_table = KfxSymbol::Table as u32;
        let sym_table_row = KfxSymbol::TableRow as u32;
        let sym_type = KfxSymbol::Type as u32;
        let has_native_tables = self.has_native_tables
            || self.entities.iter().any(|e| {
                e.chunk_type == sym_table
                    || e.chunk_type == sym_table_row
                    || (section_data.is_empty()
                        && e.chunk_type == SYM_STORYLINE
                        && crate::ion::IonReader::new(&e.data)
                            .decode_all()
                            .is_ok_and(|vals| {
                                storyline_contains_native_table(
                                    &vals,
                                    sym_type,
                                    sym_table,
                                    sym_table_row,
                                )
                            }))
            });
        if has_native_tables {
            feature_list.push(make_feature(YJ_NS, "yj_table", 7, 0));
            feature_list.push(make_feature(YJ_NS, "yj_table_viewer", 2, 0));
        }

        let features = IonValue::Struct(vec![(
            KfxSymbol::Features as u32,
            IonValue::List(feature_list),
        )]);
        self.push_ion_entity(SYM_CONTENT_FEATURES, SINGLETON_ID, &features);
    }

    pub(crate) fn resolve_cover_resource_id(&self) -> Option<String> {
        self.book.resolve_cover_resource_id()
    }

    pub(crate) fn has_cover_resource(&self) -> bool {
        self.resolve_cover_resource_id().is_some_and(|id| {
            self.book
                .resources
                .get(&id)
                .is_some_and(crate::ir::ResourceAsset::is_supported_raster_image)
        })
    }

    pub(crate) fn normalize_bcp47_tag(raw: &str) -> String {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return "en".to_string();
        }
        let parts: Vec<&str> = trimmed
            .split(['-', '_'])
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            return "en".to_string();
        }
        let mut normalized = Vec::with_capacity(parts.len());
        let first_lower = parts[0].to_ascii_lowercase();
        let is_private_or_grandfathered = first_lower == "x" || first_lower == "i";
        normalized.push(first_lower);

        for sub in &parts[1..] {
            if is_private_or_grandfathered {
                normalized.push(sub.to_ascii_lowercase());
            } else if sub.len() == 4 && sub.bytes().all(|b| b.is_ascii_alphabetic()) {
                let mut chars = sub.chars();
                let mut s = String::with_capacity(4);
                if let Some(c) = chars.next() {
                    s.push(c.to_ascii_uppercase());
                }
                for c in chars {
                    s.push(c.to_ascii_lowercase());
                }
                normalized.push(s);
            } else if (sub.len() == 2 && sub.bytes().all(|b| b.is_ascii_alphabetic()))
                || (sub.len() == 3 && sub.bytes().all(|b| b.is_ascii_digit()))
            {
                normalized.push(sub.to_ascii_uppercase());
            } else {
                normalized.push(sub.to_ascii_lowercase());
            }
        }
        normalized.join("-")
    }

    /// Normalizes a language tag for KFX `$490 book_metadata` (`kindle_title_metadata`).
    ///
    /// Kindle OS `KPPMainApp` queries `/mnt/us/system/kll/kll.<$490 language>.en.klld` for
    /// Word Wise definitions, where only `kll.en.en.klld` exists on device; collapsing
    /// English subtags (`"en"`, `"eng"`) to `"en"` prevents missing-dictionary failures
    /// while preserving normalized BCP-47 tags for non-English languages.
    pub(crate) fn kindle_metadata_language(raw: &str) -> String {
        let bcp47 = Self::normalize_bcp47_tag(raw);
        let primary = bcp47.split('-').next().unwrap_or("");
        if matches!(primary, "en" | "eng") {
            "en".to_string()
        } else {
            bcp47
        }
    }

    pub(crate) fn extract_isbn(identifier: &str) -> Option<(String, bool)> {
        let trimmed = identifier.trim();
        let stripped = trimmed
            .strip_prefix("urn:isbn:")
            .or_else(|| trimmed.strip_prefix("URN:ISBN:"))
            .or_else(|| trimmed.strip_prefix("isbn:"))
            .or_else(|| trimmed.strip_prefix("ISBN:"))
            .unwrap_or(trimmed)
            .trim();
        let compact: String = stripped
            .chars()
            .filter(|c| !matches!(c, '-' | ' '))
            .map(|c| c.to_ascii_uppercase())
            .collect();
        let bytes = compact.as_bytes();
        if bytes.len() == 10
            && bytes[..9].iter().all(u8::is_ascii_digit)
            && (bytes[9].is_ascii_digit() || bytes[9] == b'X')
        {
            return Some((compact, false));
        }
        if bytes.len() == 13
            && (bytes.starts_with(b"978") || bytes.starts_with(b"979"))
            && bytes.iter().all(u8::is_ascii_digit)
        {
            return Some((compact, true));
        }
        None
    }

    pub(crate) fn build_book_metadata(&mut self) {
        let lang = Self::kindle_metadata_language(&self.book.metadata.language);
        let mut title_metadata = vec![kv_str("title", self.book.metadata.title.clone())];

        let mut emitted_author = false;
        for creator in &self.book.metadata.creators {
            let trimmed = creator.trim();
            if !trimmed.is_empty() {
                title_metadata.push(kv_str("author", trimmed));
                emitted_author = true;
            }
        }
        if !emitted_author {
            title_metadata.push(kv_str("author", ""));
        }

        title_metadata.extend([
            kv_str("language", lang),
            kv_str("cde_content_type", self.content_type.as_str()),
            kv_str("ASIN", self.asin.clone()),
            kv_str("content_id", self.content_id.clone()),
            kv_str("asset_id", self.container_id.clone()),
            kv_str("book_id", self.book_id.clone()),
            kv_bool("is_sample", false),
            kv_bool("override_kindle_font", false),
        ]);

        for (key, opt) in [
            ("description", self.book.metadata.description.as_deref()),
            ("publisher", self.book.metadata.publisher.as_deref()),
            ("issue_date", self.book.metadata.date.as_deref()),
        ] {
            if let Some(val) = opt.map(str::trim).filter(|s| !s.is_empty()) {
                title_metadata.push(kv_str(key, val));
            }
        }

        let ident = self.book.metadata.identifier.trim();
        if !ident.is_empty() {
            if let Some((isbn, is_isbn13)) = Self::extract_isbn(ident) {
                title_metadata.push(kv_str("ISBN", isbn.clone()));
                title_metadata.push(kv_str(if is_isbn13 { "ISBN-13" } else { "ISBN-10" }, isbn));
            } else {
                title_metadata.push(kv_str("identifier", ident));
            }
        }

        if self.has_cover_resource()
            && let Some(cover_id) = self.resolve_cover_resource_id()
        {
            let cover_sym_name = self
                .resource_symbols
                .get(&cover_id)
                .map(|alloc| alloc.res_sym_name.clone())
                .unwrap_or(cover_id);
            title_metadata.push(kv_str("cover_image", cover_sym_name));
        }

        const EBOOK_META: [(&str, &str); 6] = [
            ("book_type", "reflowable"),
            ("locations_match", "true"),
            ("is_dictionary", "false"),
            ("dictionary_lookup", "false"),
            ("selection", "enabled"),
            ("nested_span", "enabled"),
        ];
        const AUDIT_META: [(&str, &str); 2] = [
            ("file_creator", "YJConversionTools"),
            ("creator_version", "2.15.0"),
        ];

        let category = |name: &str, items: Vec<IonValue>| {
            IonValue::Struct(vec![
                (
                    KfxSymbol::Category as u32,
                    IonValue::String(name.to_string()),
                ),
                (KfxSymbol::Metadata as u32, IonValue::List(items)),
            ])
        };
        let static_kv = |pairs: &[(&str, &str)]| pairs.iter().map(|&(k, v)| kv_str(k, v)).collect();

        let categorised = IonValue::Struct(vec![(
            KfxSymbol::CategorisedMetadata as u32,
            IonValue::List(vec![
                category("kindle_title_metadata", title_metadata),
                category("kindle_ebook_metadata", static_kv(&EBOOK_META)),
                category("kindle_audit_metadata", static_kv(&AUDIT_META)),
            ]),
        )]);
        self.push_ion_entity(SYM_BOOK_METADATA, SINGLETON_ID, &categorised);
    }

    pub(crate) fn build_metadata(&mut self, section_data: &[SectionPackData]) {
        // In Yellowjacket specification, entity $258 (metadata) contains solely structural
        // reading_orders. Bibliographic data resides strictly in entity $490 (book_metadata).
        let meta = IonValue::Struct(vec![(
            KfxSymbol::ReadingOrders as u32,
            IonValue::List(vec![make_reading_order(section_data)]),
        )]);
        self.push_ion_entity(SYM_METADATA, SINGLETON_ID, &meta);
    }

    pub(crate) fn build_document_data(
        &mut self,
        section_data: &[SectionPackData],
        symbols: &LocalSymbols,
    ) {
        let sym_ltr = KfxSymbol::Ltr as u32;
        let sym_rtl = KfxSymbol::Rtl as u32;
        let sym_horiz_tb = KfxSymbol::HorizontalTb as u32;
        let sym_value = KfxSymbol::Value as u32;
        let sym_unit = KfxSymbol::Unit as u32;
        let sym_em = KfxSymbol::Em as u32;

        let resolved_writing_mode = match self
            .book
            .metadata
            .writing_mode
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("vertical-rl") => KfxSymbol::VerticalRl as u32,
            Some("vertical-lr") => KfxSymbol::VerticalLr as u32,
            _ => sym_horiz_tb,
        };
        let resolved_direction = match self
            .book
            .metadata
            .direction
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .as_deref()
        {
            Some("rtl") => sym_rtl,
            Some("ltr") => sym_ltr,
            _ if resolved_writing_mode == sym_horiz_tb
                && self
                    .book
                    .metadata
                    .page_progression_direction
                    .as_deref()
                    .is_some_and(|p| p.trim().eq_ignore_ascii_case("rtl")) =>
            {
                sym_rtl
            }
            _ => sym_ltr,
        };

        let em_dim = |val: &str| {
            IonValue::Struct(vec![
                (sym_value, IonValue::Decimal(val.to_string())),
                (sym_unit, IonValue::Symbol(sym_em)),
            ])
        };

        let max_sym = (FIRST_LOCAL_SYMBOL_ID + symbols.names.len() as u32).saturating_sub(1);
        let max_id = max_sym.max(self.next_eid.saturating_sub(1)) as i64;

        let mut doc_fields = vec![
            (
                KfxSymbol::Direction as u32,
                IonValue::Symbol(resolved_direction),
            ),
            (
                KfxSymbol::ColumnCount as u32,
                IonValue::Symbol(KfxSymbol::Auto as u32),
            ),
            (KfxSymbol::FontSize as u32, em_dim("1.0")),
            (
                KfxSymbol::WritingMode as u32,
                IonValue::Symbol(resolved_writing_mode),
            ),
            (
                KfxSymbol::Selection as u32,
                IonValue::Symbol(KfxSymbol::Enabled as u32),
            ),
            (KfxSymbol::MaxId as u32, IonValue::Int(max_id)),
            (KfxSymbol::LineHeight as u32, em_dim("1.2")),
            (
                KfxSymbol::FontFamily as u32,
                IonValue::String("serif".to_string()),
            ),
            (
                KfxSymbol::SpacingPercentBase as u32,
                IonValue::Symbol(KfxSymbol::Width as u32),
            ),
            (
                KfxSymbol::ReadingOrders as u32,
                IonValue::List(vec![make_reading_order(section_data)]),
            ),
        ];

        if let Some(ppd) = self.book.metadata.page_progression_direction.as_deref() {
            let dirs = match ppd.trim().to_ascii_lowercase().as_str() {
                "rtl" => Some((sym_rtl, KfxSymbol::BindingDirectionRight as u32)),
                "ltr" => Some((sym_ltr, KfxSymbol::BindingDirectionLeft as u32)),
                _ => None,
            };
            if let Some((prog, bind)) = dirs {
                doc_fields.push((
                    KfxSymbol::PageProgressionDirection as u32,
                    IonValue::Symbol(prog),
                ));
                doc_fields.push((KfxSymbol::BindingDirection as u32, IonValue::Symbol(bind)));
            }
        }

        self.push_ion_entity(
            SYM_DOCUMENT_DATA,
            SINGLETON_ID,
            &IonValue::Struct(doc_fields),
        );
    }
}
