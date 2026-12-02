//! Drop-cap styling detection, opening quote preservation, and text span splitting.

use crate::ir::TextSpan;
pub use crate::util::is_opening_quote;

/// Collapses whitespace-only spans between `start_idx` and `end_idx` (exclusive),
/// preserving any `anchor_id` by clearing text rather than deleting the span.
/// Returns the updated `end_idx`.
fn collapse_whitespace_spans_between(
    spans: &mut Vec<TextSpan>,
    start_idx: usize,
    mut end_idx: usize,
) -> usize {
    let mut i = start_idx + 1;
    while i < end_idx {
        if spans[i].text.trim().is_empty() {
            if spans[i].anchor_id.is_some() {
                spans[i].text.clear();
                i += 1;
            } else {
                spans.remove(i);
                end_idx -= 1;
            }
        } else {
            i += 1;
        }
    }
    end_idx
}

/// Applies drop-cap enhancements to paragraph text spans:
/// - Case A: If an explicit `<span class="dropcap">` contains only an opening quotation mark,
///   borrows the first character from the next non-empty span and applies `"dropcap_2"`.
/// - Case B: If the paragraph has automatic dropcap styling (`p_dropcap == true`), splits the
///   initial letter (or opening quote + first letter) into a dedicated dropcap span.
pub fn finish_paragraph_dropcaps(spans: &mut Vec<TextSpan>, p_dropcap: bool, p_l2: bool) {
    if spans.is_empty() {
        return;
    }

    // Case A: An explicit dropcap span already exists (e.g. <span class="dropcap">“</span>).
    // If it contains only an opening quotation mark, borrow the first character from the next non-empty span.
    let explicit_dropcap_idx = spans
        .iter()
        .position(|s| s.style.as_deref().is_some_and(|st| st.contains("dropcap")));
    if let Some(dc_idx) = explicit_dropcap_idx {
        let trimmed = spans[dc_idx].text.trim_start().to_string();
        spans[dc_idx].text = trimmed;
        let dc_trimmed = spans[dc_idx].text.trim().to_string();
        let mut dc_chars = dc_trimmed.chars();
        if let Some(first_ch) = dc_chars.next()
            && is_opening_quote(first_ch)
            && dc_chars.next().is_none()
        {
            let next_pos = spans[dc_idx + 1..]
                .iter()
                .position(|s| !s.text.trim().is_empty())
                .map(|p| dc_idx + 1 + p);
            if let Some(n_idx) = next_pos {
                let n_idx = collapse_whitespace_spans_between(spans, dc_idx, n_idx);
                let next_span = &mut spans[n_idx];
                let next_trimmed = next_span.text.trim_start();
                let mut next_chars = next_trimmed.chars();
                if let Some(second_ch) = next_chars.next() {
                    let ch_len = second_ch.len_utf8();
                    let remaining = next_trimmed[ch_len..].to_string();
                    next_span.text = remaining;
                    let empty_unanchored =
                        next_span.text.is_empty() && next_span.anchor_id.is_none();
                    if empty_unanchored {
                        spans.remove(n_idx);
                    }
                    spans[dc_idx].text = dc_trimmed;
                    spans[dc_idx].text.push(second_ch);
                    if let Some(ref mut st) = spans[dc_idx].style
                        && !st.contains("dropcap_2")
                    {
                        st.push_str(" dropcap_2");
                    }
                }
            }
        }
        return;
    }

    // Case B: Automatic dropcap extraction from paragraph styling (e.g. <p class="has-dropcap">)
    if p_dropcap && let Some(first_idx) = spans.iter().position(|s| !s.text.trim().is_empty()) {
        let orig_text = spans[first_idx].text.clone();
        let mut char_indices = orig_text.char_indices().peekable();

        // 1. Skip leading whitespace safely
        let mut first_non_ws = None;
        while let Some(&(idx, ch)) = char_indices.peek() {
            if ch.is_whitespace() {
                char_indices.next();
            } else {
                first_non_ws = Some((idx, ch));
                break;
            }
        }

        if let Some((start_byte, first_ch)) = first_non_ws {
            char_indices.next(); // Consume first_ch
            let is_quote = is_opening_quote(first_ch);

            let mut drop_chars = String::new();
            drop_chars.push(first_ch);
            let mut is_two_char = false;
            let mut rest_start_byte = start_byte + first_ch.len_utf8();

            if is_quote {
                while let Some(&(_, ch)) = char_indices.peek() {
                    if ch.is_whitespace() {
                        char_indices.next();
                    } else {
                        break;
                    }
                }
                if let Some((idx, second_ch)) = char_indices.next() {
                    drop_chars.push(second_ch);
                    is_two_char = true;
                    rest_start_byte = idx + second_ch.len_utf8();
                } else {
                    rest_start_byte = orig_text.len();
                    // Check next non-empty span for second character
                    let next_pos = spans[first_idx + 1..]
                        .iter()
                        .position(|s| !s.text.trim().is_empty())
                        .map(|p| first_idx + 1 + p);
                    if let Some(n_idx) = next_pos {
                        let n_idx = collapse_whitespace_spans_between(spans, first_idx, n_idx);
                        let next_text = spans[n_idx].text.clone();
                        let mut next_char_indices = next_text.char_indices().peekable();
                        while let Some(&(_, ch)) = next_char_indices.peek() {
                            if ch.is_whitespace() {
                                next_char_indices.next();
                            } else {
                                break;
                            }
                        }
                        if let Some((n_byte, second_ch)) = next_char_indices.next() {
                            drop_chars.push(second_ch);
                            is_two_char = true;
                            let next_rest_byte = n_byte + second_ch.len_utf8();
                            spans[n_idx].text = next_text[next_rest_byte..].to_string();
                            if spans[n_idx].text.is_empty() && spans[n_idx].anchor_id.is_none() {
                                spans.remove(n_idx);
                            }
                        }
                    }
                }
            }

            let rest_text = orig_text[rest_start_byte..].to_string();
            let orig_style = spans[first_idx].style.take();
            let orig_href = spans[first_idx].href.clone();
            let drop_tag = match (is_two_char, p_l2) {
                (true, true) => "dropcap_l2 dropcap_2",
                (false, true) => "dropcap_l2 dropcap",
                (true, false) => "dropcap_2",
                (false, false) => "dropcap",
            };
            let drop_style = match &orig_style {
                Some(s) => format!("{} {}", s, drop_tag),
                None => drop_tag.to_string(),
            };
            spans[first_idx].text = drop_chars;
            spans[first_idx].style = Some(drop_style);
            if !rest_text.is_empty() {
                spans.insert(
                    first_idx + 1,
                    TextSpan {
                        text: rest_text,
                        style: orig_style,
                        anchor_id: None,
                        href: orig_href,
                        ruby: None,
                    },
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_p2_18_dropcap_trims_leading_whitespace_case_a_and_case_b() {
        // Case A: explicit dropcap span with leading whitespace and opening quote
        let mut explicit_spans = vec![
            TextSpan {
                text: "  “".to_string(),
                style: Some("dropcap".to_string()),
                anchor_id: Some("a1".to_string()),
                href: None,
                ruby: None,
            },
            TextSpan {
                text: "Hello world".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            },
        ];
        finish_paragraph_dropcaps(&mut explicit_spans, false, false);
        assert_eq!(explicit_spans[0].text, "“H");
        assert_eq!(explicit_spans[0].anchor_id.as_deref(), Some("a1"));
        assert!(
            explicit_spans[0]
                .style
                .as_deref()
                .unwrap()
                .contains("dropcap_2")
        );
        assert_eq!(explicit_spans[1].text, "ello world");

        // Case B: automatic dropcap with newline + spaces leading whitespace
        let mut auto_spans = vec![TextSpan {
            text: "\n  Once upon a time".to_string(),
            style: None,
            anchor_id: Some("p_start".to_string()),
            href: None,
            ruby: None,
        }];
        finish_paragraph_dropcaps(&mut auto_spans, true, false);
        assert_eq!(auto_spans.len(), 2);
        assert_eq!(auto_spans[0].text, "O");
        assert_eq!(auto_spans[0].anchor_id.as_deref(), Some("p_start"));
        assert_eq!(auto_spans[0].style.as_deref(), Some("dropcap"));
        assert_eq!(auto_spans[1].text, "nce upon a time");
    }

    #[test]
    fn test_dropcap_collapses_whitespace_spans_preserving_anchors() {
        // Case A: <span class="dropcap">“</span> <span id="w1">Hello</span>
        let mut case_a = vec![
            TextSpan {
                text: "“".to_string(),
                style: Some("dropcap".to_string()),
                anchor_id: None,
                href: None,
                ruby: None,
            },
            TextSpan {
                text: "   ".to_string(),
                style: None,
                anchor_id: Some("mid_anchor".to_string()),
                href: None,
                ruby: None,
            },
            TextSpan {
                text: " ".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            },
            TextSpan {
                text: "Hello".to_string(),
                style: None,
                anchor_id: Some("w1".to_string()),
                href: None,
                ruby: None,
            },
        ];
        finish_paragraph_dropcaps(&mut case_a, false, false);
        assert_eq!(case_a[0].text, "“H");
        assert_eq!(case_a.len(), 3);
        assert_eq!(case_a[1].text, "");
        assert_eq!(case_a[1].anchor_id.as_deref(), Some("mid_anchor"));
        assert_eq!(case_a[2].text, "ello");
        assert_eq!(case_a[2].anchor_id.as_deref(), Some("w1"));

        // Case B: quote-only first span + whitespace span + text span
        let mut case_b = vec![
            TextSpan {
                text: "  “ ".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            },
            TextSpan {
                text: " \n ".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            },
            TextSpan {
                text: "Hello".to_string(),
                style: None,
                anchor_id: None,
                href: None,
                ruby: None,
            },
        ];
        finish_paragraph_dropcaps(&mut case_b, true, false);
        assert_eq!(case_b.len(), 2);
        assert_eq!(case_b[0].text, "“H");
        assert_eq!(case_b[0].style.as_deref(), Some("dropcap_2"));
        assert_eq!(case_b[1].text, "ello");
    }
}
