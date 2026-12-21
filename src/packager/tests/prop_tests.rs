//! Property-based tests for packager internals (`is_reserved_packager_symbol`,
//! BCP-47 language normalization, `extract_isbn`, `strip_part_suffix`).
//!
//! Covers invariants `KFX-6`, `KFX-7`, `KFX-8`, `KFX-10`, and probes `KFX-GAP-1`.

use super::*;
use crate::ir::ResourceAsset;
use crate::packager::navigation::strip_part_suffix;
use crate::packager::resources::is_reserved_packager_symbol;
use proptest::prelude::*;
use std::collections::HashSet;

proptest! {
    // INV: KFX-6, commit b1b2cd2 (reserved packager symbol remap collision-freedom)
    #[test]
    fn prop_allocate_resource_symbols_collision_free(
        ids in prop::collection::btree_set(
            prop_oneof![
                Just("toc_nav".to_string()),
                Just("landmarks_nav".to_string()),
                Just("page_list_nav".to_string()),
                Just("style_1".to_string()),
                Just("c_1".to_string()),
                Just("story_1".to_string()),
                Just("resource/x".to_string()),
                Just("content_42".to_string()),
                Just("a_7".to_string()),
                Just("note_3".to_string()),
                Just("res_1".to_string()),
                "[a-z]{1,8}\\.jpg",
            ],
            1..=12
        )
    ) {
        let mut book = BookIR::default();
        for id in &ids {
            book.resources.insert(
                id.clone(),
                ResourceAsset {
                    id: id.clone(),
                    mime_type: "image/jpeg".to_string(),
                    data: b"\xFF\xD8\xFF\xE0mock".to_vec(),
                },
            );
        }
        let mut packager = KfxPackager::new(&book, "EBOK");
        let mut symbols = LocalSymbols::new();
        packager.allocate_resource_symbols(&mut symbols);

        let mut used_res_names = HashSet::new();
        let mut used_sids = HashSet::new();
        for sym in packager.resource_symbols.values() {
            prop_assert!(
                !is_reserved_packager_symbol(&sym.res_sym_name),
                "allocated reserved name {:?}",
                sym.res_sym_name
            );
            prop_assert!(
                used_res_names.insert(sym.res_sym_name.clone()),
                "duplicate res_sym_name {:?}",
                sym.res_sym_name
            );
            prop_assert!(
                used_sids.insert(sym.res_sym_id),
                "duplicate res_sym_id {}",
                sym.res_sym_id
            );
            prop_assert!(
                used_sids.insert(sym.raw_sym_id),
                "duplicate raw_sym_id {}",
                sym.raw_sym_id
            );
        }
    }

    // INV: KFX-7, commit 6fae29d (BCP-47 idempotence & English tag collapse)
    #[test]
    fn prop_normalize_bcp47_and_kindle_language(tag in ".{0,32}") {
        let norm1 = KfxPackager::normalize_bcp47_tag(&tag);
        let norm2 = KfxPackager::normalize_bcp47_tag(&norm1);
        prop_assert_eq!(&norm1, &norm2, "normalize_bcp47_tag must be idempotent");

        let kl = KfxPackager::kindle_metadata_language(&tag);
        let primary = norm1.split('-').next().unwrap_or("");
        if matches!(primary, "en" | "eng") {
            prop_assert_eq!(kl, "en");
        } else {
            prop_assert_eq!(kl, norm1);
        }
    }

    // INV: KFX-7, commit 6fae29d (targeted English subtag collapse)
    #[test]
    fn prop_kindle_metadata_language_collapses_english(
        primary in prop_oneof![Just("en"), Just("EN"), Just("En"), Just("eng"), Just("ENG")],
        sep in prop_oneof![Just("-"), Just("_")],
        region in "[a-zA-Z]{2}",
    ) {
        let tag = format!("{primary}{sep}{region}");
        prop_assert_eq!(KfxPackager::kindle_metadata_language(&tag), "en");
    }

    // INV: KFX-8, commit 40af9c8 (extract_isbn UTF-8 safety & format soundness)
    #[test]
    fn prop_extract_isbn_never_panics_and_format_sound(raw in ".{0,64}") {
        if let Some((digits, is_13)) = KfxPackager::extract_isbn(&raw) {
            if is_13 {
                prop_assert_eq!(digits.len(), 13);
                prop_assert!(digits.starts_with("978") || digits.starts_with("979"));
                prop_assert!(digits.bytes().all(|b| b.is_ascii_digit()));
            } else {
                prop_assert_eq!(digits.len(), 10);
                prop_assert!(digits.as_bytes()[..9].iter().all(u8::is_ascii_digit));
                let last = digits.as_bytes()[9];
                prop_assert!(last.is_ascii_digit() || last == b'X');
            }
        }
    }

    // INV: KFX-10, commit 746e6bd (strip_part_suffix safety & prefix property)
    #[test]
    fn prop_strip_part_suffix_prefix_and_semantics(
        base in "[a-z0-9_]{0,16}",
        suffix in prop_oneof![
            Just("".to_string()),
            (0u32..=999).prop_map(|n| format!("_p{n}")),
            Just("_part".to_string()),
            Just("_px".to_string()),
            Just("_p".to_string()),
        ],
    ) {
        let input = format!("{base}{suffix}");
        let stripped = strip_part_suffix(&input);
        prop_assert!(input.starts_with(stripped));

        // Compute the expected result against the full `input`, since `base` itself
        // may legitimately end in `_p<digits>` (e.g., `"__p0"` or stacked `"sec_p1_p2"`).
        let expected = match input.rsplit_once("_p") {
            Some((head, digits))
                if !head.is_empty()
                    && !digits.is_empty()
                    && digits.bytes().all(|b| b.is_ascii_digit()) =>
            {
                head
            }
            _ => input.as_str(),
        };
        prop_assert_eq!(stripped, expected);

        // If `stripped` does not itself end in `_p<digits>`, stripping again is a no-op (idempotent).
        if !matches!(
            stripped.rsplit_once("_p"),
            Some((head, digits))
                if !head.is_empty()
                    && !digits.is_empty()
                    && digits.bytes().all(|b| b.is_ascii_digit())
        ) {
            prop_assert_eq!(strip_part_suffix(stripped), stripped);
        }
    }
}

// INV: KFX-10, commit 746e6bd (explicit edge cases incl. stacked suffixes & "__p0")
#[test]
fn test_strip_part_suffix_edge_cases() {
    assert_eq!(strip_part_suffix("__p0"), "_");
    assert_eq!(strip_part_suffix("_p0"), "_p0");
    assert_eq!(strip_part_suffix("sec_p1"), "sec");
    assert_eq!(strip_part_suffix("sec_p1_p2"), "sec_p1");
    assert_eq!(strip_part_suffix(strip_part_suffix("sec_p1_p2")), "sec");
    assert_eq!(strip_part_suffix("sec_part"), "sec_part");
    assert_eq!(strip_part_suffix("sec_px"), "sec_px");
    assert_eq!(strip_part_suffix("sec_p"), "sec_p");
}

// INV: KFX-GAP-1, commit 40af9c8 (probe permissive checksum & ASCII-only separator stripping)
#[test]
fn probe_kfx_gap_1_extract_isbn_checksum_and_separators() {
    // Structurally valid but checksum-invalid ISBNs are currently accepted.
    assert_eq!(
        KfxPackager::extract_isbn("0000000000"),
        Some(("0000000000".to_string(), false))
    );
    assert_eq!(
        KfxPackager::extract_isbn("9780000000000"),
        Some(("9780000000000".to_string(), true))
    );
    // Only ASCII '-' and ' ' are stripped (not NBSP, tab, or en-dash).
    assert_eq!(KfxPackager::extract_isbn("978\u{00A0}0698405776"), None);
    assert_eq!(KfxPackager::extract_isbn("978\t0698405776"), None);
    assert_eq!(KfxPackager::extract_isbn("978\u{2013}0698405776"), None);
    // Valid ASCII hyphen/space formatting succeeds.
    assert_eq!(
        KfxPackager::extract_isbn("urn:isbn:978-0-698-40577-6"),
        Some(("9780698405776".to_string(), true))
    );
}
