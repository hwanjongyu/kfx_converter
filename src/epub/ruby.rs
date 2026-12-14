//! East Asian Ruby / Furigana parsing and text span layout.

use crate::ir::TextSpan;

/// State machine for processing HTML `<ruby>`, `<rb>`, `<rt>`, `<rtc>`, and `<rp>` elements.
#[derive(Debug, Default)]
pub struct RubyState {
    pub in_ruby: bool,
    pub in_rt: bool,
    pub in_rp: bool,
    pub ruby_bases: Vec<String>,
    pub ruby_rts: Vec<String>,
    pub current_base: String,
    pub current_rt: String,
}

impl RubyState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets state at the start of a `<ruby>` element.
    pub fn start_ruby(&mut self) {
        self.in_ruby = true;
        self.in_rt = false;
        self.in_rp = false;
        self.ruby_bases.clear();
        self.ruby_rts.clear();
        self.current_base.clear();
        self.current_rt.clear();
    }

    /// Handles text content inside `<ruby>` tags.
    pub fn handle_text(&mut self, text: &str) {
        if self.in_rp {
            // Discard fallback parentheses (<rp>(</rp>) so they don't render alongside ruby annotations
        } else if self.in_rt {
            self.current_rt.push_str(text);
        } else {
            self.current_base.push_str(text);
        }
    }

    fn push_trimmed_segment(buf: &mut String, out: &mut Vec<String>) {
        let raw = std::mem::take(buf);
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            out.push(trimmed.to_string());
        }
    }

    /// Handles start tag events within `<ruby>` context.
    pub fn on_start_tag(&mut self, tag: &[u8]) {
        match tag {
            b"rb" => {
                Self::push_trimmed_segment(&mut self.current_base, &mut self.ruby_bases);
            }
            b"rt" | b"rtc" => {
                self.in_rt = true;
                Self::push_trimmed_segment(&mut self.current_base, &mut self.ruby_bases);
                self.current_rt.clear();
            }
            b"rp" => {
                self.in_rp = true;
            }
            _ => {}
        }
    }

    /// Handles end tag events for ruby sub-elements.
    /// Returns `true` if `</ruby>` was reached and spans should be emitted.
    pub fn on_end_tag(&mut self, tag: &[u8]) -> bool {
        match tag {
            b"rt" | b"rtc" => {
                self.in_rt = false;
                Self::push_trimmed_segment(&mut self.current_rt, &mut self.ruby_rts);
                false
            }
            b"rp" => {
                self.in_rp = false;
                false
            }
            b"rb" => {
                Self::push_trimmed_segment(&mut self.current_base, &mut self.ruby_bases);
                false
            }
            b"ruby" => {
                self.in_ruby = false;
                self.in_rt = false;
                self.in_rp = false;
                Self::push_trimmed_segment(&mut self.current_base, &mut self.ruby_bases);
                Self::push_trimmed_segment(&mut self.current_rt, &mut self.ruby_rts);
                true
            }
            _ => false,
        }
    }

    /// Emits structured `TextSpan`s with `ruby` annotations attached to base characters.
    pub fn emit_spans(
        &mut self,
        base_style: Option<String>,
        anchor: &Option<String>,
        href: &Option<String>,
        spans: &mut Vec<TextSpan>,
    ) {
        let mut pending_anchor = anchor.clone();
        if self.ruby_bases.len() == self.ruby_rts.len() {
            for (b, r) in self.ruby_bases.drain(..).zip(self.ruby_rts.drain(..)) {
                if !b.is_empty() {
                    spans.push(TextSpan {
                        text: b,
                        style: base_style.clone(),
                        anchor_id: pending_anchor.take(),
                        href: href.clone(),
                        ruby: if r.is_empty() { None } else { Some(r) },
                    });
                }
            }
        } else if self.ruby_rts.len() == 1 {
            let b = self.ruby_bases.join("");
            let r = self.ruby_rts.pop().unwrap_or_default();
            if !b.is_empty() {
                spans.push(TextSpan {
                    text: b,
                    style: base_style.clone(),
                    anchor_id: pending_anchor.take(),
                    href: href.clone(),
                    ruby: if r.is_empty() { None } else { Some(r) },
                });
            }
        } else if self.ruby_rts.is_empty() {
            for b in self.ruby_bases.drain(..) {
                if !b.is_empty() {
                    spans.push(TextSpan {
                        text: b,
                        style: base_style.clone(),
                        anchor_id: pending_anchor.take(),
                        href: href.clone(),
                        ruby: None,
                    });
                }
            }
        } else {
            let b = self.ruby_bases.join("");
            let r = self.ruby_rts.join("");
            if !b.is_empty() {
                spans.push(TextSpan {
                    text: b,
                    style: base_style.clone(),
                    anchor_id: pending_anchor.take(),
                    href: href.clone(),
                    ruby: if r.is_empty() { None } else { Some(r) },
                });
            }
        }
        self.ruby_bases.clear();
        self.ruby_rts.clear();
        self.current_base.clear();
        self.current_rt.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ruby_emit_spans_attaches_anchor_only_to_first_non_empty_span() {
        // 1. Multiple base/rt pairs: anchor attaches solely to spans[0]
        let mut ruby = RubyState::new();
        ruby.start_ruby();
        ruby.ruby_bases = vec!["漢".to_string(), "字".to_string()];
        ruby.ruby_rts = vec!["かん".to_string(), "じ".to_string()];
        let mut spans = Vec::new();
        let anchor = Some("r1".to_string());
        ruby.emit_spans(Some("s1".to_string()), &anchor, &None, &mut spans);
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].anchor_id.as_deref(), Some("r1"));
        assert_eq!(spans[0].ruby.as_deref(), Some("かん"));
        assert_eq!(spans[1].anchor_id, None);
        assert_eq!(spans[1].ruby.as_deref(), Some("じ"));

        // 2. Empty ruby_rts with multiple bases: anchor attaches solely to spans[0]
        let mut ruby_no_rt = RubyState::new();
        ruby_no_rt.start_ruby();
        ruby_no_rt.ruby_bases = vec!["東".to_string(), "京".to_string()];
        let mut spans_no_rt = Vec::new();
        ruby_no_rt.emit_spans(None, &anchor, &None, &mut spans_no_rt);
        assert_eq!(spans_no_rt.len(), 2);
        assert_eq!(spans_no_rt[0].anchor_id.as_deref(), Some("r1"));
        assert_eq!(spans_no_rt[0].ruby, None);
        assert_eq!(spans_no_rt[1].anchor_id, None);
        assert_eq!(spans_no_rt[1].ruby, None);

        // 3. First base is empty/whitespace: anchor attaches to the first non-empty emitted span
        let mut ruby_leading_empty = RubyState::new();
        ruby_leading_empty.start_ruby();
        ruby_leading_empty.on_start_tag(b"rb");
        ruby_leading_empty.handle_text("   ");
        ruby_leading_empty.on_end_tag(b"rb");
        ruby_leading_empty.on_start_tag(b"rb");
        ruby_leading_empty.handle_text("語");
        ruby_leading_empty.on_end_tag(b"rb");
        ruby_leading_empty.on_start_tag(b"rb");
        ruby_leading_empty.handle_text("彙");
        ruby_leading_empty.on_end_tag(b"rb");
        ruby_leading_empty.on_end_tag(b"ruby");
        let mut spans_leading = Vec::new();
        ruby_leading_empty.emit_spans(None, &anchor, &None, &mut spans_leading);
        assert_eq!(spans_leading.len(), 2);
        assert_eq!(spans_leading[0].text, "語");
        assert_eq!(spans_leading[0].anchor_id.as_deref(), Some("r1"));
        assert_eq!(spans_leading[1].text, "彙");
        assert_eq!(spans_leading[1].anchor_id, None);

        // Also verify direct empty first base in paired mode
        let mut ruby_direct_empty = RubyState::new();
        ruby_direct_empty.start_ruby();
        ruby_direct_empty.ruby_bases = vec!["".to_string(), "本".to_string(), "語".to_string()];
        ruby_direct_empty.ruby_rts = vec!["x".to_string(), "ほん".to_string(), "ご".to_string()];
        let mut spans_direct_empty = Vec::new();
        ruby_direct_empty.emit_spans(None, &anchor, &None, &mut spans_direct_empty);
        assert_eq!(spans_direct_empty.len(), 2);
        assert_eq!(spans_direct_empty[0].text, "本");
        assert_eq!(spans_direct_empty[0].anchor_id.as_deref(), Some("r1"));
        assert_eq!(spans_direct_empty[1].text, "語");
        assert_eq!(spans_direct_empty[1].anchor_id, None);
    }
}
