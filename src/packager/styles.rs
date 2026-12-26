//! Style maps and CSS inheritance tokens for KFX packaging.

use super::{KfxPackager, symbols::LocalSymbols};
use crate::ion::IonValue;
use crate::symbols::KfxSymbol;

#[derive(Debug, Clone, Copy)]
pub struct StyleSymMap {
    pub h1: u32,
    pub h2: u32,
    pub h3: u32,
    pub p: u32,
    pub p_first: u32,
    pub align_center: u32,
    pub align_right: u32,
    pub align_justify: u32,
    pub blockquote: u32,
    pub bold: u32,
    pub italic: u32,
    pub underline: u32,
    pub strikethrough: u32,
    pub superscript: u32,
    pub subscript: u32,
    pub code: u32,
    pub small_caps: u32,
    pub dropcap: u32,
    pub dropcap_2: u32,
    pub uppercase: u32,
    pub lowercase: u32,
    pub ruby: u32,
    pub img: u32,
    pub cover_img: u32,
    pub h1_center: u32,
    pub h2_center: u32,
    pub h3_center: u32,
    pub font_size_xs: u32,
    pub font_size_sm: u32,
    pub font_size_lg: u32,
    pub font_size_xl: u32,
    pub font_size_xxl: u32,
    pub dropcap_l2: u32,
    pub dropcap_l2_bold: u32,
    pub dropcap_l2_c2: u32,
    pub dropcap_l2_c2_bold: u32,
    pub dropcap_l3_bold: u32,
    pub dropcap_l3_c2_bold: u32,
    pub hanging_indent: u32,
    pub link: u32,
    pub p_first_justify: u32,
    pub blockquote_justify: u32,
    pub blockquote_normal: u32,
    pub blockquote_normal_justify: u32,
}

/// Extracts block-level text styling tokens that must cascade down to child spans
/// (CSS inheritance emulation). Headings exclude font-size (their own style sets size).
pub fn inherited_text_tokens(block_style: Option<&str>, include_size: bool) -> String {
    let Some(st) = block_style else {
        return String::new();
    };
    let mut italic_override: Option<bool> = None;
    let mut bold_override: Option<bool> = None;
    let mut last_color: Option<&str> = None;
    let mut has_any = false;
    for t in st.split_whitespace() {
        match t {
            "italic" => {
                italic_override = Some(true);
                has_any = true;
            }
            "font_style_normal" => italic_override = Some(false),
            "bold" => {
                bold_override = Some(true);
                has_any = true;
            }
            "font_weight_normal" => bold_override = Some(false),
            "small_caps" | "uppercase" | "lowercase" | "underline" | "code" => has_any = true,
            _ if include_size && t.starts_with("font_size_") => has_any = true,
            _ if t.strip_prefix("color__").is_some_and(|hex| {
                hex.len() == 6 && hex.bytes().all(|b| b.is_ascii_hexdigit())
            }) =>
            {
                last_color = Some(t);
                has_any = true;
            }
            _ => {}
        }
    }
    if !has_any {
        return String::new();
    }
    let mut out = String::new();
    let mut emitted_italic = false;
    let mut emitted_bold = false;
    let mut emitted_color = false;
    for t in st.split_whitespace() {
        let tok = match t {
            "italic" | "font_style_normal" if italic_override == Some(true) && !emitted_italic => {
                emitted_italic = true;
                "italic"
            }
            "bold" | "font_weight_normal" if bold_override == Some(true) && !emitted_bold => {
                emitted_bold = true;
                "bold"
            }
            "small_caps" | "uppercase" | "lowercase" | "underline" | "code" => t,
            _ if include_size && t.starts_with("font_size_") => t,
            _ if last_color == Some(t) && !emitted_color => {
                emitted_color = true;
                t
            }
            _ => continue,
        };
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(tok);
    }
    out
}

fn make_unit(val: &str, unit: KfxSymbol) -> IonValue {
    IonValue::Struct(vec![
        (KfxSymbol::Value as u32, IonValue::Decimal(val.to_string())),
        (KfxSymbol::Unit as u32, IonValue::Symbol(unit as u32)),
    ])
}

fn make_em(val: &str) -> IonValue {
    make_unit(val, KfxSymbol::Em)
}

fn make_percent(val: &str) -> IonValue {
    make_unit(val, KfxSymbol::Percent)
}

fn sym_prop(key: KfxSymbol, val: KfxSymbol) -> (u32, IonValue) {
    (key as u32, IonValue::Symbol(val as u32))
}

fn em_prop(key: KfxSymbol, val: &str) -> (u32, IonValue) {
    (key as u32, make_em(val))
}

fn make_heading(
    sid: u32,
    size: &str,
    margin_top: &str,
    margin_bottom: &str,
    centered: bool,
) -> IonValue {
    let mut fields = vec![
        (KfxSymbol::StyleName as u32, IonValue::Symbol(sid)),
        em_prop(KfxSymbol::FontSize, size),
        sym_prop(KfxSymbol::FontWeight, KfxSymbol::Bold),
        em_prop(KfxSymbol::LineHeight, "1.3"),
        em_prop(KfxSymbol::MarginTop, margin_top),
        em_prop(KfxSymbol::MarginBottom, margin_bottom),
    ];
    if centered {
        fields.push(sym_prop(KfxSymbol::TextAlignment, KfxSymbol::Center));
        fields.push(em_prop(KfxSymbol::TextIndent, "0.0"));
    }
    IonValue::Struct(fields)
}

fn make_para(sid: u32, indent: &str, align: Option<KfxSymbol>, align_last: bool) -> IonValue {
    let mut fields = vec![(KfxSymbol::StyleName as u32, IonValue::Symbol(sid))];
    if let Some(a) = align.filter(|_| !align_last) {
        fields.push(sym_prop(KfxSymbol::TextAlignment, a));
    }
    fields.push(em_prop(KfxSymbol::LineHeight, "1.4"));
    fields.push(em_prop(KfxSymbol::MarginBottom, "0.4"));
    fields.push(em_prop(KfxSymbol::TextIndent, indent));
    if let Some(a) = align.filter(|_| align_last) {
        fields.push(sym_prop(KfxSymbol::TextAlignment, a));
    }
    IonValue::Struct(fields)
}

fn make_blockquote(sid: u32, italic: bool, justify: bool) -> IonValue {
    let mut fields = vec![
        (KfxSymbol::StyleName as u32, IonValue::Symbol(sid)),
        em_prop(KfxSymbol::MarginLeft, "1.5"),
        em_prop(KfxSymbol::MarginRight, "1.5"),
        em_prop(KfxSymbol::MarginTop, "0.8"),
        em_prop(KfxSymbol::MarginBottom, "0.8"),
    ];
    if italic {
        fields.push(sym_prop(KfxSymbol::FontStyle, KfxSymbol::Italic));
    }
    if justify {
        fields.push(sym_prop(KfxSymbol::TextAlignment, KfxSymbol::Justify));
    }
    IonValue::Struct(fields)
}

fn make_dropcap(sid: u32, lines: i64, chars: i64, bold: bool) -> IonValue {
    let size = if lines == 2 { "2.2" } else { "3.0" };
    let mut fields = vec![
        (KfxSymbol::StyleName as u32, IonValue::Symbol(sid)),
        em_prop(KfxSymbol::FontSize, size),
    ];
    if bold {
        fields.push(sym_prop(KfxSymbol::FontWeight, KfxSymbol::Bold));
    }
    fields.push(em_prop(KfxSymbol::LineHeight, "0.9"));
    fields.push(em_prop(KfxSymbol::MarginRight, "0.15"));
    fields.push((KfxSymbol::DropcapLines as u32, IonValue::Int(lines)));
    fields.push((KfxSymbol::DropcapChars as u32, IonValue::Int(chars)));
    IonValue::Struct(fields)
}

enum StyleSpec {
    Heading(&'static str, &'static str, &'static str, bool),
    Para(&'static str, Option<KfxSymbol>, bool),
    Blockquote(bool, bool),
    Dropcap(i64, i64, bool),
    FontSize(&'static str),
    Sym(KfxSymbol, KfxSymbol),
    Flag(KfxSymbol),
    Script(&'static str),
    Code,
    Ruby,
    Img,
    Empty,
    HangingIndent,
}

impl StyleSpec {
    fn build(&self, sid: u32) -> IonValue {
        let name = (KfxSymbol::StyleName as u32, IonValue::Symbol(sid));
        match *self {
            Self::Heading(size, mt, mb, centered) => make_heading(sid, size, mt, mb, centered),
            Self::Para(indent, align, align_last) => make_para(sid, indent, align, align_last),
            Self::Blockquote(italic, justify) => make_blockquote(sid, italic, justify),
            Self::Dropcap(lines, chars, bold) => make_dropcap(sid, lines, chars, bold),
            Self::FontSize(size) => {
                IonValue::Struct(vec![name, em_prop(KfxSymbol::FontSize, size)])
            }
            Self::Sym(key, val) => IonValue::Struct(vec![name, sym_prop(key, val)]),
            Self::Flag(key) => IonValue::Struct(vec![name, (key as u32, IonValue::Bool(true))]),
            Self::Script(shift) => IonValue::Struct(vec![
                name,
                em_prop(KfxSymbol::FontSize, "0.75"),
                em_prop(KfxSymbol::BaselineShift, shift),
            ]),
            Self::Code => IonValue::Struct(vec![
                name,
                (
                    KfxSymbol::FontFamily as u32,
                    IonValue::String("monospace".to_string()),
                ),
                em_prop(KfxSymbol::FontSize, "0.9"),
            ]),
            Self::Ruby => IonValue::Struct(vec![
                name,
                sym_prop(KfxSymbol::RubyTextAlign, KfxSymbol::SpaceAround),
                sym_prop(KfxSymbol::RubyBaseAlign, KfxSymbol::SpaceAround),
                sym_prop(KfxSymbol::RubyBaseEdgeAlign, KfxSymbol::Separate),
            ]),
            Self::Img => IonValue::Struct(vec![
                name,
                (KfxSymbol::Width as u32, make_percent("100.0")),
                sym_prop(KfxSymbol::BoxAlign, KfxSymbol::Center),
                sym_prop(KfxSymbol::TextAlignment, KfxSymbol::Center),
                em_prop(KfxSymbol::MarginTop, "0.5"),
                em_prop(KfxSymbol::MarginBottom, "0.5"),
            ]),
            Self::Empty => IonValue::Struct(vec![name]),
            Self::HangingIndent => IonValue::Struct(vec![
                name,
                em_prop(KfxSymbol::LineHeight, "1.4"),
                em_prop(KfxSymbol::MarginBottom, "0.4"),
                em_prop(KfxSymbol::MarginLeft, "1.5"),
                em_prop(KfxSymbol::TextIndent, "-1.5"),
                sym_prop(KfxSymbol::TextAlignment, KfxSymbol::Justify),
            ]),
        }
    }
}

// Interning order defines local SIDs 852..=895; do not reorder or insert entries.
// Additional block styles after `style_link` are resolved symbolically via `$ion_symbol_table`.
const STYLE_SPECS: [(&str, StyleSpec); 44] = [
    ("style_h1", StyleSpec::Heading("1.6", "1.2", "0.6", false)),
    ("style_h2", StyleSpec::Heading("1.35", "1.0", "0.5", false)),
    ("style_h3", StyleSpec::Heading("1.2", "0.8", "0.4", false)),
    ("style_p", StyleSpec::Para("1.0", None, false)),
    ("style_p_first", StyleSpec::Para("0.0", None, false)),
    (
        "style_align_center",
        StyleSpec::Para("0.0", Some(KfxSymbol::Center), false),
    ),
    (
        "style_align_right",
        StyleSpec::Para("0.0", Some(KfxSymbol::Right), false),
    ),
    (
        "style_align_justify",
        StyleSpec::Para("1.0", Some(KfxSymbol::Justify), false),
    ),
    ("style_blockquote", StyleSpec::Blockquote(true, false)),
    (
        "style_bold",
        StyleSpec::Sym(KfxSymbol::FontWeight, KfxSymbol::Bold),
    ),
    (
        "style_italic",
        StyleSpec::Sym(KfxSymbol::FontStyle, KfxSymbol::Italic),
    ),
    ("style_underline", StyleSpec::Flag(KfxSymbol::Underline)),
    (
        "style_strikethrough",
        StyleSpec::Flag(KfxSymbol::Strikethrough),
    ),
    ("style_superscript", StyleSpec::Script("0.35")),
    ("style_subscript", StyleSpec::Script("-0.20")),
    ("style_code", StyleSpec::Code),
    (
        "style_small_caps",
        StyleSpec::Sym(KfxSymbol::FontVariant, KfxSymbol::SmallCaps),
    ),
    ("style_dropcap", StyleSpec::Dropcap(3, 1, false)),
    ("style_dropcap_2", StyleSpec::Dropcap(3, 2, false)),
    (
        "style_uppercase",
        StyleSpec::Sym(KfxSymbol::TextTransform, KfxSymbol::Uppercase),
    ),
    ("style_ruby", StyleSpec::Ruby),
    ("style_img", StyleSpec::Img),
    ("style_cover_img", StyleSpec::Empty),
    (
        "style_h1_center",
        StyleSpec::Heading("1.6", "1.2", "0.6", true),
    ),
    (
        "style_h2_center",
        StyleSpec::Heading("1.35", "1.0", "0.5", true),
    ),
    (
        "style_h3_center",
        StyleSpec::Heading("1.2", "0.8", "0.4", true),
    ),
    ("style_font_size_xs", StyleSpec::FontSize("0.67")),
    ("style_font_size_sm", StyleSpec::FontSize("0.75")),
    ("style_font_size_lg", StyleSpec::FontSize("1.15")),
    ("style_font_size_xl", StyleSpec::FontSize("1.50")),
    ("style_font_size_xxl", StyleSpec::FontSize("2.00")),
    ("style_dropcap_l2", StyleSpec::Dropcap(2, 1, false)),
    ("style_dropcap_l2_bold", StyleSpec::Dropcap(2, 1, true)),
    ("style_dropcap_l2_c2", StyleSpec::Dropcap(2, 2, false)),
    ("style_dropcap_l2_c2_bold", StyleSpec::Dropcap(2, 2, true)),
    ("style_dropcap_l3_bold", StyleSpec::Dropcap(3, 1, true)),
    ("style_dropcap_l3_c2_bold", StyleSpec::Dropcap(3, 2, true)),
    ("style_hanging_indent", StyleSpec::HangingIndent),
    // Underline without text_color for Light/Dark/Sepia safety.
    ("style_link", StyleSpec::Flag(KfxSymbol::Underline)),
    (
        "style_p_first_justify",
        StyleSpec::Para("0.0", Some(KfxSymbol::Justify), true),
    ),
    (
        "style_blockquote_justify",
        StyleSpec::Blockquote(true, true),
    ),
    (
        "style_blockquote_normal",
        StyleSpec::Blockquote(false, false),
    ),
    (
        "style_blockquote_normal_justify",
        StyleSpec::Blockquote(false, true),
    ),
    (
        "style_lowercase",
        StyleSpec::Sym(KfxSymbol::TextTransform, KfxSymbol::Lowercase),
    ),
];

impl<'a> KfxPackager<'a> {
    pub(crate) fn build_styles(
        &mut self,
        symbols: &mut LocalSymbols,
    ) -> (StyleSymMap, Vec<(u32, IonValue)>) {
        let mut sids = [0u32; STYLE_SPECS.len()];
        let mut style_list = Vec::with_capacity(STYLE_SPECS.len());
        for (i, (name, spec)) in STYLE_SPECS.iter().enumerate() {
            let sid = symbols.intern(name);
            sids[i] = sid;
            style_list.push((sid, spec.build(sid)));
        }

        let map = StyleSymMap {
            h1: sids[0],
            h2: sids[1],
            h3: sids[2],
            p: sids[3],
            p_first: sids[4],
            align_center: sids[5],
            align_right: sids[6],
            align_justify: sids[7],
            blockquote: sids[8],
            bold: sids[9],
            italic: sids[10],
            underline: sids[11],
            strikethrough: sids[12],
            superscript: sids[13],
            subscript: sids[14],
            code: sids[15],
            small_caps: sids[16],
            dropcap: sids[17],
            dropcap_2: sids[18],
            uppercase: sids[19],
            lowercase: sids[43],
            ruby: sids[20],
            img: sids[21],
            cover_img: sids[22],
            h1_center: sids[23],
            h2_center: sids[24],
            h3_center: sids[25],
            font_size_xs: sids[26],
            font_size_sm: sids[27],
            font_size_lg: sids[28],
            font_size_xl: sids[29],
            font_size_xxl: sids[30],
            dropcap_l2: sids[31],
            dropcap_l2_bold: sids[32],
            dropcap_l2_c2: sids[33],
            dropcap_l2_c2_bold: sids[34],
            dropcap_l3_bold: sids[35],
            dropcap_l3_c2_bold: sids[36],
            hanging_indent: sids[37],
            link: sids[38],
            p_first_justify: sids[39],
            blockquote_justify: sids[40],
            blockquote_normal: sids[41],
            blockquote_normal_justify: sids[42],
        };

        (map, style_list)
    }

    pub(crate) fn emit_used_styles(
        &mut self,
        style_list: Vec<(u32, IonValue)>,
        used_styles: &std::collections::HashSet<u32>,
    ) {
        let sym_style = KfxSymbol::Style as u32;
        for (sym_id_val, val) in style_list {
            if used_styles.contains(&sym_id_val) {
                self.push_ion_entity(sym_style, sym_id_val, &val);
            }
        }
    }
}
