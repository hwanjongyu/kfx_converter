use kfx_converter::enhancements::dictionary::{
    CASE_SENSITIVE_ACRONYMS, COMMON_ENGLISH_LEMMAS, LemmaDictionary,
};
use kfx_converter::ir::{Block, BookIR, BookMetadata, Section, TextSpan};
use kfx_converter::{WordWiseBuilder, WordWisePacingConfig};
use rusqlite::Connection;
use std::collections::HashMap;

fn collect_sqlite_glosses(builder: &WordWiseBuilder) -> Vec<(usize, Option<usize>, u8, u32)> {
    let mut conn = Connection::open_in_memory().expect("open in-memory sqlite");
    builder
        .populate_connection(&mut conn)
        .expect("populate sqlite glosses");
    let mut stmt = conn
        .prepare("SELECT start, end, difficulty, sense_id FROM glosses ORDER BY start ASC")
        .expect("prepare glosses query");
    let rows = stmt
        .query_map([], |row| {
            let start: i64 = row.get(0)?;
            let end: Option<i64> = row.get(1)?;
            let difficulty: u8 = row.get(2)?;
            let sense_id: u32 = row.get(3)?;
            Ok((
                start as usize,
                end.map(|v| v as usize),
                difficulty,
                sense_id,
            ))
        })
        .expect("query glosses");
    rows.collect::<Result<Vec<_>, _>>().expect("collect rows")
}

#[test]
fn test_word_wise_false_positive_golden_blacklist() {
    let dict = LemmaDictionary::new();

    // Doubled-consonant / -ss false positives (e.g., "Telling" -> "tel", "discuss" -> "discus")
    for word in ["telling", "Telling", "discuss", "discussed", "discussing"] {
        assert_eq!(
            dict.lookup(word, 3),
            None,
            "blacklisted word {word:?} must not match an unrelated stem"
        );
        assert_eq!(
            dict.lookup_with_context(word, 3, false),
            None,
            "mid-sentence blacklisted word {word:?} must not match"
        );
    }

    // Missing-common-lemma homograph traps
    for word in [
        "married",
        "paying",
        "phones",
        "crossed",
        "setting",
        "pointed",
        "putting",
        "finally",
        "supply",
        "improved",
        "improving",
        "rented",
        "renting",
        "traded",
        "trading",
        "plated",
        "plating",
        "shaded",
        "shading",
        "slaved",
        "slaving",
        "graded",
        "grading",
        "stated",
        "stating",
        "staged",
        "staging",
        "spared",
        "sparing",
        "sloped",
        "sloping",
        "aided",
        "aiding",
        "belled",
        "belling",
        "massed",
        "massing",
        "shined",
        "shining",
        "scared",
        "scaring",
        "primed",
        "priming",
        "casting",
        "suited",
        "suiting",
        "morning",
        "mornings",
        "shopping",
        "shopped",
        "penning",
        "penned",
        "lotting",
        "lotted",
    ] {
        assert_eq!(
            dict.lookup(word, 3),
            None,
            "everyday word {word:?} must not fall through to a rare homograph"
        );
    }

    // Lowercase / Title-Case acronyms and 3-letter noise stems
    for word in [
        "led", "Led", "leds", "Leds", "apr", "atm", "atms", "url", "urls", "roms", "cpus", "apis",
        "cnned", "wwwed", "booing", "seeing",
    ] {
        assert_eq!(
            dict.lookup(word, 3),
            None,
            "lowercase/noise token {word:?} must remain suppressed"
        );
    }

    // Mid-sentence Title-Case proper nouns (must be suppressed when at_sentence_start = false)
    for proper_noun in [
        "Grace", "Victor", "Frank", "Cliff", "Wade", "Ms", "Los", "Gus",
    ] {
        assert_eq!(
            dict.lookup_with_context(proper_noun, 3, false),
            None,
            "mid-sentence proper noun {proper_noun:?} must remain suppressed"
        );
    }
}

#[test]
fn test_word_wise_true_lemma_identity_whitelist() {
    let dict = LemmaDictionary::new();

    // Must match the exact sense_id of the true base lemma (not a truncated homograph)
    let expected_mappings = [
        // Natural double-letter lemmas (-ll/-ss/-ff/-zz)
        ("culled", "cull"),
        ("culling", "cull"),
        ("polled", "poll"),
        ("installed", "install"),
        ("canvassed", "canvass"),
        ("lolled", "loll"),
        ("lolling", "loll"),
        ("palled", "pall"),
        ("palling", "pall"),
        // CVC-doubled stems
        ("charring", "char"),
        ("jarred", "jar"),
        ("compelled", "compel"),
        ("hopped", "hop"),
        // -es / -ize / single -s / -ied / -ily / -cked / -ier / -iest / 3-letter VCC
        ("galvanizes", "galvanize"),
        ("scrutinizes", "scrutinize"),
        ("utilizes", "utilize"),
        ("seizes", "seize"),
        ("avalanches", "avalanche"),
        ("caches", "cache"),
        ("canoes", "canoe"),
        ("hiatuses", "hiatus"),
        ("nexuses", "nexus"),
        ("caucuses", "caucus"),
        ("biases", "bias"),
        ("aliases", "alias"),
        ("poles", "pole"),
        ("envied", "envy"),
        ("pitied", "pity"),
        ("stealthily", "stealthy"),
        ("frolicked", "frolic"),
        ("loftiest", "lofty"),
        ("erred", "err"),
        ("ebbed", "ebb"),
        ("cookies", "cookie"),
        ("reveries", "reverie"),
        ("overlies", "overlie"),
        ("collies", "collie"),
        ("finessed", "finesse"),
    ];

    for (inflected, true_lemma) in expected_mappings {
        let expected = dict
            .lookup(true_lemma, 3)
            .unwrap_or_else(|| panic!("expected true lemma {true_lemma:?} to exist in dictionary"));
        assert_eq!(
            dict.lookup(inflected, 3),
            Some(expected),
            "{inflected:?} must resolve to exact sense_id of {true_lemma:?}"
        );
    }

    // Uppercase plural acronyms must resolve mid-sentence to their singular uppercase acronym
    for (plural_acr, singular_acr) in [
        ("LEDs", "LED"),
        ("URLs", "URL"),
        ("ROMs", "ROM"),
        ("ATMs", "ATM"),
        ("CPUs", "CPU"),
    ] {
        let expected = dict
            .lookup(singular_acr, 3)
            .unwrap_or_else(|| panic!("expected acronym {singular_acr:?} to exist in dictionary"));
        assert_eq!(
            dict.lookup_with_context(plural_acr, 3, false),
            Some(expected),
            "mid-sentence uppercase plural acronym {plural_acr:?} must match {singular_acr:?}"
        );
    }
}

#[test]
fn test_word_wise_property_invariants_across_tables() {
    let dict = LemmaDictionary::new();

    // 1. Every lowercase/Title-Case acronym in CASE_SENSITIVE_ACRONYMS (and its lowercase plural,
    // except standalone English lemma "ides") must never match.
    for &acr in CASE_SENSITIVE_ACRONYMS {
        assert_eq!(
            dict.lookup(acr, 3),
            None,
            "lowercase acronym {acr:?} must be suppressed"
        );
        let plural = format!("{acr}s");
        if plural != "ides" {
            assert_eq!(
                dict.lookup(&plural, 3),
                None,
                "lowercase plural acronym {plural:?} must be suppressed"
            );
        }
    }

    // 2. Every COMMON_ENGLISH_LEMMAS entry ending in doubled consonant (-ll/-ss) that is NOT
    // itself in VOCAB_MAP must never undouble into a truncated stem on +ing or +ed (unless the
    // inflected form itself is a direct standalone lemma in WWK1, e.g., "swelling"/"yelling").
    let direct_wwk1_doubled_ing_or_ed = ["swelling", "yelling"];
    for &lemma in COMMON_ENGLISH_LEMMAS {
        if lemma.ends_with("ll") || lemma.ends_with("ss") {
            for suffix in ["ing", "ed"] {
                let inflected = format!("{lemma}{suffix}");
                if direct_wwk1_doubled_ing_or_ed.contains(&inflected.as_str()) {
                    continue;
                }
                assert_eq!(
                    dict.lookup(&inflected, 3),
                    None,
                    "doubled common lemma inflection {inflected:?} (base {lemma:?}) must not undouble to a wrong word"
                );
            }
        }
    }
}

#[test]
fn test_word_wise_book_level_precision_and_pacing_guardrails() {
    let dict = LemmaDictionary::new();

    let heading_text = "An Abstruse Chapter";
    let trap_para = "He met Mr. Grave, Dr. Sage, and J. R. R. Foster while telling and discussing how they improved and rented the house.";
    let valid_para = "He left. Abstruse semi-elucidate LEDs galvanized hiatuses.";

    let mut book = BookIR {
        metadata: BookMetadata {
            title: "Quality Guardrail Test".to_string(),
            language: "en".to_string(),
            ..Default::default()
        },
        sections: vec![Section {
            id: "sec1".to_string(),
            title: "Chapter 1".to_string(),
            blocks: vec![
                Block::Heading {
                    id: "h1".to_string(),
                    level: 1,
                    spans: vec![TextSpan {
                        text: heading_text.to_string(),
                        ..Default::default()
                    }],
                    style: None,
                },
                Block::Paragraph {
                    id: "p1".to_string(),
                    spans: vec![TextSpan {
                        text: trap_para.to_string(),
                        ..Default::default()
                    }],
                    style: None,
                },
                Block::Paragraph {
                    id: "p2".to_string(),
                    spans: vec![TextSpan {
                        text: valid_para.to_string(),
                        ..Default::default()
                    }],
                    style: None,
                },
            ],
        }],
        ..Default::default()
    };
    book.normalize();

    let pacing = WordWisePacingConfig {
        min_distance: 0,
        min_word_gap: 0,
        max_glosses_per_window_by_tier: None,
        max_glosses_per_window: 50,
        ..Default::default()
    };

    let mut builder =
        WordWiseBuilder::new("B0QUALITY1", "CR!QUALITY1", "en", "en", "1").with_pacing(pacing);
    builder.generate_from_book(&book);

    let glosses = collect_sqlite_glosses(&builder);
    let p1_offset = 1 + heading_text.encode_utf16().count();
    let p2_offset = p1_offset + trap_para.encode_utf16().count();

    // Heading + trap paragraph must produce ZERO glosses
    let pre_p2_glosses: Vec<_> = glosses.iter().filter(|g| g.0 < p2_offset).collect();
    assert!(
        pre_p2_glosses.is_empty(),
        "heading and trap paragraph must emit zero false positives, got {pre_p2_glosses:?}"
    );

    // Valid paragraph must emit exact glosses at exact UTF-16 PID offsets
    let expected_tokens = [
        ("Abstruse", dict.lookup("abstruse", 3).unwrap()),
        ("elucidate", dict.lookup("elucidate", 3).unwrap()),
        ("LEDs", dict.lookup("LED", 3).unwrap()),
        ("galvanized", dict.lookup("galvanize", 3).unwrap()),
        ("hiatuses", dict.lookup("hiatus", 3).unwrap()),
    ];
    let gloss_by_start: HashMap<usize, (u8, u32)> = glosses
        .iter()
        .map(|&(s, _, d, sid)| (s, (d, sid)))
        .collect();

    for (token, expected) in expected_tokens {
        let rel_byte = valid_para.find(token).expect("token present in valid_para");
        let rel_utf16 = valid_para[..rel_byte].encode_utf16().count();
        let pid = p2_offset + rel_utf16;
        assert_eq!(
            gloss_by_start.get(&pid).copied(),
            Some(expected),
            "expected gloss for {token:?} at PID {pid}, got {glosses:?}"
        );
    }
}
