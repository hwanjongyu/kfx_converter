use super::*;

#[test]
fn test_section_fragmentation() {
    let mut book = BookIR::default();
    let mut blocks = Vec::new();
    for i in 0..20 {
        blocks.push(Block::Paragraph {
            id: format!("p_{}", i),
            spans: vec![TextSpan {
                text: "a".repeat(100),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            }],
            style: None,
        });
    }
    book.sections.push(Section {
        id: "sec_1".to_string(),
        title: "Long Section".to_string(),
        blocks,
        linear: true,
    });

    // Split with max_chars = 500, max_blocks = 10
    book.fragment_large_sections(500, 10);
    assert_eq!(book.sections.len(), 4);
    assert_eq!(book.sections[0].id, "sec_1_p1");
    assert_eq!(book.sections[1].id, "sec_1_p2");
    assert_eq!(book.sections[2].id, "sec_1_p3");
    assert_eq!(book.sections[3].id, "sec_1_p4");
    assert_eq!(book.sections[0].blocks.len(), 5);
}

#[test]
fn test_ir_normalize_idempotent() {
    let mut book = BookIR::default();
    book.resources.insert(
        "cover.jpg".to_string(),
        ResourceAsset {
            id: "cover.jpg".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0u8; 10],
        },
    );
    book.sections.push(Section {
        id: "sec_1".to_string(),
        title: "Chapter 1".to_string(),
        blocks: vec![Block::Paragraph {
            id: "p1".to_string(),
            spans: vec![TextSpan {
                text: "Content".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            }],
            style: None,
        }],
        linear: true,
    });

    book.normalize();
    assert_eq!(book.sections.len(), 2);
    assert_eq!(book.sections[0].id, "cover");
    assert_eq!(book.sections[1].id, "sec_1");

    // Calling normalize again must be idempotent and not duplicate the cover section
    book.normalize();
    assert_eq!(book.sections.len(), 2);
    assert_eq!(book.sections[0].id, "cover");
}

#[test]
fn test_unicode_char_count() {
    let block = Block::Paragraph {
        id: "p_korean".to_string(),
        spans: vec![TextSpan {
            text: "안녕하세요 세계!".to_string(), // 9 Unicode characters, but 23 bytes in UTF-8
            style: None,
            anchor_id: None,
            href: None,
            ruby: None,
        }],
        style: None,
    };
    assert_eq!(block.char_count(), 9);
}

#[test]
fn test_section_fragmentation_updates_toc_and_page_list() {
    let mut book = BookIR::default();
    let mut blocks = Vec::new();
    for i in 0..10 {
        blocks.push(Block::Paragraph {
            id: format!("p_{}", i),
            spans: vec![TextSpan {
                text: "Block of text ".repeat(10),
                style: None,
                anchor_id: if i == 5 {
                    Some("mid_anchor".to_string())
                } else {
                    None
                },
                href: None,
                ruby: None,
            }],
            style: None,
        });
    }
    book.sections.push(Section {
        id: "chapter_1".to_string(),
        title: "Chapter 1".to_string(),
        blocks,
        linear: true,
    });

    book.toc.push(TocItem {
        title: "Chapter 1 Beginning".to_string(),
        target_section: "chapter_1".to_string(),
        target_anchor: None,
        children: vec![TocItem {
            title: "Mid Chapter".to_string(),
            target_section: "chapter_1".to_string(),
            target_anchor: Some("mid_anchor".to_string()),
            children: Vec::new(),
        }],
    });

    book.page_list.push(PageEntry {
        page_number: "1".to_string(),
        target_section: "chapter_1".to_string(),
        target_anchor: None,
    });

    // Fragment with max 4 blocks per section
    book.fragment_large_sections(100_000, 4);

    assert_eq!(book.sections.len(), 3);
    assert_eq!(book.sections[0].id, "chapter_1_p1");
    assert_eq!(book.sections[1].id, "chapter_1_p2");
    assert_eq!(book.sections[2].id, "chapter_1_p3");

    // TOC top level should point to first part chapter_1_p1
    assert_eq!(book.toc[0].target_section, "chapter_1_p1");
    // Child pointing to "mid_anchor" (block index 5, in part 2) should point to chapter_1_p2
    assert_eq!(book.toc[0].children[0].target_section, "chapter_1_p2");
    // Page list should point to chapter_1_p1
    assert_eq!(book.page_list[0].target_section, "chapter_1_p1");
}

#[test]
fn test_forced_page_break_section_fragmentation() {
    let mut book = BookIR::default();
    book.sections.push(Section {
        id: "chapter_scene".to_string(),
        title: "Chapter Scene".to_string(),
        blocks: vec![
            Block::Paragraph {
                id: "p_1".to_string(),
                spans: vec![TextSpan {
                    text: "Scene 1 content.".to_string(),
                    style: None,
                    anchor_id: None,
                    href: None,
                    ruby: None,
                }],
                style: None,
            },
            Block::Paragraph {
                id: "p_2".to_string(),
                spans: vec![TextSpan {
                    text: "Scene 2 content starting on a fresh page.".to_string(),
                    style: None,
                    anchor_id: None,
                    href: None,
                    ruby: None,
                }],
                style: Some("page_break_before".to_string()),
            },
        ],
        linear: true,
    });

    // Even with huge max_chars and max_blocks, forced page break must partition into 2 sections
    book.fragment_large_sections(100_000, 100);

    assert_eq!(
        book.sections.len(),
        2,
        "Expected 2 sections partitioned by forced page break"
    );
    assert_eq!(book.sections[0].id, "chapter_scene_p1");
    assert_eq!(book.sections[1].id, "chapter_scene_p2");
    assert_eq!(book.sections[0].blocks.len(), 1);
    assert_eq!(book.sections[1].blocks.len(), 1);
}

#[test]
fn test_ir_resolve_cover_resource_id() {
    let mut book = BookIR::default();
    assert_eq!(book.resolve_cover_resource_id(), None);

    // 1. Matched by ID heuristic
    book.resources.insert(
        "cover_img".to_string(),
        crate::ir::ResourceAsset {
            id: "cover_img".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF, 0xE0],
        },
    );
    assert_eq!(
        book.resolve_cover_resource_id(),
        Some("cover_img".to_string())
    );

    // 2. Explicit metadata overrides heuristic
    book.metadata.cover_image_id = Some("explicit_cover".to_string());
    book.resources.insert(
        "explicit_cover".to_string(),
        crate::ir::ResourceAsset {
            id: "explicit_cover".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF, 0xE0],
        },
    );
    assert_eq!(
        book.resolve_cover_resource_id(),
        Some("explicit_cover".to_string())
    );

    // 3. Explicit metadata pointing to a non-image (e.g. cover.xhtml) falls back to image
    book.resources.remove("explicit_cover");
    book.metadata.cover_image_id = Some("cover_xhtml_doc".to_string());
    book.resources.insert(
        "cover_xhtml_doc".to_string(),
        crate::ir::ResourceAsset {
            id: "cover_xhtml_doc".to_string(),
            mime_type: "application/xhtml+xml".to_string(),
            data: b"<html>cover</html>".to_vec(),
        },
    );
    // Must reject the non-image cover_xhtml_doc and fall back to cover_img
    assert_eq!(
        book.resolve_cover_resource_id(),
        Some("cover_img".to_string())
    );
}

#[test]
fn test_ensure_cover_section_idempotent() {
    let mut book = BookIR::default();
    book.resources.insert(
        "cover.jpg".to_string(),
        crate::ir::ResourceAsset {
            id: "cover.jpg".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF, 0xE0],
        },
    );
    book.sections.push(Section {
        id: "chapter1".to_string(),
        title: "Chapter 1".to_string(),
        blocks: vec![Block::Paragraph {
            id: "p1".to_string(),
            spans: vec![TextSpan {
                text: "Hello world".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            }],
            style: None,
        }],
        linear: true,
    });

    assert_eq!(book.sections.len(), 1);
    book.ensure_cover_section();
    assert_eq!(book.sections.len(), 2);
    assert_eq!(book.sections[0].id, "cover");
    assert_eq!(book.sections[1].id, "chapter1");

    // Calling it again should be idempotent
    book.ensure_cover_section();
    assert_eq!(book.sections.len(), 2);
}

#[test]
fn test_typed_ir_style_roundtrip() {
    let span_tokens = "bold italic underline strike dropcap_2 font_size_lg custom_author";
    let span_styles = SpanStyles::from_tokens(span_tokens);
    assert!(span_styles.format.bold);
    assert!(span_styles.format.italic);
    assert!(span_styles.format.underline);
    assert!(span_styles.format.strikethrough);
    assert_eq!(span_styles.dropcap, DropCapStyle::StandardTwoChar);
    assert_eq!(span_styles.font_size, FontSizeBucket::Large);
    assert_eq!(
        span_styles.custom_classes,
        vec!["custom_author".to_string()]
    );

    let block_tokens = "align_center p_first hanging_indent page_break_before custom_scene";
    let block_style = BlockStyle::from_tokens(block_tokens);
    assert_eq!(block_style.alignment, TextAlignment::Center);
    assert!(block_style.is_first_paragraph);
    assert!(block_style.is_hanging_indent);
    assert!(block_style.page_break_before);
    assert_eq!(block_style.custom_classes, vec!["custom_scene".to_string()]);

    // TextSpan and Block integration
    let span = TextSpan {
        text: "Opening text".to_string(),
        style: Some(span_tokens.to_string()),
        anchor_id: None,
        href: None,
        ruby: None,
    };
    assert_eq!(
        span.resolved_styles().dropcap,
        DropCapStyle::StandardTwoChar
    );

    let block = Block::Paragraph {
        id: "p1".to_string(),
        spans: vec![span],
        style: Some(block_tokens.to_string()),
    };
    assert_eq!(block.resolved_style().alignment, TextAlignment::Center);
}

#[test]
fn test_block_plain_text_and_char_count_and_page_break_after() {
    let heading = Block::Heading {
        id: "h1".to_string(),
        level: 1,
        spans: vec![TextSpan {
            text: "Introduction".to_string(),
            style: None,
            anchor_id: None,
            href: None,
            ruby: None,
        }],
        style: Some("page_break_after".to_string()),
    };
    assert_eq!(heading.plain_text(), "Introduction");
    assert_eq!(heading.char_count(), 12);
    assert!(heading.has_page_break_after());
    assert!(!heading.has_page_break_before());

    let image = Block::Image {
        id: "img1".to_string(),
        resource_id: "res1".to_string(),
        alt: Some("A diagram".to_string()),
        width: Some(100),
        height: Some(100),
        href: None,
    };
    assert_eq!(image.plain_text(), "A diagram");
    assert_eq!(image.char_count(), 9);

    let hr = Block::HorizontalRule;
    assert_eq!(hr.plain_text(), "---");
    assert_eq!(hr.char_count(), 3);

    let table = Block::Table {
        id: "t1".to_string(),
        rows: vec![
            vec!["Col1".to_string(), "Col2".to_string()],
            vec!["Val1".to_string(), "Val2".to_string()],
        ],
        cell_spans: Vec::new(),
    };
    assert_eq!(table.char_count(), 19);
    assert_eq!(table.char_count(), table.plain_text().chars().count());

    let list = Block::List {
        id: "l1".to_string(),
        ordered: false,
        items: vec![vec![Block::Paragraph {
            id: "li1".to_string(),
            spans: vec![TextSpan {
                text: "Item 1".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            }],
            style: None,
        }]],
    };
    assert_eq!(list.char_count(), 6);
    assert_eq!(list.plain_text(), "Item 1");

    let multi_list = Block::List {
        id: "l2".to_string(),
        ordered: true,
        items: vec![
            vec![Block::Paragraph {
                id: "li2_1".to_string(),
                spans: vec![TextSpan {
                    text: "First".to_string(),
                    style: None,
                    anchor_id: None,
                    href: None,
                    ruby: None,
                }],
                style: None,
            }],
            vec![Block::Paragraph {
                id: "li2_2".to_string(),
                spans: vec![TextSpan {
                    text: "Second".to_string(),
                    style: None,
                    anchor_id: None,
                    href: None,
                    ruby: None,
                }],
                style: None,
            }],
        ],
    };
    assert_eq!(multi_list.plain_text(), "First\nSecond");
    assert_eq!(multi_list.char_count(), 12);
    assert_eq!(
        multi_list.char_count(),
        multi_list.plain_text().chars().count()
    );
}

#[test]
fn test_wave1_ir_helpers_utf16_raster_cover_and_uri_controls() {
    assert_eq!(str_utf16_len("abc"), 3);
    assert_eq!(str_utf16_len("한글"), 2);
    assert_eq!(str_utf16_len("📖"), 2);
    assert_eq!(str_utf16_len("𠮷"), 2);

    let jpg = ResourceAsset {
        id: "cover.jpg".to_string(),
        mime_type: "image/jpeg; charset=binary".to_string(),
        data: vec![0xFF, 0xD8, 0xFF, 0xE0],
    };
    let svg = ResourceAsset {
        id: "cover.svg".to_string(),
        mime_type: "image/svg+xml".to_string(),
        data: b"<svg/>".to_vec(),
    };
    let font = ResourceAsset {
        id: "body.ttf".to_string(),
        mime_type: "font/ttf".to_string(),
        data: vec![0, 1, 0, 0],
    };
    assert!(jpg.is_supported_raster_image());
    assert!(!svg.is_supported_raster_image());
    assert!(!font.is_supported_raster_image());

    let mut book = BookIR::default();
    book.metadata.cover_image_id = Some("cover.svg".to_string());
    book.resources.insert("cover.svg".to_string(), svg);
    book.resources.insert("body.ttf".to_string(), font);
    assert_eq!(book.resolve_cover_resource_id(), None);
    assert_eq!(book.resolve_resource_key("cover.svg"), None);
    assert_eq!(book.resolve_resource_key("body.ttf"), None);

    book.resources
        .insert("OEBPS/Images/My Cover.jpg".to_string(), jpg);
    assert_eq!(
        book.resolve_cover_resource_id(),
        Some("OEBPS/Images/My Cover.jpg".to_string())
    );
    assert_eq!(
        book.resolve_resource_key("Images/My%20Cover.jpg"),
        Some("OEBPS/Images/My Cover.jpg".to_string())
    );

    let sections_owned = book.sections_with_cover();
    assert!(matches!(sections_owned, Cow::Owned(_)));
    assert_eq!(sections_owned.len(), 1);
    assert!(sections_owned[0].is_cover_section(0));
    assert!(!sections_owned[0].is_cover_section(1));

    book.ensure_cover_section();
    let sections_borrowed = book.sections_with_cover();
    assert!(matches!(sections_borrowed, Cow::Borrowed(_)));

    let img_none = Block::Image {
        id: "img1".to_string(),
        resource_id: "missing.jpg".to_string(),
        alt: None,
        width: None,
        height: None,
        href: None,
    };
    assert_eq!(Block::image_fallback_text(None), "[Image]");
    assert_eq!(Block::image_fallback_text(Some("   ")), "[Image]");
    assert_eq!(Block::image_fallback_text(Some("  Fig 1  ")), "Fig 1");
    assert_eq!(img_none.yellowjacket_pid_len(true), 1);
    assert_eq!(img_none.yellowjacket_pid_len(false), 7);
    assert!(img_none.contains_image());

    let list_with_img = Block::List {
        id: "l_img".to_string(),
        ordered: false,
        items: vec![vec![img_none]],
    };
    assert!(list_with_img.contains_image());

    // Unicode C1 control chars stripped; mailto whitespace rejected
    assert_eq!(
        sanitize_href_whitespace("java\u{0085}script:alert(1)"),
        "javascript:alert(1)"
    );
    assert_eq!(
        classify_uri("java\u{0085}script:alert(1)"),
        Some(UriKind::Blocked)
    );
    assert_eq!(
        classify_uri("mailto:user @example.com"),
        Some(UriKind::Blocked)
    );
    assert_eq!(
        classify_uri("mailto:user@example.com"),
        Some(UriKind::External("mailto:user@example.com".to_string()))
    );
    assert!(!is_allowlisted_external_uri(
        "https://example.com/\u{0085}x"
    ));
}

#[test]
fn test_ir_deeply_nested_list_iterative_ops_and_drop() {
    // 1. Construct a 20,000-level deeply nested Block::List programmatically
    let mut deep_block = Block::Paragraph {
        id: "leaf_p".to_string(),
        spans: vec![TextSpan {
            text: "deepest".to_string(),
            style: None,
            anchor_id: Some("end_anchor".to_string()),
            href: None,
            ruby: None,
        }],
        style: None,
    };
    for i in 0..20_000usize {
        deep_block = Block::List {
            id: format!("list_{}", i),
            ordered: i % 2 == 0,
            items: vec![vec![deep_block]],
        };
    }

    assert_eq!(deep_block.char_count(), 7);
    assert_eq!(deep_block.plain_text(), "deepest");
    drop(deep_block);

    // 2. Construct a 10,000-level nested Block::List + 10,000-level nested TocItem
    // and run BookIR::fragment_large_sections (exercising iterative update_toc_items).
    let mut sec_deep_list = Block::Paragraph {
        id: "sec_leaf".to_string(),
        spans: vec![TextSpan {
            text: "item".to_string(),
            style: None,
            anchor_id: None,
            href: None,
            ruby: None,
        }],
        style: None,
    };
    for i in 0..10_000usize {
        sec_deep_list = Block::List {
            id: format!("sec_list_{}", i),
            ordered: false,
            items: vec![vec![sec_deep_list]],
        };
    }

    let mut deep_toc = TocItem {
        title: "Leaf TOC".to_string(),
        target_section: "sec_1".to_string(),
        target_anchor: Some("end_anchor".to_string()),
        children: Vec::new(),
    };
    for i in (0..9_999usize).rev() {
        deep_toc = TocItem {
            title: format!("TOC {}", i),
            target_section: "sec_1".to_string(),
            target_anchor: None,
            children: vec![deep_toc],
        };
    }

    let mut book = BookIR::default();
    book.sections.push(Section {
        id: "sec_1".to_string(),
        title: "Section 1".to_string(),
        blocks: vec![
            sec_deep_list,
            Block::Paragraph {
                id: "tail_p".to_string(),
                spans: vec![TextSpan {
                    text: "tail".to_string(),
                    style: None,
                    anchor_id: Some("end_anchor".to_string()),
                    href: None,
                    ruby: None,
                }],
                style: None,
            },
        ],
        linear: true,
    });
    book.toc.push(deep_toc);

    book.fragment_large_sections(100_000, 1);

    assert_eq!(book.sections.len(), 2);
    assert_eq!(book.toc[0].target_section, "sec_1_p1");

    // Walk iteratively to the deepest TocItem to avoid stack overflow in test verification
    let mut curr = &book.toc[0];
    let mut depth = 1usize;
    while let Some(next) = curr.children.first() {
        curr = next;
        depth += 1;
    }
    assert_eq!(depth, 10_000);
    assert_eq!(curr.target_section, "sec_1_p2");
}

#[test]
fn test_block_plain_text_nested_and_empty_list_joining() {
    fn p(id: &str, text: &str) -> Block {
        Block::Paragraph {
            id: id.to_string(),
            spans: vec![TextSpan {
                text: text.to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            }],
            style: None,
        }
    }

    fn reference_recursive_plain_text(block: &Block) -> String {
        match block {
            Block::List { items, .. } => items
                .iter()
                .flat_map(|item| item.iter().map(reference_recursive_plain_text))
                .collect::<Vec<_>>()
                .join("\n"),
            other => other.plain_text(),
        }
    }

    let empty_list = Block::List {
        id: "empty".to_string(),
        ordered: false,
        items: Vec::new(),
    };
    assert_eq!(empty_list.plain_text(), "");

    // ["a", empty_list, "b"] -> "a\n\nb"
    let list_with_empty_middle = Block::List {
        id: "outer_empty_mid".to_string(),
        ordered: false,
        items: vec![
            vec![p("p1", "a")],
            vec![empty_list.clone()],
            vec![p("p2", "b")],
        ],
    };
    assert_eq!(list_with_empty_middle.plain_text(), "a\n\nb");
    assert_eq!(
        list_with_empty_middle.plain_text(),
        reference_recursive_plain_text(&list_with_empty_middle)
    );

    // Leading and trailing empty nested lists
    let leading_empty = Block::List {
        id: "leading_empty".to_string(),
        ordered: true,
        items: vec![vec![empty_list.clone()], vec![p("p3", "only")]],
    };
    assert_eq!(leading_empty.plain_text(), "\nonly");
    assert_eq!(
        leading_empty.plain_text(),
        reference_recursive_plain_text(&leading_empty)
    );

    let trailing_empty = Block::List {
        id: "trailing_empty".to_string(),
        ordered: false,
        items: vec![vec![p("p4", "only")], vec![empty_list]],
    };
    assert_eq!(trailing_empty.plain_text(), "only\n");
    assert_eq!(
        trailing_empty.plain_text(),
        reference_recursive_plain_text(&trailing_empty)
    );

    // Multi-level nested list with multiple blocks in a single item
    let nested = Block::List {
        id: "nested_outer".to_string(),
        ordered: false,
        items: vec![vec![
            p("x", "x"),
            Block::List {
                id: "nested_inner".to_string(),
                ordered: true,
                items: vec![vec![p("y", "y")], vec![p("z", "z")]],
            },
            p("w", "w"),
        ]],
    };
    assert_eq!(nested.plain_text(), "x\ny\nz\nw");
    assert_eq!(nested.plain_text(), reference_recursive_plain_text(&nested));
}

#[test]
fn test_extract_anchors_from_list_block_and_exact_style_tokens() {
    let list_block = Block::List {
        id: "l_anchors".to_string(),
        ordered: false,
        items: vec![vec![
            Block::Paragraph {
                id: "li_p".to_string(),
                spans: vec![TextSpan {
                    text: "Item".to_string(),
                    style: None,
                    anchor_id: Some("list_item_anchor".to_string()),
                    href: None,
                    ruby: None,
                }],
                style: None,
            },
            Block::List {
                id: "l_inner".to_string(),
                ordered: true,
                items: vec![vec![Block::Heading {
                    id: "li_h".to_string(),
                    level: 3,
                    spans: vec![TextSpan {
                        text: "Nested".to_string(),
                        style: None,
                        anchor_id: Some("nested_list_anchor".to_string()),
                        href: None,
                        ruby: None,
                    }],
                    style: None,
                }]],
            },
        ]],
    };

    let anchors = extract_anchors_from_block(&list_block);
    assert_eq!(anchors, vec!["list_item_anchor", "nested_list_anchor"]);

    let mut book = BookIR::default();
    book.sections.push(Section {
        id: "sec_1".to_string(),
        title: "Sec".to_string(),
        blocks: vec![
            Block::Paragraph {
                id: "p0".to_string(),
                spans: vec![TextSpan {
                    text: "First".to_string(),
                    style: None,
                    anchor_id: None,
                    href: None,
                    ruby: None,
                }],
                style: None,
            },
            list_block,
        ],
        linear: true,
    });
    book.toc.push(TocItem {
        title: "Nested Target".to_string(),
        target_section: "sec_1".to_string(),
        target_anchor: Some("nested_list_anchor".to_string()),
        children: Vec::new(),
    });
    book.fragment_large_sections(100_000, 1);
    assert_eq!(book.toc[0].target_section, "sec_1_p2");

    // Exact token matching and overrides
    let span_styles =
        SpanStyles::from_tokens("bold italic font_weight_normal font_style_normal subject");
    assert!(!span_styles.format.bold);
    assert!(!span_styles.format.italic);
    assert!(!span_styles.format.subscript);
    assert_eq!(span_styles.custom_classes, vec!["subject"]);

    let block_style = BlockStyle::from_tokens("align_center align_left");
    assert_eq!(block_style.alignment, TextAlignment::Left);
}

#[test]
fn test_fragment_large_sections_remaps_internal_hrefs_iteratively_and_idempotently() {
    let mut deep_list_link = Block::Paragraph {
        id: "leaf_link_p".to_string(),
        spans: vec![
            TextSpan {
                text: "SameSecFrag".to_string(),
                style: None,
                anchor_id: None,
                href: Some("#anc_p2".to_string()),
                ruby: None,
            },
            TextSpan {
                text: "OtherSecFrag".to_string(),
                style: None,
                anchor_id: None,
                href: Some("sec_2#b_id".to_string()),
                ruby: None,
            },
            TextSpan {
                text: "BareSec".to_string(),
                style: None,
                anchor_id: None,
                href: Some("sec_2".to_string()),
                ruby: None,
            },
            TextSpan {
                text: "External".to_string(),
                style: None,
                anchor_id: None,
                href: Some("https://Example.com/path?a=1#frag".to_string()),
                ruby: None,
            },
        ],
        style: None,
    };
    for i in 0..10_000usize {
        deep_list_link = Block::List {
            id: format!("deep_l_{}", i),
            ordered: false,
            items: vec![vec![deep_list_link]],
        };
    }

    let mut book = BookIR::default();
    book.sections.push(Section {
        id: "sec_1".to_string(),
        title: "Section 1".to_string(),
        blocks: vec![
            deep_list_link,
            Block::Paragraph {
                id: "p2_block".to_string(),
                spans: vec![TextSpan {
                    text: "Target in p2".to_string(),
                    style: None,
                    anchor_id: Some("anc_p2".to_string()),
                    href: Some("#anc_p2".to_string()),
                    ruby: None,
                }],
                style: Some("page_break_before".to_string()),
            },
        ],
        linear: true,
    });
    book.sections.push(Section {
        id: "sec_2".to_string(),
        title: "Section 2".to_string(),
        blocks: vec![
            Block::Paragraph {
                id: "first_s2".to_string(),
                spans: vec![TextSpan {
                    text: "S2 part 1".to_string(),
                    style: None,
                    anchor_id: None,
                    href: Some("sec_1#anc_p2".to_string()),
                    ruby: None,
                }],
                style: None,
            },
            Block::Paragraph {
                id: "b_id".to_string(),
                spans: vec![TextSpan {
                    text: "S2 part 2".to_string(),
                    style: None,
                    anchor_id: None,
                    href: Some("sec_1".to_string()),
                    ruby: None,
                }],
                style: Some("page_break_before".to_string()),
            },
        ],
        linear: true,
    });

    book.normalize();
    assert_eq!(book.sections.len(), 4);
    assert_eq!(book.sections[0].id, "sec_1_p1");
    assert_eq!(book.sections[1].id, "sec_1_p2");
    assert_eq!(book.sections[2].id, "sec_2_p1");
    assert_eq!(book.sections[3].id, "sec_2_p2");

    // Walk iteratively down the 10,000-level nested list in sec_1_p1
    let mut cur = &book.sections[0].blocks[0];
    while let Block::List { items, .. } = cur {
        cur = &items[0][0];
    }
    let Block::Paragraph { spans, .. } = cur else {
        panic!("Expected leaf paragraph");
    };
    assert_eq!(spans[0].href.as_deref(), Some("sec_1_p2#anc_p2"));
    assert_eq!(spans[1].href.as_deref(), Some("sec_2_p2#b_id"));
    assert_eq!(spans[2].href.as_deref(), Some("sec_2_p1"));
    assert_eq!(
        spans[3].href.as_deref(),
        Some("https://Example.com/path?a=1#frag")
    );

    // Same-part anchor stays #anc_p2 in sec_1_p2
    let Block::Paragraph {
        spans: s1_p2_spans, ..
    } = &book.sections[1].blocks[0]
    else {
        panic!("Expected p2 block");
    };
    assert_eq!(s1_p2_spans[0].href.as_deref(), Some("#anc_p2"));

    // Cross-section links in sec_2_p1 / sec_2_p2
    let Block::Paragraph {
        spans: s2_p1_spans, ..
    } = &book.sections[2].blocks[0]
    else {
        panic!("Expected s2_p1 block");
    };
    assert_eq!(s2_p1_spans[0].href.as_deref(), Some("sec_1_p2#anc_p2"));

    let Block::Paragraph {
        spans: s2_p2_spans, ..
    } = &book.sections[3].blocks[0]
    else {
        panic!("Expected s2_p2 block");
    };
    assert_eq!(s2_p2_spans[0].href.as_deref(), Some("sec_1_p1"));

    // Idempotency: second normalize() preserves all remapped hrefs identically
    book.normalize();
    assert_eq!(book.sections.len(), 4);
    let mut cur2 = &book.sections[0].blocks[0];
    while let Block::List { items, .. } = cur2 {
        cur2 = &items[0][0];
    }
    let Block::Paragraph { spans: spans2, .. } = cur2 else {
        panic!("Expected leaf paragraph");
    };
    assert_eq!(spans2[0].href.as_deref(), Some("sec_1_p2#anc_p2"));
    assert_eq!(spans2[1].href.as_deref(), Some("sec_2_p2#b_id"));
    assert_eq!(spans2[2].href.as_deref(), Some("sec_2_p1"));
}

#[test]
fn test_resolve_cover_resource_id_deterministic_across_insertion_orders() {
    let keys_forward = [
        "img_12.png",
        "cover_z.jpg",
        "cover_a.jpg",
        "thumb_b.jpg",
        "thumb_a.jpg",
        "img_01.png",
        "img_02.png",
        "img_03.png",
        "img_04.png",
        "img_05.png",
        "img_06.png",
        "img_07.png",
    ];

    let build_book = |order: Vec<&str>, cover_id: Option<&str>| {
        let mut book = BookIR::default();
        book.metadata.cover_image_id = cover_id.map(str::to_string);
        for k in order {
            book.resources.insert(
                k.to_string(),
                ResourceAsset {
                    id: k.to_string(),
                    mime_type: "image/jpeg".to_string(),
                    data: vec![0xFF, 0xD8, 0xFF, 0xD9],
                },
            );
        }
        book
    };

    let reversed: Vec<&str> = keys_forward.iter().copied().rev().collect();
    let mut rotated: Vec<&str> = keys_forward.to_vec();
    rotated.rotate_left(5);

    // Tier 3 ("cover") determinism
    assert_eq!(
        build_book(keys_forward.to_vec(), None).resolve_cover_resource_id(),
        Some("cover_a.jpg".to_string())
    );
    assert_eq!(
        build_book(reversed.clone(), None).resolve_cover_resource_id(),
        Some("cover_a.jpg".to_string())
    );
    assert_eq!(
        build_book(rotated.clone(), None).resolve_cover_resource_id(),
        Some("cover_a.jpg".to_string())
    );

    // Tier 1 path-boundary filename fallback determinism ("sub/cover_z.jpg" -> "cover_z.jpg" ahead of Tier 3 "cover_a.jpg")
    assert_eq!(
        build_book(keys_forward.to_vec(), Some("sub/cover_z.jpg")).resolve_cover_resource_id(),
        Some("cover_z.jpg".to_string())
    );
    assert_eq!(
        build_book(reversed, Some("sub/cover_z.jpg")).resolve_cover_resource_id(),
        Some("cover_z.jpg".to_string())
    );
    assert_eq!(
        build_book(
            vec!["dir_b/cover.jpg", "dir_a/cover.jpg"],
            Some("OEBPS/cover.jpg")
        )
        .resolve_cover_resource_id(),
        Some("dir_a/cover.jpg".to_string())
    );
    assert_eq!(
        build_book(
            vec!["dir_a/cover.jpg", "dir_b/cover.jpg"],
            Some("OEBPS/cover.jpg")
        )
        .resolve_cover_resource_id(),
        Some("dir_a/cover.jpg".to_string())
    );

    // Tier 5 fallback determinism (only img_01..img_12)
    let plain_keys: Vec<&str> = keys_forward
        .iter()
        .copied()
        .filter(|k| k.starts_with("img_"))
        .collect();
    let plain_rev: Vec<&str> = plain_keys.iter().copied().rev().collect();
    assert_eq!(
        build_book(plain_keys, None).resolve_cover_resource_id(),
        Some("img_01.png".to_string())
    );
    assert_eq!(
        build_book(plain_rev, None).resolve_cover_resource_id(),
        Some("img_01.png".to_string())
    );
}

#[test]
fn test_resolve_cover_resource_id_no_suffix_substring_false_match() {
    let make_asset = |id: &str, mime: &str| ResourceAsset {
        id: id.to_string(),
        mime_type: mime.to_string(),
        data: vec![0xFF, 0xD8, 0xFF, 0xD9],
    };

    // 1. Exact filename boundary match beats earlier lexicographical suffix substring ("discover.jpg")
    let mut book = BookIR::default();
    book.metadata.cover_image_id = Some("cover.jpg".to_string());
    book.resources.insert(
        "OEBPS/Images/discover.jpg".to_string(),
        make_asset("OEBPS/Images/discover.jpg", "image/jpeg"),
    );
    book.resources.insert(
        "OEBPS/Images/cover.jpg".to_string(),
        make_asset("OEBPS/Images/cover.jpg", "image/jpeg"),
    );
    assert_eq!(
        book.resolve_cover_resource_id(),
        Some("OEBPS/Images/cover.jpg".to_string())
    );

    // 2. When only "discover.jpg" exists, "cover.jpg" does NOT false-match Tier 1 and falls through to Tier 2
    let mut fallback_book = BookIR::default();
    fallback_book.metadata.cover_image_id = Some("cover.jpg".to_string());
    fallback_book.resources.insert(
        "OEBPS/Images/discover.jpg".to_string(),
        make_asset("OEBPS/Images/discover.jpg", "image/jpeg"),
    );
    fallback_book.resources.insert(
        "OEBPS/Images/hero.png".to_string(),
        make_asset("OEBPS/Images/hero.png", "image/png"),
    );
    fallback_book.sections.push(Section {
        id: "sec0".to_string(),
        title: "Intro".to_string(),
        blocks: vec![Block::Image {
            id: "img0".to_string(),
            resource_id: "OEBPS/Images/hero.png".to_string(),
            alt: None,
            width: None,
            height: None,
            href: None,
        }],
        linear: true,
    });
    assert_eq!(
        fallback_book.resolve_cover_resource_id(),
        Some("OEBPS/Images/hero.png".to_string())
    );

    // 3. Empty or whitespace-only cover_image_id skips Tier 1 and falls through to Tier 2
    let mut empty_id_book = BookIR::default();
    empty_id_book.resources.insert(
        "a_other.png".to_string(),
        make_asset("a_other.png", "image/png"),
    );
    empty_id_book.resources.insert(
        "b_hero.png".to_string(),
        make_asset("b_hero.png", "image/png"),
    );
    empty_id_book.sections.push(Section {
        id: "sec0".to_string(),
        title: "Intro".to_string(),
        blocks: vec![Block::Image {
            id: "img0".to_string(),
            resource_id: "b_hero.png".to_string(),
            alt: None,
            width: None,
            height: None,
            href: None,
        }],
        linear: true,
    });
    assert_eq!(empty_id_book.resolve_resource_key(""), None);
    assert_eq!(empty_id_book.resolve_resource_key("   "), None);

    empty_id_book.metadata.cover_image_id = Some(String::new());
    assert_eq!(
        empty_id_book.resolve_cover_resource_id(),
        Some("b_hero.png".to_string())
    );

    empty_id_book.metadata.cover_image_id = Some("   ".to_string());
    assert_eq!(
        empty_id_book.resolve_cover_resource_id(),
        Some("b_hero.png".to_string())
    );
}

#[test]
fn test_ir_deep_block_and_toc_iterative_clone_and_drop() {
    // 1. 20,000-level deep Block::List including multi-item and empty-slot subtree at top
    let mut deep_block = Block::Paragraph {
        id: "leaf_p".to_string(),
        spans: vec![TextSpan {
            text: "deep_leaf".to_string(),
            style: None,
            anchor_id: Some("leaf_anc".to_string()),
            href: None,
            ruby: None,
        }],
        style: None,
    };
    for i in 0..20_000usize {
        deep_block = Block::List {
            id: format!("list_{}", i),
            ordered: i % 2 == 0,
            items: vec![vec![deep_block]],
        };
    }
    deep_block = Block::List {
        id: "outer_multi".to_string(),
        ordered: true,
        items: vec![
            vec![Block::Paragraph {
                id: "first_item".to_string(),
                spans: vec![TextSpan {
                    text: "head".to_string(),
                    ..Default::default()
                }],
                style: None,
            }],
            Vec::new(),
            vec![deep_block],
        ],
    };

    let cloned_block = deep_block.clone();
    assert_eq!(cloned_block.char_count(), deep_block.char_count());
    assert_eq!(cloned_block.plain_text(), deep_block.plain_text());
    if let Block::List { items, ordered, .. } = &cloned_block {
        assert!(*ordered);
        assert_eq!(items.len(), 3);
        assert_eq!(items[0].len(), 1);
        assert!(items[1].is_empty());
        assert_eq!(items[2].len(), 1);
    } else {
        panic!("Expected cloned outer Block::List");
    }
    drop(cloned_block);
    drop(deep_block);

    // 2. 20,000-level deep TocItem with multi-child ordering check
    let mut deep_toc = TocItem {
        title: "Leaf TOC".to_string(),
        target_section: "sec_leaf".to_string(),
        target_anchor: Some("leaf_anc".to_string()),
        children: Vec::new(),
    };
    for i in (0..19_999usize).rev() {
        deep_toc = TocItem {
            title: format!("TOC {}", i),
            target_section: "sec_mid".to_string(),
            target_anchor: None,
            children: vec![deep_toc],
        };
    }
    let root_toc = TocItem {
        title: "Root".to_string(),
        target_section: "sec_root".to_string(),
        target_anchor: None,
        children: vec![
            TocItem {
                title: "Sibling First".to_string(),
                target_section: "sec_s1".to_string(),
                target_anchor: None,
                children: Vec::new(),
            },
            deep_toc,
            TocItem {
                title: "Sibling Last".to_string(),
                target_section: "sec_s3".to_string(),
                target_anchor: None,
                children: Vec::new(),
            },
        ],
    };

    let cloned_toc = root_toc.clone();
    assert_eq!(cloned_toc.children.len(), 3);
    assert_eq!(cloned_toc.children[0].title, "Sibling First");
    assert_eq!(cloned_toc.children[2].title, "Sibling Last");

    let mut curr = &cloned_toc.children[1];
    let mut depth = 1usize;
    while let Some(next) = curr.children.first() {
        curr = next;
        depth += 1;
    }
    assert_eq!(depth, 20_000);
    assert_eq!(curr.title, "Leaf TOC");
    assert_eq!(curr.target_section, "sec_leaf");
    assert_eq!(curr.target_anchor.as_deref(), Some("leaf_anc"));

    drop(cloned_toc);
    drop(root_toc);
}

#[test]
fn test_span_and_block_style_explicit_reset_lossless_roundtrip() {
    // Explicit normal overrides survive from_tokens -> to_tokens roundtrip
    let reset_span = SpanStyles::from_tokens("bold font_weight_normal italic font_style_normal");
    assert!(!reset_span.format.bold);
    assert!(!reset_span.format.italic);
    assert!(reset_span.explicit_normal_weight);
    assert!(reset_span.explicit_normal_style);
    assert_eq!(
        reset_span.to_tokens(),
        "font_weight_normal font_style_normal"
    );
    assert_eq!(SpanStyles::from_tokens(&reset_span.to_tokens()), reset_span);

    // Subsequent bold/italic clears explicit_normal flags
    let re_enabled = SpanStyles::from_tokens("font_weight_normal bold font_style_normal italic");
    assert!(re_enabled.format.bold);
    assert!(re_enabled.format.italic);
    assert!(!re_enabled.explicit_normal_weight);
    assert!(!re_enabled.explicit_normal_style);
    assert_eq!(re_enabled.to_tokens(), "bold italic");

    // Default SpanStyles does not emit explicit reset tokens
    let default_span = SpanStyles::default();
    assert!(!default_span.explicit_normal_weight);
    assert!(!default_span.explicit_normal_style);
    assert_eq!(default_span.to_tokens(), "");

    // TextSpan::with_resolved_styles preserves explicit normal overrides
    let span = TextSpan {
        text: "upright".to_string(),
        style: Some("bold font_weight_normal font_style_normal".to_string()),
        ..Default::default()
    };
    let resolved = span.resolved_styles();
    let rebuilt = span.clone().with_resolved_styles(&resolved);
    assert_eq!(
        rebuilt.style.as_deref(),
        Some("font_weight_normal font_style_normal")
    );

    // Explicit align_left survives BlockStyle roundtrip
    let reset_block = BlockStyle::from_tokens("align_center align_left");
    assert_eq!(reset_block.alignment, TextAlignment::Left);
    assert!(reset_block.explicit_align_left);
    assert_eq!(reset_block.to_tokens(), "align_left");
    assert_eq!(
        BlockStyle::from_tokens(&reset_block.to_tokens()),
        reset_block
    );

    // Overriding align_left with align_right clears explicit_align_left
    let overridden_block = BlockStyle::from_tokens("align_left align_right");
    assert_eq!(overridden_block.alignment, TextAlignment::Right);
    assert!(!overridden_block.explicit_align_left);
    assert_eq!(overridden_block.to_tokens(), "align_right");

    // Default BlockStyle does not emit align_left
    let default_block = BlockStyle::default();
    assert!(!default_block.explicit_align_left);
    assert_eq!(default_block.to_tokens(), "");

    // Block::with_resolved_style preserves explicit align_left
    let p = Block::Paragraph {
        id: "p_align".to_string(),
        spans: vec![],
        style: Some("align_justify align_left".to_string()),
    };
    let p_style = p.resolved_style();
    let p_rebuilt = p.with_resolved_style(&p_style);
    let Block::Paragraph { ref style, .. } = p_rebuilt else {
        panic!("Expected Paragraph");
    };
    assert_eq!(style.as_deref(), Some("align_left"));
}

#[test]
fn test_image_yellowjacket_pid_len_clamps_resolved_to_one() {
    let img_long_alt = Block::Image {
        id: "img_long".to_string(),
        resource_id: "fig.png".to_string(),
        alt: Some("A".repeat(400)),
        width: Some(800),
        height: Some(600),
        href: None,
    };
    assert_eq!(img_long_alt.yellowjacket_pid_len(true), 1);
    assert_eq!(img_long_alt.yellowjacket_pid_len(false), 400);
}

#[test]
fn test_content_type_enum_parsing_and_formatting() {
    // Default & canonical formatting
    assert_eq!(ContentType::default(), ContentType::Ebok);
    assert_eq!(ContentType::Ebok.as_str(), "EBOK");
    assert_eq!(ContentType::Pdoc.as_str(), "PDOC");
    assert_eq!(ContentType::Ebok.to_string(), "EBOK");
    assert_eq!(ContentType::Pdoc.to_string(), "PDOC");
    assert_eq!(ContentType::Ebok.as_ref(), "EBOK");
    assert_eq!(ContentType::Pdoc.as_ref(), "PDOC");
    assert_eq!(String::from(ContentType::Ebok), "EBOK");
    assert_eq!(String::from(ContentType::Pdoc), "PDOC");

    // Strict parsing (case-insensitive & trimmed)
    assert_eq!(ContentType::parse_strict("EBOK"), Ok(ContentType::Ebok));
    assert_eq!(ContentType::parse_strict("  ebok\t"), Ok(ContentType::Ebok));
    assert_eq!(ContentType::parse_strict("PDOC"), Ok(ContentType::Pdoc));
    assert_eq!(ContentType::parse_strict(" pDoC\n"), Ok(ContentType::Pdoc));
    assert_eq!("ebok".parse::<ContentType>(), Ok(ContentType::Ebok));
    assert_eq!("pdoc".parse::<ContentType>(), Ok(ContentType::Pdoc));

    let err = ContentType::parse_strict("../../evil").unwrap_err();
    assert!(err.contains("Invalid KFX content type"));
    assert!(err.contains("\"EBOK\" or \"PDOC\""));
    assert!("".parse::<ContentType>().is_err());
    assert!("MOBI".parse::<ContentType>().is_err());

    // Lossy parsing defaults unrecognized inputs to Ebok
    assert_eq!(ContentType::from_lossy("PDOC"), ContentType::Pdoc);
    assert_eq!(ContentType::from_lossy("  pdoc "), ContentType::Pdoc);
    assert_eq!(ContentType::from_lossy("EBOK"), ContentType::Ebok);
    assert_eq!(ContentType::from_lossy("ebok"), ContentType::Ebok);
    assert_eq!(ContentType::from_lossy(""), ContentType::Ebok);
    assert_eq!(ContentType::from_lossy("../../evil"), ContentType::Ebok);
    assert_eq!(ContentType::from_lossy("PDOC2"), ContentType::Ebok);
}

#[test]
fn test_stage3_collect_block_anchors_and_clone_table_and_image() {
    let tbl = Block::Table {
        id: "tbl_main".to_string(),
        rows: vec![vec!["Cell A".to_string(), "Cell B".to_string()]],
        cell_spans: vec![vec![
            vec![
                TextSpan {
                    text: String::new(),
                    anchor_id: Some("  #td_a  ".to_string()),
                    ..Default::default()
                },
                TextSpan {
                    text: "Cell A".to_string(),
                    anchor_id: Some("   ".to_string()),
                    href: Some("#target".to_string()),
                    ..Default::default()
                },
            ],
            vec![TextSpan {
                text: "Cell B".to_string(),
                anchor_id: Some("span_b".to_string()),
                ..Default::default()
            }],
        ]],
    };

    assert_eq!(
        collect_block_anchors(&tbl, false),
        vec!["td_a".to_string(), "span_b".to_string()]
    );
    assert_eq!(
        collect_block_anchors(&tbl, true),
        vec![
            "tbl_main".to_string(),
            "td_a".to_string(),
            "span_b".to_string(),
        ]
    );

    let img = Block::Image {
        id: "img_link".to_string(),
        resource_id: "fig.png".to_string(),
        alt: Some("Fig".to_string()),
        width: Some(10),
        height: Some(20),
        href: Some("sec_1#td_a".to_string()),
    };
    let cloned_tbl = tbl.clone();
    let cloned_img = img.clone();
    assert_eq!(collect_block_anchors(&cloned_tbl, true).len(), 3);
    match &cloned_img {
        Block::Image { href, .. } => assert_eq!(href.as_deref(), Some("sec_1#td_a")),
        _ => panic!("Expected Block::Image"),
    }
}

#[test]
fn test_stage3_fragment_large_sections_remaps_table_and_image_hrefs() {
    let mut book = BookIR::default();
    book.sections.push(Section {
        id: "sec_1".to_string(),
        title: "Section 1".to_string(),
        blocks: vec![
            Block::Paragraph {
                id: "p_0".to_string(),
                spans: vec![TextSpan {
                    text: "a".repeat(400),
                    href: None,
                    ..Default::default()
                }],
                style: None,
            },
            Block::Table {
                id: "tbl_links".to_string(),
                rows: vec![vec![
                    "Link to part2".to_string(),
                    "Nested target".to_string(),
                ]],
                cell_spans: vec![vec![
                    vec![TextSpan {
                        text: "Link to part2".to_string(),
                        href: Some("#cell_target".to_string()),
                        ..Default::default()
                    }],
                    vec![TextSpan {
                        text: "Nested target".to_string(),
                        href: Some("https://example.com".to_string()),
                        ..Default::default()
                    }],
                ]],
            },
            Block::List {
                id: "list_links".to_string(),
                ordered: false,
                items: vec![
                    vec![Block::Image {
                        id: "img_in_list".to_string(),
                        resource_id: "fig.png".to_string(),
                        alt: Some("Diagram".to_string()),
                        width: None,
                        height: None,
                        href: Some("#cell_target".to_string()),
                    }],
                    vec![Block::Table {
                        id: "tbl_in_list".to_string(),
                        rows: vec![vec!["To top".to_string()]],
                        cell_spans: vec![vec![vec![TextSpan {
                            text: "To top".to_string(),
                            href: Some("sec_1".to_string()),
                            ..Default::default()
                        }]]],
                    }],
                ],
            },
            Block::Paragraph {
                id: "p_1".to_string(),
                spans: vec![TextSpan {
                    text: "b".repeat(400),
                    ..Default::default()
                }],
                style: None,
            },
            Block::Table {
                id: "tbl_anchor_holder".to_string(),
                rows: vec![vec!["Target cell".to_string()]],
                cell_spans: vec![vec![vec![TextSpan {
                    text: "Target cell".to_string(),
                    anchor_id: Some("cell_target".to_string()),
                    ..Default::default()
                }]]],
            },
        ],
        linear: true,
    });

    book.fragment_large_sections(450, 10);
    assert!(
        book.sections.len() >= 2,
        "Section should fragment into multiple parts"
    );

    let target_part = book
        .sections
        .iter()
        .find(|s| {
            s.blocks
                .iter()
                .any(|b| collect_block_anchors(b, false).contains(&"cell_target".to_string()))
        })
        .map(|s| s.id.clone())
        .expect("Fragmented section containing cell_target anchor");
    assert_ne!(target_part, book.sections[0].id);

    let expected_cell_href = format!("{}#cell_target", target_part);
    match &book.sections[0].blocks[1] {
        Block::Table { cell_spans, .. } => {
            assert_eq!(
                cell_spans[0][0][0].href.as_deref(),
                Some(expected_cell_href.as_str())
            );
            assert_eq!(
                cell_spans[0][1][0].href.as_deref(),
                Some("https://example.com")
            );
        }
        other => panic!("Expected top-level Table, got {:?}", other),
    }
    match &book.sections[0].blocks[2] {
        Block::List { items, .. } => {
            match &items[0][0] {
                Block::Image { href, .. } => {
                    assert_eq!(href.as_deref(), Some(expected_cell_href.as_str()));
                }
                other => panic!("Expected list-nested Image, got {:?}", other),
            }
            match &items[1][0] {
                Block::Table { cell_spans, .. } => {
                    assert_eq!(
                        cell_spans[0][0][0].href.as_deref(),
                        Some(book.sections[0].id.as_str())
                    );
                }
                other => panic!("Expected list-nested Table, got {:?}", other),
            }
        }
        other => panic!("Expected List block, got {:?}", other),
    }
}

#[test]
fn test_ensure_cover_section_dedups_aliased_cover_resource_id() {
    let mut book = BookIR::default();
    book.metadata.cover_image_id = Some("cover_id".to_string());
    book.resources.insert(
        "cover_id".to_string(),
        ResourceAsset {
            id: "cover_id".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF, 0xD9],
        },
    );
    // Wait: test both explicit cover_image_id + alias AND Tier 2 alias without cover_image_id!
    let mut book_tier2 = BookIR::default();
    book_tier2.resources.insert(
        "OEBPS/Images/my cover.jpg".to_string(),
        ResourceAsset {
            id: "OEBPS/Images/my cover.jpg".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF, 0xD9],
        },
    );
    book_tier2.sections.push(Section {
        id: "cover_page".to_string(),
        title: "Cover".to_string(),
        blocks: vec![Block::Image {
            id: "img_c".to_string(),
            resource_id: "OEBPS/Text/../Images/my%20cover.jpg".to_string(),
            alt: Some("Cover".to_string()),
            width: None,
            height: None,
            href: None,
        }],
        linear: true,
    });

    assert_eq!(
        book_tier2.resolve_cover_resource_id().as_deref(),
        Some("OEBPS/Images/my cover.jpg")
    );
    assert_eq!(book_tier2.sections_with_cover().len(), 1);
    book_tier2.ensure_cover_section();
    assert_eq!(
        book_tier2.sections.len(),
        1,
        "ensure_cover_section must not insert duplicate cover section when alias matches"
    );

    // Also verify explicit cover_image_id = "OEBPS/Images/my cover.jpg" with alias in section 0
    book.resources.insert(
        "OEBPS/Images/cover.jpg".to_string(),
        ResourceAsset {
            id: "OEBPS/Images/cover.jpg".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF, 0xD9],
        },
    );
    book.metadata.cover_image_id = Some("OEBPS/Images/cover.jpg".to_string());
    book.sections.push(Section {
        id: "sec0".to_string(),
        title: "Cover".to_string(),
        blocks: vec![Block::Image {
            id: "img0".to_string(),
            resource_id: "./Images/cover.jpg".to_string(),
            alt: None,
            width: None,
            height: None,
            href: None,
        }],
        linear: true,
    });
    assert_eq!(book.sections_with_cover().len(), 1);
    book.ensure_cover_section();
    assert_eq!(book.sections.len(), 1);
}

#[test]
fn test_fragment_large_sections_fast_path_equivalence() {
    let mut book = BookIR::default();
    book.sections.push(Section {
        id: "sec1".to_string(),
        title: "Chapter 1".to_string(),
        blocks: vec![
            Block::Paragraph {
                id: "p1".to_string(),
                spans: vec![TextSpan {
                    text: "Link to anchor".to_string(),
                    href: Some("sec2#a1".to_string()),
                    anchor_id: Some("top1".to_string()),
                    ..Default::default()
                }],
                style: None,
            },
            Block::Paragraph {
                id: "p2".to_string(),
                spans: vec![TextSpan {
                    text: "Self link".to_string(),
                    href: Some("#top1".to_string()),
                    ..Default::default()
                }],
                style: None,
            },
        ],
        linear: true,
    });
    book.sections.push(Section {
        id: "sec2".to_string(),
        title: "Chapter 2".to_string(),
        blocks: vec![Block::Paragraph {
            id: "p3".to_string(),
            spans: vec![TextSpan {
                text: "Target".to_string(),
                anchor_id: Some("a1".to_string()),
                ..Default::default()
            }],
            style: None,
        }],
        linear: true,
    });
    book.toc.push(TocItem {
        title: "Ch 2".to_string(),
        target_section: "sec2".to_string(),
        target_anchor: Some("a1".to_string()),
        children: Vec::new(),
    });
    book.page_list.push(PageEntry {
        page_number: "1".to_string(),
        target_section: "sec1".to_string(),
        target_anchor: Some("top1".to_string()),
    });

    // Fast-path: no section exceeds limits
    book.fragment_large_sections(DEFAULT_MAX_SECTION_CHARS, DEFAULT_MAX_SECTION_BLOCKS);
    assert_eq!(book.sections.len(), 2);
    assert_eq!(book.sections[0].id, "sec1");
    assert_eq!(book.sections[1].id, "sec2");
    if let Block::Paragraph { spans, .. } = &book.sections[0].blocks[0] {
        assert_eq!(spans[0].href.as_deref(), Some("sec2#a1"));
    } else {
        panic!("expected paragraph");
    }
    if let Block::Paragraph { spans, .. } = &book.sections[0].blocks[1] {
        assert_eq!(spans[0].href.as_deref(), Some("#top1"));
    } else {
        panic!("expected paragraph");
    }
    assert_eq!(book.toc[0].target_section, "sec2");
    assert_eq!(book.page_list[0].target_section, "sec1");
}

#[test]
fn test_resource_key_index_parity() {
    let mut book = BookIR::default();
    for id in [
        "OEBPS/Images/cover.jpg",
        "OEBPS/Images/my cover.png",
        "OEBPS/Images/Sub/Logo.JPG",
        "fonts/font.ttf",
    ] {
        let mime = if id.ends_with(".ttf") {
            "font/ttf"
        } else if id.ends_with(".png") {
            "image/png"
        } else {
            "image/jpeg"
        };
        book.resources.insert(
            id.to_string(),
            ResourceAsset {
                id: id.to_string(),
                mime_type: mime.to_string(),
                data: vec![1, 2, 3],
            },
        );
    }

    let index = ResourceKeyIndex::build(&book.resources);
    for query in [
        "OEBPS/Images/cover.jpg",
        "./OEBPS/Text/../Images/my%20cover.png",
        "oebps/images/sub/logo.jpg",
        "Logo.JPG",
        "fonts/font.ttf",
        "missing.png",
        "",
    ] {
        assert_eq!(
            index.resolve(query),
            book.resolve_resource_key(query),
            "ResourceKeyIndex mismatch for query {query:?}"
        );
    }
}

#[test]
fn test_fragment_large_sections_dedups_colliding_part_ids() {
    let mut book = BookIR::default();
    book.sections.push(Section {
        id: "sec1".to_string(),
        title: "Chapter 1".to_string(),
        blocks: vec![
            Block::Paragraph {
                id: "b1".to_string(),
                spans: vec![
                    TextSpan {
                        text: "Self".to_string(),
                        anchor_id: Some("p1_anchor".to_string()),
                        href: Some("sec1".to_string()),
                        ..Default::default()
                    },
                    TextSpan {
                        text: "Part2".to_string(),
                        href: Some("sec1#p2_anchor".to_string()),
                        ..Default::default()
                    },
                    TextSpan {
                        text: "SameSectionToPart2".to_string(),
                        href: Some("#p2_anchor".to_string()),
                        ..Default::default()
                    },
                    TextSpan {
                        text: "SamePartAnchor".to_string(),
                        href: Some("#p1_anchor".to_string()),
                        ..Default::default()
                    },
                    TextSpan {
                        text: "Keep".to_string(),
                        href: Some("sec1_p1#keep".to_string()),
                        ..Default::default()
                    },
                ],
                style: None,
            },
            Block::Paragraph {
                id: "b2".to_string(),
                spans: vec![TextSpan {
                    text: "Second part".to_string(),
                    anchor_id: Some("p2_anchor".to_string()),
                    ..Default::default()
                }],
                style: None,
            },
        ],
        linear: true,
    });
    book.sections.push(Section {
        id: "sec1_p1".to_string(),
        title: "Existing P1".to_string(),
        blocks: vec![Block::Paragraph {
            id: "b_keep".to_string(),
            spans: vec![TextSpan {
                text: "Kept".to_string(),
                anchor_id: Some("keep".to_string()),
                ..Default::default()
            }],
            style: None,
        }],
        linear: true,
    });
    book.sections.push(Section {
        id: "sec1_p2".to_string(),
        title: "Existing P2".to_string(),
        blocks: vec![Block::Paragraph {
            id: "b_p2".to_string(),
            spans: vec![TextSpan {
                text: "Preexisting P2".to_string(),
                ..Default::default()
            }],
            style: None,
        }],
        linear: true,
    });

    book.toc.push(TocItem {
        title: "Sec 1".to_string(),
        target_section: "sec1".to_string(),
        target_anchor: None,
        children: Vec::new(),
    });
    book.toc.push(TocItem {
        title: "Existing P1".to_string(),
        target_section: "sec1_p1".to_string(),
        target_anchor: Some("keep".to_string()),
        children: Vec::new(),
    });
    book.page_list.push(PageEntry {
        page_number: "1".to_string(),
        target_section: "sec1".to_string(),
        target_anchor: None,
    });
    book.page_list.push(PageEntry {
        page_number: "2".to_string(),
        target_section: "sec1".to_string(),
        target_anchor: Some("p2_anchor".to_string()),
    });

    book.fragment_large_sections(10_000, 1);

    let ids: Vec<&str> = book.sections.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, vec!["sec1_p1_2", "sec1_p2_2", "sec1_p1", "sec1_p2"]);

    assert_eq!(book.toc[0].target_section, "sec1_p1_2");
    assert_eq!(book.toc[1].target_section, "sec1_p1");
    assert_eq!(book.page_list[0].target_section, "sec1_p1_2");
    assert_eq!(book.page_list[1].target_section, "sec1_p2_2");

    if let Block::Paragraph { spans, .. } = &book.sections[0].blocks[0] {
        assert_eq!(spans[0].href.as_deref(), Some("sec1_p1_2"));
        assert_eq!(spans[1].href.as_deref(), Some("sec1_p2_2#p2_anchor"));
        assert_eq!(spans[2].href.as_deref(), Some("sec1_p2_2#p2_anchor"));
        assert_eq!(spans[3].href.as_deref(), Some("#p1_anchor"));
        assert_eq!(spans[4].href.as_deref(), Some("sec1_p1#keep"));
    } else {
        panic!("expected paragraph");
    }
}

#[test]
fn test_cover_section_dedups_existing_cover_id() {
    let mut book = BookIR::default();
    book.metadata.title = "Cover ID Collision".to_string();
    book.metadata.cover_image_id = Some("cover.jpg".to_string());
    book.resources.insert(
        "cover.jpg".to_string(),
        ResourceAsset {
            id: "cover.jpg".to_string(),
            mime_type: "image/jpeg".to_string(),
            data: vec![0xFF, 0xD8, 0xFF, 0xD9],
        },
    );
    book.sections.push(Section {
        id: "cover".to_string(),
        title: "Title page".to_string(),
        blocks: vec![Block::Paragraph {
            id: "title_p".to_string(),
            spans: vec![TextSpan {
                text: "Title page".to_string(),
                ..Default::default()
            }],
            style: None,
        }],
        linear: true,
    });
    book.toc.push(TocItem {
        title: "Title Page".to_string(),
        target_section: "cover".to_string(),
        target_anchor: None,
        children: Vec::new(),
    });

    // 1. sections_with_cover prepends "cover_2" without mutating self.sections
    {
        let with_cover = book.sections_with_cover();
        assert_eq!(with_cover.len(), 2);
        assert_eq!(with_cover[0].id, "cover_2");
        assert!(with_cover[0].is_cover_section(0));
        assert_eq!(with_cover[1].id, "cover");
    }

    // 2. ensure_cover_section prepends "cover_2" and preserves original "cover" at index 1
    book.ensure_cover_section();
    assert_eq!(book.sections.len(), 2);
    assert_eq!(book.sections[0].id, "cover_2");
    assert!(book.sections[0].is_cover_section(0));
    assert_eq!(book.sections[1].id, "cover");

    // Idempotent on second call
    book.ensure_cover_section();
    assert_eq!(book.sections.len(), 2);
    assert_eq!(book.sections[0].id, "cover_2");

    // 3. Packaging & resolving TOC target "cover" resolves to index 1 ("cover"), not index 0 ("cover_2")
    let mut packager = crate::packager::KfxPackager::new(&book, "EBOK");
    let mut buf = std::io::Cursor::new(Vec::new());
    packager
        .package(&mut buf)
        .expect("packaging should succeed");

    let decode_struct = |data: &[u8]| -> Vec<(u32, crate::ion::IonValue)> {
        let mut r = crate::ion::IonReader::new(data);
        match r.decode_value().expect("valid ion") {
            crate::ion::IonValue::Struct(fields) => fields,
            other => panic!("expected Struct, got {other:?}"),
        }
    };

    let doc_data = packager
        .entities
        .iter()
        .find(|e| e.chunk_type == crate::symbols::SYM_DOCUMENT_DATA)
        .expect("document_data");
    let reading_orders = decode_struct(&doc_data.data)
        .into_iter()
        .find(|(k, _)| *k == crate::symbols::KfxSymbol::ReadingOrders as u32)
        .map(|(_, v)| v)
        .expect("reading_orders");
    let crate::ion::IonValue::List(orders) = reading_orders else {
        panic!("expected List");
    };
    let crate::ion::IonValue::Struct(order_fields) = &orders[0] else {
        panic!("expected Struct");
    };
    let crate::ion::IonValue::List(sec_syms) = order_fields
        .iter()
        .find(|(k, _)| *k == crate::symbols::KfxSymbol::Sections as u32)
        .map(|(_, v)| v)
        .expect("sections")
    else {
        panic!("expected sections list");
    };
    assert_eq!(sec_syms.len(), 2);
    let first_block_eid_for_sec = |sec_sym_val: &crate::ion::IonValue| -> i64 {
        let crate::ion::IonValue::Symbol(sec_sym) = sec_sym_val else {
            panic!("expected Symbol");
        };
        let sec_ent = packager
            .entities
            .iter()
            .find(|e| e.chunk_type == crate::symbols::SYM_SECTION && e.entity_id == *sec_sym)
            .expect("section entity");
        let crate::ion::IonValue::List(page_templates) = decode_struct(&sec_ent.data)
            .into_iter()
            .find(|(k, _)| *k == crate::symbols::KfxSymbol::PageTemplates as u32)
            .map(|(_, v)| v)
            .expect("page_templates")
        else {
            panic!("expected page_templates List");
        };
        let crate::ion::IonValue::Struct(pt_fields) = &page_templates[0] else {
            panic!("expected page_template Struct");
        };
        let crate::ion::IonValue::Symbol(story_sym) = pt_fields
            .iter()
            .find(|(k, _)| *k == crate::symbols::KfxSymbol::StoryName as u32)
            .map(|(_, v)| v)
            .expect("story_name")
        else {
            panic!("expected story_name Symbol");
        };
        let story_ent = packager
            .entities
            .iter()
            .find(|e| e.chunk_type == crate::symbols::SYM_STORYLINE && e.entity_id == *story_sym)
            .expect("storyline entity");
        let crate::ion::IonValue::List(content_list) = decode_struct(&story_ent.data)
            .into_iter()
            .find(|(k, _)| *k == crate::symbols::KfxSymbol::ContentList as u32)
            .map(|(_, v)| v)
            .expect("content_list")
        else {
            panic!("expected content_list");
        };
        let crate::ion::IonValue::Struct(block_fields) = &content_list[0] else {
            panic!("expected block Struct");
        };
        let crate::ion::IonValue::Int(eid) = block_fields
            .iter()
            .find(|(k, _)| *k == crate::symbols::KfxSymbol::Id as u32)
            .map(|(_, v)| v)
            .expect("block id")
        else {
            panic!("expected Int block id");
        };
        *eid
    };
    let sec0_eid = first_block_eid_for_sec(&sec_syms[0]);
    let sec1_eid = first_block_eid_for_sec(&sec_syms[1]);
    assert_ne!(sec0_eid, sec1_eid);

    let sym_nav_container = crate::symbols::KfxSymbol::NavContainer as u32;
    let sym_nav_type = crate::symbols::KfxSymbol::NavType as u32;
    let sym_toc = crate::symbols::KfxSymbol::Toc as u32;
    let sym_entries = crate::symbols::KfxSymbol::Entries as u32;
    let toc_nav = packager
        .entities
        .iter()
        .find(|e| {
            e.chunk_type == sym_nav_container
                && decode_struct(&e.data)
                    .iter()
                    .any(|(k, v)| *k == sym_nav_type && v == &crate::ion::IonValue::Symbol(sym_toc))
        })
        .expect("TOC nav_container");
    let crate::ion::IonValue::List(entries) = decode_struct(&toc_nav.data)
        .into_iter()
        .find(|(k, _)| *k == sym_entries)
        .map(|(_, v)| v)
        .expect("entries")
    else {
        panic!("expected entries List");
    };
    let crate::ion::IonValue::Annotated(_, inner) = &entries[0] else {
        panic!("expected Annotated NavUnit");
    };
    let crate::ion::IonValue::Struct(unit_fields) = inner.as_ref() else {
        panic!("expected Struct NavUnit");
    };
    let crate::ion::IonValue::Struct(pos_fields) = unit_fields
        .iter()
        .find(|(k, _)| *k == crate::symbols::KfxSymbol::TargetPosition as u32)
        .map(|(_, v)| v)
        .expect("target_position")
    else {
        panic!("expected target_position Struct");
    };
    let crate::ion::IonValue::Int(toc_target_eid) = pos_fields
        .iter()
        .find(|(k, _)| *k == crate::symbols::KfxSymbol::Id as u32)
        .map(|(_, v)| v)
        .expect("target id")
    else {
        panic!("expected target id Int");
    };
    assert_eq!(
        *toc_target_eid, sec1_eid,
        "TOC target 'cover' must resolve to index 1 (original cover section), not index 0 (synthetic cover_2)"
    );
    assert_ne!(*toc_target_eid, sec0_eid);
}

#[test]
fn test_resource_key_index_parity_on_case_and_basename_ties() {
    let mut book = BookIR::default();
    for (id, mime) in [
        ("OEBPS/Images/cover.jpg", "image/jpeg"),
        ("OEBPS/Images/Cover.jpg", "image/jpeg"),
        ("OEBPS/A/logo.png", "image/png"),
        ("OEBPS/B/Logo.png", "image/png"),
        ("OEBPS/C/LOGO.PNG", "image/png"),
        ("OEBPS/A/icon.svg", "image/svg+xml"),
        ("OEBPS/B/icon.png", "image/png"),
        ("OEBPS/Z/unique.gif", "image/gif"),
    ] {
        book.resources.insert(
            id.to_string(),
            ResourceAsset {
                id: id.to_string(),
                mime_type: mime.to_string(),
                data: vec![1, 2, 3],
            },
        );
    }

    let index = ResourceKeyIndex::build(&book.resources);

    // 1. Case-insensitive full-path tie: "Cover.jpg" < "cover.jpg" lexicographically
    assert_eq!(
        book.resolve_resource_key("oebps/images/COVER.JPG")
            .as_deref(),
        Some("OEBPS/Images/Cover.jpg")
    );
    // 2. Exact match still beats lexicographically smaller case-variant
    assert_eq!(
        book.resolve_resource_key("OEBPS/Images/cover.jpg")
            .as_deref(),
        Some("OEBPS/Images/cover.jpg")
    );
    // 3. Basename-only tie: "OEBPS/A/logo.png" < "OEBPS/B/Logo.png" < "OEBPS/C/LOGO.PNG"
    assert_eq!(
        book.resolve_resource_key("logo.png").as_deref(),
        Some("OEBPS/A/logo.png")
    );
    // 4. Unsupported SVG sharing basename is ignored in favor of supported PNG
    assert_eq!(
        book.resolve_resource_key("icon.png").as_deref(),
        Some("OEBPS/B/icon.png")
    );
    assert_eq!(book.resolve_resource_key("icon.svg"), None);

    for query in [
        "OEBPS/Images/cover.jpg",
        "OEBPS/Images/Cover.jpg",
        "oebps/images/COVER.JPG",
        "OEBPS/Text/../Images/COVER.JPG",
        "logo.png",
        "LOGO.PNG",
        "OEBPS/B/Logo.png",
        "icon.png",
        "icon.svg",
        "unique.gif",
        "missing.png",
    ] {
        assert_eq!(
            index.resolve(query),
            book.resolve_resource_key(query),
            "Parity mismatch between ResourceKeyIndex::resolve and BookIR::resolve_resource_key for {query:?}"
        );
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;

    fn arb_block() -> impl Strategy<Value = Block> {
        prop_oneof![
            ("[a-z0-9_]{1,8}", ".{0,64}").prop_map(|(id, text)| Block::Paragraph {
                id,
                spans: vec![TextSpan {
                    text,
                    style: None,
                    anchor_id: None,
                    href: None,
                    ruby: None,
                }],
                style: None,
            }),
            ("[a-z0-9_]{1,8}", 1u8..=6, ".{0,32}").prop_map(|(id, level, text)| {
                Block::Heading {
                    id,
                    level,
                    spans: vec![TextSpan {
                        text,
                        style: None,
                        anchor_id: None,
                        href: None,
                        ruby: None,
                    }],
                    style: None,
                }
            }),
            (
                "[a-z0-9_]{1,8}",
                prop_oneof![Just("cover.jpg"), Just("fig.png"), Just("missing.jpg")]
            )
                .prop_map(|(id, res)| Block::Image {
                    id,
                    resource_id: res.to_string(),
                    alt: None,
                    width: None,
                    height: None,
                    href: None,
                }),
        ]
    }

    fn section_snapshot(book: &BookIR) -> Vec<(String, String, Vec<String>)> {
        book.sections
            .iter()
            .map(|s| {
                (
                    s.id.clone(),
                    s.title.clone(),
                    s.blocks.iter().map(Block::plain_text).collect(),
                )
            })
            .collect()
    }

    proptest! {
        // INV: commit 67248ee (BookIR::normalize() idempotence)
        #[test]
        fn prop_book_ir_normalize_idempotent(
            sections in prop::collection::vec(
                ("[a-z0-9_]{1,8}", ".{0,16}", prop::collection::vec(arb_block(), 0..=8)),
                0..=5
            ),
            has_cover_res in any::<bool>(),
        ) {
            let mut book = BookIR::default();
            if has_cover_res {
                book.resources.insert(
                    "cover.jpg".to_string(),
                    ResourceAsset {
                        id: "cover.jpg".to_string(),
                        mime_type: "image/jpeg".to_string(),
                        data: b"\xFF\xD8\xFF\xE0mock".to_vec(),
                    },
                );
            }
            for (id, title, blocks) in sections {
                book.sections.push(Section { id, title, blocks, linear: true, });
            }
            book.normalize();
            let once = section_snapshot(&book);
            book.normalize();
            let twice = section_snapshot(&book);
            prop_assert_eq!(once, twice);
        }
    }
}
