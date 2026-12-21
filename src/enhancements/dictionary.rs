//! Kindle Word Wise Dictionary & Morphological Lookup Engine
//!
//! Provides a clean-room, dynamically loaded `(lemma -> (difficulty, sense_id))` dictionary
//! backed by a user-supplied `WWK1` cache or read-only Kindle `.klld` database, paired with
//! guarded English morphological stemming and acronym/proper-noun suppression rules.

use super::klld_extractor;
use crate::sync::KindleSync;
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use thiserror::Error;

pub const WWK1_MAGIC: &[u8; 4] = b"WWK1";
const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";
pub const MAX_DICTIONARY_FILE_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB

#[derive(Debug, Error)]
pub enum DictionaryError {
    #[error("I/O error accessing dictionary '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Invalid WWK1 dictionary format: {0}")]
    InvalidFormat(String),
    #[error("Truncated WWK1 dictionary data: {0}")]
    Truncated(String),
    #[error("Invalid UTF-8 lemma in dictionary: {0}")]
    InvalidUtf8(String),
    #[error("SQLite/KLLD extraction error: {0}")]
    Sqlite(String),
    #[error("Refusing unsafe symlink path: {0}")]
    UnsafePath(PathBuf),
    #[error("Dictionary file exceeds size limit ({size} bytes > {limit} bytes): {path}")]
    TooLarge {
        path: PathBuf,
        size: u64,
        limit: u64,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DictionarySource {
    Explicit,
    EnvVar,
    Cache,
    KindleAutoExtracted,
}

#[derive(Debug, Clone)]
pub struct LoadedDictionary {
    pub dict: LemmaDictionary,
    pub source: DictionarySource,
    pub path: PathBuf,
}

pub const ENGLISH_STOPWORDS: &[&str] = &[
    "a",
    "about",
    "above",
    "after",
    "again",
    "against",
    "all",
    "am",
    "an",
    "and",
    "any",
    "are",
    "aren't",
    "as",
    "at",
    "be",
    "because",
    "been",
    "before",
    "being",
    "below",
    "between",
    "both",
    "but",
    "by",
    "can",
    "can't",
    "cannot",
    "could",
    "couldn't",
    "did",
    "didn't",
    "do",
    "does",
    "doesn't",
    "doing",
    "don't",
    "down",
    "during",
    "each",
    "few",
    "for",
    "from",
    "further",
    "had",
    "hadn't",
    "has",
    "hasn't",
    "have",
    "haven't",
    "having",
    "he",
    "he'd",
    "he'll",
    "he's",
    "her",
    "here",
    "here's",
    "hers",
    "herself",
    "him",
    "himself",
    "his",
    "how",
    "how's",
    "i",
    "i'd",
    "i'll",
    "i'm",
    "i've",
    "if",
    "in",
    "into",
    "is",
    "isn't",
    "it",
    "it's",
    "its",
    "itself",
    "let's",
    "me",
    "more",
    "most",
    "mustn't",
    "my",
    "myself",
    "no",
    "nor",
    "not",
    "of",
    "off",
    "on",
    "once",
    "only",
    "or",
    "other",
    "ought",
    "our",
    "ours",
    "ourselves",
    "out",
    "over",
    "own",
    "same",
    "shan't",
    "she",
    "she'd",
    "she'll",
    "she's",
    "should",
    "shouldn't",
    "so",
    "some",
    "such",
    "than",
    "that",
    "that's",
    "the",
    "their",
    "theirs",
    "them",
    "themselves",
    "then",
    "there",
    "there's",
    "these",
    "they",
    "they'd",
    "they'll",
    "they're",
    "they've",
    "this",
    "those",
    "through",
    "to",
    "too",
    "under",
    "until",
    "up",
    "very",
    "was",
    "wasn't",
    "we",
    "we'd",
    "we'll",
    "we're",
    "we've",
    "were",
    "weren't",
    "what",
    "what's",
    "when",
    "when's",
    "where",
    "where's",
    "which",
    "while",
    "who",
    "who's",
    "whom",
    "why",
    "why's",
    "with",
    "won't",
    "would",
    "wouldn't",
    "you",
    "you'd",
    "you'll",
    "you're",
    "you've",
    "your",
    "yours",
    "yourself",
    "yourselves",
];

/// High-frequency A1/A2 English base lemmas intentionally absent from (or unglossed in)
/// user-supplied Word Wise dictionaries. Checked only when direct lookup misses so loaded
/// dictionary entries are never masked.
pub const COMMON_ENGLISH_LEMMAS: &[&str] = &[
    "aid", "angry", "apply", "ask", "back", "bell", "bit", "box", "break", "bring", "build",
    "busy", "buy", "call", "car", "care", "carry", "cast", "change", "clean", "close", "come",
    "cook", "copy", "cross", "cry", "cut", "dance", "dirty", "discuss", "do", "drink", "drive",
    "dry", "easy", "eat", "end", "fade", "fall", "feel", "fill", "final", "find", "fly", "follow",
    "fry", "funny", "get", "give", "go", "grade", "happy", "hat", "hear", "heavy", "help", "hit",
    "hold", "hop", "hope", "hurry", "improve", "jump", "keep", "kick", "kill", "know", "lack",
    "laugh", "learn", "leave", "lie", "like", "live", "lock", "look", "lose", "lot", "love",
    "lucky", "make", "marry", "mass", "meet", "morning", "move", "need", "open", "pack", "pass",
    "pay", "pen", "phone", "pick", "plate", "play", "point", "pole", "pretty", "prime", "pull",
    "push", "put", "read", "ready", "rent", "reply", "ride", "rock", "roll", "rope", "run", "sack",
    "say", "scare", "see", "seem", "sell", "send", "set", "shade", "shine", "shop", "show", "sing",
    "sit", "slave", "sleep", "slope", "smile", "son", "spare", "stage", "stand", "start", "state",
    "stay", "step", "stop", "study", "suit", "supply", "swim", "take", "talk", "teach", "tell",
    "think", "trade", "try", "turn", "ugly", "use", "wait", "walk", "want", "wash", "wear", "win",
    "work", "worry", "write",
];

/// Short ambiguous acronyms that must only match when written in all-uppercase
/// (e.g., `"LED"`, `"LED's"`, `"APR"`).
pub const CASE_SENSITIVE_ACRONYMS: &[&str] = &[
    "abc", "abs", "api", "apr", "asap", "atm", "bbc", "bbq", "ceo", "cfo", "cli", "cpu", "cto",
    "diy", "dna", "dns", "dvd", "faq", "fbi", "fyi", "gdp", "gnp", "gps", "gpu", "gui", "hiv",
    "html", "http", "ibm", "icu", "ide", "ios", "irs", "isp", "json", "lan", "lcd", "led", "mba",
    "mph", "nasa", "nato", "pdf", "phd", "psi", "rna", "rom", "rpm", "sdk", "sim", "sms", "sql",
    "ssh", "ssl", "tls", "url", "usa", "usb", "vhs", "vip", "vpn", "xml",
];

static STOPWORDS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
static COMMON_LEMMAS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
static ACRONYMS_SET: OnceLock<HashSet<&'static str>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StemOutcome {
    Found((u8, u32)),
    CommonStop,
    Miss,
}

fn is_all_upper(s: &str) -> bool {
    let mut has_alpha = false;
    for c in s.chars() {
        if c.is_alphabetic() {
            has_alpha = true;
            if !c.is_ascii_uppercase() {
                return false;
            }
        }
    }
    has_alpha
}

fn is_title_case(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_uppercase() && chars.any(|c| c.is_lowercase())
}

fn is_plural_all_upper(s: &str) -> bool {
    let Some(prefix) = s.strip_suffix('s') else {
        return false;
    };
    prefix.chars().filter(|c| c.is_ascii_uppercase()).count() >= 2 && is_all_upper(prefix)
}

fn is_ascii_vowel(b: u8) -> bool {
    matches!(b, b'a' | b'e' | b'i' | b'o' | b'u')
}

/// Returns `true` when `s` ends in a single ASCII vowel (`a,e,i,o,u`) followed by
/// a single ASCII consonant excluding `w, x, y` (preceded by a non-vowel or start of string).
fn ends_in_single_vowel_consonant(s: &str) -> bool {
    let bytes = s.as_bytes();
    let len = bytes.len();
    if len < 2 {
        return false;
    }
    let last = bytes[len - 1];
    let prev = bytes[len - 2];
    if !last.is_ascii_alphabetic() || is_ascii_vowel(last) || matches!(last, b'w' | b'x' | b'y') {
        return false;
    }
    if !is_ascii_vowel(prev) {
        return false;
    }
    len == 2 || !is_ascii_vowel(bytes[len - 3])
}

fn init_static_sets() -> (
    &'static HashSet<&'static str>,
    &'static HashSet<&'static str>,
    &'static HashSet<&'static str>,
) {
    let stopwords = STOPWORDS_SET.get_or_init(|| ENGLISH_STOPWORDS.iter().copied().collect());
    let common_lemmas =
        COMMON_LEMMAS_SET.get_or_init(|| COMMON_ENGLISH_LEMMAS.iter().copied().collect());
    let acronyms = ACRONYMS_SET.get_or_init(|| CASE_SENSITIVE_ACRONYMS.iter().copied().collect());
    (stopwords, common_lemmas, acronyms)
}

fn cache_recovery_err(err: DictionaryError, cache_path: &Path) -> DictionaryError {
    let hint = format!(
        " (run 'kfx-conv --import-klld <path/to/kll.en.en.klld>' or remove '{}')",
        cache_path.display()
    );
    match err {
        DictionaryError::InvalidFormat(msg) => {
            DictionaryError::InvalidFormat(format!("{msg}{hint}"))
        }
        DictionaryError::Truncated(msg) => DictionaryError::Truncated(format!("{msg}{hint}")),
        DictionaryError::InvalidUtf8(msg) => DictionaryError::InvalidUtf8(format!("{msg}{hint}")),
        DictionaryError::Sqlite(msg) => DictionaryError::Sqlite(format!("{msg}{hint}")),
        other => other,
    }
}

fn io_err(path: &Path, source: std::io::Error) -> DictionaryError {
    DictionaryError::Io {
        path: path.to_path_buf(),
        source,
    }
}

#[derive(Debug, Clone)]
pub struct LemmaDictionary {
    entries: Arc<HashMap<String, (u8, u32)>>,
}

impl LemmaDictionary {
    /// Returns an empty dictionary with zero entries.
    pub fn empty() -> Self {
        Self {
            entries: Arc::new(HashMap::new()),
        }
    }

    /// Side-effect-free constructor returning an empty dictionary after initializing static sets.
    pub fn new() -> Self {
        let _ = init_static_sets();
        Self::empty()
    }

    /// Constructs a dictionary from an iterator of `(lemma, difficulty, sense_id)` tuples.
    ///
    /// - Lowercases lemma keys.
    /// - Skips empty keys, keys longer than 255 UTF-8 bytes, and difficulties outside `1..=5`.
    /// - Uses first-entry-wins deduplication for deterministic output.
    pub fn from_entries<I, S>(iter: I) -> Self
    where
        I: IntoIterator<Item = (S, u8, u32)>,
        S: AsRef<str>,
    {
        let mut map = HashMap::new();
        for (lemma, diff, sense_id) in iter {
            if !(1..=5).contains(&diff) {
                continue;
            }
            let key = lemma.as_ref().to_lowercase();
            if key.is_empty() || key.len() > 255 {
                continue;
            }
            map.entry(key).or_insert((diff, sense_id));
        }
        Self {
            entries: Arc::new(map),
        }
    }

    /// Parses and strictly validates a `WWK1` binary dictionary buffer.
    pub fn from_wwk1_bytes(bytes: &[u8]) -> Result<Self, DictionaryError> {
        if bytes.len() < 8 {
            return Err(DictionaryError::Truncated(format!(
                "expected at least 8-byte header, got {} bytes",
                bytes.len()
            )));
        }
        if &bytes[0..4] != WWK1_MAGIC {
            return Err(DictionaryError::InvalidFormat(
                "missing 'WWK1' magic header".to_string(),
            ));
        }
        let count_bytes: [u8; 4] = bytes[4..8]
            .try_into()
            .map_err(|_| DictionaryError::Truncated("missing entry count".to_string()))?;
        let count = u32::from_le_bytes(count_bytes) as usize;
        let max_possible = (bytes.len() - 8) / 6;
        if count > max_possible {
            return Err(DictionaryError::InvalidFormat(format!(
                "declared entry count {count} exceeds maximum possible {max_possible} for {} bytes",
                bytes.len()
            )));
        }

        let mut map = HashMap::with_capacity(count);
        let mut offset = 8usize;
        for idx in 0..count {
            if offset >= bytes.len() {
                return Err(DictionaryError::Truncated(format!(
                    "unexpected EOF reading lemma length at entry {idx}"
                )));
            }
            let len = bytes[offset] as usize;
            offset += 1;
            if len == 0 {
                return Err(DictionaryError::InvalidFormat(format!(
                    "empty lemma at entry {idx}"
                )));
            }
            if bytes.len() - offset < len + 5 {
                return Err(DictionaryError::Truncated(format!(
                    "entry {idx} claims {len} lemma bytes + 5 tail bytes, only {} remaining",
                    bytes.len() - offset
                )));
            }
            let lemma = std::str::from_utf8(&bytes[offset..offset + len])
                .map_err(|e| DictionaryError::InvalidUtf8(format!("entry {idx}: {e}")))?;
            offset += len;
            let diff = bytes[offset];
            offset += 1;
            if !(1..=5).contains(&diff) {
                return Err(DictionaryError::InvalidFormat(format!(
                    "entry {idx} ('{lemma}') has invalid difficulty {diff}; expected 1..=5"
                )));
            }
            let sense_bytes: [u8; 4] = bytes[offset..offset + 4]
                .try_into()
                .map_err(|_| DictionaryError::Truncated(format!("entry {idx} missing sense_id")))?;
            let sense_id = u32::from_le_bytes(sense_bytes);
            offset += 4;
            let lower = lemma.to_lowercase();
            if map.contains_key(&lower) {
                return Err(DictionaryError::InvalidFormat(format!(
                    "entry {idx} ('{lemma}') collides with existing lowercase key '{lower}'"
                )));
            }
            map.insert(lower, (diff, sense_id));
        }

        if offset != bytes.len() {
            return Err(DictionaryError::InvalidFormat(format!(
                "unexpected trailing bytes: consumed {offset} of {} bytes",
                bytes.len()
            )));
        }

        Ok(Self {
            entries: Arc::new(map),
        })
    }

    /// Serializes this dictionary to deterministic `WWK1` binary format (sorted by lemma bytes).
    pub fn to_wwk1_bytes(&self) -> Vec<u8> {
        let mut sorted: Vec<(&str, &(u8, u32))> = self
            .entries
            .iter()
            .filter(|(k, _)| !k.is_empty() && k.len() <= 255)
            .map(|(k, v)| (k.as_str(), v))
            .collect();
        sorted.sort_unstable_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));

        let mut out = Vec::with_capacity(8 + sorted.len() * 14);
        out.extend_from_slice(WWK1_MAGIC);
        out.extend_from_slice(&(sorted.len() as u32).to_le_bytes());
        for (lemma, &(diff, sense_id)) in sorted {
            out.push(lemma.len() as u8);
            out.extend_from_slice(lemma.as_bytes());
            out.push(diff);
            out.extend_from_slice(&sense_id.to_le_bytes());
        }
        out
    }

    /// Loads a dictionary from either a `WWK1` cache file or a SQLite `.klld` database.
    ///
    /// Reading a `.klld` file extracts clean-room lemma metadata strictly read-only into memory
    /// without mutating the local cache.
    pub fn load_from_file(path: &Path) -> Result<Self, DictionaryError> {
        let meta = std::fs::metadata(path).map_err(|e| io_err(path, e))?;
        if !meta.is_file() {
            return Err(DictionaryError::InvalidFormat(format!(
                "dictionary path '{}' is not a regular file",
                path.display()
            )));
        }
        if meta.len() > MAX_DICTIONARY_FILE_BYTES {
            return Err(DictionaryError::TooLarge {
                path: path.to_path_buf(),
                size: meta.len(),
                limit: MAX_DICTIONARY_FILE_BYTES,
            });
        }

        let mut file = std::fs::File::open(path).map_err(|e| io_err(path, e))?;
        let mut header = [0u8; 16];
        let mut header_len = 0usize;
        while header_len < header.len() {
            let n = file
                .read(&mut header[header_len..])
                .map_err(|e| io_err(path, e))?;
            if n == 0 {
                break;
            }
            header_len += n;
        }
        let sniff = &header[..header_len];

        if sniff.len() >= WWK1_MAGIC.len() && &sniff[..WWK1_MAGIC.len()] == WWK1_MAGIC {
            let mut bytes = Vec::with_capacity(meta.len() as usize);
            bytes.extend_from_slice(sniff);
            let remaining_limit = MAX_DICTIONARY_FILE_BYTES.saturating_sub(sniff.len() as u64) + 1;
            file.take(remaining_limit)
                .read_to_end(&mut bytes)
                .map_err(|e| io_err(path, e))?;
            if bytes.len() as u64 > MAX_DICTIONARY_FILE_BYTES {
                return Err(DictionaryError::TooLarge {
                    path: path.to_path_buf(),
                    size: bytes.len() as u64,
                    limit: MAX_DICTIONARY_FILE_BYTES,
                });
            }
            return Self::from_wwk1_bytes(&bytes);
        }

        if sniff.len() == SQLITE_MAGIC.len() && sniff == SQLITE_MAGIC {
            drop(file);
            return klld_extractor::extract_klld_entries(path);
        }

        Err(DictionaryError::InvalidFormat(format!(
            "unrecognized dictionary format in '{}' (expected WWK1 or SQLite .klld)",
            path.display()
        )))
    }

    /// Returns the default OS-standard local `WWK1` cache path.
    pub fn default_cache_path() -> PathBuf {
        crate::pipeline::default_data_dir().join("wordwise_dict.wwk1")
    }

    /// Resolves a Word Wise dictionary following strict precedence:
    /// explicit path -> `KFX_WORDWISE_DICT` env var -> local `WWK1` cache -> Kindle `.klld` auto-extract.
    pub fn resolve(
        explicit_path: Option<&Path>,
        kindle_root: Option<&Path>,
    ) -> Result<Option<LoadedDictionary>, DictionaryError> {
        let env_path = std::env::var_os("KFX_WORDWISE_DICT")
            .filter(|v| !v.to_string_lossy().trim().is_empty())
            .map(PathBuf::from);
        let cache_path = Self::default_cache_path();
        Self::resolve_with_cache_and_env(
            explicit_path,
            env_path.as_deref(),
            &cache_path,
            kindle_root,
            true,
        )
    }

    /// Testable resolver accepting explicit env, cache path, Kindle root, and probe toggle.
    pub fn resolve_with_cache_and_env(
        explicit_path: Option<&Path>,
        env_path: Option<&Path>,
        cache_path: &Path,
        kindle_root: Option<&Path>,
        allow_device_probe: bool,
    ) -> Result<Option<LoadedDictionary>, DictionaryError> {
        // 1. Explicit path (--word-wise-dict)
        if let Some(path) = explicit_path {
            let dict = Self::load_from_file(path)?;
            return Ok(Some(LoadedDictionary {
                dict,
                source: DictionarySource::Explicit,
                path: path.to_path_buf(),
            }));
        }

        // 2. Environment variable (KFX_WORDWISE_DICT)
        if let Some(path) = env_path {
            let dict = Self::load_from_file(path)?;
            return Ok(Some(LoadedDictionary {
                dict,
                source: DictionarySource::EnvVar,
                path: path.to_path_buf(),
            }));
        }

        // 3. Local cache (refuse symlink ancestors and symlink leaf)
        crate::storage::reject_symlink_ancestors_chain(cache_path).map_err(|e| {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                DictionaryError::UnsafePath(cache_path.to_path_buf())
            } else {
                io_err(cache_path, e)
            }
        })?;
        match std::fs::symlink_metadata(cache_path) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    return Err(DictionaryError::UnsafePath(cache_path.to_path_buf()));
                }
                let dict = Self::load_from_file(cache_path)
                    .map_err(|e| cache_recovery_err(e, cache_path))?;
                return Ok(Some(LoadedDictionary {
                    dict,
                    source: DictionarySource::Cache,
                    path: cache_path.to_path_buf(),
                }));
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(io_err(cache_path, e)),
        }

        // 4. Connected Kindle auto-extraction into local cache
        let detected_root = match kindle_root {
            Some(r) => Some(r.to_path_buf()),
            None if allow_device_probe => KindleSync::detect_kindle_root(),
            None => None,
        };
        if let Some(root) = detected_root
            && let Some(klld_path) = klld_extractor::find_kindle_klld(&root)
        {
            crate::storage::reject_symlink_ancestors_under(&root, &klld_path).map_err(|e| {
                if e.kind() == std::io::ErrorKind::PermissionDenied {
                    DictionaryError::UnsafePath(klld_path.clone())
                } else {
                    io_err(&klld_path, e)
                }
            })?;
            match std::fs::symlink_metadata(&klld_path) {
                Ok(meta) if meta.file_type().is_symlink() => {
                    return Err(DictionaryError::UnsafePath(klld_path));
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
                Err(e) => return Err(io_err(&klld_path, e)),
            }

            klld_extractor::import_klld_to_cache(&klld_path, cache_path)?;
            let dict = Self::load_from_file(cache_path)?;
            return Ok(Some(LoadedDictionary {
                dict,
                source: DictionarySource::KindleAutoExtracted,
                path: cache_path.to_path_buf(),
            }));
        }

        // 5. No dictionary available
        Ok(None)
    }

    /// Returns the total number of distinct lemmas loaded in the dictionary.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns whether the dictionary contains no entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Looks up a word candidate with sentence-position context.
    ///
    /// - Enforces all-uppercase matching for ambiguous acronyms (`CASE_SENSITIVE_ACRONYMS`).
    /// - Suppresses mid-sentence Title-Case proper nouns (`!at_sentence_start && is_title_case`).
    /// - Never lets `COMMON_ENGLISH_LEMMAS` mask entries present in the loaded dictionary.
    /// - Applies suffix-specific English orthography stemming rules with `CommonStop` short-circuiting.
    pub fn lookup_with_context(
        &self,
        word: &str,
        min_word_len: usize,
        at_sentence_start: bool,
    ) -> Option<(u8, u32)> {
        let (stopwords, common_lemmas, acronyms) = init_static_sets();
        let vocab = &*self.entries;

        let raw_trimmed = word.trim().trim_matches(
            &[
                '\'', '’', '"', '“', '”', '`', ',', '.', ';', ':', '!', '?', '-',
            ][..],
        );
        let raw_base = raw_trimmed
            .strip_suffix("'s")
            .or_else(|| raw_trimmed.strip_suffix("’s"))
            .or_else(|| raw_trimmed.strip_suffix("'S"))
            .or_else(|| raw_trimmed.strip_suffix("’S"))
            .unwrap_or(raw_trimmed);

        let is_upper = is_all_upper(raw_base);
        let plural_upper = is_plural_all_upper(raw_base);
        let title_case = is_title_case(raw_base);

        const STACK_CAP: usize = 64;

        let mut clean_stack = [0u8; STACK_CAP];
        let clean_heap: Option<String>;
        let clean: &str = {
            let bytes = raw_base.as_bytes();
            let mut i = 0usize;
            let mut len = 0usize;
            let mut fast = true;
            while i < bytes.len() {
                let b = bytes[i];
                if b < 0x80 && len < STACK_CAP {
                    clean_stack[len] = b.to_ascii_lowercase();
                    len += 1;
                    i += 1;
                } else if b == 0xE2
                    && bytes.get(i + 1) == Some(&0x80)
                    && bytes.get(i + 2) == Some(&0x99)
                    && len < STACK_CAP
                {
                    clean_stack[len] = b'\'';
                    len += 1;
                    i += 3;
                } else {
                    fast = false;
                    break;
                }
            }
            if fast {
                std::str::from_utf8(&clean_stack[..len]).expect("ASCII bytes are valid UTF-8")
            } else {
                let mut owned = raw_base.to_lowercase();
                if owned.contains('’') {
                    owned = owned.replace('’', "'");
                }
                clean_heap = Some(owned);
                clean_heap.as_deref().unwrap_or_default()
            }
        };

        if clean.len() < min_word_len || stopwords.contains(clean) {
            return None;
        }

        if acronyms.contains(clean) && !is_upper {
            return None;
        }

        if !at_sentence_start && title_case && !plural_upper {
            return None;
        }

        // Direct lookup (VOCAB_MAP always takes precedence over COMMON_ENGLISH_LEMMAS)
        if let Some(&res) = vocab.get(clean) {
            return Some(res);
        }
        if common_lemmas.contains(clean) {
            return None;
        }

        let mut stem_buf = [0u8; STACK_CAP];
        let mut stem_heap = String::new();
        let mut build_stem = |stem: &str, suffix: &str| -> StemOutcome {
            let total = stem.len().saturating_add(suffix.len());
            let s = if total <= stem_buf.len() {
                stem_buf[..stem.len()].copy_from_slice(stem.as_bytes());
                stem_buf[stem.len()..total].copy_from_slice(suffix.as_bytes());
                std::str::from_utf8(&stem_buf[..total]).expect("valid UTF-8 stem + ASCII suffix")
            } else {
                stem_heap.clear();
                stem_heap.reserve(total);
                stem_heap.push_str(stem);
                stem_heap.push_str(suffix);
                stem_heap.as_str()
            };
            if acronyms.contains(s) && !(is_upper || plural_upper) {
                return StemOutcome::CommonStop;
            }
            if s.len() >= min_word_len
                && let Some(&res) = vocab.get(s)
            {
                return StemOutcome::Found(res);
            }
            if common_lemmas.contains(s) || stopwords.contains(s) {
                return StemOutcome::CommonStop;
            }
            StemOutcome::Miss
        };

        let probe_stem = |s: &str| -> StemOutcome {
            if acronyms.contains(s) && !(is_upper || plural_upper) {
                return StemOutcome::CommonStop;
            }
            if s.len() >= min_word_len
                && let Some(&res) = vocab.get(s)
            {
                return StemOutcome::Found(res);
            }
            if common_lemmas.contains(s) || stopwords.contains(s) {
                return StemOutcome::CommonStop;
            }
            StemOutcome::Miss
        };

        // 1. -ies -> -ie (e.g. "cookies" -> "cookie") before -y (e.g. "cities" -> "city")
        if let Some(stem) = clean.strip_suffix("ies")
            && stem.len() >= 2
        {
            match build_stem(stem, "ie") {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
            match build_stem(stem, "y") {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
        }

        // 2. -es (sibilant / -o vs non-sibilant +e / single -s) and bare -s
        if let Some(stem) = clean.strip_suffix("es") {
            let is_sibilant_or_o = stem.ends_with("ss")
                || stem.ends_with("sh")
                || stem.ends_with("ch")
                || stem.ends_with('x')
                || stem.ends_with('z')
                || stem.ends_with('o');
            if is_sibilant_or_o {
                match probe_stem(stem) {
                    StemOutcome::Found(res) => return Some(res),
                    StemOutcome::CommonStop => return None,
                    StemOutcome::Miss => {}
                }
                return match build_stem(stem, "e") {
                    StemOutcome::Found(res) => Some(res),
                    StemOutcome::CommonStop | StemOutcome::Miss => None,
                };
            }
            match build_stem(stem, "e") {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
            if stem.ends_with('s') {
                return match probe_stem(stem) {
                    StemOutcome::Found(res) => Some(res),
                    StemOutcome::CommonStop | StemOutcome::Miss => None,
                };
            }
            return None;
        } else if !clean.ends_with("ss")
            && let Some(stem) = clean.strip_suffix('s')
        {
            return match probe_stem(stem) {
                StemOutcome::Found(res) => Some(res),
                StemOutcome::CommonStop | StemOutcome::Miss => None,
            };
        }

        // 3. -ied -> -y
        if let Some(stem) = clean.strip_suffix("ied")
            && stem.len() >= 2
        {
            match build_stem(stem, "y") {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
        }

        // 4. -ed and -ing
        for (suffix, is_ing) in [("ed", false), ("ing", true)] {
            if let Some(stem) = clean.strip_suffix(suffix) {
                // (a) -ying -> -ie ("lying" -> "lie")
                if is_ing
                    && let Some(y_base) = stem.strip_suffix('y')
                    && !y_base.is_empty()
                {
                    match build_stem(y_base, "ie") {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                }

                // (b) -cked / -cking -> -c (only after probing full -ck stem)
                if stem.ends_with("ck") {
                    match probe_stem(stem) {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                    if stem.len() >= 4
                        && let Some(c_stem) = stem.strip_suffix('k')
                    {
                        match probe_stem(c_stem) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                }

                // (c) Doubled-consonant check: stop on common doubled lemmas ("telling" -> "tell")
                // and preserve natural double-letter lemmas ("culled" -> "cull", "polled" -> "poll")
                // before undoubling CVC-doubled verbs ("compelled" -> "compel", "setting" -> "set").
                let bytes = stem.as_bytes();
                if bytes.len() > 2 {
                    let last = bytes[bytes.len() - 1];
                    if last.is_ascii_alphabetic() && last == bytes[bytes.len() - 2] {
                        if common_lemmas.contains(stem) || stopwords.contains(stem) {
                            return None;
                        }
                        if matches!(last, b'l' | b's' | b'f' | b'z')
                            && stem.len() >= min_word_len
                            && let Some(&res) = vocab.get(stem)
                        {
                            return Some(res);
                        }
                        let single = &stem[..bytes.len() - 1];
                        match probe_stem(single) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                }

                // (d) Bare stem vs +e ordering with English CVC orthography guard
                if ends_in_single_vowel_consonant(stem) {
                    match build_stem(stem, "e") {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                    if stem.len() >= 4 {
                        match probe_stem(stem) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                } else {
                    if stem.len() >= 3 && (common_lemmas.contains(stem) || stopwords.contains(stem))
                    {
                        return None;
                    }
                    let bytes = stem.as_bytes();
                    let is_3letter_wxy =
                        bytes.len() == 3 && stem.ends_with(['w', 'x', 'y']) && bytes[1] != bytes[2];
                    let is_vcc_doubled = bytes.len() == 3
                        && is_ascii_vowel(bytes[0])
                        && !is_ascii_vowel(bytes[1])
                        && bytes[1].is_ascii_alphabetic()
                        && bytes[1] == bytes[2];
                    if stem.len() >= 4 || is_3letter_wxy || is_vcc_doubled {
                        match probe_stem(stem) {
                            StemOutcome::Found(res) => return Some(res),
                            StemOutcome::CommonStop => return None,
                            StemOutcome::Miss => {}
                        }
                    }
                    match build_stem(stem, "e") {
                        StemOutcome::Found(res) => return Some(res),
                        StemOutcome::CommonStop => return None,
                        StemOutcome::Miss => {}
                    }
                }
            }
        }

        // 5. -ily -> -y
        if let Some(stem) = clean.strip_suffix("ily")
            && stem.len() >= 2
        {
            match build_stem(stem, "y") {
                StemOutcome::Found(res) => return Some(res),
                StemOutcome::CommonStop => return None,
                StemOutcome::Miss => {}
            }
        } else if let Some(stem) = clean.strip_suffix("ly")
            && stem.len() >= 4
        {
            // 6. Separate -ly (NO undoubling and NO generic +e)
            return match probe_stem(stem) {
                StemOutcome::Found(res) => Some(res),
                StemOutcome::CommonStop | StemOutcome::Miss => None,
            };
        }

        // 7. -ier / -iest -> -y
        for suffix in ["ier", "iest"] {
            if let Some(stem) = clean.strip_suffix(suffix)
                && stem.len() >= 2
            {
                match build_stem(stem, "y") {
                    StemOutcome::Found(res) => return Some(res),
                    StemOutcome::CommonStop => return None,
                    StemOutcome::Miss => {}
                }
            }
        }

        None
    }

    /// Looks up a word candidate in the dictionary assuming sentence-initial context.
    /// Normalizes punctuation and attempts standard English suffix stemming.
    pub fn lookup(&self, word: &str, min_word_len: usize) -> Option<(u8, u32)> {
        self.lookup_with_context(word, min_word_len, true)
    }
}

impl Default for LemmaDictionary {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;

    /// Builds a clean-room synthetic dictionary with sequential IDs (no real Kindle sense_ids).
    fn synthetic_dict() -> LemmaDictionary {
        let entries: &[(&str, u8, u32)] = &[
            ("abstruse", 1, 1001),
            ("ameliorate", 1, 1002),
            ("ameliorating", 1, 1003),
            ("jaundice", 1, 1004),
            ("jaundiced", 1, 1005),
            ("elucidate", 1, 1006),
            ("zenith", 2, 1007),
            ("endocrine", 2, 1008),
            ("endocrinology", 2, 1009),
            ("abbe", 2, 1010),
            ("compel", 3, 1011),
            ("scarcely", 3, 1012),
            ("eff", 3, 1013),
            ("inning", 3, 1014),
            ("envy", 3, 1015),
            ("pity", 3, 1016),
            ("stealthy", 3, 1017),
            ("wary", 3, 1018),
            ("frolic", 3, 1019),
            ("mimic", 3, 1020),
            ("picnic", 3, 1021),
            ("lofty", 3, 1022),
            ("petty", 3, 1023),
            ("embodied", 3, 1024),
            ("galvanize", 3, 1025),
            ("scrutinize", 3, 1026),
            ("utilize", 3, 1027),
            ("seize", 3, 1028),
            ("avalanche", 3, 1029),
            ("cache", 3, 1030),
            ("canoe", 3, 1031),
            ("finesse", 3, 1032),
            ("hiatus", 3, 1033),
            ("nexus", 3, 1034),
            ("caucus", 3, 1035),
            ("bias", 3, 1036),
            ("alias", 3, 1037),
            ("cull", 3, 1038),
            ("poll", 3, 1039),
            ("install", 3, 1040),
            ("canvass", 3, 1041),
            ("loll", 3, 1042),
            ("pall", 3, 1043),
            ("milled", 3, 1044),
            ("milling", 3, 1045),
            ("char", 3, 1046),
            ("jar", 3, 1047),
            ("err", 4, 1048),
            ("ell", 4, 1049),
            ("unearth", 4, 1050),
            ("ebb", 5, 1051),
            ("housewife", 5, 1052),
            ("handbook", 5, 1053),
            ("wry", 5, 1054),
            ("pole", 5, 1055),
            ("rope", 5, 1056),
            ("hop", 5, 1057),
            ("sack", 5, 1058),
            ("lie", 5, 1059),
            ("mat", 5, 1060),
            ("axe", 5, 1061),
            ("rose", 5, 1062),
            ("curse", 5, 1063),
            ("case", 5, 1064),
            ("corpse", 5, 1065),
            ("muse", 5, 1066),
            ("bite", 5, 1067),
            ("mate", 5, 1068),
            ("cane", 5, 1069),
            ("grace", 5, 1070),
            ("cliff", 5, 1071),
            ("led", 4, 1072),
            ("apr", 4, 1073),
            ("atm", 4, 1074),
            ("url", 4, 1075),
            ("rom", 4, 1076),
            ("cpu", 4, 1077),
            ("api", 4, 1078),
            ("dvd", 4, 1079),
            ("ide", 4, 1080),
            ("usb", 4, 1081),
            ("ides", 4, 1082),
            ("cd-rom", 4, 1083),
            // Homograph traps that must NEVER be hit from common-lemma inflections
            ("liv", 2, 2001),
            ("fad", 2, 2002),
            ("car", 5, 2003),
            ("hate", 5, 2005),
            ("rune", 2, 2006),
            ("sone", 2, 2007),
            ("paye", 2, 2008),
            ("passe", 2, 2009),
            ("crosse", 2, 2010),
            ("boxe", 2, 2011),
            ("pol", 2, 2012),
            ("phon", 2, 2013),
            ("marri", 2, 2014),
            ("sett", 2, 2015),
            ("pointe", 2, 2016),
            ("putt", 2, 2017),
            ("finale", 2, 2018),
            ("sup", 2, 2019),
            ("tel", 2, 2020),
            ("discus", 2, 2021),
            ("improv", 2, 2022),
            ("rente", 2, 2023),
            ("aide", 2, 2024),
            ("corps", 3, 2025),
            ("curs", 3, 2026),
            ("cul", 2, 2027),
            ("cnn", 2, 2028),
            ("www", 2, 2029),
            ("boo", 2, 2030),
        ];
        LemmaDictionary::from_entries(entries.iter().copied())
    }

    #[test]
    fn test_new_is_empty_and_side_effect_free() {
        let dict = LemmaDictionary::new();
        assert!(dict.is_empty());
        assert_eq!(dict.len(), 0);
        assert_eq!(dict.lookup("abstruse", 3), None);
    }

    #[test]
    fn test_lemma_dictionary_lookups() {
        let dict = synthetic_dict();

        // 1. Direct hit
        assert_eq!(dict.lookup("ameliorate", 3), Some((1, 1002)));
        // 2. Inflected form directly in dictionary
        assert_eq!(dict.lookup("ameliorating", 3), Some((1, 1003)));
        // 3. Stopword filtered (including curly apostrophe normalization)
        assert_eq!(dict.lookup("the", 3), None);
        assert_eq!(dict.lookup("because", 3), None);
        assert_eq!(dict.lookup("don't", 3), None);
        assert_eq!(dict.lookup("don’t", 3), None);
        assert_eq!(dict.lookup("wasn’t", 3), None);
        assert_eq!(dict.lookup("--the--", 3), None);
        // 4. Short word filtered
        assert_eq!(dict.lookup("it", 3), None);
        // 5. Doubled consonant
        assert_eq!(dict.lookup("compelled", 3), Some((3, 1011)));
        // 6. Smart apostrophe (UTF-8 3-byte curly quote)
        assert_eq!(dict.lookup("ameliorate’s", 3), Some((1, 1002)));
        assert_eq!(dict.lookup("ameliorate's", 3), Some((1, 1002)));
        // 7. Curated entries
        assert_eq!(dict.lookup("jaundiced", 3), Some((1, 1005)));
        assert_eq!(dict.lookup("jaundice", 3), Some((1, 1004)));
        assert_eq!(dict.lookup("housewife", 3), Some((5, 1052)));
        assert_eq!(dict.lookup("endocrine", 3), Some((2, 1008)));
        // 8. English orthography guard against spurious 3-letter suffix stripping
        assert_eq!(dict.lookup("lived", 3), None);
        assert_eq!(dict.lookup("Lived", 3), None);
        assert_eq!(dict.lookup("faded", 3), None);
        assert_eq!(dict.lookup("hoped", 3), None);
        assert_eq!(dict.lookup("cared", 3), None);
    }

    #[test]
    fn test_lookup_multibyte_utf8_doubled_trailing_bytes_no_panic() {
        let dict = synthetic_dict();
        for candidate in [
            "丸s", "充s", "興ed", "쀀s", "ṹs", "丸ing", "丸ly", "丸es", "丸ed",
        ] {
            assert_eq!(dict.lookup(candidate, 3), None);
        }
        assert!(dict.lookup("compelled", 3).is_some());
        assert!(dict.lookup("hopped", 3).is_some());
        assert!(dict.lookup("ameliorating", 3).is_some());
    }

    #[test]
    fn test_wwk1_roundtrip_and_strict_validation() {
        let dict = LemmaDictionary::from_entries([
            ("Zenith", 2, 200),
            ("abstruse", 1, 100),
            ("abstruse", 5, 999), // duplicate: first wins
            ("", 1, 1),           // skipped
            ("bad_diff_low", 0, 2),
            ("bad_diff_high", 6, 3),
        ]);
        assert_eq!(dict.len(), 2);
        let bytes1 = dict.to_wwk1_bytes();
        let bytes2 = dict.to_wwk1_bytes();
        assert_eq!(bytes1, bytes2, "serialization must be deterministic");

        let decoded = LemmaDictionary::from_wwk1_bytes(&bytes1).expect("roundtrip must succeed");
        assert_eq!(decoded.len(), 2);
        assert_eq!(decoded.lookup("abstruse", 3), Some((1, 100)));
        assert_eq!(decoded.lookup("zenith", 3), Some((2, 200)));

        let push_record = |buf: &mut Vec<u8>, lemma: &[u8], diff: u8, sense_id: u32| {
            buf.push(lemma.len() as u8);
            buf.extend_from_slice(lemma);
            buf.push(diff);
            buf.extend_from_slice(&sense_id.to_le_bytes());
        };

        // Truncated header
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(&[]),
            Err(DictionaryError::Truncated(_))
        ));
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(b"WWK1\x01\x00"),
            Err(DictionaryError::Truncated(_))
        ));

        // Bad magic
        let mut bad_magic = b"WWK2".to_vec();
        bad_magic.extend_from_slice(&1u32.to_le_bytes());
        push_record(&mut bad_magic, b"alpha", 1, 100);
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(&bad_magic),
            Err(DictionaryError::InvalidFormat(_))
        ));

        // Forged entry count overflow
        let mut count_overflow = b"WWK1".to_vec();
        count_overflow.extend_from_slice(&u32::MAX.to_le_bytes());
        push_record(&mut count_overflow, b"alpha", 1, 100);
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(&count_overflow),
            Err(DictionaryError::InvalidFormat(_))
        ));

        // Mid-entry truncation
        let mut trunc = b"WWK1".to_vec();
        trunc.extend_from_slice(&1u32.to_le_bytes());
        trunc.push(5);
        trunc.extend_from_slice(b"trunc");
        trunc.push(3);
        trunc.extend_from_slice(&[0x01, 0x02]);
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(&trunc),
            Err(DictionaryError::Truncated(_))
        ));

        // Invalid UTF-8
        let mut bad_utf8 = b"WWK1".to_vec();
        bad_utf8.extend_from_slice(&1u32.to_le_bytes());
        push_record(&mut bad_utf8, &[0xFF, 0xFE, 0xFD], 1, 10);
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(&bad_utf8),
            Err(DictionaryError::InvalidUtf8(_))
        ));

        // Invalid difficulty byte
        let mut bad_diff = b"WWK1".to_vec();
        bad_diff.extend_from_slice(&1u32.to_le_bytes());
        push_record(&mut bad_diff, b"alpha", 9, 10);
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(&bad_diff),
            Err(DictionaryError::InvalidFormat(_))
        ));

        // Trailing bytes rejected
        let mut trailing = bytes1.clone();
        trailing.push(0x00);
        assert!(matches!(
            LemmaDictionary::from_wwk1_bytes(&trailing),
            Err(DictionaryError::InvalidFormat(_))
        ));
    }

    #[test]
    fn test_s_suffix_never_tries_plus_e_stemming() {
        let dict = synthetic_dict();

        for inflected in ["sons", "pays", "runs", "hats", "bits"] {
            assert_eq!(dict.lookup(inflected, 3), None);
        }
        // "cars" has "car" in synthetic dict, never "care"
        assert_eq!(dict.lookup("cars", 3), Some((5, 2003)));

        for inflected in ["passes", "crosses", "boxes"] {
            assert_eq!(dict.lookup(inflected, 3), None);
        }
        assert_eq!(dict.lookup("setting", 3), None);
        assert_eq!(dict.lookup("compelled", 3), Some((3, 1011)));
        assert_eq!(dict.lookup("hopped", 3), Some((5, 1057)));
        assert_eq!(dict.lookup("lying", 3), Some((5, 1059)));
        assert_eq!(dict.lookup("ameliorating", 3), Some((1, 1003)));
        assert_eq!(dict.lookup("roped", 3), Some((5, 1056)));
    }

    #[test]
    fn test_stemming_false_positives_blocked_by_common_lemmas_and_rules() {
        let dict = synthetic_dict();

        assert_eq!(dict.lookup("married", 3), None);
        assert_eq!(dict.lookup("paying", 3), None);
        assert_eq!(dict.lookup("phones", 3), None);
        assert_eq!(dict.lookup("poles", 3), Some((5, 1055)));
        assert_eq!(dict.lookup("crossed", 3), None);
        assert_eq!(dict.lookup("setting", 3), None);
        assert_eq!(dict.lookup("pointed", 3), None);
        assert_eq!(dict.lookup("putting", 3), None);
        assert_eq!(dict.lookup("finally", 3), None);
        assert_eq!(dict.lookup("supply", 3), None);
    }

    #[test]
    fn test_new_inflection_rules_ied_ily_cked_cking_ier_iest() {
        let dict = synthetic_dict();

        assert_eq!(dict.lookup("embodied", 3), Some((3, 1024)));
        assert_eq!(dict.lookup("envied", 3), Some((3, 1015)));
        assert_eq!(dict.lookup("pitied", 3), Some((3, 1016)));

        assert_eq!(dict.lookup("stealthily", 3), Some((3, 1017)));
        assert_eq!(dict.lookup("warily", 3), Some((3, 1018)));
        assert_eq!(dict.lookup("happily", 3), None);

        assert_eq!(dict.lookup("frolicked", 3), Some((3, 1019)));
        assert_eq!(dict.lookup("frolicking", 3), Some((3, 1019)));
        assert_eq!(dict.lookup("mimicked", 3), Some((3, 1020)));
        assert_eq!(dict.lookup("picnicking", 3), Some((3, 1021)));
        assert_eq!(dict.lookup("rocked", 3), None);
        assert_eq!(dict.lookup("lacked", 3), None);
        assert_eq!(dict.lookup("packed", 3), None);
        assert_eq!(dict.lookup("picked", 3), None);

        assert_eq!(dict.lookup("loftiest", 3), Some((3, 1022)));
        assert_eq!(dict.lookup("pettiest", 3), Some((3, 1023)));
        assert_eq!(dict.lookup("easier", 3), None);
        assert_eq!(dict.lookup("happiest", 3), None);
    }

    #[test]
    fn test_vocab_map_not_masked_by_common_lemmas() {
        let dict = synthetic_dict();
        assert_eq!(dict.lookup("abstruse", 3), Some((1, 1001)));
        assert_eq!(dict.lookup("ameliorate", 3), Some((1, 1002)));
        assert_eq!(dict.lookup("compel", 3), Some((3, 1011)));
        assert_eq!(dict.lookup("compelled", 3), Some((3, 1011)));
        assert_eq!(dict.lookup("hop", 3), Some((5, 1057)));
        assert_eq!(dict.lookup("hopped", 3), Some((5, 1057)));
        assert_eq!(dict.lookup("rope", 3), Some((5, 1056)));
        assert_eq!(dict.lookup("roped", 3), Some((5, 1056)));
        assert_eq!(dict.lookup("pole", 3), Some((5, 1055)));
        assert_eq!(dict.lookup("sack", 3), Some((5, 1058)));
        assert_eq!(dict.lookup("scarcely", 3), Some((3, 1012)));
        assert_eq!(dict.lookup("lying", 3), Some((5, 1059)));
    }

    #[test]
    fn test_case_sensitive_acronyms() {
        let dict = synthetic_dict();
        assert_eq!(dict.lookup_with_context("led", 3, true), None);
        assert_eq!(dict.lookup_with_context("Led", 3, true), None);
        assert_eq!(dict.lookup_with_context("apr", 3, true), None);
        assert_eq!(dict.lookup_with_context("atm", 3, true), None);

        assert_eq!(dict.lookup_with_context("LED", 3, false), Some((4, 1072)));
        assert_eq!(dict.lookup_with_context("LED's", 3, false), Some((4, 1072)));
        assert_eq!(dict.lookup_with_context("APR", 3, false), Some((4, 1073)));
        assert_eq!(dict.lookup_with_context("ATM", 3, false), Some((4, 1074)));
    }

    #[test]
    fn test_proper_noun_mid_sentence_guard() {
        let dict = synthetic_dict();
        for name in ["Grace", "Victor", "Frank", "Cliff", "Wade", "Grace's"] {
            assert_eq!(dict.lookup_with_context(name, 3, false), None);
        }
        assert_eq!(dict.lookup_with_context("grace", 3, false), Some((5, 1070)));
        assert_eq!(dict.lookup_with_context("cliff", 3, false), Some((5, 1071)));
        assert_eq!(dict.lookup_with_context("Grace", 3, true), Some((5, 1070)));
    }

    #[test]
    fn test_cvc_orthography_and_min_word_len_boundaries() {
        let dict = synthetic_dict();
        assert!(ends_in_single_vowel_consonant("mat"));
        assert!(ends_in_single_vowel_consonant("it"));
        assert!(ends_in_single_vowel_consonant("rop"));
        assert!(!ends_in_single_vowel_consonant("wait"));
        assert!(!ends_in_single_vowel_consonant("fast"));
        assert!(!ends_in_single_vowel_consonant("fox"));
        assert!(!ends_in_single_vowel_consonant("pay"));
        assert!(!ends_in_single_vowel_consonant("a"));

        assert_eq!(dict.lookup("it", 3), None);
        assert_eq!(dict.lookup("its", 3), None);
        assert_eq!(dict.lookup("wry", 3), Some((5, 1054)));
        assert_eq!(dict.lookup("mat", 3), Some((5, 1060)));
        assert_eq!(dict.lookup("mats", 3), Some((5, 1060)));
    }

    #[test]
    fn test_es_stemming_sibilant_plus_e_and_single_s_recovery() {
        let dict = synthetic_dict();
        for (inflected, expected) in [
            ("galvanizes", (3, 1025)),
            ("scrutinizes", (3, 1026)),
            ("utilizes", (3, 1027)),
            ("seizes", (3, 1028)),
            ("avalanches", (3, 1029)),
            ("caches", (3, 1030)),
            ("canoes", (3, 1031)),
            ("finesses", (3, 1032)),
            ("hiatuses", (3, 1033)),
            ("nexuses", (3, 1034)),
            ("caucuses", (3, 1035)),
            ("biases", (3, 1036)),
            ("aliases", (3, 1037)),
            ("poles", (5, 1055)),
            ("axes", (5, 1061)),
            ("roses", (5, 1062)),
            ("curses", (5, 1063)),
            ("cases", (5, 1064)),
            ("corpses", (5, 1065)),
            ("muses", (5, 1066)),
            ("bites", (5, 1067)),
            ("mates", (5, 1068)),
            ("canes", (5, 1069)),
        ] {
            assert_eq!(dict.lookup(inflected, 3), Some(expected), "{inflected:?}");
        }

        for blocked in ["passes", "crosses", "boxes", "phones", "does", "goes"] {
            assert_eq!(dict.lookup(blocked, 3), None, "{blocked:?}");
        }
    }

    #[test]
    fn test_is_plural_all_upper_and_acronym_plural_gating() {
        for valid in [
            "LEDs", "APIs", "URLs", "CPUs", "PCs", "ATMs", "ROMs", "IDEs", "CD-ROMs",
        ] {
            assert!(is_plural_all_upper(valid));
        }
        for invalid in [
            "Leds", "leds", "LED", "LEDS", "Ms", "Us", "Los", "Grace", "s", "",
        ] {
            assert!(!is_plural_all_upper(invalid));
        }

        let dict = synthetic_dict();
        for lower_or_title in [
            "leds", "Leds", "urls", "Urls", "roms", "atms", "cpus", "apis", "dvds", "ide", "Ide",
            "usbs", "Usbs",
        ] {
            assert_eq!(dict.lookup_with_context(lower_or_title, 3, true), None);
            assert_eq!(dict.lookup_with_context(lower_or_title, 3, false), None);
        }

        assert_eq!(dict.lookup_with_context("ides", 3, true), Some((4, 1082)));
        for (plural, expected) in [
            ("LEDs", (4, 1072)),
            ("URLs", (4, 1075)),
            ("ROMs", (4, 1076)),
            ("ATMs", (4, 1074)),
            ("CPUs", (4, 1077)),
            ("LEDS", (4, 1072)),
            ("LED's", (4, 1072)),
            ("LEDs'", (4, 1072)),
            ("CD-ROMs", (4, 1083)),
            ("APIs", (4, 1078)),
        ] {
            assert_eq!(dict.lookup_with_context(plural, 3, false), Some(expected));
            assert_eq!(dict.lookup_with_context(plural, 3, true), Some(expected));
        }
    }

    #[test]
    fn test_vcc_3letter_doubled_consonant_stemming_guard() {
        let dict = synthetic_dict();
        assert_eq!(dict.lookup("erred", 3), Some((4, 1048)));
        assert_eq!(dict.lookup("ebbed", 3), Some((5, 1051)));
        assert_eq!(dict.lookup("effed", 3), Some((3, 1013)));
        assert_eq!(dict.lookup("elled", 3), Some((4, 1049)));
        assert_eq!(dict.lookup("inning", 3), Some((3, 1014)));
        assert_eq!(dict.lookup("inned", 3), None);

        for blocked in [
            "added", "adding", "egged", "egging", "odded", "cnned", "wwwed", "booing", "seeing",
        ] {
            assert_eq!(dict.lookup(blocked, 3), None);
        }
        assert_eq!(dict.lookup("abbed", 3), Some((2, 1010)));
    }

    #[test]
    fn test_doubled_consonant_and_common_lemma_false_positive_guards() {
        let dict = synthetic_dict();
        assert_eq!(dict.lookup("Telling", 3), None);
        assert_eq!(dict.lookup("telling", 3), None);
        assert_eq!(dict.lookup_with_context("telling", 3, false), None);

        for word in ["discuss", "discussed", "discussing"] {
            assert_eq!(dict.lookup(word, 3), None);
        }

        for word in [
            "improved",
            "improving",
            "rented",
            "renting",
            "traded",
            "trading",
            "plated",
            "shaded",
            "slaved",
            "graded",
            "stated",
            "staged",
            "spared",
            "sloped",
            "aided",
            "belled",
            "massed",
            "shined",
            "scared",
            "primed",
            "casting",
            "suited",
        ] {
            assert_eq!(dict.lookup(word, 3), None);
        }

        for (inflected, expected) in [
            ("culled", (3, 1038)),
            ("culling", (3, 1038)),
            ("polled", (3, 1039)),
            ("installed", (3, 1040)),
            ("canvassed", (3, 1041)),
            ("lolled", (3, 1042)),
            ("lolling", (3, 1042)),
            ("palled", (3, 1043)),
            ("palling", (3, 1043)),
            ("milled", (3, 1044)),
            ("milling", (3, 1045)),
            ("charring", (3, 1046)),
            ("jarred", (3, 1047)),
            ("compelled", (3, 1011)),
            ("hopped", (5, 1057)),
        ] {
            assert_eq!(dict.lookup(inflected, 3), Some(expected), "{inflected:?}");
        }
        assert_eq!(dict.lookup("setting", 3), None);
        assert_eq!(dict.lookup("putting", 3), None);
    }

    #[test]
    fn test_resolve_with_cache_and_env_precedence_and_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let explicit = tmp.path().join("explicit.wwk1");
        let env_file = tmp.path().join("env.wwk1");
        let cache = tmp.path().join("cache.wwk1");
        let kindle_root = tmp.path().join("kindle");
        let kll_dir = kindle_root.join("system").join("kll");
        std::fs::create_dir_all(&kll_dir).unwrap();
        let klld = kll_dir.join("kll.en.en.klld");

        std::fs::write(
            &explicit,
            LemmaDictionary::from_entries([("alpha", 1, 10)]).to_wwk1_bytes(),
        )
        .unwrap();
        std::fs::write(
            &env_file,
            LemmaDictionary::from_entries([("beta", 2, 20)]).to_wwk1_bytes(),
        )
        .unwrap();
        {
            let conn = Connection::open(&klld).unwrap();
            conn.execute_batch(
                "CREATE TABLE lemmas (id INTEGER PRIMARY KEY, lemma TEXT);
                 CREATE TABLE senses (id INTEGER PRIMARY KEY, term_lemma_id INTEGER, corpus_count INTEGER, sense_number INTEGER);
                 INSERT INTO lemmas VALUES (1, 'delta');
                 INSERT INTO senses VALUES (40, 1, 10, 1);",
            )
            .unwrap();
        }

        // 0. None available
        let missing_cache = tmp.path().join("missing.wwk1");
        assert!(
            LemmaDictionary::resolve_with_cache_and_env(None, None, &missing_cache, None, false)
                .unwrap()
                .is_none()
        );

        // 1. Explicit wins over env, cache, and Kindle
        let loaded = LemmaDictionary::resolve_with_cache_and_env(
            Some(&explicit),
            Some(&env_file),
            &cache,
            Some(&kindle_root),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(loaded.source, DictionarySource::Explicit);
        assert_eq!(loaded.dict.lookup("alpha", 3), Some((1, 10)));

        // 2. Env wins over cache and Kindle
        let loaded = LemmaDictionary::resolve_with_cache_and_env(
            None,
            Some(&env_file),
            &cache,
            Some(&kindle_root),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(loaded.source, DictionarySource::EnvVar);
        assert_eq!(loaded.dict.lookup("beta", 3), Some((2, 20)));

        // 3. Kindle auto-extraction populates cache when cache is missing
        let loaded = LemmaDictionary::resolve_with_cache_and_env(
            None,
            None,
            &cache,
            Some(&kindle_root),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(loaded.source, DictionarySource::KindleAutoExtracted);
        assert_eq!(loaded.dict.lookup("delta", 3), Some((1, 40)));
        assert!(cache.is_file());

        // 4. Subsequent resolve reads directly from cache
        std::fs::write(
            &cache,
            LemmaDictionary::from_entries([("gamma", 3, 30)]).to_wwk1_bytes(),
        )
        .unwrap();
        let loaded = LemmaDictionary::resolve_with_cache_and_env(
            None,
            None,
            &cache,
            Some(&kindle_root),
            false,
        )
        .unwrap()
        .unwrap();
        assert_eq!(loaded.source, DictionarySource::Cache);
        assert_eq!(loaded.dict.lookup("gamma", 3), Some((3, 30)));

        // 5. Invalid explicit path fails fast
        assert!(
            LemmaDictionary::resolve_with_cache_and_env(
                Some(&tmp.path().join("nope.wwk1")),
                None,
                &cache,
                None,
                false,
            )
            .is_err()
        );

        // 6. Corrupt cache fails fast with recovery hint
        std::fs::write(&cache, b"CORRUPT").unwrap();
        let err = LemmaDictionary::resolve_with_cache_and_env(None, None, &cache, None, false)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("--import-klld"),
            "expected recovery hint in: {err}"
        );

        // 7. Direct load_from_file on .klld succeeds without touching cache
        let fresh_cache = tmp.path().join("unused.wwk1");
        let klld_dict = LemmaDictionary::load_from_file(&klld).unwrap();
        assert_eq!(klld_dict.lookup("delta", 3), Some((1, 40)));
        assert!(!fresh_cache.exists());

        #[cfg(unix)]
        {
            let sym_cache = tmp.path().join("sym_cache.wwk1");
            std::os::unix::fs::symlink(&explicit, &sym_cache).unwrap();
            assert!(matches!(
                LemmaDictionary::resolve_with_cache_and_env(None, None, &sym_cache, None, false),
                Err(DictionaryError::UnsafePath(_))
            ));
        }
    }

    #[test]
    fn test_optional_real_dictionary_parity() {
        let Some(path) = std::env::var_os("KFX_WORDWISE_DICT")
            .filter(|v| !v.to_string_lossy().trim().is_empty())
            .map(PathBuf::from)
        else {
            eprintln!("skipping real dictionary parity test (KFX_WORDWISE_DICT not set)");
            return;
        };
        let dict =
            LemmaDictionary::load_from_file(&path).expect("KFX_WORDWISE_DICT must load cleanly");
        assert!(
            dict.len() >= 50_000,
            "Expected >= 50,000 lemmas, got {}",
            dict.len()
        );
        assert!(dict.lookup("abstruse", 3).is_some());
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;

    proptest! {
        // INV: WW-3, commits 674f011, 6b0d36c
        #[test]
        fn prop_ends_in_single_vowel_consonant_sound(s in ".{0,24}") {
            let res = ends_in_single_vowel_consonant(&s);
            let bytes = s.as_bytes();
            let expected = bytes.len() >= 2
                && bytes[bytes.len() - 1].is_ascii_alphabetic()
                && !is_ascii_vowel(bytes[bytes.len() - 1])
                && !matches!(bytes[bytes.len() - 1], b'w' | b'x' | b'y')
                && is_ascii_vowel(bytes[bytes.len() - 2])
                && (bytes.len() == 2 || !is_ascii_vowel(bytes[bytes.len() - 3]));
            prop_assert_eq!(res, expected);
        }
    }
}
