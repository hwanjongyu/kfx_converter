use super::*;

#[test]
fn test_p1_7_unclosed_void_html5_tags_in_head_body_and_footnotes() {
    let html = r#"<html>
<head>
  <meta charset="utf-8">
  <link rel="stylesheet" href="s.css">
  <base href="/">
</head>
<body>
  <p>Line 1<br>Line 2<wbr>!</p>
  <hr>
  <img src="fig.png" alt="Tom &amp; Jerry">
  <aside epub:type="footnote" id="fn1">
<p>Note line 1<br>Note line 2</p>
  </aside>
  <p>Sibling paragraph after footnote</p>
</body>
</html>"#;

    let (blocks, footnotes) = parse_xhtml_with_manifest(html, &HashMap::new());
    assert_eq!(
        footnotes.get("fn1").map(String::as_str),
        Some("Note line 1 Note line 2")
    );
    let texts: Vec<String> = blocks.iter().map(Block::plain_text).collect();
    assert!(texts.iter().any(|t| t == "Line 1\nLine 2!"));
    assert!(texts.iter().any(|t| t == "---"));
    assert!(texts.iter().any(|t| t == "Tom & Jerry"));
    assert!(
        texts
            .iter()
            .any(|t| t == "Sibling paragraph after footnote")
    );
}

#[test]
fn test_p1_11_plural_footnote_containers_and_backlinks() {
    let xhtml = r##"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
  <p>Main claim<a id="fnref1" href="#fn1" epub:type="noteref">1</a> and second<a id="fnref2" href="#fn2">2</a>.</p>
  <section epub:type="footnotes" id="footnotes">
<ol class="endnotes">
  <li id="fn1"><p>First distinct note. <a href="#fnref1" role="doc-backlink">Back</a></p></li>
  <li id="fn2"><p>Second distinct note. <a href="#fnref2" class="footnote-back">Back</a></p></li>
</ol>
  </section>
  <p>After footnotes</p>
</body>
</html>"##;

    let (blocks, footnotes) = parse_xhtml_with_manifest(xhtml, &HashMap::new());
    assert_eq!(footnotes.len(), 2, "footnotes: {:?}", footnotes);
    assert_eq!(
        footnotes.get("fn1").map(String::as_str),
        Some("First distinct note.")
    );
    assert_eq!(
        footnotes.get("fn2").map(String::as_str),
        Some("Second distinct note.")
    );
    assert!(!footnotes.contains_key("footnotes"));
    assert!(!footnotes.contains_key("fnref1"));
    assert!(blocks.iter().any(|b| b.plain_text() == "After footnotes"));
}

#[test]
fn test_p1_11_blockquote_p_center_flush_and_non_a_id_anchors() {
    let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <blockquote>
<p>Quoted one</p>
<p>Quoted two</p>
  </blockquote>
  <p>Open before center<center>Centered text</center></p>
  <section id="sec_anchor">
<h2 id="h_anchor">Heading</h2>
  </section>
  <p id="empty_p"></p>
  <ul><li id="li_anchor">List item</li></ul>
  <p>Inline <span id="span_anchor">target</span> end</p>
</body>
</html>"#;

    let blocks = parse_xhtml_blocks(xhtml);
    // Blockquote <p>s retain blockquote style
    let bq1 = &blocks[0];
    let bq2 = &blocks[1];
    assert_eq!(bq1.plain_text(), "Quoted one");
    assert_eq!(bq2.plain_text(), "Quoted two");
    assert!(bq1.resolved_style().is_blockquote);
    assert!(bq2.resolved_style().is_blockquote);

    // Open paragraph before <center> was flushed instead of discarded
    assert_eq!(blocks[2].plain_text(), "Open before center");
    assert_eq!(blocks[3].plain_text(), "Centered text");
    assert_eq!(
        blocks[3].resolved_style().alignment,
        crate::ir::TextAlignment::Center
    );

    // Non-<a> anchors captured
    let mut collected_anchors = Vec::new();
    for b in &blocks {
        match b {
            Block::Paragraph { spans, .. } | Block::Heading { spans, .. } => {
                for s in spans {
                    if let Some(ref a) = s.anchor_id {
                        collected_anchors.push(a.clone());
                    }
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    for cb in item {
                        if let Block::Paragraph { spans, .. } = cb {
                            for s in spans {
                                if let Some(ref a) = s.anchor_id {
                                    collected_anchors.push(a.clone());
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    for expected in [
        "sec_anchor",
        "h_anchor",
        "empty_p",
        "li_anchor",
        "span_anchor",
    ] {
        assert!(
            collected_anchors.iter().any(|a| a == expected),
            "Missing anchor '{}' in {:?}",
            expected,
            collected_anchors
        );
    }
}

#[test]
fn test_p1_11_nested_inline_styles_and_css_overrides() {
    let mut css = CssStylesheet::new();
    css.add_css(
        "p.epigraph { font-style: italic; text-align: center; } \
         span.accent { color: #003366; font-weight: bold; }",
    );

    let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <p class="epigraph" style="font-style: normal; text-align: left">Overridden epigraph</p>
  <p><b>outer <b>inner</b> <span style="font-weight: normal">normal</span> still bold</b></p>
  <p><span class="accent">a <i>b</i> c</span></p>
  <p><b>unclosed bold</p>
  <p>clean next paragraph</p>
</body>
</html>"#;

    let (blocks, _) = parse_xhtml_with_css(xhtml, &HashMap::new(), &css);
    assert_eq!(blocks.len(), 5);

    // 1. Cascaded + inline override on <p>
    if let Block::Paragraph { style, .. } = &blocks[0] {
        let st = style.as_deref().unwrap_or("");
        assert!(
            st.split_whitespace().any(|t| t == "align_left"),
            "st: {}",
            st
        );
        assert!(
            !st.split_whitespace().any(|t| t == "align_center"),
            "st: {}",
            st
        );
        assert!(
            st.split_whitespace().any(|t| t == "font_style_normal"),
            "st: {}",
            st
        );
        assert!(!st.split_whitespace().any(|t| t == "italic"), "st: {}", st);
    } else {
        panic!("expected paragraph 0");
    }

    // 2. Nested <b> + font-weight: normal override
    if let Block::Paragraph { spans, .. } = &blocks[1] {
        let find_span = |needle: &str| {
            spans
                .iter()
                .find(|s| s.text == needle)
                .unwrap_or_else(|| panic!("missing span {:?} in {:?}", needle, spans))
        };
        assert!(find_span("outer ").resolved_styles().format.bold);
        assert!(find_span("inner").resolved_styles().format.bold);
        let norm = find_span("normal");
        assert!(
            !norm.resolved_styles().format.bold,
            "font-weight: normal must suppress outer <b>: {:?}",
            norm
        );
        assert!(find_span(" still bold").resolved_styles().format.bold);
    } else {
        panic!("expected paragraph 1");
    }

    // 3. Outer <span> style preserved across inner <i>
    if let Block::Paragraph { spans, .. } = &blocks[2] {
        let b_span = spans.iter().find(|s| s.text == "b").unwrap();
        let b_st = b_span.style.as_deref().unwrap_or("");
        assert!(b_st.contains("color__003366"), "b_st: {}", b_st);
        assert!(
            b_st.split_whitespace().any(|t| t == "bold"),
            "b_st: {}",
            b_st
        );
        assert!(
            b_st.split_whitespace().any(|t| t == "italic"),
            "b_st: {}",
            b_st
        );
        let c_span = spans.iter().find(|s| s.text == " c").unwrap();
        assert!(
            c_span
                .style
                .as_deref()
                .unwrap_or("")
                .contains("color__003366")
        );
    } else {
        panic!("expected paragraph 2");
    }

    // 4. Unclosed <b> does not bleed past </p>
    if let Block::Paragraph { spans, .. } = &blocks[4] {
        assert!(!spans[0].resolved_styles().format.bold);
    } else {
        panic!("expected paragraph 4");
    }
}

#[test]
fn test_link_allowlist_self_closing_pending_anchor_order_and_dropcap_href() {
    // 1. Allowlisted external URIs vs blocked dangerous schemes + control char stripping
    assert_eq!(
        normalize_span_href("  HTTPS://Example.COM/Path?q=a%20b#frag  ", None).as_deref(),
        Some("https://Example.COM/Path?q=a%20b#frag")
    );
    assert_eq!(
        normalize_span_href("HTTP://example.com/ok", None).as_deref(),
        Some("http://example.com/ok")
    );
    assert_eq!(
        normalize_span_href("MAILTO:Reader@Example.com?subject=Hi%20All", None).as_deref(),
        Some("mailto:Reader@Example.com?subject=Hi%20All")
    );
    for bad in [
        "javascript:alert(1)",
        "java\nscript:alert(1)",
        "  \tjava\r\nscript:alert(1)",
        "data:text/html,<script>alert(1)</script>",
        "vbscript:msgbox(1)",
        "file:///etc/passwd",
        "about:blank",
        "blob:https://example.com/123",
        "ftp://example.com/file",
        "//evil.test/steal",
        "http://",
        "https://#onlyfrag",
        "mailto:",
        "   ",
    ] {
        assert_eq!(
            normalize_span_href(bad, None),
            None,
            "Dangerous/empty URI must be rejected: {:?}",
            bad
        );
    }

    // 2. Self-closing <a href="#x"/> emits no span; <a id="x"/> keeps anchor;
    //    nested <section id="footnotes"><ol><li id="fn1"><p>...</p> puts "fn1" at offset 0;
    //    has-dropcap preserves href on trailing remainder span.
    let xhtml = r##"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <p>Before<a href="#empty_only"/> middle <a id="kept_empty" href="#target"/> after</p>
  <p><a href="javascript:alert(1)"><b>Unsafe text</b></a></p>
  <p class="has-dropcap"><a id="dc_anc" href="#target">Once upon</a></p>
  <section id="footnotes">
<ol>
  <li id="fn1"><p>First note text</p></li>
</ol>
  </section>
</body>
</html>"##;

    let (blocks, _) = parse_xhtml_with_manifest(xhtml, &HashMap::new());
    // Paragraph 0: no zero-length span carrying href without anchor
    if let Block::Paragraph { spans, .. } = &blocks[0] {
        assert!(
            !spans
                .iter()
                .any(|s| s.text.is_empty() && s.anchor_id.is_none()),
            "Self-closing <a href/> without id must not emit empty span: {:?}",
            spans
        );
        assert!(
            spans
                .iter()
                .any(|s| s.anchor_id.as_deref() == Some("kept_empty") && s.text.is_empty())
        );
    } else {
        panic!("Expected paragraph 0");
    }

    // Paragraph 1: blocked javascript: drops href while keeping inner bold text intact
    if let Block::Paragraph { spans, .. } = &blocks[1] {
        assert_eq!(spans[0].text, "Unsafe text");
        assert_eq!(spans[0].href, None);
        assert!(spans[0].resolved_styles().format.bold);
    } else {
        panic!("Expected paragraph 1");
    }

    // Paragraph 2: dropcap preserves href on both initial letter and remainder
    if let Block::Paragraph { spans, .. } = &blocks[2] {
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].text, "O");
        assert_eq!(spans[0].anchor_id.as_deref(), Some("dc_anc"));
        assert_eq!(spans[0].href.as_deref(), Some("#target"));
        assert_eq!(spans[1].text, "nce upon");
        assert_eq!(spans[1].anchor_id, None);
        assert_eq!(spans[1].href.as_deref(), Some("#target"));
    } else {
        panic!("Expected paragraph 2");
    }

    // List block: "footnotes" and "fn1" both emitted at offset 0 BEFORE "First note text"
    if let Block::List { items, .. } = &blocks[3] {
        if let Block::Paragraph { spans, .. } = &items[0][0] {
            let mut offset = 0usize;
            let mut anc_offsets = Vec::new();
            for s in spans {
                if let Some(ref anc) = s.anchor_id {
                    anc_offsets.push((anc.as_str(), offset));
                }
                offset += s.text.chars().count();
            }
            assert!(
                anc_offsets.contains(&("footnotes", 0)),
                "Expected footnotes at offset 0, got {:?}",
                anc_offsets
            );
            assert!(
                anc_offsets.contains(&("fn1", 0)),
                "Expected fn1 at offset 0 (not end of span), got {:?}",
                anc_offsets
            );
        } else {
            panic!("Expected list item paragraph");
        }
    } else {
        panic!("Expected list block");
    }
}

#[test]
fn test_normalize_span_href_query_stripping_and_standalone_relative() {
    // Standalone mode (link_ctx == None) preserves decoded relative paths + fragments,
    // strips internal ?query suffixes, and returns None for bare "#".
    assert_eq!(
        normalize_span_href("../Text/ch%202.xhtml?ver=1#sec%201", None).as_deref(),
        Some("../Text/ch 2.xhtml#sec 1")
    );
    assert_eq!(normalize_span_href("#", None), None);
    assert_eq!(
        normalize_span_href("#sec%201", None).as_deref(),
        Some("#sec 1")
    );

    // Chapter context resolves relative path after stripping ?query and decoding %20
    let mut href_to_section = HashMap::new();
    href_to_section.insert("OEBPS/Text/ch 2.xhtml".to_string(), "section_2".to_string());
    let ctx = XhtmlLinkContext {
        current_section_id: "section_1",
        current_chapter_dir: "OEBPS/Part1",
        href_to_section: &href_to_section,
        href_lc_to_section: None,
    };
    assert_eq!(
        normalize_span_href("../Text/ch%202.xhtml?cache=bust#sec%201", Some(&ctx)).as_deref(),
        Some("section_2#sec 1")
    );
}

#[test]
fn test_normalize_span_href_rejects_encoded_schemes_and_backslash_protocol_relative() {
    let mut href_to_section = HashMap::new();
    href_to_section.insert("OEBPS/Text/ch1.xhtml".to_string(), "section_1".to_string());
    // Even if a malicious/broken manifest ever mapped these keys, post-decode URI check rejects them
    href_to_section.insert("javascript:alert(1)".to_string(), "section_1".to_string());
    href_to_section.insert("file:///etc/passwd".to_string(), "section_1".to_string());
    href_to_section.insert("data:text/html,hi".to_string(), "section_1".to_string());
    let ctx = XhtmlLinkContext {
        current_section_id: "section_1",
        current_chapter_dir: "OEBPS/Text",
        href_to_section: &href_to_section,
        href_lc_to_section: None,
    };

    let blocked_cases = [
        "javascript%3Aalert(1)",
        "JAVASCRIPT%3aalert(1)",
        "data%3Atext/html,hi",
        "file%3A///etc/passwd",
        r"\\attacker.example\share",
        r"/\attacker.example/share",
        r"\/attacker.example/share",
        "./javascript%3Aalert(1)",
        r"./\\evil.com\path",
        "%2F%2Fevil.com/path",
        "https%3A//evil.com/path",
        "\u{0085}javascript:alert(1)",
        "javascript\u{0085}:alert(1)",
        "mailto:user @example.com",
    ];

    for bad in blocked_cases {
        assert_eq!(
            normalize_span_href(bad, None),
            None,
            "Expected None (link_ctx=None) for blocked href: {:?}",
            bad
        );
        assert_eq!(
            normalize_span_href(bad, Some(&ctx)),
            None,
            "Expected None (link_ctx=Some) for blocked href: {:?}",
            bad
        );
    }
}

#[test]
fn test_p2_15_block_anchor_marks_stack_prevents_li_empty_p_leak() {
    let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <ul>
<li id="fn1"><p></p></li>
<li>Next</li>
  </ul>
</body>
</html>"#;
    let blocks = parse_xhtml_blocks(xhtml);
    assert_eq!(blocks.len(), 1);
    let Block::List { items, .. } = &blocks[0] else {
        panic!("Expected list block, got {:?}", blocks);
    };
    assert_eq!(items.len(), 2, "items: {:?}", items);

    // First <li> must contain "fn1"
    let li1_anchors: Vec<&str> = items[0]
        .iter()
        .flat_map(|b| match b {
            Block::Paragraph { spans, .. } | Block::Heading { spans, .. } => spans.as_slice(),
            _ => &[],
        })
        .filter_map(|s| s.anchor_id.as_deref())
        .collect();
    assert_eq!(li1_anchors, vec!["fn1"]);

    // Second <li> must NOT inherit leaked "fn1"
    let li2_anchors: Vec<&str> = items[1]
        .iter()
        .flat_map(|b| match b {
            Block::Paragraph { spans, .. } | Block::Heading { spans, .. } => spans.as_slice(),
            _ => &[],
        })
        .filter_map(|s| s.anchor_id.as_deref())
        .collect();
    assert!(
        li2_anchors.is_empty(),
        "fn1 must not leak to next <li>: {:?}",
        items[1]
    );
    assert_eq!(items[1][0].plain_text(), "Next");
}

#[test]
fn test_p2_15_img_in_heading_preserves_heading_and_figure_anchors() {
    let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <h1 style="text-align: center">Head <img id="i1" src="a.jpg" alt="Pic"/> Tail</h1>
  <figure id="fig1"><img src="b.jpg" alt="Fig1"/></figure>
  <p>After fig1</p>
  <figure id="fig2"><img id="photo2" src="c.jpg" alt="Fig2"/></figure>
  <p>After fig2</p>
</body>
</html>"#;
    let blocks = parse_xhtml_blocks(xhtml);
    assert_eq!(blocks.len(), 8, "blocks: {:#?}", blocks);

    // <h1> split by <img> preserves Block::Heading, level 1, and style on both halves
    match &blocks[0] {
        Block::Heading {
            level,
            spans,
            style,
            ..
        } => {
            assert_eq!(*level, 1);
            assert_eq!(spans[0].text, "Head ");
            assert!(style.as_deref().unwrap_or("").contains("align_center"));
        }
        other => panic!("Expected Heading before img, got {:?}", other),
    }
    match &blocks[1] {
        Block::Image {
            id, resource_id, ..
        } => {
            assert_eq!(id, "i1");
            assert_eq!(resource_id, "a.jpg");
        }
        other => panic!("Expected Image i1, got {:?}", other),
    }
    match &blocks[2] {
        Block::Heading {
            level,
            spans,
            style,
            ..
        } => {
            assert_eq!(*level, 1);
            assert_eq!(spans[0].text, " Tail");
            assert!(style.as_deref().unwrap_or("").contains("align_center"));
        }
        other => panic!("Expected Heading after img, got {:?}", other),
    }

    // <figure id="fig1"><img src="b.jpg"/></figure> binds fig1 directly to Block::Image.id
    match &blocks[3] {
        Block::Image {
            id, resource_id, ..
        } => {
            assert_eq!(id, "fig1");
            assert_eq!(resource_id, "b.jpg");
        }
        other => panic!("Expected Image fig1, got {:?}", other),
    }
    match &blocks[4] {
        Block::Paragraph { spans, .. } => {
            assert_eq!(spans[0].text, "After fig1");
            assert!(spans.iter().all(|s| s.anchor_id.is_none()));
        }
        other => panic!("Expected Paragraph after fig1, got {:?}", other),
    }

    // <figure id="fig2"><img id="photo2" src="c.jpg"/></figure> keeps both anchors before/on image
    match &blocks[5] {
        Block::Paragraph { spans, .. } => {
            assert_eq!(spans.len(), 1);
            assert_eq!(spans[0].text, "");
            assert_eq!(spans[0].anchor_id.as_deref(), Some("fig2"));
        }
        other => panic!("Expected anchor-marker paragraph for fig2, got {:?}", other),
    }
    match &blocks[6] {
        Block::Image { id, .. } => assert_eq!(id, "photo2"),
        other => panic!("Expected Image photo2, got {:?}", other),
    }
    match &blocks[7] {
        Block::Paragraph { spans, .. } => {
            assert_eq!(spans[0].text, "After fig2");
            assert!(spans.iter().all(|s| s.anchor_id.is_none()));
        }
        other => panic!("Expected Paragraph after fig2, got {:?}", other),
    }
}

#[test]
fn test_p2_15_nested_tables_list_routing_anchor_containment_and_eof_flush() {
    // 1. Nested table inside <td>, <td id> containment, empty <td/>, block tags & <img> inside <td>,
    //    and heading flush before <table>.
    let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <h2>Before table</h2>
  <table id="tbl1">
<tr id="row1">
  <td id="c1"><p>OuterA</p><table><tr><td id="inner_c">Inner1</td><td>Inner2</td></tr></table><p>OuterB</p><img id="td_img" src="x.jpg" alt="Icon"/></td>
  <td/>
  <td>Col3</td>
</tr>
<tr>
  <td>Row2A</td>
  <td>Row2B</td>
</tr>
  </table>
  <p>Post table</p>
  <ul>
<li>Intro<table><tr><td>L1</td><td>L2</td></tr></table></li>
  </ul>
</body>
</html>"#;
    let blocks = parse_xhtml_blocks(xhtml);
    assert_eq!(blocks.len(), 4, "blocks: {:#?}", blocks);
    assert!(matches!(&blocks[0], Block::Heading { level: 2, .. }));
    assert_eq!(blocks[0].plain_text(), "Before table");

    match &blocks[1] {
        Block::Table { id, rows, .. } => {
            assert_eq!(id, "tbl1");
            assert_eq!(rows.len(), 2);
            assert_eq!(rows[0].len(), 3);
            assert_eq!(rows[0][0], "OuterA Inner1 Inner2 OuterB Icon");
            assert_eq!(rows[0][1], "");
            assert_eq!(rows[0][2], "Col3");
            assert_eq!(rows[1], vec!["Row2A", "Row2B"]);
        }
        other => panic!("Expected Table, got {:?}", other),
    }

    // Neither row1, c1, inner_c, nor td_img leaked onto Post table
    match &blocks[2] {
        Block::Paragraph { spans, .. } => {
            assert_eq!(spans[0].text, "Post table");
            assert!(
                spans.iter().all(|s| s.anchor_id.is_none()),
                "Table cell anchors leaked: {:?}",
                spans
            );
        }
        other => panic!("Expected Post table paragraph, got {:?}", other),
    }

    // Table inside <li> routed into Block::List item blocks after Intro paragraph
    match &blocks[3] {
        Block::List { items, .. } => {
            assert_eq!(items.len(), 1);
            assert_eq!(items[0].len(), 2, "list item blocks: {:?}", items[0]);
            assert_eq!(items[0][0].plain_text(), "Intro");
            match &items[0][1] {
                Block::Table { rows, .. } => assert_eq!(rows, &vec![vec!["L1", "L2"]]),
                other => panic!("Expected Table inside list item, got {:?}", other),
            }
        }
        other => panic!("Expected List block, got {:?}", other),
    }

    // 2. Unclosed table at EOF flushes cleanly (and contains <td id>)
    let eof_xhtml = r#"<html><body><table id="unclosed"><tr><td id="eof_td">Cell A</td><td>Cell B"#;
    let eof_blocks = parse_xhtml_blocks(eof_xhtml);
    assert_eq!(eof_blocks.len(), 1, "eof_blocks: {:?}", eof_blocks);
    match &eof_blocks[0] {
        Block::Table { id, rows, .. } => {
            assert_eq!(id, "unclosed");
            assert_eq!(rows, &vec![vec!["Cell A", "Cell B"]]);
        }
        other => panic!("Expected unclosed Table at EOF, got {:?}", other),
    }
}

#[test]
fn test_p2_16_bounded_tag_stacks_deep_nesting_exits_cleanly() {
    let deep_divs_open = "<div>".repeat(1_000);
    let deep_spans_open = "<span><b>".repeat(600);
    let deep_spans_close = "</b></span>".repeat(600);
    let deep_bq_open = "<blockquote>".repeat(400);
    let deep_bq_close = "</blockquote>".repeat(400);

    let xhtml = format!(
        concat!(
            "<html>",
            "<head>{divs}</head>",
            "<body>",
            "<aside epub:type=\"footnote\" id=\"fn1\">{divs}Note body</aside>",
            "<p>{spans}Deep text{spans_close}</p>",
            "<p><b>{spans}Unclosed deep inline</p>",
            "<p>Clean after unclosed</p>",
            "{bq_open}<p>Quoted</p>{bq_close}",
            "<p>Plain after blockquote</p>",
            "</body></html>"
        ),
        divs = deep_divs_open,
        spans = deep_spans_open,
        spans_close = deep_spans_close,
        bq_open = deep_bq_open,
        bq_close = deep_bq_close,
    );

    let (blocks, footnotes) = parse_xhtml_with_manifest(&xhtml, &HashMap::new());
    assert_eq!(
        footnotes.get("fn1").map(String::as_str),
        Some("Note body"),
        "Footnote sentinel must exit cleanly despite 1,000 unclosed inner divs"
    );
    let texts: Vec<String> = blocks.iter().map(Block::plain_text).collect();
    assert!(texts.iter().any(|t| t == "Deep text"), "texts: {:?}", texts);
    assert!(
        texts.iter().any(|t| t == "Clean after unclosed"),
        "texts: {:?}",
        texts
    );
    // Clean paragraph after unclosed deep <b><span> must not inherit bold
    let clean_p = blocks
        .iter()
        .find(|b| b.plain_text() == "Clean after unclosed")
        .unwrap();
    if let Block::Paragraph { spans, .. } = clean_p {
        assert!(!spans[0].resolved_styles().format.bold);
    }
    // Quoted paragraph has blockquote style, and paragraph after all </blockquote>s does not
    let quoted_p = blocks.iter().find(|b| b.plain_text() == "Quoted").unwrap();
    assert!(quoted_p.resolved_style().is_blockquote);
    let plain_p = blocks
        .iter()
        .find(|b| b.plain_text() == "Plain after blockquote")
        .unwrap();
    assert!(!plain_p.resolved_style().is_blockquote);
}

#[test]
fn test_span_unstyled_unknown_classes_do_not_leak_as_kfx_styles() {
    let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <p><span class="sub">Sub</span> <span class="sup">Sup</span> <span class="code">Code</span> <span class="bold">Bold</span> <span class="italic">Italic</span> <span class="underline">Underline</span> <span class="strike">Strike</span> <span class="noteref">Ref</span></p>
  <p><span class="dropcap">T</span>he <span class="small-caps">Small</span> and <span class="all-caps">Loud</span></p>
</body>
</html>"#;

    let empty_css = CssStylesheet::new();
    let (blocks, _) = parse_xhtml_with_css(xhtml, &HashMap::new(), &empty_css);
    assert_eq!(blocks.len(), 2);

    // 1. Unstyled raw class names must NOT leak into SpanStyles formatting or custom_classes
    match &blocks[0] {
        Block::Paragraph { spans, .. } => {
            for label in [
                "Sub",
                "Sup",
                "Code",
                "Bold",
                "Italic",
                "Underline",
                "Strike",
                "Ref",
            ] {
                let span = spans
                    .iter()
                    .find(|s| s.text.trim() == label)
                    .unwrap_or_else(|| panic!("Missing span {label:?}: {spans:?}"));
                assert_eq!(
                    span.resolved_styles(),
                    crate::ir::SpanStyles::default(),
                    "Unstyled span {label:?} leaked styles: {:?}",
                    span.style
                );
            }
        }
        other => panic!("Expected Paragraph, got {:?}", other),
    }

    // 2. Semantic allowlisted classes (`dropcap`, `small-caps`, `all-caps`) continue working
    match &blocks[1] {
        Block::Paragraph { spans, .. } => {
            let dropcap_span = spans.iter().find(|s| s.text == "T").unwrap();
            assert_eq!(
                dropcap_span.resolved_styles().dropcap,
                crate::ir::DropCapStyle::StandardSingleChar
            );
            let sc_span = spans.iter().find(|s| s.text == "Small").unwrap();
            assert!(sc_span.resolved_styles().format.small_caps);
            let uc_span = spans.iter().find(|s| s.text == "Loud").unwrap();
            assert!(uc_span.resolved_styles().format.uppercase);
        }
        other => panic!("Expected Paragraph, got {:?}", other),
    }

    // 3. CSS-backed `.sub { font-weight: bold; }` applies `bold` without leaking `subscript`
    let mut book_css = CssStylesheet::new();
    book_css.add_css(".sub { font-weight: bold; }");
    let (styled_blocks, _) = parse_xhtml_with_css(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><body><p><span class="sub">StyledSub</span></p></body></html>"#,
        &HashMap::new(),
        &book_css,
    );
    assert_eq!(styled_blocks.len(), 1);
    match &styled_blocks[0] {
        Block::Paragraph { spans, .. } => {
            let st = spans[0].resolved_styles();
            assert!(st.format.bold, "CSS-backed .sub should be bold: {:?}", st);
            assert!(
                !st.format.subscript,
                "CSS-backed .sub must not leak raw subscript token: {:?}",
                st
            );
        }
        other => panic!("Expected Paragraph, got {:?}", other),
    }
}

#[test]
fn test_parse_xhtml_with_warnings_reports_malformed_xml_and_preserves_prefix() {
    let empty_css = CssStylesheet::new();

    // 1. Well-formed XHTML produces zero warnings
    let valid_xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <p>Clean paragraph.</p>
</body>
</html>"#;
    let ok_res = parse_xhtml_with_warnings(valid_xhtml, &HashMap::new(), &empty_css, None);
    assert!(
        ok_res.warnings.is_empty(),
        "Well-formed XHTML must produce no warnings, got: {:?}",
        ok_res.warnings
    );
    assert_eq!(ok_res.blocks.len(), 1);
    assert_eq!(ok_res.blocks[0].plain_text(), "Clean paragraph.");

    // 2. Malformed XML emits byte-offset warning and preserves already-parsed prefix blocks
    let malformed_xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <p>Valid prefix paragraph.</p>
  <p>Broken <span class="unterminated>trailing text</p>
</body>
</html>"#;
    let err_res = parse_xhtml_with_warnings(malformed_xhtml, &HashMap::new(), &empty_css, None);
    assert!(
        err_res
            .warnings
            .iter()
            .any(|w| w.contains("XHTML parse error at byte offset")),
        "Expected XHTML parse error diagnostic warning, got: {:?}",
        err_res.warnings
    );
    assert!(
        err_res
            .blocks
            .iter()
            .any(|b| b.plain_text() == "Valid prefix paragraph."),
        "Valid blocks before the syntax error must be preserved: {:?}",
        err_res.blocks
    );
}

#[test]
fn test_stage3a_table_rich_spans_formatting_isolation_and_anchor_containment() {
    // 1. Direct trim_cell_spans test: preserves empty-text anchor markers and clears
    //    style/href on whitespace-only anchor spans.
    let mut raw_spans = vec![
        TextSpan {
            text: "   ".to_string(),
            style: Some("bold".to_string()),
            anchor_id: Some("lead_anc".to_string()),
            href: Some("#x".to_string()),
            ruby: None,
        },
        TextSpan {
            text: "  Hello ".to_string(),
            style: Some("italic".to_string()),
            anchor_id: None,
            href: None,
            ruby: None,
        },
        TextSpan {
            text: "World  ".to_string(),
            style: None,
            anchor_id: None,
            href: None,
            ruby: None,
        },
        TextSpan {
            text: " \n ".to_string(),
            style: Some("underline".to_string()),
            anchor_id: Some("trail_anc".to_string()),
            href: Some("#y".to_string()),
            ruby: None,
        },
    ];
    trim_cell_spans(&mut raw_spans);
    assert_eq!(raw_spans.len(), 4);
    assert_eq!(raw_spans[0].text, "");
    assert_eq!(raw_spans[0].anchor_id.as_deref(), Some("lead_anc"));
    assert_eq!(raw_spans[0].style, None);
    assert_eq!(raw_spans[0].href, None);
    assert_eq!(raw_spans[1].text, "Hello ");
    assert_eq!(raw_spans[2].text, "World");
    assert_eq!(raw_spans[3].text, "");
    assert_eq!(raw_spans[3].anchor_id.as_deref(), Some("trail_anc"));
    assert_eq!(raw_spans[3].style, None);
    assert_eq!(raw_spans[3].href, None);

    // 2. Full XHTML table with anchors, formatting, links, ruby, <p>/<hr>, unclosed tags,
    //    empty <td id/>, and nested <table> inside <td>.
    let xhtml = r##"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <table id="tbl_rich">
<tr id="tr_hdr">
  <th id="th_1"><b>Header</b> <a href="#ref1">Link</a></th>
  <td id="td_empty"/>
</tr>
<tr>
  <td id="td_unclosed"><b><a href="#bleed">Unclosed</td>
  <td>CleanCell <ruby>漢<rt>かん</rt></ruby></td>
</tr>
<tr>
  <td><p id="inner_p">Before</p><hr/><table id="nested_tbl"><tr><td id="nc1"><i>N1</i></td><td><a href="#n2">N2</a></td></tr></table><a id="empty_a"/>After</td>
  <td><p>P1</p><div>P2</div></td>
</tr>
  </table>
  <p>Post table clean</p>
</body>
</html>"##;

    let blocks = parse_xhtml_blocks(xhtml);
    assert_eq!(blocks.len(), 2, "blocks: {:#?}", blocks);

    let Block::Table {
        id,
        rows,
        cell_spans,
    } = &blocks[0]
    else {
        panic!("Expected Table, got {:?}", blocks[0]);
    };
    assert_eq!(id, "tbl_rich");
    assert_eq!(rows.len(), 3);
    assert_eq!(cell_spans.len(), 3);

    // 1:1 parity between rows[r][c] and cell_spans[r][c]
    for (r_idx, (row, span_row)) in rows.iter().zip(cell_spans.iter()).enumerate() {
        assert_eq!(row.len(), span_row.len(), "row {r_idx} column count");
        for (c_idx, (plain, spans)) in row.iter().zip(span_row.iter()).enumerate() {
            let joined: String = spans.iter().map(|s| s.text.as_str()).collect();
            assert_eq!(plain, &joined, "mismatch at cell ({r_idx}, {c_idx})");
        }
    }

    // Row 0: <tr id="tr_hdr"> and <th id="th_1"> contained in (0, 0); <td id="td_empty"/> in (0, 1)
    let r0c0_anchors: Vec<&str> = cell_spans[0][0]
        .iter()
        .filter_map(|s| s.anchor_id.as_deref())
        .collect();
    assert_eq!(r0c0_anchors, vec!["tr_hdr", "th_1"]);
    assert!(
        cell_spans[0][0]
            .iter()
            .any(|s| s.text == "Header" && s.resolved_styles().format.bold)
    );
    assert!(
        cell_spans[0][0]
            .iter()
            .any(|s| s.text == "Link" && s.href.as_deref() == Some("#ref1"))
    );
    assert_eq!(rows[0][1], "");
    assert_eq!(
        cell_spans[0][1]
            .iter()
            .filter_map(|s| s.anchor_id.as_deref())
            .collect::<Vec<_>>(),
        vec!["td_empty"]
    );

    // Row 1: unclosed <b><a href="#bleed"> does NOT bleed into cell (1, 1)
    assert_eq!(rows[1][0], "Unclosed");
    assert!(
        cell_spans[1][0]
            .iter()
            .any(|s| s.anchor_id.as_deref() == Some("td_unclosed"))
    );
    assert_eq!(rows[1][1], "CleanCell 漢");
    assert!(
        cell_spans[1][1]
            .iter()
            .all(|s| { !s.resolved_styles().format.bold && s.href.is_none() })
    );
    assert!(
        cell_spans[1][1]
            .iter()
            .any(|s| s.text == "漢" && s.ruby.as_deref() == Some("かん"))
    );

    // Row 2: nested table preserves child styles/links/anchors and <hr/> appends ---
    assert_eq!(rows[2][0], "Before --- N1 N2 After");
    assert!(
        cell_spans[2][0]
            .iter()
            .any(|s| s.anchor_id.as_deref() == Some("inner_p"))
    );
    assert!(
        cell_spans[2][0]
            .iter()
            .any(|s| s.anchor_id.as_deref() == Some("nested_tbl"))
    );
    assert!(
        cell_spans[2][0]
            .iter()
            .any(|s| s.anchor_id.as_deref() == Some("nc1")
                && s.text == "N1"
                && s.resolved_styles().format.italic)
    );
    assert!(
        cell_spans[2][0]
            .iter()
            .any(|s| s.text == "N2" && s.href.as_deref() == Some("#n2"))
    );
    assert!(
        cell_spans[2][0]
            .iter()
            .any(|s| s.anchor_id.as_deref() == Some("empty_a"))
    );
    assert_eq!(rows[2][1], "P1 P2");

    // Post-table paragraph has no leaked bold, href, or table anchors
    match &blocks[1] {
        Block::Paragraph { spans, .. } => {
            assert_eq!(spans.len(), 1);
            assert_eq!(spans[0].text, "Post table clean");
            assert!(!spans[0].resolved_styles().format.bold);
            assert!(spans[0].href.is_none());
            assert!(spans[0].anchor_id.is_none());
        }
        other => panic!("Expected clean post-table Paragraph, got {:?}", other),
    }

    // 3. Unclosed table at EOF flushes cell_spans 1:1 with rows and contains anchors
    let eof_blocks = parse_xhtml_blocks(r#"<html><body><table><tr><td id="eof_c"><b>A"#);
    assert_eq!(eof_blocks.len(), 1);
    match &eof_blocks[0] {
        Block::Table {
            rows, cell_spans, ..
        } => {
            assert_eq!(rows, &vec![vec!["A"]]);
            assert_eq!(cell_spans[0][0][0].text, "A");
            assert_eq!(cell_spans[0][0][0].anchor_id.as_deref(), Some("eof_c"));
            assert!(cell_spans[0][0][0].resolved_styles().format.bold);
        }
        other => panic!("Expected Table at EOF, got {:?}", other),
    }
}

#[test]
fn test_stage3b_image_links_svg_xlink_and_in_cell_img() {
    let xhtml = r##"<html xmlns="http://www.w3.org/1999/xhtml" xmlns:xlink="http://www.w3.org/1999/xlink">
<body>
  <p><a href="#t1"><img src="fig1.png" alt="Diagram"/></a></p>
  <p><a id="a_img" href="ch2.xhtml#fig"><img src="fig2.png"/></a></p>
  <svg><a xlink:href="#svg_t"><image xlink:href="vec.svg"/></a></svg>
  <p><a href="javascript:alert(1)"><img src="blocked.png"/></a></p>
  <table>
<tr>
  <td id="c_img"><a id="cell_a" href="#cell_t"><img id="img_id" src="icon.png" alt="Cell Img"/></a></td>
  <td><img id="no_alt_img" src="empty.png" alt=""/></td>
</tr>
  </table>
</body>
</html>"##;

    let blocks = parse_xhtml_blocks(xhtml);
    assert_eq!(blocks.len(), 5, "blocks: {:#?}", blocks);

    match &blocks[0] {
        Block::Image {
            resource_id,
            alt,
            href,
            ..
        } => {
            assert_eq!(resource_id, "fig1.png");
            assert_eq!(alt.as_deref(), Some("Diagram"));
            assert_eq!(href.as_deref(), Some("#t1"));
        }
        other => panic!("Expected linked Image 1, got {:?}", other),
    }

    // <a id="a_img" href="ch2.xhtml#fig"><img src="fig2.png"/></a> adopts a_img without dangling span
    match &blocks[1] {
        Block::Image {
            id,
            resource_id,
            href,
            ..
        } => {
            assert_eq!(id, "a_img");
            assert_eq!(resource_id, "fig2.png");
            assert_eq!(href.as_deref(), Some("ch2.xhtml#fig"));
        }
        other => panic!("Expected linked Image 2, got {:?}", other),
    }

    // SVG <a xlink:href><image xlink:href/></a>
    match &blocks[2] {
        Block::Image {
            resource_id, href, ..
        } => {
            assert_eq!(resource_id, "vec.svg");
            assert_eq!(href.as_deref(), Some("#svg_t"));
        }
        other => panic!("Expected SVG linked Image 3, got {:?}", other),
    }

    // Blocked href degrades cleanly to href: None
    match &blocks[3] {
        Block::Image {
            resource_id, href, ..
        } => {
            assert_eq!(resource_id, "blocked.png");
            assert_eq!(*href, None);
        }
        other => panic!("Expected unlinked blocked Image 4, got {:?}", other),
    }

    // In-cell <img> emits linked TextSpan for alt and retains anchor when alt is empty
    match &blocks[4] {
        Block::Table {
            rows, cell_spans, ..
        } => {
            assert_eq!(rows[0][0], "Cell Img");
            let img_span = cell_spans[0][0]
                .iter()
                .find(|s| s.text == "Cell Img")
                .expect("missing Cell Img span");
            assert_eq!(img_span.href.as_deref(), Some("#cell_t"));
            assert_eq!(img_span.anchor_id.as_deref(), Some("cell_a"));
            let cell0_anchors: Vec<&str> = cell_spans[0][0]
                .iter()
                .filter_map(|s| s.anchor_id.as_deref())
                .collect();
            assert_eq!(cell0_anchors, vec!["c_img", "img_id", "cell_a"]);

            assert_eq!(rows[0][1], "");
            let cell1_anchors: Vec<&str> = cell_spans[0][1]
                .iter()
                .filter_map(|s| s.anchor_id.as_deref())
                .collect();
            assert_eq!(cell1_anchors, vec!["no_alt_img"]);
        }
        other => panic!("Expected Table block 5, got {:?}", other),
    }
}

#[test]
fn test_stage3c_link_pseudo_css_resolution_and_last_wins_cleanup() {
    let mut book_css = CssStylesheet::new();
    book_css.add_css(
        r#"
        a:link { color: #0044AA; text-decoration: underline; font-weight: bold; }
        a:visited { color: purple; font-style: italic; }
        a.plain:link { text-decoration: none; font-weight: normal; color: #006633; }
        a.plain:visited { font-style: normal; color: navy; }
        "#,
    );

    let xhtml = r##"<html xmlns="http://www.w3.org/1999/xhtml">
<body>
  <p><a href="#ch2">Default</a> <a class="plain" href="#ch3"><span style="color: #880000">Plain</span></a> <a id="anc_only">AnchorOnly</a> <a href="javascript:void(0)">Blocked</a></p>
</body>
</html>"##;

    let (blocks, _) = parse_xhtml_with_css(xhtml, &HashMap::new(), &book_css);
    assert_eq!(blocks.len(), 1);
    let Block::Paragraph { spans, .. } = &blocks[0] else {
        panic!("Expected Paragraph, got {:?}", blocks[0]);
    };

    let def_span = spans.iter().find(|s| s.text == "Default").unwrap();
    let def_classes = &def_span.resolved_styles().custom_classes;
    assert!(
        def_classes
            .iter()
            .any(|c| c == "link_unvisited_color_0044AA")
    );
    assert!(def_classes.iter().any(|c| c == "link_unvisited_underline"));
    assert!(def_classes.iter().any(|c| c == "link_unvisited_bold"));
    assert!(def_classes.iter().any(|c| c == "link_visited_color_800080"));
    assert!(def_classes.iter().any(|c| c == "link_visited_italic"));

    // .plain overrides replace prior unvisited/visited tokens cleanly (last-wins),
    // while inner <span style="color: #880000"> keeps its own color token without clobbering link_state colors.
    let plain_span = spans.iter().find(|s| s.text == "Plain").unwrap();
    let plain_classes = &plain_span.resolved_styles().custom_classes;
    assert!(
        plain_classes
            .iter()
            .any(|c| c == "link_unvisited_underline_none")
    );
    assert!(
        !plain_classes
            .iter()
            .any(|c| c == "link_unvisited_underline")
    );
    assert!(
        plain_classes
            .iter()
            .any(|c| c == "link_unvisited_weight_normal")
    );
    assert!(!plain_classes.iter().any(|c| c == "link_unvisited_bold"));
    assert!(
        plain_classes
            .iter()
            .any(|c| c == "link_unvisited_color_006633")
    );
    assert!(
        !plain_classes
            .iter()
            .any(|c| c == "link_unvisited_color_0044AA")
    );
    assert!(
        plain_classes
            .iter()
            .any(|c| c == "link_visited_style_normal")
    );
    assert!(!plain_classes.iter().any(|c| c == "link_visited_italic"));
    assert!(
        plain_classes
            .iter()
            .any(|c| c == "link_visited_color_000080")
    );
    assert!(
        !plain_classes
            .iter()
            .any(|c| c == "link_visited_color_800080")
    );
    assert!(plain_classes.iter().any(|c| c == "color__880000"));

    // Non-href and blocked-href anchors must NOT receive link_unvisited_* / link_visited_* tokens
    for label in ["AnchorOnly", "Blocked"] {
        let s = spans.iter().find(|s| s.text == label).unwrap();
        let classes = &s.resolved_styles().custom_classes;
        assert!(
            classes
                .iter()
                .all(|c| !c.starts_with("link_unvisited_") && !c.starts_with("link_visited_")),
            "Anchor {label} unexpectedly received link-state tokens: {classes:?}"
        );
    }

    // Direct last-wins check across stacked style_stack frames in resolve_active_span_attrs
    let stack = vec![
        StyleFrameKind::Inline {
            tag: b"a".to_vec(),
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            sup: false,
            sub: false,
            code: false,
            css_tokens: vec![
                "link_unvisited_underline".to_string(),
                "link_unvisited_bold".to_string(),
                "link_unvisited_color_0044AA".to_string(),
                "link_visited_italic".to_string(),
                "link_visited_color_800080".to_string(),
            ],
            href: Some("#x".to_string()),
            anchor: None,
            is_noteref: false,
            emitted_span: false,
        },
        StyleFrameKind::Inline {
            tag: b"span".to_vec(),
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            sup: false,
            sub: false,
            code: false,
            css_tokens: vec![
                "link_unvisited_underline_none".to_string(),
                "link_unvisited_weight_normal".to_string(),
                "link_unvisited_color_006633".to_string(),
                "link_visited_style_normal".to_string(),
                "link_visited_color_000080".to_string(),
            ],
            href: None,
            anchor: None,
            is_noteref: false,
            emitted_span: false,
        },
    ];
    let attrs = resolve_active_span_attrs(&stack);
    let tokens: Vec<&str> = attrs
        .style
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    assert_eq!(
        tokens,
        vec![
            "link_unvisited_underline_none",
            "link_unvisited_weight_normal",
            "link_unvisited_color_006633",
            "link_visited_style_normal",
            "link_visited_color_000080",
        ]
    );
}

#[test]
fn test_quick_xml_general_ref_splitting_and_whitespace_preservation() {
    let xhtml = r##"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
  <p>Foo &mdash; bar</p>
  <p>A&nbsp;B</p>
  <p>Tom &amp; Jerry</p>
  <p>&ldquo;Hello&rdquo;</p>
  <p>Dash &#x2014; and&#160;space</p>
  <p>Keep &madeup; verbatim</p>
  <p>&amp;lt;tag&amp;gt; and &amp;#8212;</p>
  <h1>Ch. 1 &mdash; Intro &amp; &#x201C;Scope&#x201D;</h1>
  <table>
<tr>
  <th>Col &amp; 1</th>
  <td>Val &mdash; A&#160;B</td>
</tr>
  </table>
  <p>Base <ruby>A&amp;B<rt>a&#x2014;b</rt></ruby> end</p>
  <ul><li>Item 1 &mdash; A&nbsp;B</li></ul>
  <div>&ldquo;Implicit&rdquo;</div>
  <div>&nbsp;SkippedLeading</div>
  <p>&nbsp;ExplicitLeading</p>
  <aside epub:type="footnote" id="fn_ent">
<p>Note &mdash; see A&amp;B &#160;end.</p>
  </aside>
</body>
</html>"##;

    let empty_css = CssStylesheet::new();
    let parsed = parse_xhtml_with_warnings(xhtml, &HashMap::new(), &empty_css, None);
    assert!(
        parsed.warnings.is_empty(),
        "Unexpected warnings: {:?}",
        parsed.warnings
    );

    let blocks = &parsed.blocks;
    assert_eq!(blocks[0].plain_text(), "Foo — bar");
    assert_eq!(blocks[1].plain_text(), "A\u{00A0}B");
    assert_eq!(blocks[2].plain_text(), "Tom & Jerry");
    assert_eq!(blocks[3].plain_text(), "“Hello”");
    assert_eq!(blocks[4].plain_text(), "Dash — and\u{00A0}space");
    assert_eq!(blocks[5].plain_text(), "Keep &madeup; verbatim");
    assert_eq!(blocks[6].plain_text(), "&lt;tag&gt; and &#8212;");

    // Heading preserves Text -> GeneralRef -> Text
    assert!(matches!(blocks[7], Block::Heading { level: 1, .. }));
    assert_eq!(blocks[7].plain_text(), "Ch. 1 — Intro & “Scope”");

    // Table cells preserve entities and spaces
    let Block::Table { rows, .. } = &blocks[8] else {
        panic!("Expected Table at blocks[8], got {:?}", blocks[8]);
    };
    assert_eq!(rows, &vec![vec!["Col & 1", "Val — A\u{00A0}B"]]);

    // Ruby base and <rt> preserve entities
    let Block::Paragraph { spans, .. } = &blocks[9] else {
        panic!("Expected Paragraph at blocks[9], got {:?}", blocks[9]);
    };
    let ruby_span = spans
        .iter()
        .find(|s| s.text == "A&B")
        .expect("ruby base A&B");
    assert_eq!(ruby_span.ruby.as_deref(), Some("a—b"));
    assert_eq!(blocks[9].plain_text(), "Base A&B end");

    // List item preserves entities & adjacent whitespace
    let Block::List { items, .. } = &blocks[10] else {
        panic!("Expected List at blocks[10], got {:?}", blocks[10]);
    };
    assert_eq!(items[0][0].plain_text(), "Item 1 — A\u{00A0}B");

    // Implicit <p> edge cases inside bare <div> vs explicit <p>
    assert_eq!(blocks[11].plain_text(), "“Implicit”");
    assert_eq!(blocks[12].plain_text(), "SkippedLeading");
    assert_eq!(blocks[13].plain_text(), "\u{00A0}ExplicitLeading");

    // Footnote body preserves Text -> GeneralRef -> Text
    assert_eq!(
        parsed.footnotes.get("fn_ent").map(String::as_str),
        Some("Note — see A&B \u{00A0}end.")
    );
}

#[test]
fn test_p1_b3_lists_ruby_images_caption_anchors_and_synthetic_ids() {
    let mut href_to_id = HashMap::new();
    href_to_id.insert("OEBPS/ch1/fig.jpg".to_string(), "img_ch1".to_string());
    href_to_id.insert("OEBPS/ch2/fig.jpg".to_string(), "img_ch2".to_string());
    href_to_id.insert("fig.jpg".to_string(), "img_ch1".to_string());

    let mut href_to_section = HashMap::new();
    href_to_section.insert("ch1/page.xhtml".to_string(), "sec1".to_string());
    let link_ctx = XhtmlLinkContext {
        current_section_id: "sec1",
        current_chapter_dir: "OEBPS/ch1",
        href_to_section: &href_to_section,
        href_lc_to_section: None,
    };

    let xhtml = r#"<html xmlns="http://www.w3.org/1999/xhtml"><body id="body_top">
<ul id="ul_top"><li>Unclosed 1<li>Unclosed 2</ul>
<li>Stray item</li>
<div><ruby>
  <rb>東</rb>
  <rt>とう</rt>
  <rb>京</rb>
  <rt>きょう</rt>
</ruby></div>
<div><ruby>
  漢
  <rt>
  かん
  </rt>
</ruby></div>
<img src="../ch2/fig.jpg?v=2#frag" alt="ch2"/>
<img src="./fig.jpg" alt="ch1"/>
<table>
  <caption id="cap_1">Table <b>Caption</b></caption>
  <tr><td>A</td><td>B</td></tr>
</table>
<p><sup id="sup_1">1</sup> <sub id="sub_1">2</sub> <pre id="pre_1">code</pre></p>
<ol id="ol_top"><li>Ordered</li></ol>
</body></html>"#;

    let sheet = CssStylesheet::new();
    let (blocks, _) = parse_xhtml_with_css_and_context(xhtml, &href_to_id, &sheet, Some(&link_ctx));

    // Synthetic block IDs use __kfx_auto_ prefix and are unique
    let mut seen_ids = std::collections::HashSet::new();
    for b in &blocks {
        let id = match b {
            Block::Paragraph { id, .. }
            | Block::Heading { id, .. }
            | Block::Image { id, .. }
            | Block::List { id, .. }
            | Block::Table { id, .. } => id.as_str(),
            Block::HorizontalRule => continue,
        };
        assert!(
            id.starts_with(crate::ir::SYNTHETIC_BLOCK_ID_PREFIX),
            "id={id}"
        );
        assert!(seen_ids.insert(id.to_string()), "duplicate id={id}");
    }

    // Unclosed <li> preserves both items, body_top & ul_top anchors preserved
    let Block::List { items, .. } = &blocks[0] else {
        panic!("Expected List at blocks[0], got {:?}", blocks[0]);
    };
    assert_eq!(items.len(), 2);
    assert_eq!(items[0][0].plain_text(), "Unclosed 1");
    assert_eq!(items[1][0].plain_text(), "Unclosed 2");

    // Stray <li> outside <ul>/<ol> is preserved
    assert_eq!(blocks[1].plain_text(), "Stray item");

    // <ruby> outside block tags emits implicit Paragraph and strips pretty-print whitespace
    let Block::Paragraph {
        spans: ruby_spans, ..
    } = &blocks[2]
    else {
        panic!("Expected ruby Paragraph at blocks[2], got {:?}", blocks[2]);
    };
    assert_eq!(ruby_spans.len(), 2);
    assert_eq!(ruby_spans[0].text, "東");
    assert_eq!(ruby_spans[0].ruby.as_deref(), Some("とう"));
    assert_eq!(ruby_spans[1].text, "京");
    assert_eq!(ruby_spans[1].ruby.as_deref(), Some("きょう"));

    // Direct-text <ruby> without <rb> also emits implicit Paragraph and trims whitespace
    let Block::Paragraph {
        spans: direct_ruby_spans,
        ..
    } = &blocks[3]
    else {
        panic!(
            "Expected direct ruby Paragraph at blocks[3], got {:?}",
            blocks[3]
        );
    };
    assert_eq!(direct_ruby_spans.len(), 1);
    assert_eq!(direct_ruby_spans[0].text, "漢");
    assert_eq!(direct_ruby_spans[0].ruby.as_deref(), Some("かん"));

    // parse_image_block resolves ../ch2/fig.jpg?v=2#frag and ./fig.jpg against current_chapter_dir
    let Block::Image {
        resource_id: r1, ..
    } = &blocks[4]
    else {
        panic!("Expected Image at blocks[4]");
    };
    let Block::Image {
        resource_id: r2, ..
    } = &blocks[5]
    else {
        panic!("Expected Image at blocks[5]");
    };
    assert_eq!(r1, "img_ch2");
    assert_eq!(r2, "img_ch1");

    // <caption> emitted BEFORE Block::Table with anchor cap_1 preserved
    assert_eq!(blocks[6].plain_text(), "Table Caption");
    assert!(matches!(blocks[7], Block::Table { .. }));

    // Anchors on body, ul, ol, pre, sup, sub, caption captured
    let all_anchors: Vec<String> = blocks
        .iter()
        .flat_map(|b| match b {
            Block::Paragraph { spans, .. } => spans
                .iter()
                .filter_map(|s| s.anchor_id.clone())
                .collect::<Vec<_>>(),
            Block::List { items, .. } => items
                .iter()
                .flatten()
                .flat_map(|cb| match cb {
                    Block::Paragraph { spans, .. } => spans
                        .iter()
                        .filter_map(|s| s.anchor_id.clone())
                        .collect::<Vec<_>>(),
                    _ => Vec::new(),
                })
                .collect(),
            _ => Vec::new(),
        })
        .collect();
    for expected in [
        "body_top", "ul_top", "cap_1", "sup_1", "sub_1", "pre_1", "ol_top",
    ] {
        assert!(
            all_anchors.iter().any(|a| a == expected),
            "Missing anchor '{expected}' in {all_anchors:?}"
        );
    }
}

#[test]
fn test_p2_4_void_img_strips_one_shot_start_tokens() {
    let html_p = r#"<html><body><p class="pagebreak" style="text-align:center">Before<img src="a.jpg"/>After</p></body></html>"#;
    let blocks_p = parse_xhtml_blocks_with_manifest(html_p, &HashMap::new());
    assert_eq!(blocks_p.len(), 3);
    let Block::Paragraph {
        style: pre_style, ..
    } = &blocks_p[0]
    else {
        panic!("Expected pre-image Paragraph, got {:?}", blocks_p[0]);
    };
    let pre_tokens: Vec<&str> = pre_style
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    assert!(pre_tokens.contains(&"page_break_before"), "{pre_tokens:?}");
    assert!(pre_tokens.contains(&"p_first"), "{pre_tokens:?}");
    assert!(pre_tokens.contains(&"align_center"), "{pre_tokens:?}");

    assert!(matches!(blocks_p[1], Block::Image { .. }));

    let Block::Paragraph {
        style: post_style, ..
    } = &blocks_p[2]
    else {
        panic!("Expected post-image Paragraph, got {:?}", blocks_p[2]);
    };
    let post_tokens: Vec<&str> = post_style
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    assert!(post_tokens.contains(&"align_center"), "{post_tokens:?}");
    assert!(
        !post_tokens.contains(&"page_break_before"),
        "{post_tokens:?}"
    );
    assert!(!post_tokens.contains(&"p_first"), "{post_tokens:?}");

    let html_h = r#"<html><body><h2 class="pagebreak" style="text-align:right">Title<img src="a.jpg"/>Sub</h2></body></html>"#;
    let blocks_h = parse_xhtml_blocks_with_manifest(html_h, &HashMap::new());
    assert_eq!(blocks_h.len(), 3);
    let Block::Heading {
        style: h_pre_style, ..
    } = &blocks_h[0]
    else {
        panic!("Expected pre-image Heading, got {:?}", blocks_h[0]);
    };
    assert!(
        h_pre_style
            .as_deref()
            .unwrap_or("")
            .split_whitespace()
            .any(|t| t == "page_break_before")
    );
    assert!(matches!(blocks_h[1], Block::Image { .. }));
    let Block::Heading {
        style: h_post_style,
        ..
    } = &blocks_h[2]
    else {
        panic!("Expected post-image Heading, got {:?}", blocks_h[2]);
    };
    let h_post_tokens: Vec<&str> = h_post_style
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    assert!(h_post_tokens.contains(&"align_right"), "{h_post_tokens:?}");
    assert!(
        !h_post_tokens.contains(&"page_break_before"),
        "{h_post_tokens:?}"
    );

    // Empty pre-image paragraph still keeps one-shot tokens on the post-image text
    let html_empty_pre =
        r#"<html><body><p class="pagebreak"><img src="a.jpg"/>After</p></body></html>"#;
    let blocks_empty_pre = parse_xhtml_blocks_with_manifest(html_empty_pre, &HashMap::new());
    assert_eq!(blocks_empty_pre.len(), 2);
    assert!(matches!(blocks_empty_pre[0], Block::Image { .. }));
    let Block::Paragraph {
        style: after_style, ..
    } = &blocks_empty_pre[1]
    else {
        panic!("Expected post-image Paragraph");
    };
    let after_tokens: Vec<&str> = after_style
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .collect();
    assert!(
        after_tokens.contains(&"page_break_before"),
        "{after_tokens:?}"
    );
    assert!(after_tokens.contains(&"p_first"), "{after_tokens:?}");
}

#[test]
fn test_p2_5_implicit_paragraphs_consume_pending_page_break() {
    let html_text =
        r#"<html><body><div class="pagebreak">Bare text</div><p>Next</p></body></html>"#;
    let blocks_text = parse_xhtml_blocks_with_manifest(html_text, &HashMap::new());
    assert_eq!(blocks_text.len(), 2);
    let Block::Paragraph {
        style: s0,
        spans: sp0,
        ..
    } = &blocks_text[0]
    else {
        panic!("Expected Paragraph[0]");
    };
    assert_eq!(sp0[0].text, "Bare text");
    assert!(
        s0.as_deref()
            .unwrap_or("")
            .split_whitespace()
            .any(|t| t == "page_break_before"),
        "Implicit paragraph should consume pending_page_break: {s0:?}"
    );
    let Block::Paragraph { style: s1, .. } = &blocks_text[1] else {
        panic!("Expected Paragraph[1]");
    };
    assert!(
        !s1.as_deref()
            .unwrap_or("")
            .split_whitespace()
            .any(|t| t == "page_break_before"),
        "Subsequent <p> must not receive leaked page_break_before: {s1:?}"
    );

    let html_ruby = r#"<html><body><hr style="page-break-after:always"/><ruby>漢<rt>かん</rt></ruby><p>After</p></body></html>"#;
    let blocks_ruby = parse_xhtml_blocks_with_manifest(html_ruby, &HashMap::new());
    assert_eq!(blocks_ruby.len(), 2); // implicit ruby p, After p
    let Block::Paragraph { style: sr, .. } = &blocks_ruby[0] else {
        panic!(
            "Expected ruby Paragraph at blocks[0], got {:?}",
            blocks_ruby[0]
        );
    };
    assert!(
        sr.as_deref()
            .unwrap_or("")
            .split_whitespace()
            .any(|t| t == "page_break_before"),
        "Implicit ruby paragraph should consume pending_page_break: {sr:?}"
    );
    let Block::Paragraph { style: sa, .. } = &blocks_ruby[1] else {
        panic!("Expected After Paragraph at blocks[1]");
    };
    assert!(
        !sa.as_deref()
            .unwrap_or("")
            .split_whitespace()
            .any(|t| t == "page_break_before"),
        "Following <p> must not receive leaked page_break_before: {sa:?}"
    );

    let html_dedup = r#"<html><body><div class="pagebreak"><blockquote class="pagebreak">Quoted</blockquote></div></body></html>"#;
    let blocks_dedup = parse_xhtml_blocks_with_manifest(html_dedup, &HashMap::new());
    assert_eq!(blocks_dedup.len(), 1);
    let Block::Paragraph { style: sd, .. } = &blocks_dedup[0] else {
        panic!("Expected Paragraph");
    };
    let pb_count = sd
        .as_deref()
        .unwrap_or("")
        .split_whitespace()
        .filter(|t| *t == "page_break_before")
        .count();
    assert_eq!(pb_count, 1, "page_break_before must appear once: {sd:?}");
}

#[test]
fn test_p2_6_eof_table_before_list_overflow_and_saved_parent_blocks() {
    // 1. Unclosed <table> inside unclosed <li> at EOF lands inside the list item
    let html_tbl_in_li = r#"<html><body><ul><li>Lead<table><tr><td>Cell</td></tr>"#;
    let blocks_tbl = parse_xhtml_blocks_with_manifest(html_tbl_in_li, &HashMap::new());
    assert_eq!(blocks_tbl.len(), 1, "Expected single List: {blocks_tbl:?}");
    let Block::List { items, .. } = &blocks_tbl[0] else {
        panic!("Expected Block::List");
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].len(), 2);
    assert_eq!(items[0][0].plain_text(), "Lead");
    assert!(matches!(items[0][1], Block::Table { .. }));

    // 2. 35 nested <ul><li> tags with text "Deep" at innermost unclosed <li> at EOF
    let mut deep_html = String::from("<html><body>");
    for _ in 0..35 {
        deep_html.push_str("<ul><li>");
    }
    deep_html.push_str("Deep");
    let blocks_deep = parse_xhtml_blocks_with_manifest(&deep_html, &HashMap::new());
    assert_eq!(blocks_deep.len(), 1);
    fn contains_text(blocks: &[Block], needle: &str) -> bool {
        blocks.iter().any(|b| match b {
            Block::Paragraph { .. } | Block::Heading { .. } => b.plain_text().contains(needle),
            Block::List { items, .. } => items.iter().any(|item| contains_text(item, needle)),
            _ => false,
        })
    }
    assert!(
        contains_text(&blocks_deep, "Deep"),
        "Deep overflow list item text must not be dropped at EOF: {blocks_deep:?}"
    );

    // 3. Unclosed stray <li>Orphan followed by <ul><li>Child</li></ul> preserves "Orphan" before List
    let html_orphan_closed = r#"<html><body><li>Orphan<ul><li>Child</li></ul></body></html>"#;
    let blocks_orphan_closed =
        parse_xhtml_blocks_with_manifest(html_orphan_closed, &HashMap::new());
    assert_eq!(
        blocks_orphan_closed.len(),
        2,
        "Orphan must be emitted before List on </ul>: {blocks_orphan_closed:?}"
    );
    assert_eq!(blocks_orphan_closed[0].plain_text(), "Orphan");
    assert!(matches!(blocks_orphan_closed[1], Block::List { .. }));

    // Also verify unclosed <ul> at EOF preserves saved_parent_blocks before List
    let html_orphan_eof = r#"<html><body><li>Orphan<ul><li>Child"#;
    let blocks_orphan_eof = parse_xhtml_blocks_with_manifest(html_orphan_eof, &HashMap::new());
    assert_eq!(
        blocks_orphan_eof.len(),
        2,
        "Orphan must be emitted before List at EOF: {blocks_orphan_eof:?}"
    );
    assert_eq!(blocks_orphan_eof[0].plain_text(), "Orphan");
    assert!(matches!(blocks_orphan_eof[1], Block::List { .. }));
}

#[test]
fn test_p2_8_href_lc_to_id_case_insensitive_image_lookup() {
    let mut href_to_id = HashMap::new();
    href_to_id.insert("OEBPS/Images/Fig1.PNG".to_string(), "img_fig1".to_string());
    let mut href_lc_to_id = HashMap::new();
    href_lc_to_id.insert("oebps/images/fig1.png".to_string(), "img_fig1".to_string());

    let ctx = XhtmlLinkContext {
        current_section_id: "section_1",
        current_chapter_dir: "OEBPS/Text",
        href_to_section: &HashMap::new(),
        href_lc_to_section: None,
    };

    let (blocks, _) = parse_xhtml_with_css_context_and_cache(
        r#"<html><body><img src="../images/fig1.png" alt="Fig"/></body></html>"#,
        &href_to_id,
        Some(&href_lc_to_id),
        &CssStylesheet::new(),
        Some(&ctx),
        None,
    );
    assert_eq!(blocks.len(), 1);
    let Block::Image { resource_id, .. } = &blocks[0] else {
        panic!("Expected Image block");
    };
    assert_eq!(resource_id, "img_fig1");
}

#[test]
fn test_p2_9_link_pseudo_parser_caching_integration() {
    let mut sheet1 = CssStylesheet::new();
    sheet1.add_css(
        r#"
        a:link { color: #0044AA; }
        a.ext:visited { color: #551A8B; }
        "#,
    );
    let mut sheet2 = CssStylesheet::new();
    sheet2.add_css(
        r#"
        a:link { color: #CC0000; }
        a.ext:visited { color: #112233; }
        "#,
    );
    let shared_cache = crate::css::ElementStyleCache::new();
    let html = r#"<html><body><p><a class="ext" href="https://example.com">Link</a> <a class="ext">Anchor</a></p></body></html>"#;

    let extract_tokens = |blocks: &[Block]| -> (Vec<String>, Vec<String>) {
        let Block::Paragraph { spans, .. } = &blocks[0] else {
            panic!("Expected Paragraph block");
        };
        let href_tokens = spans
            .iter()
            .find(|s| s.text == "Link")
            .unwrap()
            .resolved_styles()
            .custom_classes
            .clone();
        let no_href_tokens = spans
            .iter()
            .find(|s| s.text == "Anchor")
            .unwrap()
            .resolved_styles()
            .custom_classes
            .clone();
        (href_tokens, no_href_tokens)
    };

    // 1. First parse populates ElementStyleCache for ("a", Some("ext"))
    let (blocks1, _) = parse_xhtml_with_css_context_and_cache(
        html,
        &HashMap::new(),
        None,
        &sheet1,
        None,
        Some(&shared_cache),
    );
    let (href1, no_href1) = extract_tokens(&blocks1);
    assert!(
        href1.iter().any(|t| t == "link_unvisited_color_0044AA"),
        "{href1:?}"
    );
    assert!(
        href1.iter().any(|t| t == "link_visited_color_551A8B"),
        "{href1:?}"
    );
    assert!(
        no_href1
            .iter()
            .all(|t| !t.starts_with("link_unvisited_") && !t.starts_with("link_visited_")),
        "Anchor without href must not receive link pseudo tokens: {no_href1:?}"
    );

    // 2. Second parse with a different stylesheet reuses cached :link/:visited tokens from shared_cache
    let (blocks2, _) = parse_xhtml_with_css_context_and_cache(
        html,
        &HashMap::new(),
        None,
        &sheet2,
        None,
        Some(&shared_cache),
    );
    let (href2, _) = extract_tokens(&blocks2);
    assert!(
        href2.iter().any(|t| t == "link_unvisited_color_0044AA"),
        "{href2:?}"
    );
    assert!(
        href2.iter().any(|t| t == "link_visited_color_551A8B"),
        "{href2:?}"
    );

    // 3. Clearing shared_cache invalidates :link/:visited entries so sheet2 takes effect
    shared_cache.clear();
    let (blocks3, _) = parse_xhtml_with_css_context_and_cache(
        html,
        &HashMap::new(),
        None,
        &sheet2,
        None,
        Some(&shared_cache),
    );
    let (href3, _) = extract_tokens(&blocks3);
    assert!(
        href3.iter().any(|t| t == "link_unvisited_color_CC0000"),
        "{href3:?}"
    );
    assert!(
        href3.iter().any(|t| t == "link_visited_color_112233"),
        "{href3:?}"
    );
}

#[test]
fn test_p2_1_unclosed_nested_eof_and_stray_ruby_flushing() {
    let parse = |html: &str| parse_xhtml_with_manifest(html, &HashMap::new());

    // 1. Unclosed <ruby> before </p>
    let (blocks_p, _) = parse("<html><body><p><ruby>漢<rt>かん</p><p>Next</p></body></html>");
    assert_eq!(blocks_p.len(), 2);
    let Block::Paragraph { spans: p1, .. } = &blocks_p[0] else {
        panic!("Expected Paragraph 1");
    };
    assert_eq!(p1.len(), 1);
    assert_eq!(p1[0].text, "漢");
    assert_eq!(p1[0].ruby.as_deref(), Some("かん"));
    let Block::Paragraph { spans: p2, .. } = &blocks_p[1] else {
        panic!("Expected Paragraph 2");
    };
    assert_eq!(p2.len(), 1);
    assert_eq!(p2[0].text, "Next");
    assert_eq!(p2[0].ruby, None);

    // 2. Unclosed <ruby> before </h1>
    let (blocks_h, _) = parse("<html><body><h1><ruby>章<rt>しょう</h1><p>Body</p></body></html>");
    assert_eq!(blocks_h.len(), 2);
    let Block::Heading {
        level, spans: h1, ..
    } = &blocks_h[0]
    else {
        panic!("Expected Heading 1");
    };
    assert_eq!(*level, 1);
    assert_eq!(h1[0].text, "章");
    assert_eq!(h1[0].ruby.as_deref(), Some("しょう"));
    let Block::Paragraph { spans: body, .. } = &blocks_h[1] else {
        panic!("Expected Body paragraph");
    };
    assert_eq!(body[0].text, "Body");

    // 3. Nested / back-to-back unclosed <ruby>
    let (blocks_nested, _) =
        parse("<html><body><p><ruby>東<rt>とう<ruby>京<rt>きょう</ruby></p></body></html>");
    assert_eq!(blocks_nested.len(), 1);
    let Block::Paragraph { spans: np, .. } = &blocks_nested[0] else {
        panic!("Expected Paragraph for nested ruby");
    };
    assert_eq!(np.len(), 2);
    assert_eq!(np[0].text, "東");
    assert_eq!(np[0].ruby.as_deref(), Some("とう"));
    assert_eq!(np[1].text, "京");
    assert_eq!(np[1].ruby.as_deref(), Some("きょう"));

    // 4. Unclosed <ruby> inside <td> and <li>
    let (blocks_tbl, _) = parse(
        "<html><body><table><tr><td><ruby>表<rt>ひょう</td><td>After</td></tr></table></body></html>",
    );
    let Block::Table { cell_spans, .. } = &blocks_tbl[0] else {
        panic!("Expected Table block");
    };
    assert_eq!(cell_spans[0][0][0].text, "表");
    assert_eq!(cell_spans[0][0][0].ruby.as_deref(), Some("ひょう"));
    assert_eq!(cell_spans[0][1][0].text, "After");
    assert_eq!(cell_spans[0][1][0].ruby, None);

    let (blocks_li, _) =
        parse("<html><body><ul><li><ruby>項<rt>こう</li><li>Two</li></ul></body></html>");
    let Block::List { items, .. } = &blocks_li[0] else {
        panic!("Expected List block");
    };
    let Block::Paragraph { spans: li0, .. } = &items[0][0] else {
        panic!("Expected List item 0 paragraph");
    };
    assert_eq!(li0[0].text, "項");
    assert_eq!(li0[0].ruby.as_deref(), Some("こう"));
    let Block::Paragraph { spans: li1, .. } = &items[1][0] else {
        panic!("Expected List item 1 paragraph");
    };
    assert_eq!(li1[0].text, "Two");

    // 5. Unclosed <ruby> at EOF (no </ruby> or </p>)
    let (blocks_eof, _) = parse("<html><body><p><ruby>終<rt>おわり");
    assert_eq!(blocks_eof.len(), 1);
    let Block::Paragraph { spans: eof_p, .. } = &blocks_eof[0] else {
        panic!("Expected Paragraph at EOF");
    };
    assert_eq!(eof_p[0].text, "終");
    assert_eq!(eof_p[0].ruby.as_deref(), Some("おわり"));

    // 6. Stray </ruby> without open <ruby> must preserve pending_anchors
    let (blocks_stray, _) = parse(r#"<html><body><p id="anc1"></ruby>Text</p></body></html>"#);
    assert_eq!(blocks_stray.len(), 1);
    let Block::Paragraph { spans: sp, .. } = &blocks_stray[0] else {
        panic!("Expected Paragraph for stray </ruby>");
    };
    assert!(
        sp.iter()
            .any(|s| s.anchor_id.as_deref() == Some("anc1") && s.text == "Text"),
        "Stray </ruby> must not pop unrelated pending_anchors: {:?}",
        sp
    );
}

#[test]
fn test_unclosed_ruby_flushes_before_list_overflow_cell_and_img_boundaries() {
    let parse = |html: &str| {
        let mut href_to_id = HashMap::new();
        href_to_id.insert("cover.png".to_string(), "img_cover".to_string());
        parse_xhtml_with_manifest(html, &href_to_id)
    };

    // 1. Unclosed <ruby> inside <li> immediately before nested <ul>
    let (blocks_ul, _) =
        parse("<html><body><ul><li><ruby>漢<rt>かん<ul><li>Sub</li></ul></li></ul></body></html>");
    let Block::List { items, .. } = &blocks_ul[0] else {
        panic!("Expected outer List");
    };
    let Block::Paragraph { spans: p0, .. } = &items[0][0] else {
        panic!("Expected Paragraph before nested ul");
    };
    assert_eq!(p0[0].text, "漢");
    assert_eq!(p0[0].ruby.as_deref(), Some("かん"));

    // 2. Unclosed <ruby> inside overflow nested <li> (depth > MAX_LIST_DEPTH)
    let mut deep_open = String::from("<html><body>");
    let mut deep_close = String::from("</body></html>");
    for _ in 0..super::MAX_LIST_DEPTH {
        deep_open.push_str("<ul><li>");
        deep_close.insert_str(0, "</li></ul>");
    }
    let overflow_html = format!("{deep_open}<ul><li><ruby>字<rt>じ<li>Next</li></ul>{deep_close}");
    let (blocks_ov, _) = parse(&overflow_html);
    let mut spans_found = Vec::new();
    fn collect_all_spans(blocks: &[Block], out: &mut Vec<(String, Option<String>)>) {
        for b in blocks {
            match b {
                Block::Paragraph { spans, .. } | Block::Heading { spans, .. } => {
                    for s in spans {
                        out.push((s.text.clone(), s.ruby.clone()));
                    }
                }
                Block::List { items, .. } => {
                    for item in items {
                        collect_all_spans(item, out);
                    }
                }
                _ => {}
            }
        }
    }
    collect_all_spans(&blocks_ov, &mut spans_found);
    assert!(
        spans_found
            .iter()
            .any(|(t, r)| t == "字" && r.as_deref() == Some("じ")),
        "Expected flushed ruby span in overflow list, got {:?}",
        spans_found
    );
    assert!(
        spans_found.iter().any(|(t, r)| t == "Next" && r.is_none()),
        "Next overflow list item must not inherit unclosed ruby, got {:?}",
        spans_found
    );

    // 3. Unclosed <ruby> inside <td> immediately before <p> and before <img alt="..."/>
    let (blocks_cell, _) = parse(
        r#"<html><body><table><tr><td><ruby>表<rt>ひょう<p>Para</p></td><td><ruby>図<rt>ず<img src="cover.png" alt="Fig"/></td></tr></table></body></html>"#,
    );
    let Block::Table { cell_spans, .. } = &blocks_cell[0] else {
        panic!("Expected Table block");
    };
    assert!(
        cell_spans[0][0]
            .iter()
            .any(|s| s.text == "表" && s.ruby.as_deref() == Some("ひょう")),
        "Expected flushed ruby before <p> in cell: {:?}",
        cell_spans[0][0]
    );
    assert!(
        cell_spans[0][0]
            .iter()
            .any(|s| s.text == "Para" && s.ruby.is_none()),
        "Expected Para without leaked ruby: {:?}",
        cell_spans[0][0]
    );
    assert!(
        cell_spans[0][1]
            .iter()
            .any(|s| s.text == "図" && s.ruby.as_deref() == Some("ず")),
        "Expected flushed ruby before <img/> in cell: {:?}",
        cell_spans[0][1]
    );
    assert!(
        cell_spans[0][1]
            .iter()
            .any(|s| s.text == "Fig" && s.ruby.is_none()),
        "Expected alt text without leaked ruby: {:?}",
        cell_spans[0][1]
    );

    // 4. Unclosed <ruby> inside <p> immediately before <img/> outside table cell
    let (blocks_img, _) =
        parse(r#"<html><body><p><ruby>絵<rt>え<img src="cover.png"/></p></body></html>"#);
    let Block::Paragraph { spans: img_p, .. } = &blocks_img[0] else {
        panic!("Expected Paragraph before Image");
    };
    assert_eq!(img_p[0].text, "絵");
    assert_eq!(img_p[0].ruby.as_deref(), Some("え"));
    assert!(matches!(blocks_img[1], Block::Image { .. }));
}

fn collect_all_block_text(blocks: &[Block]) -> String {
    let mut out = String::new();
    for block in blocks {
        match block {
            Block::Heading { spans, .. } | Block::Paragraph { spans, .. } => {
                for span in spans {
                    out.push_str(&span.text);
                    out.push(' ');
                }
            }
            Block::List { items, .. } => {
                for item in items {
                    out.push_str(&collect_all_block_text(item));
                }
            }
            Block::Table { rows, .. } => {
                for row in rows {
                    for cell in row {
                        out.push_str(cell);
                        out.push(' ');
                    }
                }
            }
            Block::Image { alt, .. } => {
                if let Some(alt) = alt {
                    out.push_str(alt);
                    out.push(' ');
                }
            }
            Block::HorizontalRule => {}
        }
    }
    out
}

fn collect_all_anchor_ids(blocks: &[Block]) -> Vec<String> {
    let mut ids = Vec::new();
    for block in blocks {
        match block {
            Block::Heading { id, spans, .. } | Block::Paragraph { id, spans, .. } => {
                ids.push(id.clone());
                for span in spans {
                    if let Some(aid) = &span.anchor_id {
                        ids.push(aid.clone());
                    }
                }
            }
            Block::List { id, items, .. } => {
                ids.push(id.clone());
                for item in items {
                    ids.extend(collect_all_anchor_ids(item));
                }
            }
            Block::Image { id, .. } | Block::Table { id, .. } => {
                ids.push(id.clone());
            }
            Block::HorizontalRule => {}
        }
    }
    ids
}

#[test]
fn test_spine_nav_xhtml_skips_landmarks_and_page_list_while_keeping_toc() {
    let page_items: String = (1..=121)
        .map(|n| format!(r#"<li><a href="ch1.xhtml#p_{n}">{n}</a></li>"#))
        .collect();
    let xhtml = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<head><title>Contents</title></head>
<body>
  <nav epub:type="toc" id="toc">
    <h1>CONTENTS</h1>
    <ol>
      <li><a href="intro.xhtml">INTRODUCTION</a></li>
      <li><a href="ch1.xhtml">Chapter One</a></li>
    </ol>
  </nav>
  <nav epub:type="landmarks" id="landmarks" hidden="">
    <h2>Guide</h2>
    <ol>
      <li><a epub:type="cover" href="cover.xhtml">Cover</a></li>
      <li><a epub:type="bodymatter" href="intro.xhtml">Start Reading</a></li>
    </ol>
  </nav>
  <nav epub:type="page-list" id="page-list" hidden="">
    <h2>Pages</h2>
    <ol>{page_items}</ol>
  </nav>
</body>
</html>"#
    );

    let (blocks, _) = parse_xhtml_with_manifest(&xhtml, &HashMap::new());
    let text = collect_all_block_text(&blocks);

    assert!(
        text.contains("CONTENTS"),
        "Expected TOC heading in {text:?}"
    );
    assert!(
        text.contains("INTRODUCTION"),
        "Expected TOC chapter link in {text:?}"
    );
    assert!(
        text.contains("Chapter One"),
        "Expected TOC chapter link in {text:?}"
    );
    assert!(
        !text.contains("Guide"),
        "Landmarks heading leaked into body: {text:?}"
    );
    assert!(
        !text.contains("Cover"),
        "Landmarks cover leaked into body: {text:?}"
    );
    assert!(
        !text.contains("Start Reading"),
        "Landmarks entry leaked into body: {text:?}"
    );
    assert!(
        !text.contains("Pages"),
        "Page-list heading leaked into body: {text:?}"
    );
    assert!(
        !text.contains("121"),
        "Page-list numbers leaked into body: {text:?}"
    );
}

#[test]
fn test_non_body_nav_without_hidden_attr_and_role_doc_pagelist_skipped() {
    let xhtml = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
  <nav epub:type="toc">
    <h1>Contents</h1>
    <ol><li><a href="ch1.xhtml">Alpha</a></li></ol>
  </nav>
  <nav epub:type="landmarks">
    <h2>GuideNoHidden</h2>
    <ol><li><a href="cover.xhtml">CoverNoHidden</a></li></ol>
  </nav>
  <nav epub:type="page-list">
    <ol><li><a href="ch1.xhtml#p1">PageMarker99</a></li></ol>
  </nav>
  <nav role="doc-pagelist">
    <ol><li><a href="ch1.xhtml#p2">RolePageMarker77</a></li></ol>
  </nav>
  <nav hidden="">
    <ol><li><a href="fig1.xhtml">HiddenListOfFigures</a></li></ol>
  </nav>
  <nav style="display: none !important">
    <ol><li><a href="tbl1.xhtml">DisplayNoneListOfTables</a></li></ol>
  </nav>
  <nav epub:type="toc" hidden="">
    <ol><li><a href="ch2.xhtml">VisibleTocDespiteHidden</a></li></ol>
  </nav>
  <p>INTRODUCTION BODY</p>
</body>
</html>"#;

    let (blocks, _) = parse_xhtml_with_manifest(xhtml, &HashMap::new());
    let text = collect_all_block_text(&blocks);

    assert!(text.contains("Alpha"));
    assert!(text.contains("VisibleTocDespiteHidden"));
    assert!(text.contains("INTRODUCTION BODY"));
    for forbidden in [
        "GuideNoHidden",
        "CoverNoHidden",
        "PageMarker99",
        "RolePageMarker77",
        "HiddenListOfFigures",
        "DisplayNoneListOfTables",
    ] {
        assert!(
            !text.contains(forbidden),
            "Non-body nav text {forbidden:?} leaked into body: {text:?}"
        );
    }
}

#[test]
fn test_hidden_footnote_wrapper_and_pagebreak_anchor_preserved() {
    let xhtml = r##"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
  <p><span id="p_1" epub:type="pagebreak" style="display: none"></span>Body text<a epub:type="noteref" href="#fn1">1</a>.</p>
  <div hidden="">
    <aside epub:type="footnote" id="fn1">
      <p>Preserved footnote text.</p>
    </aside>
  </div>
</body>
</html>"##;

    let (blocks, footnotes) = parse_xhtml_with_manifest(xhtml, &HashMap::new());
    let text = collect_all_block_text(&blocks);
    let anchors = collect_all_anchor_ids(&blocks);

    assert!(text.contains("Body text"), "Body text missing: {text:?}");
    assert!(
        anchors.iter().any(|id| id == "p_1"),
        "Hidden pagebreak anchor p_1 must be preserved: {anchors:?}"
    );
    assert_eq!(
        footnotes.get("fn1").map(String::as_str),
        Some("Preserved footnote text."),
        "Hidden footnote inside <div hidden> must be extracted"
    );
}

// INV: WEB-1, commit 0f5617c (exhaustive combinatorial matrix for is_non_body_nav)
#[test]
fn test_is_non_body_nav_exhaustive_matrix() {
    use quick_xml::events::BytesStart;

    let tags = [b"nav".as_slice(), b"div", b"section", b"aside"];
    let types = [
        ("", false, false),
        ("landmarks", true, false),
        ("LANDMARKS", true, false),
        ("page-list", true, false),
        ("pagelist", true, false),
        ("doc-pagelist", true, false),
        ("toc", false, true),
        ("DOC-TOC", false, true),
        ("toc landmarks", true, true),
        ("footnote", false, false),
        ("doc-pagebreak", false, false),
    ];
    let attr_keys = ["epub:type", "role"];
    let styles = [
        ("", false),
        ("display:none", true),
        ("display: none;", true),
        ("color:red", false),
    ];

    for tag in tags {
        for (val, is_non_body_type, is_toc) in types {
            for attr_key in attr_keys {
                for hidden in [false, true] {
                    for (style, is_display_none) in styles {
                        let mut elem = BytesStart::new(std::str::from_utf8(tag).unwrap());
                        if !val.is_empty() {
                            elem.push_attribute((attr_key, val));
                        }
                        if hidden {
                            elem.push_attribute(("hidden", ""));
                        }
                        if !style.is_empty() {
                            elem.push_attribute(("style", style));
                        }
                        let expected = tag == b"nav"
                            && (is_non_body_type || ((hidden || is_display_none) && !is_toc));
                        assert_eq!(
                            super::helpers::is_non_body_nav(tag, &elem),
                            expected,
                            "mismatch for tag={:?} {attr_key}={val:?} hidden={hidden} style={style:?}",
                            std::str::from_utf8(tag)
                        );
                    }
                }
            }
        }
    }
}

// INV: WEB-2, commits be7ab6b, 6c12ee3, 17d4bf7 (ruby/list/table truncation properties)
#[cfg(test)]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn prop_ruby_flushing_across_block_boundaries_preserves_text(
            base in "[a-zA-Z漢]{1,8}",
            rt in "[a-zA-Zあ]{1,8}",
            close_ruby in any::<bool>(),
            boundary in prop_oneof![Just("</p><p>"), Just("</li><li>"), Just("</td><td>"), Just("")],
        ) {
            let xhtml = format!(
                "<html><body><p>pre<ruby>{base}<rt>{rt}</rt>{}{boundary}post</p></body></html>",
                if close_ruby { "</ruby>" } else { "" }
            );
            let blocks = parse_xhtml_blocks(&xhtml);
            let text = collect_all_block_text(&blocks);
            prop_assert!(text.contains("pre"), "missing 'pre' in {text:?}");
            prop_assert!(text.contains(&base), "missing base {base:?} in {text:?}");
            prop_assert!(text.contains("post"), "missing 'post' in {text:?}");
        }
    }
}

#[test]
fn test_m2_pre_block_html5_semantics_and_bidi_doc_meta() {
    let xhtml = r#"<html dir="rtl" style="writing-mode: vertical-rl;">
<body>
  <p>Before</p>
  <pre>line 1
  line 2</pre>
  <dl><dt>Term</dt><dd>Definition</dd></dl>
  <figure><figcaption>Caption</figcaption></figure>
  <details><summary>Summary</summary><p>Detail body</p></details>
  <p><bdi>ID</bdi> and <bdo dir="ltr">LTR</bdo></p>
</body>
</html>"#;

    let href_to_id = HashMap::new();
    let css = crate::css::CssStylesheet::new();
    let (blocks, _fns, _pbs, doc_meta) =
        super::parse_xhtml_with_css_context_cache_warnings_and_doc_meta(
            xhtml,
            &href_to_id,
            None,
            &css,
            None,
            None,
            None,
        );

    assert_eq!(doc_meta.direction.as_deref(), Some("rtl"));
    assert_eq!(doc_meta.writing_mode.as_deref(), Some("vertical-rl"));

    // `<pre>` must flush preceding `<p>` and remain a distinct block preserving newlines
    assert!(blocks.len() >= 6, "blocks: {blocks:#?}");
    assert_eq!(blocks[0].plain_text().trim(), "Before");
    match &blocks[1] {
        Block::Paragraph { style, .. } => {
            let st = style.as_deref().unwrap_or("");
            assert!(st.split_whitespace().any(|t| t == "pre"), "st={st}");
            assert!(st.split_whitespace().any(|t| t == "code"), "st={st}");
            assert!(blocks[1].plain_text().contains("line 1\n  line 2"));
        }
        other => panic!("expected <pre> paragraph block, got {other:?}"),
    }

    let texts: Vec<String> = blocks.iter().map(|b| b.plain_text()).collect();
    assert!(texts.iter().any(|t| t == "Term"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Definition"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Caption"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Summary"), "{texts:?}");
    assert!(texts.iter().any(|t| t == "Detail body"), "{texts:?}");
    assert!(
        texts.iter().any(|t| t.contains("ID") && t.contains("LTR")),
        "{texts:?}"
    );
}

#[test]
fn test_m2_style_cache_no_collision_for_id_and_combinators() {
    let mut css = crate::css::CssStylesheet::new();
    css.add_css(
        "#lead { color: #0044aa; }\n\
         div.box > p { font-weight: bold; }\n\
         div.box p { font-style: italic; }\n",
    );
    let xhtml = r#"<html><body>
      <p id="plain">Plain</p>
      <p id="lead">Lead</p>
      <p id="plain2">Plain2</p>
      <div class="box"><p>Direct</p><div><p>Nested</p></div></div>
      <div class="other"><p>Other</p></div>
    </body></html>"#;

    let href_to_id = HashMap::new();
    let cache = crate::css::ElementStyleCache::new();
    let (blocks, _fns, _pbs, _meta) =
        super::parse_xhtml_with_css_context_cache_warnings_and_doc_meta(
            xhtml,
            &href_to_id,
            None,
            &css,
            None,
            Some(&cache),
            None,
        );

    let style_of = |text: &str| -> String {
        blocks
            .iter()
            .find(|b| b.plain_text() == text)
            .and_then(|b| match b {
                Block::Paragraph { style, .. } => style.clone(),
                _ => None,
            })
            .unwrap_or_default()
    };

    assert!(!style_of("Plain").contains("color__0044aa"));
    assert!(style_of("Lead").contains("color__0044aa"));
    assert!(!style_of("Plain2").contains("color__0044aa"));

    let direct = style_of("Direct");
    assert!(
        direct.contains("bold") && direct.contains("italic"),
        "{direct}"
    );
    let nested = style_of("Nested");
    assert!(
        !nested.contains("bold") && nested.contains("italic"),
        "{nested}"
    );
    let other = style_of("Other");
    assert!(
        !other.contains("bold") && !other.contains("italic"),
        "{other}"
    );
}

#[test]
fn test_m3_anchor_name_does_not_match_id_link_pseudo_selector() {
    let mut css = crate::css::CssStylesheet::new();
    css.add_css("a#special:link { font-weight: bold; }");
    let xhtml = r##"<html><body>
      <p><a name="special" href="#x">NameOnly</a></p>
      <p><a id="special" href="#x">RealId</a></p>
      <p><a name="special" id="other" href="#x">Both</a></p>
    </body></html>"##;

    let href_to_id = HashMap::new();
    let cache = crate::css::ElementStyleCache::new();
    let (blocks, _fns, _pbs, _meta) =
        super::parse_xhtml_with_css_context_cache_warnings_and_doc_meta(
            xhtml,
            &href_to_id,
            None,
            &css,
            None,
            Some(&cache),
            None,
        );

    let span_style_of = |text: &str| -> String {
        blocks
            .iter()
            .find_map(|b| match b {
                Block::Paragraph { spans, .. } => spans
                    .iter()
                    .find(|s| s.text == text)
                    .and_then(|s| s.style.clone()),
                _ => None,
            })
            .unwrap_or_default()
    };

    assert!(
        !span_style_of("NameOnly").contains("link_unvisited_bold"),
        "name='special' must not match a#special:link"
    );
    assert!(
        span_style_of("RealId").contains("link_unvisited_bold"),
        "id='special' must match a#special:link"
    );
    assert!(
        !span_style_of("Both").contains("link_unvisited_bold"),
        "name='special' with id='other' must not match a#special:link"
    );
}

#[test]
fn test_m3_epub_switch_renders_only_default_including_nested_and_malformed() {
    let css = crate::css::CssStylesheet::new();
    let xhtml = r#"<html xmlns:epub="http://www.idpf.org/2007/ops"><body>
      <epub:switch>
        <epub:case required-namespace="http://www.w3.org/1998/Math/MathML">
          <p>Skipped outer case</p>
        </epub:case>
        <epub:default>
          <p>Outer default</p>
          <epub:switch>
            <epub:case required-namespace="http://example.com"><p>Skipped inner case</p></epub:case>
            <epub:default><p>Inner default</p></epub:default>
          </epub:switch>
        </epub:default>
      </epub:switch>
      <epub:switch>
        <epub:case required-namespace="http://example.com"><p>Unclosed case</p>
      </epub:switch>
      <p>After malformed switch</p>
      <epub:switch><epub:case/><epub:default/></epub:switch>
      <p>After empty switch</p>
    </body></html>"#;

    let res = parse_xhtml_with_warnings(xhtml, &HashMap::new(), &css, None);
    assert!(res.warnings.is_empty(), "warnings={:?}", res.warnings);

    let all_text: String = res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all_text.contains("Outer default"), "{all_text}");
    assert!(all_text.contains("Inner default"), "{all_text}");
    assert!(all_text.contains("After malformed switch"), "{all_text}");
    assert!(all_text.contains("After empty switch"), "{all_text}");
    assert!(!all_text.contains("Skipped outer case"), "{all_text}");
    assert!(!all_text.contains("Skipped inner case"), "{all_text}");
    assert!(!all_text.contains("Unclosed case"), "{all_text}");
}

#[test]
fn test_m3_svg_cover_preserved_and_vector_text_suppressed_with_dedup_warning() {
    let css = crate::css::CssStylesheet::new();
    let mut href_to_id = HashMap::new();
    href_to_id.insert("cover.jpg".to_string(), "img_cover".to_string());
    href_to_id.insert("poster.png".to_string(), "img_poster".to_string());

    // 1. Raster cover SVG emits Block::Image with zero INLINE_SVG_SKIPPED warning.
    let cover_xhtml = r#"<html xmlns:xlink="http://www.w3.org/1999/xlink"><body>
      <svg viewBox="0 0 100 100">
        <a xlink:href="ch1.xhtml"><image xlink:href="cover.jpg" width="100" height="100"/></a>
      </svg>
    </body></html>"#;
    let cover_res = parse_xhtml_with_warnings(cover_xhtml, &href_to_id, &css, None);
    assert!(
        cover_res.warnings.is_empty(),
        "cover SVG must not warn: {:?}",
        cover_res.warnings
    );
    assert_eq!(cover_res.blocks.len(), 1);
    match &cover_res.blocks[0] {
        Block::Image {
            resource_id, href, ..
        } => {
            assert_eq!(resource_id, "img_cover");
            assert_eq!(href.as_deref(), Some("ch1.xhtml"));
        }
        other => panic!("expected Block::Image, got {other:?}"),
    }

    // 2. Vector SVG with <text>/<title>/<desc> suppresses all text and deduplicates warning.
    let vec_xhtml = r#"<html><body>
      <p>Before</p>
      <svg><title>TitleLeak</title><desc>DescLeak</desc><text>TextLeak</text></svg>
      <svg/>
      <p>After</p>
    </body></html>"#;
    let vec_res = parse_xhtml_with_warnings(vec_xhtml, &href_to_id, &css, None);
    let vec_text: String = vec_res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(vec_text.contains("Before") && vec_text.contains("After"));
    assert!(!vec_text.contains("TitleLeak"), "{vec_text}");
    assert!(!vec_text.contains("DescLeak"), "{vec_text}");
    assert!(!vec_text.contains("TextLeak"), "{vec_text}");
    let svg_warns: Vec<&String> = vec_res
        .warnings
        .iter()
        .filter(|w| w.contains("INLINE_SVG_SKIPPED"))
        .collect();
    assert_eq!(svg_warns.len(), 1, "warnings={:?}", vec_res.warnings);

    // 3. SVG containing BOTH <image> and <text> preserves image, suppresses text, does not warn.
    let mixed_xhtml = r#"<html xmlns:xlink="http://www.w3.org/1999/xlink"><body>
      <svg>
        <image href="poster.png"/>
        <text>OverlayLeak</text>
        <title>OverlayTitle</title>
      </svg>
    </body></html>"#;
    let mixed_res = parse_xhtml_with_warnings(mixed_xhtml, &href_to_id, &css, None);
    assert!(
        mixed_res.warnings.is_empty(),
        "mixed SVG with raster <image> must not emit INLINE_SVG_SKIPPED: {:?}",
        mixed_res.warnings
    );
    assert_eq!(mixed_res.blocks.len(), 1);
    assert!(matches!(
        &mixed_res.blocks[0],
        Block::Image { resource_id, .. } if resource_id == "img_poster"
    ));

    // 4. Unclosed vector <svg> at EOF emits INLINE_SVG_SKIPPED and suppresses text.
    let unclosed_xhtml = r#"<html><body><p>Ok</p><svg><text>EofLeak</text>"#;
    let unclosed_res = parse_xhtml_with_warnings(unclosed_xhtml, &href_to_id, &css, None);
    let unclosed_text: String = unclosed_res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!unclosed_text.contains("EofLeak"), "{unclosed_text}");
    assert_eq!(
        unclosed_res
            .warnings
            .iter()
            .filter(|w| w.contains("INLINE_SVG_SKIPPED"))
            .count(),
        1
    );
}

#[test]
fn test_m3_mathml_alttext_and_zero_leak_with_dedup_warning() {
    let css = crate::css::CssStylesheet::new();
    let xhtml = r#"<html><body>
      <p>Eq1: <math alttext="E = mc^2"><mi>E</mi><mo>=</mo><mi>m</mi><msup><mi>c</mi><mn>2</mn></msup></math>.</p>
      <p>Eq2: <math><mi>x</mi><mo>+</mo><mn>1</mn></math>.</p>
      <p>Eq3: <math alttext="a &lt; b"/>.</p>
      <math/>
    </body></html>"#;

    let res = parse_xhtml_with_warnings(xhtml, &HashMap::new(), &css, None);
    let texts: Vec<String> = res.blocks.iter().map(|b| b.plain_text()).collect();
    assert_eq!(texts, vec!["Eq1: E = mc^2.", "Eq2: .", "Eq3: a < b."]);
    let math_warns: Vec<&String> = res
        .warnings
        .iter()
        .filter(|w| w.contains("MATHML_UNSUPPORTED"))
        .collect();
    assert_eq!(math_warns.len(), 1, "warnings={:?}", res.warnings);
}

#[test]
fn test_m3_embedded_media_and_noscript_strip_zero_text_with_warnings() {
    let css = crate::css::CssStylesheet::new();

    // 1. <noscript> is silently stripped (no warning, matching <script>).
    let noscript_xhtml = r#"<html><body><p>Visible</p><noscript><p>NoScriptLeak</p></noscript><noscript/></body></html>"#;
    let noscript_res = parse_xhtml_with_warnings(noscript_xhtml, &HashMap::new(), &css, None);
    assert!(
        noscript_res.warnings.is_empty(),
        "warnings={:?}",
        noscript_res.warnings
    );
    let noscript_text: String = noscript_res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(noscript_text, "Visible");

    // 2. <audio>, <video>, <canvas>, <iframe>, <object> leak zero text and emit 1 dedup warning.
    let media_xhtml = r#"<html><body>
      <p>Start</p>
      <audio controls="controls">AudioFallback</audio>
      <video>VideoFallback</video>
      <canvas>CanvasFallback</canvas>
      <iframe src="x.html">IframeFallback</iframe>
      <object data="x.swf"><param name="a" value="b"/>ObjectFallback</object>
      <audio/><video/><canvas/><iframe/><object/>
      <p>End</p>
    </body></html>"#;
    let media_res = parse_xhtml_with_warnings(media_xhtml, &HashMap::new(), &css, None);
    let media_text: String = media_res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert_eq!(media_text, "Start End");
    for leak in [
        "AudioFallback",
        "VideoFallback",
        "CanvasFallback",
        "IframeFallback",
        "ObjectFallback",
    ] {
        assert!(!media_text.contains(leak), "{media_text}");
    }
    let media_warns: Vec<&String> = media_res
        .warnings
        .iter()
        .filter(|w| w.contains("MEDIA_ELEMENT_UNSUPPORTED"))
        .collect();
    assert_eq!(media_warns.len(), 1, "warnings={:?}", media_res.warnings);
}

#[test]
fn test_m4_nested_vector_svg_inside_raster_svg_still_warns() {
    let css = crate::css::CssStylesheet::new();
    let mut href_to_id = HashMap::new();
    href_to_id.insert("a.jpg".to_string(), "img_a".to_string());

    let xhtml = r#"<html><body>
      <svg><image href="a.jpg"/><svg><text>NestedVecLeak</text></svg></svg>
    </body></html>"#;
    let res = parse_xhtml_with_warnings(xhtml, &href_to_id, &css, None);
    let text: String = res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!text.contains("NestedVecLeak"), "{text}");
    assert_eq!(res.blocks.len(), 1);
    assert!(matches!(
        &res.blocks[0],
        Block::Image { resource_id, .. } if resource_id == "img_a"
    ));
    assert_eq!(
        res.warnings
            .iter()
            .filter(|w| w.contains("INLINE_SVG_SKIPPED"))
            .count(),
        1,
        "warnings={:?}",
        res.warnings
    );

    // Outer vector SVG containing inner raster SVG still warns for outer vector frame.
    let outer_vec_xhtml = r#"<html><body>
      <svg><text>OuterVecLeak</text><svg><image href="a.jpg"/></svg></svg>
    </body></html>"#;
    let outer_res = parse_xhtml_with_warnings(outer_vec_xhtml, &href_to_id, &css, None);
    let outer_text: String = outer_res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!outer_text.contains("OuterVecLeak"), "{outer_text}");
    assert_eq!(
        outer_res
            .warnings
            .iter()
            .filter(|w| w.contains("INLINE_SVG_SKIPPED"))
            .count(),
        1,
        "warnings={:?}",
        outer_res.warnings
    );

    // Deeply nested SVG > MAX_TAG_STACK_DEPTH does not panic and stays bounded.
    let mut deep_svg = String::from("<html><body>");
    for _ in 0..(MAX_TAG_STACK_DEPTH + 16) {
        deep_svg.push_str("<svg>");
    }
    deep_svg.push_str("<text>DeepLeak</text>");
    for _ in 0..(MAX_TAG_STACK_DEPTH + 16) {
        deep_svg.push_str("</svg>");
    }
    deep_svg.push_str("</body></html>");
    let deep_res = parse_xhtml_with_warnings(&deep_svg, &href_to_id, &css, None);
    let deep_text: String = deep_res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!deep_text.contains("DeepLeak"), "{deep_text}");
    assert!(
        deep_res
            .warnings
            .iter()
            .any(|w| w.contains("INLINE_SVG_SKIPPED")),
        "warnings={:?}",
        deep_res.warnings
    );
}

#[test]
fn test_m4_table_cell_svg_raster_image_marks_frame_without_false_warning() {
    let css = crate::css::CssStylesheet::new();
    let xhtml = r#"<html><body>
      <table><tr><td><svg><image href="icon.png" alt="Icon"/></svg></td></tr></table>
    </body></html>"#;
    let res = parse_xhtml_with_warnings(xhtml, &HashMap::new(), &css, None);
    assert!(
        !res.warnings
            .iter()
            .any(|w| w.contains("INLINE_SVG_SKIPPED")),
        "table cell raster <svg><image> must not emit INLINE_SVG_SKIPPED: {:?}",
        res.warnings
    );
    let text: String = res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(text.contains("Icon"), "expected Icon alt text, got {text}");

    // Table cell vector <svg> without raster <image> still warns and suppresses text.
    let vec_cell_xhtml = r#"<html><body>
      <table><tr><td><svg><text>CellVecLeak</text></svg></td></tr></table>
    </body></html>"#;
    let vec_res = parse_xhtml_with_warnings(vec_cell_xhtml, &HashMap::new(), &css, None);
    let vec_text: String = vec_res
        .blocks
        .iter()
        .map(|b| b.plain_text())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(!vec_text.contains("CellVecLeak"), "{vec_text}");
    assert_eq!(
        vec_res
            .warnings
            .iter()
            .filter(|w| w.contains("INLINE_SVG_SKIPPED"))
            .count(),
        1,
        "warnings={:?}",
        vec_res.warnings
    );
}
