//! Property-based and exhaustive tests for Word Wise dictionary, WWK1 serialization,
//! stemming invariants, difficulty tiers, pacing, and UTF-16 PID parity.
//!
//! Covers invariants `WW-1`..`WW-6` and probes `WW-GAP-1`, `WW-GAP-2`.

#![cfg(not(target_arch = "wasm32"))]

use kfx_converter::WordWiseBuilder;
use kfx_converter::enhancements::dictionary::{
    CASE_SENSITIVE_ACRONYMS, COMMON_ENGLISH_LEMMAS, DictionaryError, ENGLISH_STOPWORDS,
    LemmaDictionary, WWK1_MAGIC,
};
use kfx_converter::enhancements::klld_extractor::difficulty_from_corpus_count;
use kfx_converter::enhancements::word_wise::{WordWiseGloss, WordWisePacingConfig};
use kfx_converter::ir::str_utf16_len;
use proptest::prelude::*;
use std::collections::BTreeMap;

fn arb_lowercase_lemma() -> impl Strategy<Value = String> {
    "[a-z][a-z'-]{0,18}".prop_filter("non-empty <= 255 bytes", |s| {
        !s.is_empty() && s.len() <= 255
    })
}

fn arb_gloss_candidates(max_len: usize) -> impl Strategy<Value = Vec<WordWiseGloss>> {
    prop::collection::vec(
        (0usize..=4000, 1u8..=5, 1u32..=20, any::<bool>()),
        0..=max_len,
    )
    .prop_map(|raw| {
        raw.into_iter()
            .map(
                |(start, difficulty, sense_id, low_confidence)| WordWiseGloss {
                    start,
                    end: Some(start + 4),
                    difficulty,
                    sense_id,
                    low_confidence,
                },
            )
            .collect()
    })
}

proptest! {
    // INV: WW-1, commit 164f441
    #[test]
    fn prop_wwk1_lowercase_roundtrip_and_determinism(
        entries in prop::collection::btree_map(
            arb_lowercase_lemma(),
            (1u8..=5, any::<u32>()),
            0..=32
        )
    ) {
        let dict = LemmaDictionary::from_entries(
            entries.iter().map(|(k, &(d, s))| (k.clone(), d, s))
        );
        let b1 = dict.to_wwk1_bytes();
        let b2 = dict.to_wwk1_bytes();
        prop_assert_eq!(&b1, &b2, "WWK1 serialization must be deterministic");

        let decoded = LemmaDictionary::from_wwk1_bytes(&b1).expect("valid WWK1 must decode");
        prop_assert_eq!(decoded.len(), entries.len());
        prop_assert_eq!(decoded.to_wwk1_bytes(), b1, "round-tripped WWK1 bytes must match verbatim");
        for (lemma, &(diff, sense_id)) in &entries {
            if lemma.bytes().all(|b| b.is_ascii_lowercase())
                && !ENGLISH_STOPWORDS.contains(&lemma.as_str())
                && !CASE_SENSITIVE_ACRONYMS.contains(&lemma.as_str())
            {
                prop_assert_eq!(decoded.lookup(lemma, 1), Some((diff, sense_id)));
            }
        }
    }

    // INV: WW-2, commit 164f441
    #[test]
    fn prop_wwk1_malformed_bytes_never_panic(
        bytes in prop::collection::vec(any::<u8>(), 0..=128)
    ) {
        let res = LemmaDictionary::from_wwk1_bytes(&bytes);
        if bytes.len() < 8 || &bytes[..4] != WWK1_MAGIC {
            prop_assert!(res.is_err());
        }
    }

    // INV: WW-3, commits 674f011, 6b0d36c, be7ab6b, 5d79461
    #[test]
    fn prop_lookup_arbitrary_unicode_never_panics(
        word in ".{0,48}",
        min_len in 0usize..=10,
        at_start in any::<bool>(),
    ) {
        let dict = LemmaDictionary::from_entries([
            ("reverie", 2, 10),
            ("discuss", 3, 20),
            ("discus", 1, 21),
            ("cull", 2, 30),
            ("cul", 1, 31),
        ]);
        let _ = dict.lookup_with_context(&word, min_len, at_start);
    }

    // INV: WW-3, commit 674f011 (-ie before -y precedence for -ies)
    #[test]
    fn prop_stemming_ies_prefers_ie_over_y(
        stem in "[a-z]{2,8}".prop_filter("avoid stop/common collisions", |s| {
            let ie = format!("{s}ie");
            let y = format!("{s}y");
            let ies = format!("{s}ies");
            !COMMON_ENGLISH_LEMMAS.contains(&ie.as_str())
                && !COMMON_ENGLISH_LEMMAS.contains(&y.as_str())
                && !COMMON_ENGLISH_LEMMAS.contains(&ies.as_str())
                && !ENGLISH_STOPWORDS.contains(&ies.as_str())
                && !ENGLISH_STOPWORDS.contains(&ie.as_str())
                && !ENGLISH_STOPWORDS.contains(&y.as_str())
        })
    ) {
        let ie = format!("{stem}ie");
        let y = format!("{stem}y");
        let ies = format!("{stem}ies");
        let dict = LemmaDictionary::from_entries([(ie.as_str(), 2, 101), (y.as_str(), 2, 202)]);
        let found = dict.lookup_with_context(&ies, 1, false);
        prop_assert_eq!(
            found,
            Some((2, 101)),
            "expected '{}' to resolve to '{}' (101) before '{}' (202), got {:?}",
            ies,
            ie,
            y,
            found
        );
    }

    // INV: WW-3, commit 6b0d36c (double-ss never strips trailing 's' to match len-1)
    #[test]
    fn prop_stemming_ss_never_strips_bare_s(
        prefix in "[a-z]{2,8}".prop_filter("avoid exact common lemma match", |p| {
            let ss = format!("{p}ss");
            let s = format!("{p}s");
            !COMMON_ENGLISH_LEMMAS.contains(&ss.as_str())
                && !ENGLISH_STOPWORDS.contains(&ss.as_str())
                && !COMMON_ENGLISH_LEMMAS.contains(&s.as_str())
        })
    ) {
        let ss = format!("{prefix}ss");
        let truncated = format!("{prefix}s");
        let dict = LemmaDictionary::from_entries([(truncated.as_str(), 2, 303)]);
        prop_assert_eq!(
            dict.lookup_with_context(&ss, 1, false),
            None,
            "word '{}' must never strip bare 's' to match '{}'",
            ss,
            truncated
        );
    }

    // INV: WW-3, commit 5d79461 (lowercase plural acronyms do not bypass acronym suppression)
    #[test]
    fn prop_lowercase_plural_acronym_suppressed(
        idx in 0..CASE_SENSITIVE_ACRONYMS.len(),
    ) {
        let acr = CASE_SENSITIVE_ACRONYMS[idx];
        let lower_plural = format!("{acr}s");
        let dict = LemmaDictionary::from_entries([(acr, 2, 500)]);
        prop_assert_eq!(
            dict.lookup_with_context(&lower_plural, 1, false),
            None,
            "lowercase plural acronym '{}' must be suppressed",
            lower_plural
        );
    }

    // INV: WW-6, commit b1b2cd2 (UTF-16 PID parity)
    #[test]
    fn prop_utf16_pid_length_parity(text in ".{0,128}") {
        let expected = text.encode_utf16().count();
        prop_assert_eq!(str_utf16_len(&text), expected);

        let mut acc = 0usize;
        for ch in text.chars() {
            let step = ch.len_utf16();
            prop_assert!(step == 1 || step == 2);
            acc += step;
        }
        prop_assert_eq!(acc, expected);
    }

    // INV: WW-GAP-1, commit 164f441 (WWK1 case-colliding entries rejected with InvalidFormat)
    #[test]
    fn probe_ww_gap_1_wwk1_case_collision_order(
        tail in "[a-z]{1,12}",
    ) {
        let upper = format!("A{tail}");
        let lower = format!("a{tail}");
        let mut bytes = Vec::new();
        bytes.extend_from_slice(WWK1_MAGIC);
        bytes.extend_from_slice(&2u32.to_le_bytes());
        for (lemma, diff, sense_id) in [(upper.as_str(), 1u8, 111u32), (lower.as_str(), 4u8, 444u32)] {
            bytes.push(lemma.len() as u8);
            bytes.extend_from_slice(lemma.as_bytes());
            bytes.push(diff);
            bytes.extend_from_slice(&sense_id.to_le_bytes());
        }
        let res = LemmaDictionary::from_wwk1_bytes(&bytes);
        prop_assert!(
            matches!(res, Err(DictionaryError::InvalidFormat(_))),
            "expected InvalidFormat for case-colliding WWK1 entries '{upper}' and '{lower}', got {res:?}"
        );
    }

    // INV: WW-GAP-2 (probe: non-ASCII uppercase expansion under stemming/lookup)
    #[test]
    fn probe_ww_gap_2_non_ascii_case_expansion_no_panic(
        suffix in prop_oneof![Just(""), Just("s"), Just("es"), Just("ed"), Just("ing"), Just("ies")],
        at_start in any::<bool>(),
    ) {
        let dict = LemmaDictionary::from_entries([
            ("istanbul", 2, 10),
            ("strasse", 2, 11),
            ("straße", 2, 12),
        ]);
        for base in ["İstanbul", "İSTANBUL", "Straße", "STRASSE", "ẞ"] {
            let word = format!("{base}{suffix}");
            let _ = dict.lookup_with_context(&word, 1, at_start);
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // INV: WW-5, commit 67248ee
    #[test]
    fn prop_filter_candidates_priority_paced_invariants(
        candidates in arb_gloss_candidates(64),
        max_diff in 0u8..=6,
        min_distance in 0usize..=100,
        max_total in 0usize..=40,
        window_size in 0usize..=1000,
        max_per_win in 0usize..=10,
    ) {
        let pacing = WordWisePacingConfig {
            max_difficulty_level: max_diff,
            min_distance,
            min_word_gap: 0,
            max_glosses_per_window: max_per_win,
            max_glosses_per_window_by_tier: None,
            window_size,
            frontmatter_skip_chars: 0,
            max_total_glosses: max_total,
            repeat_cooldown_chars: 0,
            max_occurrences_per_sense: None,
            skip_headings: true,
        };
        let selected = WordWiseBuilder::filter_candidates_priority_paced(&candidates, &pacing);

        prop_assert!(selected.len() <= max_total);
        for pair in selected.windows(2) {
            prop_assert!(
                pair[0].start < pair[1].start,
                "output must be strictly sorted by start offset: {} >= {}",
                pair[0].start,
                pair[1].start
            );
            if min_distance > 0 {
                prop_assert!(
                    pair[1].start - pair[0].start >= min_distance,
                    "spacing violated: {} - {} < {}",
                    pair[1].start,
                    pair[0].start,
                    min_distance
                );
            }
        }
        for g in &selected {
            prop_assert!(g.difficulty <= max_diff.min(5));
        }
        if window_size > 0 && max_per_win > 0 {
            let mut left = 0usize;
            for right in 0..selected.len() {
                while selected[right].start.saturating_sub(selected[left].start) >= window_size {
                    left += 1;
                }
                prop_assert!(
                    right - left < max_per_win,
                    "window cap violated: {} > {}",
                    right - left + 1,
                    max_per_win
                );
            }
        }
    }
}

// INV: WW-4, commit 164f441 (total exhaustive boundary proof)
#[test]
fn test_difficulty_from_corpus_count_exhaustive_boundaries() {
    assert_eq!(difficulty_from_corpus_count(None), 1);
    let expected_cases = [
        (i64::MIN, 1),
        (-1, 1),
        (0, 1),
        (19, 1),
        (20, 1),
        (21, 2),
        (79, 2),
        (80, 2),
        (81, 3),
        (249, 3),
        (250, 3),
        (251, 4),
        (799, 4),
        (800, 4),
        (801, 5),
        (i64::MAX, 5),
    ];
    let mut prev = 1u8;
    for (count, expected) in expected_cases {
        let got = difficulty_from_corpus_count(Some(count));
        assert_eq!(got, expected, "count={count}");
        assert!((1..=5).contains(&got));
        assert!(got >= prev, "monotonicity violated at {count}");
        prev = got;
    }
}

// INV: WW-2, commit 164f441 (explicit WWK1 structural rejection checks)
#[test]
fn test_wwk1_rejects_all_malformed_variants() {
    // Too short (< 8)
    assert!(LemmaDictionary::from_wwk1_bytes(b"WWK1\x00\x00\x00").is_err());
    // Bad magic
    assert!(LemmaDictionary::from_wwk1_bytes(b"NOPE\x00\x00\x00\x00").is_err());
    // Count too large for remaining bytes
    assert!(LemmaDictionary::from_wwk1_bytes(b"WWK1\x01\x00\x00\x00").is_err());
    // Zero lemma length
    assert!(
        LemmaDictionary::from_wwk1_bytes(b"WWK1\x01\x00\x00\x00\x00\x01\x00\x00\x00\x00").is_err()
    );
    // Invalid UTF-8 lemma
    assert!(
        LemmaDictionary::from_wwk1_bytes(b"WWK1\x01\x00\x00\x00\x01\xFF\x01\x00\x00\x00\x00")
            .is_err()
    );
    // Invalid difficulty 0 and 6
    assert!(
        LemmaDictionary::from_wwk1_bytes(b"WWK1\x01\x00\x00\x00\x01a\x00\x01\x00\x00\x00").is_err()
    );
    assert!(
        LemmaDictionary::from_wwk1_bytes(b"WWK1\x01\x00\x00\x00\x01a\x06\x01\x00\x00\x00").is_err()
    );
    // Trailing byte
    assert!(LemmaDictionary::from_wwk1_bytes(b"WWK1\x00\x00\x00\x00\x00").is_err());
}

// INV: WW-3, commits 674f011, 6b0d36c (fixed historical regression blacklist)
#[test]
fn test_stemming_historical_regression_blacklist() {
    // Dict has spurious truncated/doubled-consonant+e targets ("morn", "shope", "penne", "lotte")
    // while common base lemmas ("morning", "shop", "pen", "lot") are absent from the dict.
    let dict = LemmaDictionary::from_entries([
        ("morn", 2, 1),
        ("shope", 2, 2),
        ("penne", 2, 3),
        ("lotte", 2, 4),
        ("cooky", 2, 5),
        ("cookie", 2, 6),
        ("revery", 2, 7),
        ("reverie", 2, 8),
        ("overly", 2, 9),
        ("overlie", 2, 10),
        ("colly", 2, 11),
        ("collie", 2, 12),
        ("finesse", 2, 13),
    ]);
    // Note: when both "finess" and "finesse" exist in a dict, `-ed` strips before `-d`,
    // so "finessed" resolves to "finess" rather than "finesse". With only "finesse" present
    // (matching commit 674f011's fixture), "finessed" preserves resolution to "finesse".
    for w in [
        "morning", "mornings", "shopping", "shopped", "penning", "penned", "lotting", "lotted",
    ] {
        assert_eq!(
            dict.lookup_with_context(w, 1, false),
            None,
            "regression word '{w}' matched!"
        );
    }
    assert_eq!(dict.lookup_with_context("cookies", 1, false), Some((2, 6)));
    assert_eq!(dict.lookup_with_context("reveries", 1, false), Some((2, 8)));
    assert_eq!(
        dict.lookup_with_context("overlies", 1, false),
        Some((2, 10))
    );
    assert_eq!(dict.lookup_with_context("collies", 1, false), Some((2, 12)));
    assert_eq!(
        dict.lookup_with_context("finessed", 1, false),
        Some((2, 13))
    );

    // Verify WWK1 insertion order independence via BTreeMap vs reverse insertion.
    let mut map = BTreeMap::new();
    map.insert("zeta", (2, 1));
    map.insert("alpha", (4, 2));
    map.insert("mid", (3, 3));
    let d1 = LemmaDictionary::from_entries(map.iter().map(|(&k, &(d, s))| (k, d, s)));
    let d2 = LemmaDictionary::from_entries(map.iter().rev().map(|(&k, &(d, s))| (k, d, s)));
    assert_eq!(d1.to_wwk1_bytes(), d2.to_wwk1_bytes());
}
