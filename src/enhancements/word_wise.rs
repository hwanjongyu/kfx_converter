//! Kindle Word Wise Database Builder
//!
//! Generates binary-compliant SQLite files (`LanguageLayer.<lang>.<asin>.kll`) for Amazon Kindle e-readers.

use rusqlite::{Connection, Result as SqlResult, params};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordWiseGloss {
    pub start: usize,
    pub end: Option<usize>,
    pub difficulty: u8,
    pub sense_id: u32,
    pub low_confidence: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WordWisePacingConfig {
    /// Maximum vocabulary difficulty level to retain: `1` (hardest/fewest hints) to `5` (easiest/most hints).
    pub max_difficulty_level: u8,
    /// Minimum physical character distance between consecutive gloss starts.
    pub min_distance: usize,
    /// Minimum character gap between the end of one glossed word and the start of the next.
    /// Enforced only when `min_distance > 0` and both neighbors have `word_len > 0`.
    pub min_word_gap: usize,
    /// Flat fallback maximum allowed gloss annotations within a single reading window
    /// when `max_glosses_per_window_by_tier` is `None`.
    pub max_glosses_per_window: usize,
    /// Optional cumulative per-tier window caps `[tier1, tier2, tier3, tier4, tier5]`.
    /// When `Some(caps)`, at every window of `window_size`, glosses with `difficulty <= tier`
    /// must not exceed `caps[tier - 1]` for all `tier in diff..=max_difficulty_level.min(5)`.
    pub max_glosses_per_window_by_tier: Option<[usize; 5]>,
    /// Size of the sliding reading window in UTF-16 code units (typically 1 Kindle page ~ 800 chars).
    pub window_size: usize,
    /// Number of initial characters to skip (covers, copyright, TOC frontmatter).
    pub frontmatter_skip_chars: usize,
    /// Maximum total annotations allowed per book.
    pub max_total_glosses: usize,
    /// Minimum UTF-16 character distance before the same `sense_id` may be glossed again (`0` disables).
    pub repeat_cooldown_chars: usize,
    /// Optional cap on how many times any single `sense_id` may be glossed per book.
    pub max_occurrences_per_sense: Option<usize>,
    /// Whether to skip gloss extraction on `Block::Heading` while preserving exact PID offsets.
    pub skip_headings: bool,
}

impl Default for WordWisePacingConfig {
    fn default() -> Self {
        Self {
            max_difficulty_level: 5,
            min_distance: 20,
            min_word_gap: 6,
            max_glosses_per_window: 14,
            max_glosses_per_window_by_tier: Some([2, 3, 5, 9, 14]),
            window_size: 800,
            frontmatter_skip_chars: 0,
            max_total_glosses: 25_000,
            repeat_cooldown_chars: 15_000,
            max_occurrences_per_sense: Some(3),
            skip_headings: true,
        }
    }
}

#[derive(Debug, Clone)]
struct RawCandidate {
    gloss: WordWiseGloss,
    word_len: usize,
}

#[derive(Clone)]
struct SelectedEntry {
    gloss: WordWiseGloss,
    word_len: usize,
}

fn exceeds_tier_window_quotas(
    selected: &BTreeMap<usize, SelectedEntry>,
    start: usize,
    difficulty: u8,
    max_tier: u8,
    window_size: usize,
    tier_caps: [usize; 5],
    window_buf: &mut Vec<(usize, u8)>,
) -> bool {
    let start_tier = difficulty.saturating_sub(1) as usize;
    let end_tier = max_tier as usize;
    let active_caps = &tier_caps[start_tier..end_tier];
    if active_caps.contains(&0) {
        return true;
    }
    if window_size == 0 {
        return false;
    }
    let window_start = start.saturating_sub(window_size);
    let window_end = start.saturating_add(window_size);
    window_buf.clear();
    let mut inserted = false;
    let mut min_cap = usize::MAX;
    for &cap in active_caps {
        if cap < min_cap {
            min_cap = cap;
        }
    }

    if end_tier - start_tier == 1 {
        // Single active tier (difficulty == max_tier): exact flat window count without tier buckets
        for (&pos, entry) in selected.range(window_start..=window_end) {
            if !inserted && start < pos {
                window_buf.push((start, 0));
                inserted = true;
            }
            window_buf.push((pos, entry.gloss.difficulty));
        }
        if !inserted {
            window_buf.push((start, 0));
        }
        if window_buf.len() <= min_cap {
            return false;
        }
        let quota = tier_caps[start_tier];
        let mut left = 0usize;
        for right in 0..window_buf.len() {
            let r_pos = window_buf[right].0;
            while r_pos.saturating_sub(window_buf[left].0) >= window_size {
                left += 1;
            }
            if right - left + 1 > quota {
                return true;
            }
        }
        return false;
    }

    let self_bucket = start_tier as u8;
    for (&pos, entry) in selected.range(window_start..=window_end) {
        if !inserted && start < pos {
            window_buf.push((start, self_bucket));
            inserted = true;
        }
        let bucket = (entry.gloss.difficulty.saturating_sub(1) as usize).max(start_tier) as u8;
        window_buf.push((pos, bucket));
    }
    if !inserted {
        window_buf.push((start, self_bucket));
    }
    if window_buf.len() <= min_cap {
        return false;
    }

    let mut counts = [0usize; 5];
    let mut left = 0usize;
    for right in 0..window_buf.len() {
        let (r_pos, r_bucket) = window_buf[right];
        counts[r_bucket as usize] += 1;
        while r_pos.saturating_sub(window_buf[left].0) >= window_size {
            counts[window_buf[left].1 as usize] -= 1;
            left += 1;
        }
        let mut cum = 0usize;
        for t in start_tier..end_tier {
            cum += counts[t];
            if cum > tier_caps[t] {
                return true;
            }
        }
    }
    false
}

fn exceeds_window_quota(
    selected: &BTreeMap<usize, SelectedEntry>,
    start: usize,
    window_size: usize,
    quota: usize,
    max_diff: Option<u8>,
    window_buf: &mut Vec<usize>,
) -> bool {
    if quota == 0 {
        return true;
    }
    if window_size == 0 {
        return false;
    }
    let window_start = start.saturating_sub(window_size);
    let window_end = start.saturating_add(window_size);
    window_buf.clear();
    let mut inserted = false;
    for (&pos, entry) in selected.range(window_start..=window_end) {
        if max_diff.is_some_and(|tier| entry.gloss.difficulty > tier) {
            continue;
        }
        if !inserted && start < pos {
            window_buf.push(start);
            inserted = true;
        }
        window_buf.push(pos);
    }
    if !inserted {
        window_buf.push(start);
    }

    let mut left = 0usize;
    for right in 0..window_buf.len() {
        while window_buf[right].saturating_sub(window_buf[left]) >= window_size {
            left += 1;
        }
        if right - left + 1 > quota {
            return true;
        }
    }
    false
}

pub struct WordWiseBuilder {
    pub asin: String,
    pub acr: String,
    pub target_language: String,
    pub source_language: String,
    pub book_revision: String,
    pub pacing: WordWisePacingConfig,
    glosses: BTreeMap<usize, WordWiseGloss>, // BTreeMap keeps glosses sorted by start position
    last_gloss_pos: Option<usize>,
    window_positions: Vec<usize>,
}

fn is_non_sentence_ending_dot_token(token: &str) -> bool {
    let trimmed = token.trim_matches(|c: char| c == '\'' || c == '’' || c == '-');
    if trimmed.is_empty() {
        return false;
    }
    let mut chars = trimmed.chars();
    if let (Some(c), None) = (chars.next(), chars.next())
        && c.is_uppercase()
    {
        return true;
    }
    const ABBREVS: &[&str] = &[
        "mr", "mrs", "ms", "dr", "st", "prof", "rev", "capt", "gen", "col", "sgt", "lt", "hon",
        "jr", "sr", "vs", "etc",
    ];
    ABBREVS
        .iter()
        .any(|&abbr| trimmed.eq_ignore_ascii_case(abbr))
}

impl WordWiseBuilder {
    fn normalize_lang(lang: &str) -> String {
        let primary = lang.trim().split(['-', '_']).next().unwrap_or("");
        if !primary.is_empty()
            && primary.len() <= 16
            && primary.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            primary.to_ascii_lowercase()
        } else {
            "en".to_string()
        }
    }

    pub fn new(
        asin: &str,
        acr: &str,
        target_language: &str,
        source_language: &str,
        book_revision: &str,
    ) -> Self {
        Self {
            asin: asin.to_string(),
            acr: acr.to_string(),
            target_language: Self::normalize_lang(target_language),
            source_language: Self::normalize_lang(source_language),
            book_revision: book_revision.to_string(),
            pacing: WordWisePacingConfig::default(),
            glosses: BTreeMap::new(),
            last_gloss_pos: None,
            window_positions: Vec::new(),
        }
    }

    /// Sets custom pacing and sliding-window limits for Word Wise generation.
    pub fn with_pacing(mut self, pacing: WordWisePacingConfig) -> Self {
        self.pacing = pacing;
        self
    }

    /// Returns canonical Kindle Word Wise filename convention.
    pub fn get_kll_filename(asin: &str, target_language: &str) -> String {
        format!(
            "LanguageLayer.{}.{}.kll",
            Self::normalize_lang(target_language),
            crate::storage::sanitize_asin(asin)
        )
    }

    /// Adds a gloss hint without pacing constraints (e.g. for testing).
    pub fn add_gloss(
        &mut self,
        start: usize,
        end: Option<usize>,
        difficulty: u8,
        sense_id: u32,
        low_confidence: bool,
    ) {
        let diff = difficulty.clamp(1, 5);
        self.glosses.insert(
            start,
            WordWiseGloss {
                start,
                end,
                difficulty: diff,
                sense_id,
                low_confidence,
            },
        );
    }

    /// Legacy monotonic flat-window helper that adds a gloss hint if pacing allows.
    ///
    /// Requires monotonically non-decreasing `start` positions and enforces flat
    /// `max_glosses_per_window` while ignoring `max_glosses_per_window_by_tier`,
    /// `min_word_gap`, `repeat_cooldown_chars`, and `max_occurrences_per_sense`.
    /// Production `generate_from_book` uses `filter_raw_candidates_priority_paced` instead.
    /// Returns true if accepted, false if throttled/skipped to protect Kindle OS memory limit.
    pub fn add_gloss_paced(
        &mut self,
        start: usize,
        end: Option<usize>,
        difficulty: u8,
        sense_id: u32,
        low_confidence: bool,
    ) -> bool {
        if difficulty < 1 || difficulty > self.pacing.max_difficulty_level {
            return false;
        }
        if start < self.pacing.frontmatter_skip_chars {
            return false;
        }
        if self.glosses.len() >= self.pacing.max_total_glosses {
            return false;
        }
        if let Some(last) = self.last_gloss_pos
            && start.saturating_sub(last) < self.pacing.min_distance
        {
            return false;
        }
        if self.pacing.max_glosses_per_window == 0 {
            return false;
        }
        if self.pacing.window_size > 0 {
            self.window_positions
                .retain(|&p| start.saturating_sub(p) < self.pacing.window_size);
            if self.window_positions.len() >= self.pacing.max_glosses_per_window {
                return false;
            }
        }

        self.add_gloss(start, end, difficulty, sense_id, low_confidence);
        self.last_gloss_pos = Some(start);
        if self.pacing.window_size > 0 {
            self.window_positions.push(start);
        }
        true
    }

    /// Number of gloss hints.
    pub fn gloss_count(&self) -> usize {
        self.glosses.len()
    }

    /// Applies difficulty-first priority pacing across candidate glosses.
    ///
    /// Ensures:
    /// 1. Higher-difficulty words (difficulty 1 > 2 > 3 > 4 > 5) are prioritized over easier words,
    ///    and first occurrences of each `sense_id` precede repetitions (`occ_idx ASC`).
    /// 2. Neighbor spacing respects `min_distance` (and `min_word_gap` when `min_distance > 0`).
    /// 3. In any `window_size`, cumulative tier caps (or `max_glosses_per_window`) are respected.
    /// 4. Per-sense cooldown/occurrence caps and book-wide fair boundary-tier sampling apply.
    pub fn filter_candidates_priority_paced(
        candidates: &[WordWiseGloss],
        pacing: &WordWisePacingConfig,
    ) -> Vec<WordWiseGloss> {
        let raw: Vec<RawCandidate> = candidates
            .iter()
            .cloned()
            .map(|gloss| RawCandidate { gloss, word_len: 0 })
            .collect();
        Self::filter_raw_candidates_priority_paced(&raw, pacing)
    }

    fn filter_raw_candidates_priority_paced(
        candidates: &[RawCandidate],
        pacing: &WordWisePacingConfig,
    ) -> Vec<WordWiseGloss> {
        if candidates.is_empty()
            || pacing.max_difficulty_level == 0
            || pacing.max_total_glosses == 0
            || pacing.max_occurrences_per_sense == Some(0)
        {
            return Vec::new();
        }

        let max_tier = pacing.max_difficulty_level.min(5);
        let zero_window_quota = match pacing.max_glosses_per_window_by_tier {
            Some(tiers) => tiers[..max_tier as usize].iter().all(|&q| q == 0),
            None => pacing.max_glosses_per_window == 0,
        };
        if zero_window_quota {
            return Vec::new();
        }

        let mut filtered: Vec<&RawCandidate> = candidates
            .iter()
            .filter(|c| {
                c.gloss.difficulty >= 1
                    && c.gloss.difficulty <= max_tier
                    && c.gloss.start >= pacing.frontmatter_skip_chars
            })
            .collect();
        if filtered.is_empty() {
            return Vec::new();
        }

        // Assign 0-based reading-order occurrence index per sense_id.
        filtered.sort_by_key(|c| c.gloss.start);
        let mut sense_seen: HashMap<u32, usize> = HashMap::new();
        let mut ranked: Vec<(usize, &RawCandidate)> = Vec::with_capacity(filtered.len());
        for cand in filtered {
            let count = sense_seen.entry(cand.gloss.sense_id).or_insert(0);
            let occ_idx = *count;
            *count += 1;
            ranked.push((occ_idx, cand));
        }

        // Sort by priority: (difficulty ASC, occ_idx ASC, start ASC).
        ranked.sort_by(|(occ_a, a), (occ_b, b)| {
            a.gloss
                .difficulty
                .cmp(&b.gloss.difficulty)
                .then_with(|| occ_a.cmp(occ_b))
                .then_with(|| a.gloss.start.cmp(&b.gloss.start))
        });

        let mut selected: BTreeMap<usize, SelectedEntry> = BTreeMap::new();
        let mut selected_by_sense: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut window_buf: Vec<usize> = Vec::new();
        let mut tier_window_buf: Vec<(usize, u8)> = Vec::new();

        for (_occ_idx, cand) in ranked {
            let start = cand.gloss.start;

            // Duplicate start guard
            if selected.contains_key(&start) {
                continue;
            }

            // Neighbor min_distance + min_word_gap checks
            if let Some((&prev_start, prev)) = selected.range(..start).next_back() {
                if start.saturating_sub(prev_start) < pacing.min_distance {
                    continue;
                }
                if pacing.min_distance > 0
                    && prev.word_len > 0
                    && cand.word_len > 0
                    && start.saturating_sub(prev_start.saturating_add(prev.word_len))
                        < pacing.min_word_gap
                {
                    continue;
                }
            }
            if let Some((&next_start, next)) = selected.range(start..).next() {
                if next_start.saturating_sub(start) < pacing.min_distance {
                    continue;
                }
                if pacing.min_distance > 0
                    && cand.word_len > 0
                    && next.word_len > 0
                    && next_start.saturating_sub(start.saturating_add(cand.word_len))
                        < pacing.min_word_gap
                {
                    continue;
                }
            }

            // Per-sense_id repetition & cooldown checks
            let sense_id = cand.gloss.sense_id;
            if let Some(starts) = selected_by_sense.get(&sense_id) {
                if pacing
                    .max_occurrences_per_sense
                    .is_some_and(|cap| starts.len() >= cap)
                {
                    continue;
                }
                if pacing.repeat_cooldown_chars > 0
                    && starts
                        .iter()
                        .any(|&pos| pos.abs_diff(start) < pacing.repeat_cooldown_chars)
                {
                    continue;
                }
            }

            // Cumulative tier sliding-window check (single-pass O(k) two-pointer sweep)
            let window_violated = if let Some(tier_caps) = pacing.max_glosses_per_window_by_tier {
                exceeds_tier_window_quotas(
                    &selected,
                    start,
                    cand.gloss.difficulty,
                    max_tier,
                    pacing.window_size,
                    tier_caps,
                    &mut tier_window_buf,
                )
            } else {
                exceeds_window_quota(
                    &selected,
                    start,
                    pacing.window_size,
                    pacing.max_glosses_per_window,
                    None,
                    &mut window_buf,
                )
            };
            if window_violated {
                continue;
            }

            selected.insert(
                start,
                SelectedEntry {
                    gloss: cand.gloss.clone(),
                    word_len: cand.word_len,
                },
            );
            selected_by_sense.entry(sense_id).or_default().push(start);
        }

        if selected.len() <= pacing.max_total_glosses {
            return selected.into_values().map(|e| e.gloss).collect();
        }

        // Book-wide fair boundary-tier pruning: retain 100% of harder tiers,
        // uniformly sample the boundary tier across the full book span.
        let mut buckets: [Vec<WordWiseGloss>; 5] = Default::default();
        for entry in selected.into_values() {
            let idx = (entry.gloss.difficulty.clamp(1, 5) - 1) as usize;
            buckets[idx].push(entry.gloss);
        }

        let mut retained = Vec::with_capacity(pacing.max_total_glosses);
        for bucket in buckets {
            if retained.len() + bucket.len() <= pacing.max_total_glosses {
                retained.extend(bucket);
            } else {
                let budget = pacing.max_total_glosses - retained.len();
                let n = bucket.len();
                for i in 0..budget {
                    let idx = ((i as u128 * n as u128) / budget as u128) as usize;
                    retained.push(bucket[idx].clone());
                }
                break;
            }
        }
        retained.sort_by_key(|g| g.start);
        retained
    }

    fn flush_scanned_word(
        word_str: &mut String,
        word_utf16_len: &mut usize,
        start_c: usize,
        token_sentence_start: bool,
        pid: usize,
        dict: &super::dictionary::LemmaDictionary,
        raw_candidates: &mut Vec<RawCandidate>,
    ) {
        let trimmed_word = word_str.trim_end_matches('-');
        let trimmed_utf16_len = *word_utf16_len - (word_str.len() - trimmed_word.len());
        if !trimmed_word.is_empty() {
            if trimmed_word.contains('-') {
                if let Some((difficulty, sense_id)) =
                    dict.lookup_with_context(trimmed_word, 3, token_sentence_start)
                {
                    raw_candidates.push(RawCandidate {
                        gloss: WordWiseGloss {
                            start: pid + start_c,
                            end: None,
                            difficulty,
                            sense_id,
                            low_confidence: false,
                        },
                        word_len: trimmed_utf16_len,
                    });
                } else {
                    let mut sub_offset_utf16 = 0usize;
                    for (part_idx, part) in trimmed_word.split('-').enumerate() {
                        let part_len = crate::ir::str_utf16_len(part);
                        if !part.is_empty() {
                            let part_sentence_start = (part_idx == 0) && token_sentence_start;
                            if let Some((difficulty, sense_id)) =
                                dict.lookup_with_context(part, 3, part_sentence_start)
                            {
                                raw_candidates.push(RawCandidate {
                                    gloss: WordWiseGloss {
                                        start: pid + start_c + sub_offset_utf16,
                                        end: None,
                                        difficulty,
                                        sense_id,
                                        low_confidence: false,
                                    },
                                    word_len: part_len,
                                });
                            }
                        }
                        sub_offset_utf16 += part_len + 1;
                    }
                }
            } else if let Some((difficulty, sense_id)) =
                dict.lookup_with_context(trimmed_word, 3, token_sentence_start)
            {
                raw_candidates.push(RawCandidate {
                    gloss: WordWiseGloss {
                        start: pid + start_c,
                        end: None,
                        difficulty,
                        sense_id,
                        low_confidence: false,
                    },
                    word_len: trimmed_utf16_len,
                });
            }
        }
        word_str.clear();
        *word_utf16_len = 0;
    }

    fn scan_text_for_glosses(
        text: &str,
        pid: &mut usize,
        dict: &super::dictionary::LemmaDictionary,
        raw_candidates: &mut Vec<RawCandidate>,
    ) {
        let mut word_char_start: Option<usize> = None;
        let mut word_str = String::new();
        let mut word_utf16_len = 0usize;
        let mut char_idx = 0usize;
        let mut at_sentence_start = true;
        let mut token_sentence_start = true;

        let mut chars = text.chars().peekable();
        while let Some(ch) = chars.next() {
            // Hard "--" separator: flush prior word, consume all consecutive '-', reset sentence start
            if ch == '-' && chars.peek() == Some(&'-') {
                if let Some(start_c) = word_char_start.take() {
                    Self::flush_scanned_word(
                        &mut word_str,
                        &mut word_utf16_len,
                        start_c,
                        token_sentence_start,
                        *pid,
                        dict,
                        raw_candidates,
                    );
                }
                char_idx += ch.len_utf16();
                while chars.peek() == Some(&'-') {
                    let dash = chars.next().unwrap();
                    char_idx += dash.len_utf16();
                }
                at_sentence_start = false;
                continue;
            }

            let is_intra_word_punct = word_char_start.is_some()
                && (ch == '\'' || ch == '’' || ch == '-')
                && chars.peek().is_some_and(|next| next.is_alphabetic());
            let is_word_char = ch.is_alphabetic() || is_intra_word_punct;

            if is_word_char {
                if word_char_start.is_none() {
                    word_char_start = Some(char_idx);
                    token_sentence_start = at_sentence_start;
                }
                word_str.push(ch);
                word_utf16_len += ch.len_utf16();
            } else {
                let keep_mid_sentence = ch == '.'
                    && word_char_start.is_some()
                    && is_non_sentence_ending_dot_token(&word_str);
                if let Some(start_c) = word_char_start.take() {
                    Self::flush_scanned_word(
                        &mut word_str,
                        &mut word_utf16_len,
                        start_c,
                        token_sentence_start,
                        *pid,
                        dict,
                        raw_candidates,
                    );
                    at_sentence_start = false;
                }
                match ch {
                    '.' => {
                        if !keep_mid_sentence {
                            at_sentence_start = true;
                        }
                    }
                    '!' | '?' | '…' | '\n' => at_sentence_start = true,
                    ' ' | '\t' | '\r' | '"' | '\'' | '“' | '”' | '‘' | '’' | '(' | ')' | '['
                    | ']' => {}
                    _ => at_sentence_start = false,
                }
            }
            char_idx += ch.len_utf16();
        }

        if let Some(start_c) = word_char_start.take() {
            Self::flush_scanned_word(
                &mut word_str,
                &mut word_utf16_len,
                start_c,
                token_sentence_start,
                *pid,
                dict,
                raw_candidates,
            );
        }

        let block_len = char_idx.max(1);
        *pid += block_len;
    }

    /// Extracts tokens and populates Word Wise glosses directly from a BookIR document
    /// using the provided dictionary.
    pub fn generate_from_book_with_dictionary(
        &mut self,
        book: &crate::ir::BookIR,
        dict: &super::dictionary::LemmaDictionary,
    ) -> usize {
        let initial_count = self.glosses.len();
        let sections = book.sections_with_cover();

        let mut pid = 0usize;
        let mut raw_candidates: Vec<RawCandidate> = Vec::new();

        for (idx, section) in sections.iter().enumerate() {
            // Section root element occupies 1 PID position in Yellowjacket position_id_map ($265)
            pid += 1;

            let is_cover = section.is_cover_section(idx);

            if section.blocks.is_empty() {
                if !is_cover {
                    pid += 1; // Fallback empty text block placeholder
                }
                continue;
            }

            for block in &section.blocks {
                match block {
                    crate::ir::Block::Image { resource_id, .. } => {
                        let has_res = book.resolve_resource_key(resource_id).is_some();
                        pid += block.yellowjacket_pid_len(has_res);
                    }
                    crate::ir::Block::Heading { spans, .. } if self.pacing.skip_headings => {
                        let len: usize = spans
                            .iter()
                            .map(|s| crate::ir::str_utf16_len(&s.text))
                            .sum();
                        pid += len.max(1);
                    }
                    crate::ir::Block::List { .. } if block.contains_image() => {
                        let mut stack = vec![block];
                        let mut text_buf = String::new();
                        let mut need_sep = false;
                        while let Some(current) = stack.pop() {
                            match current {
                                crate::ir::Block::List { items, .. } => {
                                    for item in items.iter().rev() {
                                        for child in item.iter().rev() {
                                            stack.push(child);
                                        }
                                    }
                                }
                                crate::ir::Block::Image { resource_id, .. } => {
                                    if !text_buf.is_empty() {
                                        Self::scan_text_for_glosses(
                                            &text_buf,
                                            &mut pid,
                                            dict,
                                            &mut raw_candidates,
                                        );
                                        text_buf.clear();
                                    }
                                    need_sep = false;
                                    let has_res = book.resolve_resource_key(resource_id).is_some();
                                    pid += current.yellowjacket_pid_len(has_res);
                                }
                                other => {
                                    let piece = other.plain_text();
                                    if !piece.is_empty() {
                                        if need_sep {
                                            text_buf.push('\n');
                                        }
                                        text_buf.push_str(&piece);
                                        need_sep = true;
                                    }
                                }
                            }
                        }
                        if !text_buf.is_empty() {
                            Self::scan_text_for_glosses(
                                &text_buf,
                                &mut pid,
                                dict,
                                &mut raw_candidates,
                            );
                        }
                    }
                    _ => {
                        let text = block.plain_text();
                        Self::scan_text_for_glosses(&text, &mut pid, dict, &mut raw_candidates);
                    }
                }
            }
        }

        let prioritized = Self::filter_raw_candidates_priority_paced(&raw_candidates, &self.pacing);
        for gloss in prioritized {
            self.add_gloss(
                gloss.start,
                gloss.end,
                gloss.difficulty,
                gloss.sense_id,
                gloss.low_confidence,
            );
        }

        self.glosses.len() - initial_count
    }

    /// Extracts tokens and populates Word Wise glosses directly from a BookIR document.
    ///
    /// Delegates to [`Self::generate_from_book_with_dictionary`] with an empty dictionary so
    /// no proprietary vocabulary is embedded in the library.
    pub fn generate_from_book(&mut self, book: &crate::ir::BookIR) -> usize {
        self.generate_from_book_with_dictionary(book, &super::dictionary::LemmaDictionary::empty())
    }

    /// Writes the Word Wise `.kll` SQLite database atomically to disk.
    /// Uses a temporary file in the target directory and renames to prevent partial/corrupted
    /// writes that trigger Kindle OS `.bad_file` blacklisting.
    pub fn write_to_file<P: AsRef<Path>>(&self, path: P) -> SqlResult<()> {
        let path = path.as_ref();
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));

        let map_io = |e: std::io::Error| rusqlite::Error::ToSqlConversionFailure(Box::new(e));
        crate::storage::reject_symlink_parent(parent).map_err(map_io)?;
        crate::storage::reject_symlink_path(path).map_err(map_io)?;

        let tmp_file = tempfile::Builder::new()
            .prefix(".kfx_tmp.")
            .suffix(".kll.part")
            .tempfile_in(parent)
            .map_err(map_io)?;
        {
            let mut conn = Connection::open(tmp_file.path())?;
            self.populate_connection(&mut conn)?;
        }

        crate::storage::prepare_writable_non_symlink(path).map_err(map_io)?;
        crate::storage::reject_symlink_path(path).map_err(map_io)?;
        tmp_file.persist(path).map_err(|e| map_io(e.error))?;
        Ok(())
    }

    /// Serializes the Word Wise `.kll` SQLite database directly into an in-memory byte vector.
    pub fn to_bytes(&self) -> SqlResult<Vec<u8>> {
        let mut conn = Connection::open_in_memory()?;
        self.populate_connection(&mut conn)?;
        let data = conn.serialize(rusqlite::MAIN_DB)?;
        let mut bytes = data.to_vec();
        Self::normalize_sqlite_header(&mut bytes)?;
        Ok(bytes)
    }

    /// Stamps missing big-endian SQLite 3 header fields (`change_counter`, `version_valid_for`,
    /// `sqlite_version`) that `conn.serialize()` leaves zeroed in in-memory databases.
    fn normalize_sqlite_header(bytes: &mut [u8]) -> SqlResult<()> {
        const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
        if bytes.len() < 100 || &bytes[..16] != SQLITE_MAGIC {
            return Err(rusqlite::Error::ToSqlConversionFailure(
                std::io::Error::new(
                    std::io::ErrorKind::InvalidData,
                    "Serialized SQLite buffer missing valid 100-byte SQLite 3 header",
                )
                .into(),
            ));
        }

        let mut change_counter = u32::from_be_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
        if change_counter == 0 {
            change_counter = 1;
            bytes[24..28].copy_from_slice(&change_counter.to_be_bytes());
        }

        let version_valid_for = u32::from_be_bytes([bytes[92], bytes[93], bytes[94], bytes[95]]);
        if version_valid_for == 0 {
            bytes[92..96].copy_from_slice(&change_counter.max(1).to_be_bytes());
        }

        let sqlite_version = u32::from_be_bytes([bytes[96], bytes[97], bytes[98], bytes[99]]);
        if sqlite_version == 0 {
            let ver = u32::try_from(rusqlite::version_number())
                .ok()
                .filter(|&v| v > 0)
                .ok_or_else(|| {
                    rusqlite::Error::ToSqlConversionFailure(
                        std::io::Error::new(
                            std::io::ErrorKind::InvalidData,
                            "Invalid rusqlite::version_number() <= 0",
                        )
                        .into(),
                    )
                })?;
            bytes[96..100].copy_from_slice(&ver.to_be_bytes());
        }

        Ok(())
    }

    /// Populates tables and metadata into a SQLite connection.
    pub fn populate_connection(&self, conn: &mut Connection) -> SqlResult<()> {
        // Optimize PRAGMAs for Kindle OS eMMC flash memory, write amplification mitigation,
        // and crash resilience against corrupt .bad_file generation.
        conn.execute_batch(
            "PRAGMA page_size = 4096;
             PRAGMA journal_mode = MEMORY;
             PRAGMA synchronous = NORMAL;
             PRAGMA temp_store = MEMORY;

             CREATE TABLE IF NOT EXISTS metadata (
                 key TEXT,
                 value TEXT
             );

             CREATE TABLE IF NOT EXISTS glosses (
                 start INTEGER PRIMARY KEY,
                 end INTEGER,
                 difficulty INTEGER,
                 sense_id INTEGER,
                 low_confidence BOOLEAN
             );
             CREATE INDEX IF NOT EXISTS idx_glosses_diff_start ON glosses (difficulty, start);",
        )?;

        let tx = conn.transaction()?;

        tx.execute("DELETE FROM metadata", [])?;
        tx.execute("DELETE FROM glosses", [])?;

        // 1. Insert metadata rows
        let en_dict_id = format!("kll.{}.{}", self.source_language, self.target_language);
        let metadata_rows = [
            ("acr", self.acr.as_str()),
            ("targetLanguages", self.target_language.as_str()),
            ("sidecarRevision", "9"),
            ("bookRevision", self.book_revision.as_str()),
            ("sourceLanguage", self.source_language.as_str()),
            ("enDictionaryVersion", "2016-09-14"),
            ("enDictionaryRevision", "57"),
            ("enDictionaryId", en_dict_id.as_str()),
            ("sidecarFormat", "1.0"),
        ];

        {
            let mut stmt = tx.prepare("INSERT INTO metadata (key, value) VALUES (?1, ?2)")?;
            for (k, v) in &metadata_rows {
                stmt.execute(params![k, v])?;
            }
        }

        // 2. Insert sorted glosses
        {
            let mut stmt = tx.prepare(
                "INSERT INTO glosses (start, end, difficulty, sense_id, low_confidence)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?;
            for g in self.glosses.values() {
                stmt.execute(params![
                    g.start as i64,
                    g.end.map(|e| e as i64),
                    g.difficulty as i32,
                    g.sense_id as i64,
                    if g.low_confidence { 1 } else { 0 },
                ])?;
            }
        }

        tx.commit()?;
        Ok(())
    }
}

#[cfg(test)]
#[path = "word_wise_tests.rs"]
mod tests;
