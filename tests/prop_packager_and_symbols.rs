//! Property-based and exhaustive tests for symbols, ID helpers, cover key matching,
//! and `KfxPreflightValidator` soundness.
//!
//! Covers invariants `KFX-1`, `KFX-2`, `KFX-9`, `KFX-12`, and cover boundary matching (`992b0cb`).

use kfx_converter::container::{KfxContainer, KfxEntity};
use kfx_converter::ion::{IonReader, IonValue, IonWriter};
use kfx_converter::ir::{Block, BookIR, LandmarkItem, ResourceAsset, Section, TextSpan};
use kfx_converter::packager::KfxPackager;
use kfx_converter::packager::symbols::{
    AMAZON_YJ_SYMBOLS_MAX_ID, FIRST_LOCAL_SYMBOL_ID, LocalSymbols, SINGLETON_ID, generate_book_id,
    generate_container_id, generate_content_id, resolve_asin,
};
use kfx_converter::symbols::{
    KFX_SYMBOL_TABLE, KfxSymbol, SYM_CONTAINER_ENTITY_MAP, SYM_SECTION_POSITION_ID_MAP, SYM_STYLE,
    SYM_YJ_LOCATION_PID_MAP, symbol_id, symbol_name,
};
use kfx_converter::validator::KfxPreflightValidator;
use proptest::prelude::*;
use std::collections::HashSet;
use std::io::Cursor;

fn build_minimal_book(body_text: &str) -> BookIR {
    let mut book = BookIR::default();
    book.metadata.title = "Validator Property Book".to_string();
    book.metadata.creators = vec!["Tester".to_string()];
    book.metadata.language = "en".to_string();
    book.sections.push(Section {
        id: "sec1".to_string(),
        title: "Chapter 1".to_string(),
        blocks: vec![Block::Paragraph {
            id: "p1".to_string(),
            spans: vec![TextSpan {
                text: body_text.to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            }],
            style: None,
        }],
        linear: true,
    });
    book
}

fn decode_local_symbols(raw_kfx: &[u8]) -> LocalSymbols {
    let container = KfxContainer::from_bytes(raw_kfx).expect("KfxContainer::from_bytes");
    let ci_start = container.header.info_offset as usize;
    let ci_end = ci_start + container.header.info_length as usize;
    let ci_vals = IonReader::new(&raw_kfx[ci_start..ci_end])
        .decode_all()
        .expect("decode ContainerInfo");
    let mut local_symbols = LocalSymbols::new();
    if let IonValue::Struct(ci_fields) = &ci_vals[0] {
        let doc_off = ci_fields
            .iter()
            .find(|(k, _)| *k == KfxSymbol::Bcdocsymboloffset as u32)
            .and_then(|(_, v)| match v {
                IonValue::Int(n) => Some(*n as usize),
                _ => None,
            })
            .expect("bcDocSymbolOffset");
        let doc_len = ci_fields
            .iter()
            .find(|(k, _)| *k == KfxSymbol::Bcdocsymbollength as u32)
            .and_then(|(_, v)| match v {
                IonValue::Int(n) => Some(*n as usize),
                _ => None,
            })
            .expect("bcDocSymbolLength");
        let doc_vals = IonReader::new(&raw_kfx[doc_off..doc_off + doc_len])
            .decode_all()
            .expect("decode $ion_symbol_table");
        let sym_struct = match &doc_vals[0] {
            IonValue::Annotated(_, inner) => inner.as_ref(),
            other => other,
        };
        if let IonValue::Struct(st_fields) = sym_struct
            && let Some((_, IonValue::List(syms))) = st_fields.iter().find(|(k, _)| *k == 7)
        {
            for sym in syms {
                if let IonValue::String(name) = sym {
                    local_symbols.intern(name);
                }
            }
        }
    }
    local_symbols
}

fn encode_ion_val(val: &IonValue) -> Vec<u8> {
    let mut w = IonWriter::new();
    w.write_bvm();
    w.write_value(val);
    w.into_bytes()
}

// INV: KFX-1, commit 746e6bd
#[test]
fn test_kfx_symbol_table_integrity_exhaustive() {
    assert_eq!(SINGLETON_ID, 348);
    assert_eq!(AMAZON_YJ_SYMBOLS_MAX_ID, 851);
    assert_eq!(FIRST_LOCAL_SYMBOL_ID, 852);
    const { assert!(SINGLETON_ID < FIRST_LOCAL_SYMBOL_ID) };
    assert_eq!(KFX_SYMBOL_TABLE.len(), 852);

    let mut seen_names = HashSet::with_capacity(KFX_SYMBOL_TABLE.len());
    for id in 0u32..=AMAZON_YJ_SYMBOLS_MAX_ID {
        let name = symbol_name(u64::from(id)).expect("symbol_name must exist for 0..=851");
        assert!(seen_names.insert(name), "duplicate name '{name}' at {id}");
        assert_eq!(symbol_id(name), Some(id));
    }
    assert_eq!(symbol_name(u64::from(FIRST_LOCAL_SYMBOL_ID)), None);
}

// INV: KFX-12, commit 58fd439
#[test]
fn test_validator_rejects_deeply_nested_input_without_stack_overflow() {
    let mut val = IonValue::Null;
    for _ in 0..=KfxPreflightValidator::MAX_VALIDATOR_DEPTH {
        val = IonValue::List(vec![val]);
    }
    let data = encode_ion_val(&val);
    let entities = vec![KfxEntity {
        entity_id: SINGLETON_ID,
        chunk_type: 260,
        data,
    }];
    let validator = KfxPreflightValidator::new(&entities, None);
    assert!(validator.validate().is_err());
}

proptest! {
    // INV: KFX-2, commit b1b2cd2
    #[test]
    fn prop_local_symbols_intern_injective_and_deterministic(
        names in prop::collection::vec("[a-zA-Z0-9_/-]{1,24}", 0..=64)
    ) {
        let mut syms = LocalSymbols::new();
        let mut expected_next = FIRST_LOCAL_SYMBOL_ID;
        let mut seen = std::collections::HashMap::new();
        for name in &names {
            let id = syms.intern(name);
            if let Some(&prev_id) = seen.get(name) {
                prop_assert_eq!(id, prev_id);
            } else {
                prop_assert_eq!(id, expected_next);
                seen.insert(name.clone(), id);
                expected_next += 1;
            }
            prop_assert_eq!(syms.get_id(name), Some(id));
            prop_assert_eq!(syms.names.len(), seen.len());
        }
        // Re-interning preserves all IDs and does not grow table.
        let len_before = syms.names.len();
        for (name, &prev_id) in &seen {
            prop_assert_eq!(syms.intern(name), prev_id);
        }
        prop_assert_eq!(syms.names.len(), len_before);
    }

    // INV: KFX-9, commit 55507b4
    #[test]
    fn prop_deterministic_id_helpers(seed in ".{0,64}", ident in ".{0,64}") {
        let c1 = generate_container_id(&seed);
        let c2 = generate_container_id(&seed);
        prop_assert_eq!(&c1, &c2);
        prop_assert!(c1.starts_with("CR!"));
        prop_assert_eq!(c1.len(), 31);
        prop_assert!(c1.is_ascii());

        let cid1 = generate_content_id(&seed);
        let cid2 = generate_content_id(&seed);
        prop_assert_eq!(&cid1, &cid2);
        prop_assert_eq!(cid1.len(), 32);
        prop_assert!(cid1.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase()));

        let b1 = generate_book_id(&seed);
        let b2 = generate_book_id(&seed);
        prop_assert_eq!(&b1, &b2);
        prop_assert_eq!(b1.len(), 23);
        prop_assert!(b1.is_ascii());

        let a1 = resolve_asin(&ident, &cid1);
        let a2 = resolve_asin(&ident, &cid1);
        prop_assert_eq!(&a1, &a2);
        prop_assert!(!a1.is_empty());
        prop_assert!(a1.is_ascii());
    }

    // INV: KFX-9, commit 55507b4
    #[test]
    fn prop_resolve_asin_preserves_valid_b_plus_9(
        tail in "[0-9A-Za-z]{9}",
        lower_b in any::<bool>(),
    ) {
        let asin = format!("{}{tail}", if lower_b { 'b' } else { 'B' });
        let resolved = resolve_asin(&asin, "0123456789ABCDEF0123456789ABCDEF");
        prop_assert_eq!(resolved, asin.to_ascii_uppercase());
    }

    // INV: commit 992b0cb (cover/resource key exact path-boundary matching)
    #[test]
    fn prop_cover_resource_key_exact_boundary_matching(
        prefix in "[a-z]{1,6}",
        ws in "[ \t\r\n]{0,4}",
    ) {
        let mut book = BookIR::default();
        // Whitespace-only cover ID resolves to None when there are no resources.
        book.metadata.cover_image_id = Some(ws);
        prop_assert_eq!(book.resolve_cover_resource_id(), None);

        // Decoy resource shares suffix "cover.jpg" WITHOUT a '/' boundary.
        let decoy = format!("{prefix}cover.jpg");
        book.resources.insert(
            decoy.clone(),
            ResourceAsset {
                id: decoy,
                mime_type: "image/jpeg".to_string(),
                data: b"\xFF\xD8\xFF\xE0mock".to_vec(),
            },
        );
        // Searching for "cover.jpg" must NOT match "{prefix}cover.jpg".
        prop_assert_eq!(book.resolve_resource_key("cover.jpg"), None);

        // Adding a true path-bounded key "images/cover.jpg" must match deterministically.
        let real = "images/cover.jpg".to_string();
        book.resources.insert(
            real.clone(),
            ResourceAsset {
                id: real.clone(),
                mime_type: "image/jpeg".to_string(),
                data: b"\xFF\xD8\xFF\xE0mock".to_vec(),
            },
        );
        prop_assert_eq!(book.resolve_resource_key("cover.jpg"), Some(real));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    // INV: KFX-12, commits 58fd439, 6c12ee3, 17d4bf7, 67248ee
    #[test]
    fn prop_validator_catches_entity_mutations(
        mutation in 0u8..=4,
        word in "[a-z]{4,16}",
    ) {
        let book = build_minimal_book(&format!("Hello {word} world."));
        let mut packager = KfxPackager::new(&book, "EBOK");
        let mut buf = Cursor::new(Vec::new());
        packager.package(&mut buf).expect("valid package");
        let raw = buf.into_inner();
        let local_syms = decode_local_symbols(&raw);

        // Baseline must pass full container validation.
        prop_assert!(KfxPreflightValidator::new(&packager.entities, Some(&local_syms)).validate_container().is_ok());

        let mut mutated = packager.entities.clone();
        match mutation {
            0 => {
                // Delete a required style ($157) entity -> missing reference.
                if let Some(pos) = mutated.iter().position(|e| e.chunk_type == SYM_STYLE) {
                    mutated.remove(pos);
                }
            }
            1 => {
                // Delete $419 container_entity_map.
                if let Some(pos) = mutated.iter().position(|e| e.chunk_type == SYM_CONTAINER_ENTITY_MAP) {
                    mutated.remove(pos);
                }
            }
            2 => {
                // Corrupt $157 style_name ($173) so it != entity_id.
                if let Some(style_ent) = mutated.iter_mut().find(|e| e.chunk_type == SYM_STYLE) {
                    let decoded = IonReader::new(&style_ent.data).decode_value().unwrap();
                    if let IonValue::Struct(mut fields) = decoded {
                        let style_name_sid = KfxSymbol::StyleName as u32;
                        for (k, v) in &mut fields {
                            if *k == style_name_sid {
                                *v = IonValue::Symbol(style_ent.entity_id + 999);
                            }
                        }
                        style_ent.data = encode_ion_val(&IonValue::Struct(fields));
                    }
                }
            }
            3 => {
                // Inject an orphan $609 section_position_id_map entity.
                mutated.push(KfxEntity {
                    entity_id: 49_000,
                    chunk_type: SYM_SECTION_POSITION_ID_MAP,
                    data: encode_ion_val(&IonValue::Struct(vec![])),
                });
            }
            _ => {
                // Corrupt $621 yj.location_pid_map by clearing its list so it disagrees with $550.
                if let Some(ent) = mutated.iter_mut().find(|e| e.chunk_type == SYM_YJ_LOCATION_PID_MAP) {
                    ent.data = encode_ion_val(&IonValue::List(vec![]));
                }
            }
        }
        let res = KfxPreflightValidator::new(&mutated, Some(&local_syms)).validate_container();
        prop_assert!(res.is_err(), "mutation {mutation} should fail KfxPreflightValidator");
    }

    // INV: M1/M2/M4 i18n metadata, landmarks, lowercase, dark-mode-safe color, and break-inside: avoid
    // always produce a valid KFX container passing KfxPreflightValidator::validate_container().
    #[test]
    fn prop_m4_i18n_landmarks_and_m2_styles_pass_preflight(
        writing_mode in prop_oneof![
            Just(None),
            Just(Some("horizontal-tb")),
            Just(Some("vertical-rl")),
            Just(Some("vertical-lr")),
        ],
        direction in prop_oneof![Just(None), Just(Some("ltr")), Just(Some("rtl"))],
        ppd in prop_oneof![Just(None), Just(Some("ltr")), Just(Some("rtl"))],
        lm_types in prop::collection::vec(
            prop_oneof![
                Just("bodymatter"),
                Just("toc"),
                Just("cover"),
                Just("index"),
                Just("glossary"),
                Just("bibliography"),
            ],
            0..=4,
        ),
        use_lowercase in any::<bool>(),
        use_break_inside in any::<bool>(),
        color_hex in prop_oneof![Just("0044aa"), Just("880000"), Just("116633")],
    ) {
        let mut book = BookIR::default();
        book.metadata.title = "M4 I18n Style Book".to_string();
        book.metadata.creators = vec!["Tester".to_string()];
        book.metadata.language = match (writing_mode, direction) {
            (Some("vertical-rl") | Some("vertical-lr"), _) => "ja",
            (_, Some("rtl")) => "ar",
            _ => "en",
        }
        .to_string();
        book.metadata.writing_mode = writing_mode.map(str::to_string);
        book.metadata.direction = direction.map(str::to_string);
        book.metadata.page_progression_direction = ppd.map(str::to_string);

        let mut span_tokens = vec![format!("color__{color_hex}")];
        if use_lowercase {
            span_tokens.push("lowercase".to_string());
        }
        let block_style = use_break_inside.then(|| "break_inside_avoid".to_string());
        book.sections.push(Section {
            id: "sec1".to_string(),
            title: "Chapter 1".to_string(),
            blocks: vec![Block::Paragraph {
                id: "p1".to_string(),
                spans: vec![TextSpan {
                    text: "Sample Text Content".to_string(),
                    style: Some(span_tokens.join(" ")),
                    anchor_id: None,
                    href: None,
                    ruby: None,
                }],
                style: block_style,
            }],
            linear: true,
        });
        book.landmarks = lm_types
            .into_iter()
            .enumerate()
            .map(|(i, lm_type)| LandmarkItem {
                landmark_type: lm_type.to_string(),
                title: format!("Landmark {i}"),
                target_section_id: "sec1".to_string(),
                target_anchor: Some("p1".to_string()),
            })
            .collect();

        let mut packager = KfxPackager::new(&book, "EBOK");
        let mut buf = Cursor::new(Vec::new());
        packager.package(&mut buf).expect("valid M4 package");
        let raw = buf.into_inner();
        let local_syms = decode_local_symbols(&raw);
        let validated =
            KfxPreflightValidator::new(&packager.entities, Some(&local_syms)).validate_container();
        prop_assert!(validated.is_ok(), "preflight failed: {validated:?}");
    }
}
