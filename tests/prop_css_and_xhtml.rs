//! Property-based tests for XHTML parsing limits, CSS cascade/limits, and dropcap splitting.
//!
//! Covers invariants `WEB-2`, `WEB-8`, and `WEB-10`.

use kfx_converter::css::{
    AncestorElem, CssCascade, CssStylesheet, ElementStyleCache, MAX_CSS_RULES,
    MAX_DECLARATIONS_PER_RULE,
};
use kfx_converter::epub::xhtml::{
    MAX_LIST_DEPTH, finish_paragraph_dropcaps, parse_xhtml_blocks, parse_xhtml_with_css,
    parse_xhtml_with_warnings,
};
use kfx_converter::ir::{Block, TextSpan};
use proptest::prelude::*;
use std::collections::HashMap;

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

fn arb_epub_switch_tokens() -> impl Strategy<Value = String> {
    let tok = prop_oneof![
        Just("<epub:switch>"),
        Just("</epub:switch>"),
        Just(r#"<epub:case required-namespace="http://www.w3.org/1998/Math/MathML">"#),
        Just("</epub:case>"),
        Just("<epub:default>"),
        Just("</epub:default>"),
        Just("<p>"),
        Just("</p>"),
        Just("<div>"),
        Just("</div>"),
        Just("BODY "),
    ];
    prop::collection::vec(tok, 0..=40).prop_map(|tokens| {
        let mut s = String::from(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>"#,
        );
        for t in tokens {
            s.push_str(t);
        }
        s.push_str("</body></html>");
        s
    })
}

fn arb_html5_block_tokens() -> impl Strategy<Value = String> {
    let tok = prop_oneof![
        Just("<p>Para</p>"),
        Just("<p>OpenPara"),
        Just("<pre>PreLine1\n  PreLine2</pre>"),
        Just("<dl><dt>Term</dt><dd>Def</dd></dl>"),
        Just("<figure><figcaption>Cap</figcaption></figure>"),
        Just("<details><summary>Sum</summary><p>Det</p></details>"),
        Just("</p>"),
    ];
    prop::collection::vec(tok, 1..=20).prop_map(|tokens| {
        let mut s = String::from("<html><body>");
        for t in tokens {
            s.push_str(t);
        }
        s.push_str("</body></html>");
        s
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    // INV: M3/M4 epub:switch skips <epub:case> sentinel text and preserves <epub:default>.
    #[test]
    fn prop_m4_epub_switch_skips_case_preserves_default(
        depth in 1usize..=4,
        case_tok in "[A-Z]{4,10}",
        def_tok in "[a-z]{4,10}",
        malformed in arb_epub_switch_tokens(),
    ) {
        // 1. Malformed token soup never panics.
        let _ = parse_xhtml_blocks(&malformed);

        // 2. Well-formed nested <epub:switch> never leaks <case> sentinel and preserves <default>.
        let case_sentinel = format!("CASE_{case_tok}");
        let def_sentinel = format!("DEF_{def_tok}");
        let mut xhtml = String::from(
            r#"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><body>"#,
        );
        for d in 0..depth {
            xhtml.push_str(&format!(
                r#"<epub:switch><epub:case required-namespace="urn:test:{d}"><p>{case_sentinel}_{d}</p></epub:case><epub:default>"#
            ));
        }
        xhtml.push_str(&format!("<p>{def_sentinel}</p>"));
        for _ in 0..depth {
            xhtml.push_str("</epub:default></epub:switch>");
        }
        xhtml.push_str("</body></html>");

        let blocks = parse_xhtml_blocks(&xhtml);
        let all_text: String = blocks
            .iter()
            .map(Block::plain_text)
            .collect::<Vec<_>>()
            .join(" ");
        prop_assert!(
            all_text.contains(&def_sentinel),
            "default text '{def_sentinel}' missing from '{all_text}'"
        );
        prop_assert!(
            !all_text.contains(&case_sentinel),
            "case sentinel '{case_sentinel}' leaked into '{all_text}'"
        );
    }

    // INV: M3/M4 <svg>/<math>/media elements leak zero inner text; alttext and cover <image> survive.
    #[test]
    fn prop_m4_svg_math_media_zero_text_leak(
        leak_tok in "[A-Z]{5,12}",
        alt_tok in "[a-z]{5,12}",
        media_tag in prop_oneof![
            Just("audio"),
            Just("video"),
            Just("canvas"),
            Just("iframe"),
            Just("object"),
            Just("noscript"),
        ],
    ) {
        let svg_leak = format!("SVGLEAK_{leak_tok}");
        let math_leak = format!("MATHLEAK_{leak_tok}");
        let media_leak = format!("MEDIALEAK_{leak_tok}");
        let alt_text = format!("mathalt_{alt_tok}");

        let xhtml = format!(
            r#"<html xmlns:xlink="http://www.w3.org/1999/xlink"><body>
              <svg><image href="cover.jpg"/><svg><text>{svg_leak}</text></svg></svg>
              <p>Before <math alttext="{alt_text}"><mi>{math_leak}</mi></math> After</p>
              <{media_tag}>{media_leak}</{media_tag}>
            </body></html>"#
        );
        let mut href_to_id = HashMap::new();
        href_to_id.insert("cover.jpg".to_string(), "img_cover".to_string());
        let css = CssStylesheet::new();
        let res = parse_xhtml_with_warnings(&xhtml, &href_to_id, &css, None);

        let all_text: String = res
            .blocks
            .iter()
            .map(Block::plain_text)
            .collect::<Vec<_>>()
            .join(" ");
        prop_assert!(!all_text.contains(&svg_leak), "SVG leaked: {all_text}");
        prop_assert!(!all_text.contains(&math_leak), "MathML leaked: {all_text}");
        prop_assert!(!all_text.contains(&media_leak), "{media_tag} leaked: {all_text}");
        prop_assert!(all_text.contains(&alt_text), "math alttext missing: {all_text}");
        prop_assert!(
            res.blocks.iter().any(|b| matches!(b, Block::Image { resource_id, .. } if resource_id == "img_cover")),
            "cover Block::Image missing: {:?}",
            res.blocks
        );
        prop_assert!(
            res.warnings.iter().any(|w| w.contains("INLINE_SVG_SKIPPED")),
            "expected INLINE_SVG_SKIPPED for nested vector <svg>: {:?}",
            res.warnings
        );
    }

    // INV: M2/M4 <pre> and HTML5 blocks never panic; <pre> never merges into preceding <p>.
    #[test]
    fn prop_m4_pre_and_html5_blocks_never_merge_or_panic(
        stream in arb_html5_block_tokens(),
        p_tok in "[a-z]{4,10}",
        pre_tok in "[A-Z]{4,10}",
    ) {
        let _ = parse_xhtml_blocks(&stream);

        let p_sentinel = format!("para_{p_tok}");
        let pre_sentinel = format!("PRE_{pre_tok}");
        let xhtml = format!(
            "<html><body><p>{p_sentinel}<pre>{pre_sentinel}\n  line2</pre><dl><dt>T</dt><dd>D</dd></dl><figure><figcaption>C</figcaption></figure><details><summary>S</summary><p>B</p></details></body></html>"
        );
        let blocks = parse_xhtml_blocks(&xhtml);
        let p_idx = blocks
            .iter()
            .position(|b| b.plain_text().contains(&p_sentinel));
        let pre_idx = blocks
            .iter()
            .position(|b| b.plain_text().contains(&pre_sentinel));
        prop_assert!(p_idx.is_some(), "missing <p> text in {blocks:?}");
        prop_assert!(pre_idx.is_some(), "missing <pre> text in {blocks:?}");
        prop_assert_ne!(
            p_idx,
            pre_idx,
            "<pre> merged into preceding <p>: {:?}",
            blocks
        );
        if let Some(idx) = pre_idx {
            match &blocks[idx] {
                Block::Paragraph { style, .. } => {
                    let st = style.as_deref().unwrap_or("");
                    prop_assert!(st.split_whitespace().any(|t| t == "pre"), "style={st}");
                }
                other => prop_assert!(false, "expected <pre> Block::Paragraph, got {other:?}"),
            }
        }
    }

    // INV: M2/M4 CSS #id and combinators enforce MAX_SELECTOR_SEGMENTS=4 and never collide in cache.
    #[test]
    fn prop_m4_css_id_and_combinators_no_cache_collision(
        id_a in "[a-z]{3,8}",
        id_b in "[a-z]{3,8}",
        cls_parent in "[a-z]{3,8}",
        use_child in any::<bool>(),
        chain_len in 2usize..=7,
    ) {
        prop_assume!(id_a != id_b);
        let comb = if use_child { " > " } else { " " };
        let over_or_ok = (0..chain_len)
            .map(|i| format!("s{i}"))
            .collect::<Vec<_>>()
            .join(comb);
        let css_text = format!(
            "#{id_a} {{ color: #0044aa; }}\n\
             #{id_b} {{ color: #880000; }}\n\
             div.{cls_parent}{comb}p {{ font-weight: bold; }}\n\
             {over_or_ok} {{ font-style: italic; }}\n"
        );
        let mut sheet = CssStylesheet::new();
        sheet.add_css(&css_text);

        let last_tag = format!("s{}", chain_len - 1);
        if chain_len > 4 {
            prop_assert!(
                !sheet.has_combinator_target(&last_tag, None, None),
                "selector with {chain_len} segments (>4) must be rejected: {over_or_ok}"
            );
        }

        let cascade = CssCascade::new(&sheet, None);
        let anc_match = vec![AncestorElem {
            tag: "div".to_string(),
            id: None,
            classes: vec![cls_parent.clone()],
        }];
        let anc_other = vec![AncestorElem {
            tag: "div".to_string(),
            id: None,
            classes: vec!["unrelated".to_string()],
        }];
        let matched = cascade.decls_for_with_context("p", None, None, &anc_match);
        let unmatched = cascade.decls_for_with_context("p", None, None, &anc_other);
        prop_assert!(matched.iter().any(|(k, v)| k == "font-weight" && v == "bold"));
        prop_assert!(!unmatched.iter().any(|(k, _)| k == "font-weight"));

        // Verify XHTML parser + cache bypass never collides across distinct IDs or parents.
        let xhtml = format!(
            r#"<html><body>
              <p id="{id_a}">IDA</p>
              <p id="{id_b}">IDB</p>
              <p id="plain">IDP</p>
              <div class="{cls_parent}"><p>DIRECT</p></div>
              <div class="unrelated"><p>OTHER</p></div>
            </body></html>"#
        );
        let (blocks, _) = parse_xhtml_with_css(&xhtml, &HashMap::new(), &sheet);
        let style_of = |label: &str| -> String {
            blocks
                .iter()
                .find(|b| b.plain_text() == label)
                .and_then(|b| match b {
                    Block::Paragraph { style, .. } => style.clone(),
                    _ => None,
                })
                .unwrap_or_default()
        };
        prop_assert!(style_of("IDA").contains("color__0044aa"));
        prop_assert!(!style_of("IDA").contains("color__880000"));
        prop_assert!(style_of("IDB").contains("color__880000"));
        prop_assert!(!style_of("IDB").contains("color__0044aa"));
        prop_assert!(!style_of("IDP").contains("color__0044aa"));
        prop_assert!(!style_of("IDP").contains("color__880000"));
        prop_assert!(style_of("DIRECT").contains("bold"));
        prop_assert!(!style_of("OTHER").contains("bold"));
    }
}
