use criterion::{Criterion, black_box, criterion_group, criterion_main};
use kfx_converter::css::CssStylesheet;
use kfx_converter::ir::{Block, BookIR, BookMetadata, ContentType, Section, TextSpan};
use kfx_converter::{
    EpubReader, IonReader, IonValue, IonWriter, KfxPackager, KfxPreflightValidator,
};
use std::collections::HashMap;
use std::io::{Cursor, Write};
use std::time::Duration;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }

    fn next_usize(&mut self, bound: usize) -> usize {
        (self.next_u64() as usize) % bound
    }
}

const SAMPLE_SENTENCES: &[&str] = &[
    "Mr. Bennett examined the formidable manuscript while Dr. Watson transcribed every curious remark from the sunlit library.",
    "The sailors navigated treacherous currents, steadying the rigging as swirling clouds gathered swiftly above the harbor.",
    "She carried the fragile porcelain vessel across the hall, worrying that someone’s careless elbow might topple the relic.",
    "Prof. Albright discussed galvanizing discoveries, analyzing competing hypotheses with admirable clarity and patience.",
    "Beneath the canopy, travelers admired sprawling ferns, glistening brooks, and the lingering fragrance of cedar and rain.",
    "The committee’s revised proposals addressed recurring bottlenecks, establishing fairer schedules and clearer milestones.",
    "He replied quietly, refusing to compromise his principles even when influential voices urged expedient concessions.",
    "Modern engineers balance resilient architecture against measurable latency, profiling hot paths before tuning allocations.",
    "Across twelve chapters, the protagonist’s journey unfolds through unexpected alliances, quiet doubts, and decisive victories.",
    "Mrs. Holloway arranged freshly brewed tea beside tattered volumes annotated with faded pencil markings and marginalia.",
];

fn build_synthetic_stylesheet(include_comments: bool) -> String {
    let mut css = String::with_capacity(28_000);
    let props = [
        ("font-size", "1.05em"),
        ("line-height", "1.45"),
        ("text-indent", "1.2em"),
        ("margin-top", "0.5em"),
        ("margin-bottom", "0.5em"),
        ("font-weight", "bold"),
        ("font-style", "italic"),
        ("text-align", "justify"),
        ("color", "#222222"),
        ("text-decoration", "underline"),
        ("letter-spacing", "0.02em"),
    ];
    for i in 0..250 {
        if include_comments && i % 4 == 0 {
            css.push_str(&format!(
                "/* Section style rule {i}: typographic spacing and alignment */\n"
            ));
        }
        let prop_a = props[i % props.len()];
        let prop_b = props[(i + 3) % props.len()];
        let prop_c = props[(i + 7) % props.len()];
        if i % 15 == 0 {
            css.push_str("@media screen {\n");
        }
        let name_a = if i % 9 == 0 {
            prop_a.0.to_ascii_uppercase()
        } else {
            prop_a.0.to_string()
        };
        let important = if i % 11 == 0 { " !important" } else { "" };
        css.push_str(&format!(
            "p.cls-{i}, .alt-{i} {{\n  {name_a}: {va}{important};\n  {nb}: {vb};\n  {nc}: {vc};\n}}\n",
            va = prop_a.1,
            nb = prop_b.0,
            vb = prop_b.1,
            nc = prop_c.0,
            vc = prop_c.1,
        ));
        if i % 15 == 0 {
            css.push_str("}\n");
        }
    }
    css
}

fn build_chapter_xhtml(chapter_idx: usize, paragraphs: usize, rich: bool) -> String {
    let mut rng = Lcg::new(0x5EED_0000 + chapter_idx as u64);
    let mut html = String::with_capacity(paragraphs * 180 + 1024);
    html.push_str(
        r#"<?xml version="1.0" encoding="utf-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en">
<head>
  <title>Chapter</title>
  <link rel="stylesheet" type="text/css" href="styles.css"/>
</head>
<body>
<section class="chapter">
"#,
    );
    html.push_str(&format!(
        "<h1 id=\"ch-{chapter_idx}-h1\" class=\"cls-1\">Chapter {}: The Long Horizon</h1>\n",
        chapter_idx + 1
    ));
    html.push_str(&format!(
        "<h2 id=\"ch-{chapter_idx}-h2\" class=\"cls-2\">Section Notes and Observations</h2>\n"
    ));

    for p in 0..paragraphs {
        let s = SAMPLE_SENTENCES[rng.next_usize(SAMPLE_SENTENCES.len())];
        let cls = p % 20;
        let inline_style = if p % 5 == 0 {
            " style=\"text-indent: 1.5em; margin-bottom: 0.4em;\""
        } else if p % 7 == 0 {
            " style=\"text-align: center;\""
        } else {
            ""
        };
        if rich && p % 17 == 0 {
            let next_ch = (chapter_idx + 1) % 12;
            html.push_str(&format!(
                "<div class=\"wrap\"><p id=\"p-{chapter_idx}-{p}\" class=\"cls-{cls}\"{inline_style}>{s} <a href=\"chapter{next_ch}.xhtml#ch-{next_ch}-h1\">See chapter {}</a> <em>emphasis</em> <strong>strong</strong> <code>token_{p}</code><sup>1</sup><sub>a</sub> <ruby>漢<rt>かん</rt></ruby></p></div>\n",
                next_ch + 1
            ));
        } else if p % 4 == 0 {
            html.push_str(&format!(
                "<p id=\"p-{chapter_idx}-{p}\" class=\"cls-{cls}\"{inline_style}><em>Opening note:</em> {s} <span class=\"cls-{cls}\"><strong>continued</strong> detail</span>.</p>\n"
            ));
        } else {
            html.push_str(&format!(
                "<p id=\"p-{chapter_idx}-{p}\" class=\"cls-{cls}\"{inline_style}>{s}</p>\n"
            ));
        }
        if rich && p == paragraphs / 3 {
            html.push_str("<ul><li>First observation with <em>italic</em> phrasing.</li><li>Second observation with <strong>bold</strong> evidence.</li><li>Third observation with concise summary.</li></ul>\n");
        }
        if rich && p == (2 * paragraphs) / 3 {
            html.push_str("<table><tr><th>Term</th><th>Notes</th></tr><tr><td>Alpha</td><td>Initial measurement</td></tr><tr><td>Beta</td><td>Comparative baseline</td></tr></table>\n");
        }
    }

    html.push_str("</section>\n</body>\n</html>\n");
    html
}

fn build_synthetic_epub() -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::with_capacity(64 * 1024));
    let mut zip = ZipWriter::new(&mut cursor);
    let opts = SimpleFileOptions::default();

    zip.start_file("mimetype", opts).unwrap();
    zip.write_all(b"application/epub+zip").unwrap();

    zip.start_file("META-INF/container.xml", opts).unwrap();
    zip.write_all(
        br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
    )
    .unwrap();

    let mut manifest = String::new();
    let mut spine = String::new();
    let mut nav_items = String::new();
    for i in 0..12 {
        manifest.push_str(&format!(
            "    <item id=\"ch{i}\" href=\"chapter{i}.xhtml\" media-type=\"application/xhtml+xml\"/>\n"
        ));
        spine.push_str(&format!("    <itemref idref=\"ch{i}\"/>\n"));
        nav_items.push_str(&format!(
            "        <li><a href=\"chapter{i}.xhtml\">Chapter {}</a></li>\n",
            i + 1
        ));
    }

    let opf = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:00000000-0000-0000-0000-000000000001</dc:identifier>
    <dc:title>Synthetic Benchmark Book</dc:title>
    <dc:creator>Benchmark Author</dc:creator>
    <dc:language>en</dc:language>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="css" href="styles.css" media-type="text/css"/>
{manifest}  </manifest>
  <spine>
{spine}  </spine>
</package>"#
    );
    zip.start_file("OEBPS/content.opf", opts).unwrap();
    zip.write_all(opf.as_bytes()).unwrap();

    let nav = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<head><title>Navigation</title></head>
<body>
  <nav epub:type="toc">
    <ol>
{nav_items}    </ol>
  </nav>
</body>
</html>"#
    );
    zip.start_file("OEBPS/nav.xhtml", opts).unwrap();
    zip.write_all(nav.as_bytes()).unwrap();

    let css = build_synthetic_stylesheet(true);
    zip.start_file("OEBPS/styles.css", opts).unwrap();
    zip.write_all(css.as_bytes()).unwrap();

    for i in 0..12 {
        let xhtml = build_chapter_xhtml(i, 75, true);
        zip.start_file(format!("OEBPS/chapter{i}.xhtml"), opts)
            .unwrap();
        zip.write_all(xhtml.as_bytes()).unwrap();
    }

    zip.finish().unwrap();
    cursor.into_inner()
}

fn build_synthetic_ion_tree() -> IonValue {
    let mut rng = Lcg::new(0x10B_5EED);
    let decimals = [
        "1.25", "0.00", "-12.500", "3.14159", "0.75", "-0.125", "42.0", "100.25",
    ];
    let mut items = Vec::with_capacity(200);
    for i in 0..200 {
        let dec = decimals[rng.next_usize(decimals.len())];
        let mut fields = vec![
            (155, IonValue::Symbol(400 + (i % 50))),
            (143, IonValue::Int(i64::from(i) * 17)),
            (144, IonValue::Int(-(i64::from(i) * 3))),
            (145, IonValue::String(format!("synthetic_text_node_{i:04}"))),
            (146, IonValue::Bool(i % 2 == 0)),
            (147, IonValue::Float(f64::from(i) * 0.5)),
            (148, IonValue::Decimal(dec.to_string())),
            (
                149,
                IonValue::List(vec![
                    IonValue::Int(i64::from(i)),
                    IonValue::Decimal(decimals[(i as usize + 3) % decimals.len()].to_string()),
                    IonValue::Symbol(200 + (i % 25)),
                ]),
            ),
        ];
        if i % 4 == 0 {
            fields.push((
                150,
                IonValue::Annotated(vec![10, 11], Box::new(IonValue::String(format!("ann_{i}")))),
            ));
        }
        if i % 5 == 0 {
            fields.push((
                151,
                IonValue::Struct(vec![
                    (160, IonValue::Decimal("1.5".to_string())),
                    (161, IonValue::Bool(true)),
                    (162, IonValue::Symbol(312)),
                ]),
            ));
        }
        items.push(IonValue::Struct(fields));
    }
    IonValue::Annotated(vec![260], Box::new(IonValue::List(items)))
}

fn bench_epub_to_kfx_e2e(c: &mut Criterion) {
    let epub_bytes = build_synthetic_epub();
    let mut group = c.benchmark_group("epub_to_kfx_e2e");
    group.sample_size(20);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(4));

    group.bench_function("full_pipeline", |b| {
        b.iter(|| {
            let outcome = EpubReader::read_from_bytes_with_warnings(black_box(&epub_bytes))
                .expect("read synthetic epub");
            let mut book = outcome.book;
            book.normalize();
            let mut packager = KfxPackager::new_with_content_type(&book, ContentType::Ebok);
            let mut out = Cursor::new(Vec::with_capacity(64 * 1024));
            let written = packager.package(&mut out).expect("package kfx");
            black_box((written, out.into_inner()))
        });
    });
    group.finish();
}

fn bench_css_and_xhtml_parse(c: &mut Criterion) {
    let css_commented = build_synthetic_stylesheet(true);
    let css_clean = build_synthetic_stylesheet(false);
    let mut book_css = CssStylesheet::new();
    book_css.add_css(&css_commented);
    let xhtml = build_chapter_xhtml(0, 400, true);
    let mut href_to_id = HashMap::new();
    for i in 0..12 {
        href_to_id.insert(format!("chapter{i}.xhtml"), format!("ch{i}"));
    }

    let mut group = c.benchmark_group("css_and_xhtml_parse");
    group.sample_size(40);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(3));

    group.bench_function("add_css", |b| {
        b.iter(|| {
            let mut sheet = CssStylesheet::new();
            sheet.add_css(black_box(&css_commented));
            black_box(sheet)
        });
    });

    group.bench_function("add_css_no_comments", |b| {
        b.iter(|| {
            let mut sheet = CssStylesheet::new();
            sheet.add_css(black_box(&css_clean));
            black_box(sheet)
        });
    });

    group.bench_function("parse_xhtml_with_css", |b| {
        b.iter(|| {
            let res = EpubReader::parse_xhtml_with_css(
                black_box(&xhtml),
                black_box(&href_to_id),
                black_box(&book_css),
            );
            black_box(res)
        });
    });
    group.finish();
}

fn bench_ion_roundtrip(c: &mut Criterion) {
    let tree = build_synthetic_ion_tree();
    let mut pre_writer = IonWriter::new();
    pre_writer.write_bvm();
    pre_writer.write_value(&tree);
    let encoded = pre_writer.into_bytes();

    let mut group = c.benchmark_group("ion_roundtrip");
    group.sample_size(50);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(3));

    group.bench_function("encode", |b| {
        b.iter(|| {
            let mut writer = IonWriter::new();
            writer.write_bvm();
            writer.write_value(black_box(&tree));
            black_box(writer.into_bytes())
        });
    });

    group.bench_function("decode", |b| {
        b.iter(|| {
            let mut reader = IonReader::new(black_box(&encoded));
            let decoded = reader.decode_all().expect("decode ion");
            black_box(decoded)
        });
    });

    group.bench_function("roundtrip", |b| {
        b.iter(|| {
            let mut writer = IonWriter::new();
            writer.write_bvm();
            writer.write_value(black_box(&tree));
            let bytes = writer.into_bytes();
            let mut reader = IonReader::new(&bytes);
            let decoded = reader.decode_all().expect("decode ion");
            black_box(decoded)
        });
    });
    group.finish();
}

fn bench_packager_and_validator(c: &mut Criterion) {
    let epub_bytes = build_synthetic_epub();
    let mut book = EpubReader::read_from_bytes_with_warnings(&epub_bytes)
        .expect("read synthetic epub")
        .book;
    book.normalize();

    let mut pre_packager = KfxPackager::new_with_content_type(&book, ContentType::Ebok);
    let mut discard = Cursor::new(Vec::new());
    pre_packager.package(&mut discard).expect("pre-package kfx");
    let entities = pre_packager.entities;

    let mut group = c.benchmark_group("packager_and_validator");
    group.sample_size(25);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(3));

    group.bench_function("package", |b| {
        b.iter(|| {
            let mut packager =
                KfxPackager::new_with_content_type(black_box(&book), ContentType::Ebok);
            let mut out = Cursor::new(Vec::with_capacity(64 * 1024));
            let written = packager.package(&mut out).expect("package kfx");
            black_box((written, out.into_inner()))
        });
    });

    group.bench_function("validator", |b| {
        b.iter(|| {
            let report = KfxPreflightValidator::new(black_box(&entities), None)
                .validate()
                .expect("validate entities");
            black_box(report)
        });
    });
    group.finish();
}

#[cfg(not(target_arch = "wasm32"))]
fn build_synthetic_dictionary() -> kfx_converter::enhancements::LemmaDictionary {
    use kfx_converter::enhancements::LemmaDictionary;

    let core_lemmas = [
        ("formidable", 1u8, 1001u32),
        ("transcribe", 2, 1002),
        ("curious", 4, 1003),
        ("remark", 5, 1004),
        ("navigate", 3, 1005),
        ("treacherous", 1, 1006),
        ("steady", 4, 1007),
        ("swirl", 3, 1008),
        ("gather", 5, 1009),
        ("fragile", 3, 1010),
        ("porcelain", 2, 1011),
        ("vessel", 3, 1012),
        ("carry", 5, 1013),
        ("worry", 5, 1014),
        ("topple", 2, 1015),
        ("relic", 2, 1016),
        ("galvanize", 1, 1017),
        ("analyze", 3, 1018),
        ("hypothesis", 2, 1019),
        ("admirable", 2, 1020),
        ("clarity", 3, 1021),
        ("patience", 4, 1022),
        ("canopy", 2, 1023),
        ("admire", 4, 1024),
        ("sprawl", 2, 1025),
        ("glisten", 2, 1026),
        ("linger", 3, 1027),
        ("fragrance", 3, 1028),
        ("committee", 4, 1029),
        ("proposal", 4, 1030),
        ("recur", 2, 1031),
        ("bottleneck", 2, 1032),
        ("compromise", 3, 1033),
        ("principle", 3, 1034),
        ("influential", 2, 1035),
        ("expedient", 1, 1036),
        ("concession", 2, 1037),
        ("resilient", 2, 1038),
        ("measurable", 3, 1039),
        ("latency", 2, 1040),
        ("unexpected", 4, 1041),
        ("alliance", 3, 1042),
        ("decisive", 3, 1043),
        ("marginalia", 1, 1044),
        ("tattered", 2, 1045),
        ("annotate", 2, 1046),
        ("led", 3, 1047),
        ("url", 3, 1048),
    ];

    let mut entries: Vec<(String, u8, u32)> = Vec::with_capacity(5_000);
    for &(w, d, sid) in &core_lemmas {
        entries.push((w.to_string(), d, sid));
    }
    for i in entries.len()..5_000 {
        let diff = ((i % 5) + 1) as u8;
        let word = format!("lexeme{i:04}");
        entries.push((word, diff, 10_000 + i as u32));
    }
    LemmaDictionary::from_entries(entries)
}

#[cfg(not(target_arch = "wasm32"))]
fn build_word_wise_book() -> BookIR {
    let mut rng = Lcg::new(0x11_C0DE);
    let mut sections = Vec::with_capacity(8);
    let extra_words = "Mr. Bennett and Dr. Watson checked LEDs and URLs near well-known, half-remembered, twenty-first-century archives—carrying studies, replying swiftly, happier than yesterday’s critics, tidying shelves, galore.";

    for s in 0..8 {
        let mut blocks = Vec::with_capacity(110);
        blocks.push(Block::Heading {
            id: format!("h-{s}"),
            level: 1,
            spans: vec![TextSpan {
                text: format!("Chapter {}: Formidable Journeys and Quiet Studies", s + 1),
                ..Default::default()
            }],
            style: None,
        });
        for p in 0..105 {
            let a = SAMPLE_SENTENCES[rng.next_usize(SAMPLE_SENTENCES.len())];
            let text = if p % 5 == 0 {
                format!("{a} {extra_words}")
            } else {
                a.to_string()
            };
            blocks.push(Block::Paragraph {
                id: format!("p-{s}-{p}"),
                spans: vec![TextSpan {
                    text,
                    ..Default::default()
                }],
                style: None,
            });
        }
        sections.push(Section {
            id: format!("sec-{s}"),
            title: format!("Chapter {}", s + 1),
            blocks,
            linear: true,
        });
    }

    BookIR {
        metadata: BookMetadata {
            title: "Word Wise Benchmark Book".to_string(),
            language: "en".to_string(),
            identifier: "BENCH-WW-001".to_string(),
            ..Default::default()
        },
        sections,
        ..Default::default()
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn bench_word_wise_scan_and_pace(c: &mut Criterion) {
    use kfx_converter::{WordWiseBuilder, WordWiseGloss, WordWisePacingConfig};

    let dict = build_synthetic_dictionary();
    let book = build_word_wise_book();
    let pacing = WordWisePacingConfig::default();

    let mut rng = Lcg::new(0x9ACE_1234);
    let mut candidates = Vec::with_capacity(3_000);
    let mut pos = 0usize;
    for i in 0..3_000 {
        pos += 8 + rng.next_usize(40);
        let diff = ((rng.next_usize(5)) + 1) as u8;
        let sense_id = 100 + (rng.next_usize(900)) as u32;
        candidates.push(WordWiseGloss {
            start: pos,
            end: Some(pos + 7),
            difficulty: diff,
            sense_id,
            low_confidence: i % 13 == 0,
        });
    }

    let mut group = c.benchmark_group("word_wise_scan_and_pace");
    group.sample_size(25);
    group.warm_up_time(Duration::from_secs(1));
    group.measurement_time(Duration::from_secs(4));

    group.bench_function("generate", |b| {
        b.iter(|| {
            let mut builder = WordWiseBuilder::new("BENCHWW1", "CR!BENCH", "en", "en", "1");
            let count =
                builder.generate_from_book_with_dictionary(black_box(&book), black_box(&dict));
            black_box((count, builder.gloss_count()))
        });
    });

    group.bench_function("filter_priority_paced", |b| {
        b.iter(|| {
            let selected = WordWiseBuilder::filter_candidates_priority_paced(
                black_box(&candidates),
                black_box(&pacing),
            );
            black_box(selected)
        });
    });
    group.finish();
}

#[cfg(not(target_arch = "wasm32"))]
criterion_group!(
    benches,
    bench_epub_to_kfx_e2e,
    bench_css_and_xhtml_parse,
    bench_ion_roundtrip,
    bench_packager_and_validator,
    bench_word_wise_scan_and_pace,
);

#[cfg(target_arch = "wasm32")]
criterion_group!(
    benches,
    bench_epub_to_kfx_e2e,
    bench_css_and_xhtml_parse,
    bench_ion_roundtrip,
    bench_packager_and_validator,
);

criterion_main!(benches);
