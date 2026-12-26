//! Level-0 pure utility helpers shared across EPUB parsing, IR resolution, and KFX packaging.

/// Decodes standard percent-encoded URI strings (e.g. `%20` -> space).
pub fn decode_percent(s: &str) -> String {
    let mut result = Vec::new();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
            && let Ok(byte) = u8::from_str_radix(
                std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or_default(),
                16,
            )
        {
            result.push(byte);
            i += 3;
            continue;
        }
        result.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&result).to_string()
}

/// Collapses empty, `.` and `..` path segments inside a slash-delimited archive path.
pub fn collapse_zip_path(path: &str) -> String {
    let mut parts = Vec::new();
    for seg in path.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        } else if seg == ".." {
            parts.pop();
        } else {
            parts.push(seg);
        }
    }
    parts.join("/")
}

/// Resolves a relative or root-relative path against a base directory within a zip archive,
/// preventing path traversal vulnerabilities (`..`).
pub fn resolve_zip_path(base_dir: &str, relative_path: &str) -> String {
    let normalized_rel = relative_path.replace('\\', "/");
    let normalized_base = base_dir.replace('\\', "/");
    let combined = if normalized_base.is_empty() || normalized_rel.starts_with('/') {
        normalized_rel
    } else {
        format!("{}/{}", normalized_base.trim_matches('/'), normalized_rel)
    };
    collapse_zip_path(&combined)
}

/// Checks if a character is an opening quotation mark in Western or CJK typography.
#[inline]
pub fn is_opening_quote(c: char) -> bool {
    matches!(c, '“' | '‘' | '"' | '\'' | '«' | '‹' | '「' | '『')
}

/// Decodes XML and HTML named and numeric entities safely from a `BytesText` event.
///
/// In `quick-xml` 0.42+, entity references inside element content are emitted separately as
/// `Event::GeneralRef` (handled via `decode_general_ref`); this helper normalizes line endings
/// via `BytesText::html_content` and falls back to [`decode_html_entities`] if any literal `&`
/// sequences remain.
pub fn unescape_xml_or_html(e: &quick_xml::events::BytesText) -> String {
    let content = e.html_content();
    if content.contains('&') {
        decode_html_entities(&content)
    } else {
        content.into_owned()
    }
}

/// Decodes a `quick_xml::events::BytesRef` (`Event::GeneralRef`) into its UTF-8 text.
///
/// Resolves numeric character references (`&#160;`, `&#x2014;`, `&#x1F680;`), XML/HTML named
/// entities (`&amp;`, `&nbsp;`, `&mdash;`, etc.), and preserves unknown/malformed references as
/// `&name;`.
pub(crate) fn decode_general_ref(e: &quick_xml::events::BytesRef<'_>) -> String {
    if let Ok(Some(ch)) = e.resolve_char_ref() {
        return ch.to_string();
    }
    if let Some(decoded) = decode_named_entity(e.as_ref()) {
        return decoded.to_string();
    }
    format!("&{};", e.as_ref())
}

pub(crate) fn unescape_attr_value(attr: &quick_xml::events::attributes::Attribute<'_>) -> String {
    match attr.normalized_value_with(quick_xml::XmlVersion::Implicit1_0, 1, decode_named_entity) {
        Ok(s) => s.into_owned(),
        Err(_) => decode_html_entities(attr.value.as_ref()),
    }
}

fn decode_named_entity(name: &str) -> Option<&'static str> {
    match name {
        // Core XML
        "amp" => Some("&"),
        "lt" => Some("<"),
        "gt" => Some(">"),
        "quot" => Some("\""),
        "apos" => Some("'"),
        // Spacing & typography
        "nbsp" => Some("\u{00A0}"),
        "ensp" => Some("\u{2002}"),
        "emsp" => Some("\u{2003}"),
        "thinsp" => Some("\u{2009}"),
        "zwnj" => Some("\u{200C}"),
        "zwj" => Some("\u{200D}"),
        "lrm" => Some("\u{200E}"),
        "rlm" => Some("\u{200F}"),
        "shy" => Some(""),
        "ndash" => Some("–"),
        "mdash" => Some("—"),
        "hellip" => Some("…"),
        "lsquo" => Some("‘"),
        "rsquo" => Some("’"),
        "sbquo" => Some("‚"),
        "ldquo" => Some("“"),
        "rdquo" => Some("”"),
        "bdquo" => Some("„"),
        "laquo" => Some("«"),
        "raquo" => Some("»"),
        "lsaquo" => Some("‹"),
        "rsaquo" => Some("›"),
        "bull" => Some("•"),
        "middot" => Some("·"),
        "dagger" => Some("†"),
        "Dagger" => Some("‡"),
        "permil" => Some("‰"),
        "prime" => Some("′"),
        "Prime" => Some("″"),
        "oline" => Some("‾"),
        "frasl" => Some("⁄"),
        "copy" => Some("©"),
        "reg" => Some("®"),
        "trade" => Some("™"),
        "euro" => Some("€"),
        "pound" => Some("£"),
        "yen" => Some("¥"),
        "cent" => Some("¢"),
        "curren" => Some("¤"),
        "sect" => Some("§"),
        "para" => Some("¶"),
        "deg" => Some("°"),
        "plusmn" => Some("±"),
        "times" => Some("×"),
        "divide" => Some("÷"),
        "minus" => Some("−"),
        "iexcl" => Some("¡"),
        "iquest" => Some("¿"),
        "brvbar" => Some("¦"),
        "uml" => Some("¨"),
        "ordf" => Some("ª"),
        "ordm" => Some("º"),
        "not" => Some("¬"),
        "macr" => Some("¯"),
        "sup1" => Some("¹"),
        "sup2" => Some("²"),
        "sup3" => Some("³"),
        "acute" => Some("´"),
        "micro" => Some("µ"),
        "cedil" => Some("¸"),
        "frac14" => Some("¼"),
        "frac12" => Some("½"),
        "frac34" => Some("¾"),
        "circ" => Some("ˆ"),
        "tilde" => Some("˜"),
        // Math & symbols
        "lowast" => Some("∗"),
        "radic" => Some("√"),
        "infin" => Some("∞"),
        "ang" => Some("∠"),
        "and" => Some("∧"),
        "or" => Some("∨"),
        "cap" => Some("∩"),
        "cup" => Some("∪"),
        "int" => Some("∫"),
        "there4" => Some("∴"),
        "sim" => Some("∼"),
        "cong" => Some("≅"),
        "asymp" => Some("≈"),
        "ne" => Some("≠"),
        "equiv" => Some("≡"),
        "le" => Some("≤"),
        "ge" => Some("≥"),
        "sub" => Some("⊂"),
        "sup" => Some("⊃"),
        "nsub" => Some("⊄"),
        "sube" => Some("⊆"),
        "supe" => Some("⊇"),
        "oplus" => Some("⊕"),
        "otimes" => Some("⊗"),
        "perp" => Some("⊥"),
        "sdot" => Some("⋅"),
        "larr" => Some("←"),
        "uarr" => Some("↑"),
        "rarr" => Some("→"),
        "darr" => Some("↓"),
        "harr" => Some("↔"),
        "crarr" => Some("↵"),
        "loz" => Some("◊"),
        "spades" => Some("♠"),
        "clubs" => Some("♣"),
        "hearts" => Some("♥"),
        "diams" => Some("♦"),
        // Latin-1 & Latin Extended-A
        "Agrave" => Some("À"),
        "Aacute" => Some("Á"),
        "Acirc" => Some("Â"),
        "Atilde" => Some("Ã"),
        "Auml" => Some("Ä"),
        "Aring" => Some("Å"),
        "AElig" => Some("Æ"),
        "Ccedil" => Some("Ç"),
        "Egrave" => Some("È"),
        "Eacute" => Some("É"),
        "Ecirc" => Some("Ê"),
        "Euml" => Some("Ë"),
        "Igrave" => Some("Ì"),
        "Iacute" => Some("Í"),
        "Icirc" => Some("Î"),
        "Iuml" => Some("Ï"),
        "ETH" => Some("Ð"),
        "Ntilde" => Some("Ñ"),
        "Ograve" => Some("Ò"),
        "Oacute" => Some("Ó"),
        "Ocirc" => Some("Ô"),
        "Otilde" => Some("Õ"),
        "Ouml" => Some("Ö"),
        "Oslash" => Some("Ø"),
        "Ugrave" => Some("Ù"),
        "Uacute" => Some("Ú"),
        "Ucirc" => Some("Û"),
        "Uuml" => Some("Ü"),
        "Yacute" => Some("Ý"),
        "THORN" => Some("Þ"),
        "szlig" => Some("ß"),
        "agrave" => Some("à"),
        "aacute" => Some("á"),
        "acirc" => Some("â"),
        "atilde" => Some("ã"),
        "auml" => Some("ä"),
        "aring" => Some("å"),
        "aelig" => Some("æ"),
        "ccedil" => Some("ç"),
        "egrave" => Some("è"),
        "eacute" => Some("é"),
        "ecirc" => Some("ê"),
        "euml" => Some("ë"),
        "igrave" => Some("ì"),
        "iacute" => Some("í"),
        "icirc" => Some("î"),
        "iuml" => Some("ï"),
        "eth" => Some("ð"),
        "ntilde" => Some("ñ"),
        "ograve" => Some("ò"),
        "oacute" => Some("ó"),
        "ocirc" => Some("ô"),
        "otilde" => Some("õ"),
        "ouml" => Some("ö"),
        "oslash" => Some("ø"),
        "ugrave" => Some("ù"),
        "uacute" => Some("ú"),
        "ucirc" => Some("û"),
        "uuml" => Some("ü"),
        "yacute" => Some("ý"),
        "thorn" => Some("þ"),
        "yuml" => Some("ÿ"),
        "OElig" => Some("Œ"),
        "oelig" => Some("œ"),
        "Scaron" => Some("Š"),
        "scaron" => Some("š"),
        "Yuml" => Some("Ÿ"),
        // Greek
        "Alpha" => Some("Α"),
        "Beta" => Some("Β"),
        "Gamma" => Some("Γ"),
        "Delta" => Some("Δ"),
        "Epsilon" => Some("Ε"),
        "Zeta" => Some("Ζ"),
        "Eta" => Some("Η"),
        "Theta" => Some("Θ"),
        "Iota" => Some("Ι"),
        "Kappa" => Some("Κ"),
        "Lambda" => Some("Λ"),
        "Mu" => Some("Μ"),
        "Nu" => Some("Ν"),
        "Xi" => Some("Ξ"),
        "Omicron" => Some("Ο"),
        "Pi" => Some("Π"),
        "Rho" => Some("Ρ"),
        "Sigma" => Some("Σ"),
        "Tau" => Some("Τ"),
        "Upsilon" => Some("Υ"),
        "Phi" => Some("Φ"),
        "Chi" => Some("Χ"),
        "Psi" => Some("Ψ"),
        "Omega" => Some("Ω"),
        "alpha" => Some("α"),
        "beta" => Some("β"),
        "gamma" => Some("γ"),
        "delta" => Some("δ"),
        "epsilon" => Some("ε"),
        "zeta" => Some("ζ"),
        "eta" => Some("η"),
        "theta" => Some("θ"),
        "iota" => Some("ι"),
        "kappa" => Some("κ"),
        "lambda" => Some("λ"),
        "mu" => Some("μ"),
        "nu" => Some("ν"),
        "xi" => Some("ξ"),
        "omicron" => Some("ο"),
        "pi" => Some("π"),
        "rho" => Some("ρ"),
        "sigmaf" => Some("ς"),
        "sigma" => Some("σ"),
        "tau" => Some("τ"),
        "upsilon" => Some("υ"),
        "phi" => Some("φ"),
        "chi" => Some("χ"),
        "psi" => Some("ψ"),
        "omega" => Some("ω"),
        "thetasym" => Some("ϑ"),
        "upsih" => Some("ϒ"),
        "piv" => Some("ϖ"),
        _ => None,
    }
}

pub fn decode_html_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    const MAX_ENTITY_LOOKAHEAD: usize = 16;
    let bytes = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut copy_from = 0usize;
    let mut i = 0usize;

    while i < bytes.len() {
        if bytes[i] != b'&' {
            i += 1;
            continue;
        }
        let lookahead_end = (i + 1 + MAX_ENTITY_LOOKAHEAD).min(bytes.len());
        let mut semi_pos = None;
        let mut j = i + 1;
        while j < lookahead_end {
            let b = bytes[j];
            if b == b';' {
                semi_pos = Some(j);
                break;
            }
            if b == b'&' || b == b'<' || b.is_ascii_whitespace() || !b.is_ascii() {
                break;
            }
            j += 1;
        }

        if let Some(end_pos) = semi_pos
            && end_pos > i + 1
            && let Ok(entity) = std::str::from_utf8(&bytes[i + 1..end_pos])
        {
            if let Some(hex_or_dec) = entity.strip_prefix('#') {
                let decoded_char = if let Some(hex) = hex_or_dec
                    .strip_prefix('x')
                    .or_else(|| hex_or_dec.strip_prefix('X'))
                {
                    if !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
                        u32::from_str_radix(hex, 16)
                            .ok()
                            .filter(|&cp| cp != 0)
                            .and_then(char::from_u32)
                    } else {
                        None
                    }
                } else if !hex_or_dec.is_empty() && hex_or_dec.bytes().all(|b| b.is_ascii_digit()) {
                    hex_or_dec
                        .parse::<u32>()
                        .ok()
                        .filter(|&cp| cp != 0)
                        .and_then(char::from_u32)
                } else {
                    None
                };

                if let Some(ch) = decoded_char {
                    out.push_str(&s[copy_from..i]);
                    out.push(ch);
                    i = end_pos + 1;
                    copy_from = i;
                    continue;
                }
            } else if let Some(replacement) = decode_named_entity(entity) {
                out.push_str(&s[copy_from..i]);
                out.push_str(replacement);
                i = end_pos + 1;
                copy_from = i;
                continue;
            }
        }
        i += 1;
    }

    if copy_from < bytes.len() {
        out.push_str(&s[copy_from..]);
    }
    out
}

/// Formats a byte count into a compact human-readable KB/MB string.
pub fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes / 1024)
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn lock_unpoisoned<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// Formats a `SystemTime` into `(unix_timestamp_secs, compact_relative_label)`.
#[cfg(not(target_arch = "wasm32"))]
pub fn format_relative_time(time: std::time::SystemTime) -> (u64, String) {
    let ts = time
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let secs = time.elapsed().unwrap_or_default().as_secs();
    let label = if secs < 60 {
        "Just now".into()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86400 {
        format!("{}h ago", secs / 3600)
    } else {
        format!("{}d ago", secs / 86400)
    };
    (ts, label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_decode_percent_and_zip_paths() {
        assert_eq!(
            decode_percent("My%20Chapter%231.xhtml"),
            "My Chapter#1.xhtml"
        );
        assert_eq!(decode_percent("100%ZZ"), "100%ZZ");
        assert_eq!(
            collapse_zip_path("OEBPS/Text/../Images/./a.jpg"),
            "OEBPS/Images/a.jpg"
        );
        assert_eq!(
            resolve_zip_path("OEBPS/Text", "../Part2/ch1.xhtml"),
            "OEBPS/Part2/ch1.xhtml"
        );
        assert_eq!(
            resolve_zip_path("OEBPS", "/Images/cover.jpg"),
            "Images/cover.jpg"
        );
    }

    #[test]
    fn test_is_opening_quote() {
        assert!(is_opening_quote('“'));
        assert!(is_opening_quote('「'));
        assert!(is_opening_quote('"'));
        assert!(!is_opening_quote('A'));
    }

    #[test]
    fn test_format_file_size() {
        assert_eq!(format_file_size(0), "0 KB");
        assert_eq!(format_file_size(2048), "2 KB");
        assert_eq!(format_file_size(1024 * 1024), "1.0 MB");
        assert_eq!(format_file_size(2 * 1024 * 1024 + 512 * 1024), "2.5 MB");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn test_format_relative_time() {
        let now = std::time::SystemTime::now();
        let (ts, label) = format_relative_time(now);
        assert!(ts > 0);
        assert_eq!(label, "Just now");

        let two_hours_ago = now - std::time::Duration::from_secs(2 * 3600 + 10);
        let (_, label_2h) = format_relative_time(two_hours_ago);
        assert_eq!(label_2h, "2h ago");
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;
    use quick_xml::Reader as XmlReader;
    use quick_xml::events::Event;

    proptest! {
        // INV: WEB-3, commit 55507b4
        #[test]
        fn prop_decode_percent_never_panics_and_unreserved_fixed_point(s in ".{0,128}") {
            let decoded = decode_percent(&s);
            prop_assert!(std::str::from_utf8(decoded.as_bytes()).is_ok());
            if !s.contains('%') {
                prop_assert_eq!(decoded, s);
            }
        }

        // INV: WEB-4, commit 55507b4
        #[test]
        fn prop_collapse_and_resolve_zip_path_confinement(
            base in "[a-zA-Z0-9_/.-]{0,32}",
            rel in "[a-zA-Z0-9_/\\\\.-]{0,48}",
        ) {
            for out in [collapse_zip_path(&rel), resolve_zip_path(&base, &rel)] {
                prop_assert!(!out.starts_with('/'), "leading slash in {out:?}");
                prop_assert!(!out.contains("//"), "empty segment in {out:?}");
                for seg in out.split('/') {
                    prop_assert_ne!(seg, ".", "dot segment in {:?}", out);
                    prop_assert_ne!(seg, "..", "parent segment in {:?}", out);
                }
            }
        }

        // INV: WEB-5, commit 55507b4
        #[test]
        fn prop_decode_html_entities_never_panics_and_no_nul_from_numeric(s in ".{0,128}") {
            let out = decode_html_entities(&s);
            prop_assert!(std::str::from_utf8(out.as_bytes()).is_ok());
            if !s.contains('\0') {
                prop_assert!(!out.contains('\0'), "NUL injected from {s:?} -> {out:?}");
            }
        }

        // INV: WEB-GAP-1 (resolve_zip_path normalizes base_dir backslashes; decode_percent before resolve eliminates %2e%2e/)
        #[test]
        fn probe_web_gap_1_resolve_zip_path_precondition(
            tail in "[a-z]{1,8}",
        ) {
            let decoded = decode_percent(&format!("%2e%2e/{tail}"));
            let resolved = resolve_zip_path("OEBPS", &decoded);
            prop_assert!(!resolved.contains("../"), "expected traversal eliminated when decoded before resolve: {resolved:?}");
            prop_assert_eq!(&resolved, &tail);

            // Backslash in base_dir is normalized to '/'.
            let bs_resolved = resolve_zip_path(r"OEBPS\sub", &tail);
            prop_assert!(!bs_resolved.contains('\\'), "base_dir backslash must be normalized: {bs_resolved:?}");
            prop_assert_eq!(bs_resolved, format!("OEBPS/sub/{tail}"));
        }
    }

    // INV: WEB-5, WEB-GAP-2 (probe NUL handling in decode_html_entities vs decode_general_ref)
    #[test]
    fn probe_web_gap_2_nul_char_ref_asymmetry() {
        // decode_html_entities explicitly filters out cp == 0.
        assert_eq!(decode_html_entities("a&#0;b"), "a&#0;b");
        assert_eq!(decode_html_entities("a&#x0;b"), "a&#x0;b");
        assert!(!decode_html_entities("a&#0;b&#x0;c").contains('\0'));

        // Probe quick-xml 0.42 `decode_general_ref` directly via XmlReader on "&#0;" and "&#x0;".
        // quick-xml 0.42 rejects code point 0 with `ParseCharRefError::IllegalCharacter(0)`, so
        // `decode_general_ref` preserves the literal entity verbatim (matching `decode_html_entities`).
        for (xml, expected) in [("<p>&#0;</p>", "&#0;"), ("<p>&#x0;</p>", "&#x0;")] {
            let mut reader = XmlReader::from_str(xml);
            let mut out = String::new();
            while let Ok(ev) = reader.read_event() {
                match ev {
                    Event::GeneralRef(e) => out.push_str(&decode_general_ref(&e)),
                    Event::Eof => break,
                    _ => {}
                }
            }
            assert_eq!(out, expected);
        }
    }
}
