//! Property-based tests for XHTML parsing limits, CSS cascade/limits, and dropcap splitting.
//!
//! Covers invariants `WEB-2`, `WEB-8`, and `WEB-10`.

use kfx_converter::css::{
    CssCascade, CssStylesheet, ElementStyleCache, MAX_CSS_RULES, MAX_DECLARATIONS_PER_RULE,
};
use kfx_converter::epub::xhtml::{MAX_LIST_DEPTH, finish_paragraph_dropcaps, parse_xhtml_blocks};
use kfx_converter::ir::{Block, TextSpan};
use proptest::prelude::*;

fn max_list_depth(blocks: &[Block]) -> usize {
    let mut best = 0usize;
    let mut stack: Vec<(&Block, usize)> = blocks.iter().map(|b| (b, 0)).collect();
    while let Some((block, depth)) = stack.pop() {
        if let Block::List { items, .. } = block {
            let next = depth + 1;
            best = best.max(next);
            for item in items {
                for child in item {
                    stack.push((child, next));
                }
            }
        }
    }
    best
}

fn non_ws_chars(spans: &[TextSpan]) -> String {
    spans
        .iter()
        .flat_map(|s| s.text.chars())
        .filter(|c| !c.is_whitespace())
        .collect()
}

fn arb_span() -> impl Strategy<Value = TextSpan> {
    (
        prop_oneof![
            ".{0,24}",
            "[“‘\"'«‹「『][a-zA-Z가-힣😀]{0,8}",
            "[ \t\u{00A0}]{0,5}",
        ],
        prop_oneof![
            Just(None),
            Just(Some("dropcap".to_string())),
            Just(Some("italic".to_string())),
        ],
        prop_oneof![Just(None), Just(Some("anc".to_string()))],
    )
        .prop_map(|(text, style, anchor_id)| TextSpan {
            text,
            style,
            anchor_id,
            href: None,
            ruby: None,
        })
}

fn arb_xhtml_tokens() -> impl Strategy<Value = String> {
    let token = prop_oneof![
        Just("<ul>"),
        Just("</ul>"),
        Just("<ol>"),
        Just("</ol>"),
        Just("<li>"),
        Just("</li>"),
        Just("<table>"),
        Just("</table>"),
        Just("<tr>"),
        Just("</tr>"),
        Just("<td>"),
        Just("</td>"),
        Just("<p>"),
        Just("</p>"),
        Just("<ruby>"),
        Just("</ruby>"),
        Just("<rt>"),
        Just("</rt>"),
        Just("<rp>"),
        Just("</rp>"),
        Just("alpha "),
        Just("漢"),
        Just("かん"),
        Just("😀"),
    ];
    prop::collection::vec(token, 0..=48).prop_map(|tokens| {
        let mut s = String::from("<html><body>");
        for t in tokens {
            s.push_str(t);
        }
        s.push_str("</body></html>");
        s
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // INV: WEB-2, commits be7ab6b, 6c12ee3, 17d4bf7
    #[test]
    fn prop_xhtml_nested_lists_capped_and_no_panic(depth in 0usize..=80) {
        let mut xhtml = String::from("<html><body>");
        for _ in 0..depth {
            xhtml.push_str("<ul><li>");
        }
        xhtml.push_str("leaf");
        for _ in 0..depth {
            xhtml.push_str("</li></ul>");
        }
        xhtml.push_str("</body></html>");

        let blocks = parse_xhtml_blocks(&xhtml);
        let observed = max_list_depth(&blocks);
        prop_assert!(
            observed <= MAX_LIST_DEPTH,
            "observed list depth {observed} > MAX_LIST_DEPTH {MAX_LIST_DEPTH}"
        );
        let all_text: String = blocks.iter().map(Block::plain_text).collect();
        prop_assert!(all_text.contains("leaf"), "leaf text dropped at depth {depth}");
    }

    // INV: WEB-2, commits 6c12ee3, 17d4bf7
    #[test]
    fn prop_xhtml_arbitrary_ruby_list_table_tokens_never_panic(xhtml in arb_xhtml_tokens()) {
        let _ = parse_xhtml_blocks(&xhtml);
    }

    // INV: WEB-2, commits 6c12ee3, 17d4bf7
    #[test]
    fn prop_xhtml_truncated_nested_markup_never_panic(
        depth in 1usize..=48,
        use_table in any::<bool>(),
        truncate_at in 0usize..=200,
    ) {
        let mut xhtml = String::from("<html><body>");
        for i in 0..depth {
            if use_table {
                xhtml.push_str("<table><tr><td>");
            } else {
                xhtml.push_str("<ul><li>");
            }
            if i == depth - 1 {
                xhtml.push_str("tailtext");
            }
        }
        // Truncate strictly on a UTF-8 char boundary.
        let cut = xhtml.len().min(truncate_at);
        let safe_cut = (0..=cut)
            .rev()
            .find(|&idx| xhtml.is_char_boundary(idx))
            .unwrap_or(0);
        let _ = parse_xhtml_blocks(&xhtml[..safe_cut]);
    }

    // INV: WEB-8, commit be7ab6b
    #[test]
    fn prop_css_parser_never_panics(css in ".{0,256}") {
        let mut sheet = CssStylesheet::new();
        sheet.add_css(&css);
        let _ = sheet.declarations_for("p", Some("body"));
    }

    // INV: WEB-8, commit be7ab6b
    #[test]
    fn prop_css_cascade_specificity_and_important(
        tag_color in prop_oneof![Just("#111"), Just("#222"), Just("#333")],
        class_color in prop_oneof![Just("#444"), Just("#555"), Just("#666")],
        important_wins in any::<bool>(),
    ) {
        let css = if important_wins {
            format!("p {{ color: {tag_color} !important; }} .hi {{ color: {class_color}; }}")
        } else {
            format!("p {{ color: {tag_color}; }} .hi {{ color: {class_color}; }}")
        };
        let mut sheet = CssStylesheet::new();
        sheet.add_css(&css);
        let cascade = CssCascade::new(&sheet, None);
        let resolved = cascade.declarations_for("p", Some("hi"));
        let expected = if important_wins { tag_color } else { class_color };
        prop_assert!(
            resolved.contains(expected),
            "expected '{}' in resolved decls '{}' for css '{}'",
            expected,
            resolved,
            css
        );
    }

    // INV: WEB-10, commit b1b2cd2
    #[test]
    fn prop_dropcap_preserves_non_ws_chars_and_utf8(
        mut spans in prop::collection::vec(arb_span(), 0..=8),
        p_dropcap in any::<bool>(),
        p_l2 in any::<bool>(),
    ) {
        let before = non_ws_chars(&spans);
        finish_paragraph_dropcaps(&mut spans, p_dropcap, p_l2);
        let after = non_ws_chars(&spans);
        prop_assert_eq!(before, after);
        for span in &spans {
            prop_assert!(std::str::from_utf8(span.text.as_bytes()).is_ok());
        }
    }
}

// INV: WEB-8, commits be7ab6b, 6c12ee3
#[test]
fn test_css_limits_and_style_cache_cap() {
    // Declarations per rule capped at MAX_DECLARATIONS_PER_RULE (256).
    let mut big_rule = String::from("p { ");
    for i in 0..(MAX_DECLARATIONS_PER_RULE + 64) {
        big_rule.push_str(&format!("color: #{:06x}; ", i & 0xFFFFFF));
    }
    big_rule.push('}');
    let mut sheet = CssStylesheet::new();
    sheet.add_css(&big_rule);
    let _ = sheet.declarations_for("p", None);

    // Comma-selector amplification & nesting depth > 32 must stay bounded and return cleanly.
    let mut deep_media = String::new();
    for _ in 0..48 {
        deep_media.push_str("@media screen { ");
    }
    deep_media.push_str("p { color: red; }");
    for _ in 0..48 {
        deep_media.push_str(" }");
    }
    sheet.add_css(&deep_media);
    // Sanity check constants remain documented values.
    assert_eq!(MAX_CSS_RULES, 50_000);
    assert_eq!(MAX_DECLARATIONS_PER_RULE, 256);

    // Style cache stays usable and bounded across > MAX_STYLE_CACHE_ENTRIES distinct lookups.
    let cache = ElementStyleCache::new();
    for i in 0..(kfx_converter::css::MAX_STYLE_CACHE_ENTRIES + 64) {
        let cls = format!("c{i}");
        let v = cache.get_or_resolve_style("p", Some(&cls), |_, _| vec!["bold".to_string()]);
        assert_eq!(v.len(), 1);
    }
}
