//! Property-based and exhaustive tests for FAT32 filename, sidecar stem, ASIN, and CDE
//! sanitization (`src/sync/sanitize.rs` / `src/storage.rs`).
//!
//! Covers invariants `SYS-1`..`SYS-4`, commit `7bc2283` (`collect_sidecar_stems` /
//! `normalize_asin_10`), and probes `SYS-GAP-1` with an independent 22-name DOS reference list.

#![cfg(not(target_arch = "wasm32"))]

use kfx_converter::sync::sanitize::{
    collect_sidecar_stems, normalize_asin_10, sanitize_asin, sanitize_cde_content_type,
    sanitize_filename, sanitize_sidecar_stem,
};
use proptest::prelude::*;
use std::collections::HashSet;

/// Independent reference list of the 22 Windows/FAT32 DOS reserved device names.
const DOS_RESERVED_22: [&str; 22] = [
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

fn ref_is_dos_reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, '\u{200B}'..='\u{200D}' | '\u{FEFF}') || c == '.'
        });
    DOS_RESERVED_22.iter().any(|d| stem.eq_ignore_ascii_case(d))
}

fn check_sidecar_stem_invariants(r: &str) {
    assert!(
        (1..=64).contains(&r.chars().count()),
        "char len out of range: {r:?}"
    );
    assert!((1..=128).contains(&r.len()), "byte len out of range: {r:?}");
    assert!(
        !r.chars().any(|c| matches!(
            c,
            '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0' | ' ' | '.'
        ) || c.is_control()),
        "forbidden char in sidecar stem: {r:?}"
    );
    assert!(!ref_is_dos_reserved(r), "DOS reserved stem escaped: {r:?}");
    assert_eq!(
        sanitize_sidecar_stem(r),
        Some(r.to_string()),
        "not idempotent: {r:?}"
    );
}

proptest! {
    // INV: SYS-1, commit b1b2cd2
    #[test]
    fn prop_sanitize_filename_fat32_safety_and_idempotence(s in ".{0,200}") {
        let r = sanitize_filename(&s);
        prop_assert!(!r.is_empty());
        prop_assert!(r.len() <= 128);
        prop_assert!(std::str::from_utf8(r.as_bytes()).is_ok());
        prop_assert!(
            !r.chars().any(|c| matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' | '\0') || c.is_control()),
            "forbidden char in sanitized filename: {r:?}"
        );
        prop_assert!(!r.contains(".."), "traversal remained: {r:?}");
        prop_assert!(!ref_is_dos_reserved(&r), "DOS reserved name escaped: {r:?}");
        prop_assert!(!r.starts_with('.') && !r.starts_with(' '));
        prop_assert!(!r.ends_with('.') && !r.ends_with('_') && !r.ends_with(' '));
        prop_assert_eq!(sanitize_filename(&r), r, "not idempotent on input {:?}", s);
    }

    // INV: SYS-2, commit 7bc2283
    #[test]
    fn prop_sanitize_sidecar_stem_bounds_and_idempotence(s in ".{0,200}") {
        if let Some(r) = sanitize_sidecar_stem(&s) {
            check_sidecar_stem_invariants(&r);
        }
    }

    // INV: SYS-3, commit 7bc2283
    #[test]
    fn prop_sanitize_asin_matches_sidecar_stem_contract(s in ".{0,200}") {
        let asin = sanitize_asin(&s);
        match sanitize_sidecar_stem(&s) {
            Some(expected) => prop_assert_eq!(asin, expected),
            None => prop_assert_eq!(asin, "UNKNOWN_ASIN"),
        }
    }

    // INV: SYS-4, commit 55507b4
    #[test]
    fn prop_sanitize_cde_content_type_total(s in ".{0,48}") {
        let out = sanitize_cde_content_type(&s);
        let expected = if s.trim().eq_ignore_ascii_case("PDOC") {
            "PDOC"
        } else {
            "EBOK"
        };
        prop_assert_eq!(out, expected);
    }

    // INV: commit 7bc2283 (dual ASIN sidecar deduplication & normalize_asin_10)
    #[test]
    fn prop_collect_sidecar_stems_and_normalize_asin_10(
        asin in prop::option::of(".{0,80}"),
        cid in prop::option::of(".{0,80}"),
    ) {
        let stems = collect_sidecar_stems(asin.as_deref(), cid.as_deref());
        let mut seen_lower = HashSet::new();
        for stem in &stems {
            check_sidecar_stem_invariants(stem);
            prop_assert!(
                seen_lower.insert(stem.to_lowercase()),
                "duplicate case-insensitive stem: {stem:?} in {stems:?}"
            );
        }
        if let Some(a) = asin.as_deref()
            && let Some(alias) = normalize_asin_10(a)
        {
            prop_assert_eq!(alias.len(), 10);
            prop_assert!(alias.starts_with('B'));
            prop_assert!(alias.bytes().all(|b| b.is_ascii_alphanumeric()));
            if let Some(clean) = sanitize_sidecar_stem(a) {
                prop_assert!(!alias.eq_ignore_ascii_case(&clean));
            }
        }
    }

    // INV: SYS-GAP-1 (Unicode whitespace and zero-width format chars + DOS device names)
    #[test]
    fn probe_sys_gap_1_unicode_ws_and_dos_reserved(
        dev_idx in 0..DOS_RESERVED_22.len(),
        ws in prop_oneof![Just("\u{00A0}"), Just("\u{2003}"), Just("\u{200B}")],
        ext in prop_oneof![Just(""), Just(".txt"), Just(".kfx")],
    ) {
        let raw = format!("{}{ws}{ext}", DOS_RESERVED_22[dev_idx]);
        let r = sanitize_filename(&raw);
        prop_assert!(
            r.starts_with("book_"),
            "expected book_ prefix for DOS-reserved '{raw:?}', got '{r:?}'"
        );
        prop_assert!(!ref_is_dos_reserved(&r));
        prop_assert!(!r.is_empty());
        prop_assert!(r.len() <= 128);
        prop_assert_eq!(sanitize_filename(&r), r);
    }
}

// INV: SYS-4, commit 55507b4 (exhaustive case/whitespace grid)
#[test]
fn test_sanitize_cde_content_type_exhaustive() {
    for pdoc in ["PDOC", "pdoc", "Pdoc", "  pDoC\t", "\npdoc\r\n"] {
        assert_eq!(sanitize_cde_content_type(pdoc), "PDOC");
    }
    for ebok in [
        "EBOK", "ebok", "Ebok", "  ebok ", "", "OTHER", "PDOCX", "PD OC",
    ] {
        assert_eq!(sanitize_cde_content_type(ebok), "EBOK");
    }
}

// INV: SYS-1, commit b1b2cd2 (exhaustive DOS reserved 22-name check)
#[test]
fn test_all_22_dos_reserved_names_prefixed() {
    for dev in DOS_RESERVED_22 {
        for candidate in [
            dev.to_string(),
            dev.to_lowercase(),
            format!("{dev}.kfx"),
            format!("{dev} .txt"),
        ] {
            let out = sanitize_filename(&candidate);
            assert!(
                !ref_is_dos_reserved(&out),
                "DOS reserved name '{candidate}' escaped as '{out}'"
            );
            assert!(
                out.starts_with("book_"),
                "expected book_ prefix for '{candidate}', got '{out}'"
            );
        }
    }
}

#[test]
fn test_sanitize_filename_unicode_whitespace_idempotence_regression() {
    for (input, expected) in [
        ("a\u{a0}|", "a"),
        ("\u{a0}_", "book"),
        ("|\u{a0}a", "_\u{a0}a"),
    ] {
        let once = sanitize_filename(input);
        assert_eq!(once, expected, "unexpected result for {input:?}");
        assert_eq!(
            sanitize_filename(&once),
            once,
            "not idempotent for {input:?} -> {once:?}"
        );
    }
}
