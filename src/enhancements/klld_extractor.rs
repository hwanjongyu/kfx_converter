//! Clean-room read-only `.klld` lemma index extractor.
//!
//! Extracts strictly `(lemma, difficulty, sense_id)` lookup tuples from a user-owned
//! Kindle `kll.en.en.klld` SQLite database into the local `WWK1` cache format.
//! Dictionary definitions, gloss prose, and example sentences are never queried or stored.

use super::dictionary::{DictionaryError, LemmaDictionary};
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Maps a corpus frequency count to the 5-tier Word Wise difficulty scale.
///
/// Polarity matches Kindle's Word Wise slider (`word_wise.rs`):
/// - `1` = hardest / rarest / fewest hints
/// - `5` = easiest / most common / most hints
pub fn difficulty_from_corpus_count(corpus_count: Option<i64>) -> u8 {
    match corpus_count.unwrap_or(0) {
        c if c <= 20 => 1,
        21..=80 => 2,
        81..=250 => 3,
        251..=800 => 4,
        _ => 5,
    }
}

fn read_table_columns(conn: &Connection, table: &str) -> Result<HashSet<String>, DictionaryError> {
    // Only internal static table names are passed to PRAGMA table_info.
    let pragma = format!("PRAGMA table_info(\"{table}\")");
    let mut stmt = conn
        .prepare(&pragma)
        .map_err(|e| DictionaryError::Sqlite(format!("failed to inspect table '{table}': {e}")))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| {
            DictionaryError::Sqlite(format!("failed to read columns for '{table}': {e}"))
        })?;

    let mut cols = HashSet::new();
    for col in rows {
        let name = col.map_err(|e| {
            DictionaryError::Sqlite(format!("failed to decode column name for '{table}': {e}"))
        })?;
        cols.insert(name.to_ascii_lowercase());
    }
    Ok(cols)
}

fn is_valid_lemma_text(lemma: &str) -> bool {
    !lemma.is_empty() && lemma.len() <= 255 && !lemma.chars().any(char::is_control)
}

/// Opens a `.klld` SQLite database strictly read-only and extracts clean-room
/// `(lemma, difficulty, sense_id)` entries into an in-memory [`LemmaDictionary`].
pub fn extract_klld_entries(klld_path: &Path) -> Result<LemmaDictionary, DictionaryError> {
    let conn = Connection::open_with_flags(
        klld_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| {
        DictionaryError::Sqlite(format!(
            "failed to open '{}' read-only: {e}",
            klld_path.display()
        ))
    })?;

    let lemma_cols = read_table_columns(&conn, "lemmas")?;
    if !lemma_cols.contains("id") || !lemma_cols.contains("lemma") {
        return Err(DictionaryError::Sqlite(
            "unsupported .klld schema: table 'lemmas' must contain 'id' and 'lemma' columns"
                .to_string(),
        ));
    }

    let sense_cols = read_table_columns(&conn, "senses")?;
    if !sense_cols.contains("id") || !sense_cols.contains("term_lemma_id") {
        return Err(DictionaryError::Sqlite(
            "unsupported .klld schema: table 'senses' must contain 'id' and 'term_lemma_id' columns"
                .to_string(),
        ));
    }

    let has_corpus_count = sense_cols.contains("corpus_count");
    let has_sense_number = sense_cols.contains("sense_number");
    let has_difficulty = sense_cols.contains("difficulty");

    // Strict column allowlist: never select definition, gloss, or example sentence columns.
    let corpus_expr = if has_corpus_count {
        "s.corpus_count"
    } else {
        "NULL"
    };
    let difficulty_expr = if has_difficulty {
        "s.difficulty"
    } else {
        "NULL"
    };
    let order_by = if has_sense_number {
        "ORDER BY s.sense_number ASC, s.id ASC"
    } else {
        "ORDER BY s.id ASC"
    };

    let sql = format!(
        "SELECT l.lemma, s.id, {corpus_expr}, {difficulty_expr} \
         FROM senses s \
         INNER JOIN lemmas l ON l.id = s.term_lemma_id \
         {order_by}"
    );

    let mut stmt = conn
        .prepare(&sql)
        .map_err(|e| DictionaryError::Sqlite(format!("failed to prepare extraction query: {e}")))?;

    let mut rows = stmt
        .query([])
        .map_err(|e| DictionaryError::Sqlite(format!("failed to execute extraction query: {e}")))?;

    let mut map: HashMap<String, (u8, u32)> = HashMap::new();
    while let Some(row) = rows
        .next()
        .map_err(|e| DictionaryError::Sqlite(format!("failed to read .klld row: {e}")))?
    {
        let raw_lemma: Option<String> = row
            .get(0)
            .map_err(|e| DictionaryError::Sqlite(format!("failed to decode lemma column: {e}")))?;
        let Some(raw_lemma) = raw_lemma else {
            continue;
        };
        let trimmed = raw_lemma.trim_matches(|c: char| c.is_ascii_whitespace());
        if !is_valid_lemma_text(trimmed) {
            continue;
        }

        let sense_id_raw: i64 = row
            .get(1)
            .map_err(|e| DictionaryError::Sqlite(format!("failed to decode sense id: {e}")))?;
        let Ok(sense_id) = u32::try_from(sense_id_raw) else {
            continue;
        };

        let corpus_count: Option<i64> = row
            .get(2)
            .map_err(|e| DictionaryError::Sqlite(format!("failed to decode corpus_count: {e}")))?;
        let explicit_difficulty: Option<i64> = row
            .get(3)
            .map_err(|e| DictionaryError::Sqlite(format!("failed to decode difficulty: {e}")))?;

        let difficulty = match explicit_difficulty {
            Some(d @ 1..=5) => d as u8,
            _ => difficulty_from_corpus_count(corpus_count),
        };

        let key = trimmed.to_lowercase();
        if key.len() > 255 {
            continue;
        }
        map.entry(key).or_insert((difficulty, sense_id));
    }

    Ok(LemmaDictionary::from_entries(
        map.into_iter()
            .map(|(lemma, (diff, sid))| (lemma, diff, sid)),
    ))
}

/// Extracts clean-room `(lemma, difficulty, sense_id)` entries from `klld_path` and writes them
/// atomically to `cache_path` as a `WWK1` cache file (mode `0o600` on Unix, symlink-safe).
///
/// Returns the number of unique lemmas written to the cache.
pub fn import_klld_to_cache(klld_path: &Path, cache_path: &Path) -> Result<usize, DictionaryError> {
    let dict = extract_klld_entries(klld_path)?;
    if dict.is_empty() {
        return Err(DictionaryError::InvalidFormat(
            "No valid lemma entries found in .klld".to_string(),
        ));
    }

    let bytes = dict.to_wwk1_bytes();

    crate::storage::reject_symlink_ancestors_chain(cache_path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            DictionaryError::UnsafePath(cache_path.to_path_buf())
        } else {
            DictionaryError::Io {
                path: cache_path.to_path_buf(),
                source: e,
            }
        }
    })?;

    if let Some(parent) = cache_path.parent()
        && !parent.as_os_str().is_empty()
    {
        crate::storage::ensure_dir_exists_safe(parent).map_err(|e| {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                DictionaryError::UnsafePath(parent.to_path_buf())
            } else {
                DictionaryError::Io {
                    path: parent.to_path_buf(),
                    source: e,
                }
            }
        })?;
    }

    crate::storage::write_bytes_local_safe(cache_path, &bytes).map_err(|e| {
        if e.kind() == std::io::ErrorKind::PermissionDenied {
            DictionaryError::UnsafePath(cache_path.to_path_buf())
        } else {
            DictionaryError::Io {
                path: cache_path.to_path_buf(),
                source: e,
            }
        }
    })?;

    Ok(dict.len())
}

fn find_child_case_insensitive(dir: &Path, target: &str) -> Option<PathBuf> {
    let exact = dir.join(target);
    if std::fs::symlink_metadata(&exact).is_ok() {
        return Some(exact);
    }
    let entries = std::fs::read_dir(dir).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.eq_ignore_ascii_case(target))
        })
        .map(|entry| entry.path())
        .collect();
    matches.sort();
    matches.into_iter().next()
}

/// Locates `<kindle_root>/system/kll/kll.en.en.klld`, falling back to case-insensitive
/// segment matching for case-sensitive Linux mounts of FAT32/MTP volumes.
///
/// Uses `symlink_metadata` on the candidate segments so symlinks are surfaced for explicit
/// rejection by callers rather than silently skipped.
pub fn find_kindle_klld(kindle_root: &Path) -> Option<PathBuf> {
    let system_dir = find_child_case_insensitive(kindle_root, "system")?;
    let system_meta = std::fs::symlink_metadata(&system_dir).ok()?;
    if system_meta.file_type().is_symlink() {
        return Some(system_dir.join("kll").join("kll.en.en.klld"));
    }
    if !system_meta.file_type().is_dir() {
        return None;
    }

    let kll_dir = find_child_case_insensitive(&system_dir, "kll")?;
    let kll_meta = std::fs::symlink_metadata(&kll_dir).ok()?;
    if kll_meta.file_type().is_symlink() {
        return Some(kll_dir.join("kll.en.en.klld"));
    }
    if !kll_meta.file_type().is_dir() {
        return None;
    }

    find_child_case_insensitive(&kll_dir, "kll.en.en.klld")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn create_synthetic_klld(path: &Path, include_difficulty: bool) {
        let conn = Connection::open(path).expect("create synthetic klld");
        conn.execute_batch(
            "CREATE TABLE lemmas (
                id INTEGER PRIMARY KEY,
                lemma TEXT NOT NULL
            );",
        )
        .unwrap();

        if include_difficulty {
            conn.execute_batch(
                "CREATE TABLE senses (
                    id INTEGER PRIMARY KEY,
                    term_lemma_id INTEGER NOT NULL,
                    corpus_count INTEGER,
                    sense_number INTEGER,
                    difficulty INTEGER,
                    short_def TEXT,
                    full_def TEXT,
                    example_sentence TEXT
                );",
            )
            .unwrap();
        } else {
            conn.execute_batch(
                "CREATE TABLE senses (
                    id INTEGER PRIMARY KEY,
                    term_lemma_id INTEGER NOT NULL,
                    corpus_count INTEGER,
                    sense_number INTEGER,
                    short_def TEXT,
                    full_def TEXT,
                    example_sentence TEXT
                );",
            )
            .unwrap();
        }

        conn.execute(
            "INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)",
            (1, "Abstruse"),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)",
            (2, "  zenith  "),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)",
            (3, "lucid"),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)",
            (4, "unearth"),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)",
            (5, "handbook"),
        )
        .unwrap();
        conn.execute("INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)", (6, "   "))
            .unwrap();
        conn.execute(
            "INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)",
            (7, "bad\0lemma"),
        )
        .unwrap();
        conn.execute(
            "INSERT INTO lemmas (id, lemma) VALUES (?1, ?2)",
            (8, &"x".repeat(256)),
        )
        .unwrap();

        if include_difficulty {
            conn.execute(
                "INSERT INTO senses (id, term_lemma_id, corpus_count, sense_number, difficulty, short_def, full_def, example_sentence)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                (
                    1002,
                    1,
                    999,
                    2,
                    5,
                    "SECRET_SHORT_DEF_SHOULD_NOT_LEAK",
                    "SECRET_FULL_DEF_SHOULD_NOT_LEAK",
                    "SECRET_EXAMPLE_SHOULD_NOT_LEAK",
                ),
            )
            .unwrap();
            conn.execute(
                "INSERT INTO senses (id, term_lemma_id, corpus_count, sense_number, difficulty, short_def, full_def, example_sentence)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                (
                    1001,
                    1,
                    10,
                    1,
                    2,
                    "PRIMARY_SHORT_DEF_SECRET",
                    "PRIMARY_FULL_DEF_SECRET",
                    "PRIMARY_EXAMPLE_SECRET",
                ),
            )
            .unwrap();
        } else {
            // Two senses for 'abstruse': sense_number=1 (id=1001) must beat sense_number=2 (id=1000)
            let rows = [
                (1000i64, 1i64, 999i64, 2i64),
                (1001, 1, 20, 1),                   // -> tier 1
                (1002, 2, 21, 1),                   // -> tier 2
                (1003, 3, 250, 1),                  // -> tier 3
                (1004, 4, 800, 1),                  // -> tier 4
                (1005, 5, 801, 1),                  // -> tier 5
                (1006, 6, 5, 1),                    // skipped: empty after trim
                (1007, 7, 5, 1),                    // skipped: control char
                (1008, 8, 5, 1),                    // skipped: >255 bytes
                (-5, 3, 5, 0),                      // skipped: negative sense_id
                (i64::from(u32::MAX) + 1, 3, 5, 0), // skipped: overflow sense_id
            ];
            for (sid, lid, cc, snum) in rows {
                conn.execute(
                    "INSERT INTO senses (id, term_lemma_id, corpus_count, sense_number, short_def, full_def, example_sentence)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    (
                        sid,
                        lid,
                        cc,
                        snum,
                        "SECRET_SHORT_DEF_TOKEN",
                        "SECRET_FULL_DEF_TOKEN",
                        "SECRET_EXAMPLE_SENTENCE_TOKEN",
                    ),
                )
                .unwrap();
            }
        }
    }

    #[test]
    fn test_difficulty_from_corpus_count_boundaries() {
        assert_eq!(difficulty_from_corpus_count(None), 1);
        assert_eq!(difficulty_from_corpus_count(Some(-10)), 1);
        assert_eq!(difficulty_from_corpus_count(Some(0)), 1);
        assert_eq!(difficulty_from_corpus_count(Some(20)), 1);
        assert_eq!(difficulty_from_corpus_count(Some(21)), 2);
        assert_eq!(difficulty_from_corpus_count(Some(80)), 2);
        assert_eq!(difficulty_from_corpus_count(Some(81)), 3);
        assert_eq!(difficulty_from_corpus_count(Some(250)), 3);
        assert_eq!(difficulty_from_corpus_count(Some(251)), 4);
        assert_eq!(difficulty_from_corpus_count(Some(800)), 4);
        assert_eq!(difficulty_from_corpus_count(Some(801)), 5);
    }

    #[test]
    fn test_extract_klld_zero_definition_leak_and_tie_breaking() {
        let tmp = tempfile::tempdir().unwrap();
        let klld_path = tmp.path().join("kll.en.en.klld");
        let cache_path = tmp.path().join("sub").join("wordwise_dict.wwk1");
        create_synthetic_klld(&klld_path, false);

        let before = std::fs::read(&klld_path).unwrap();
        let count = import_klld_to_cache(&klld_path, &cache_path).expect("import must succeed");
        let after = std::fs::read(&klld_path).unwrap();
        assert_eq!(before, after, "read-only extraction must not mutate .klld");
        assert_eq!(count, 5);

        let cache_bytes = std::fs::read(&cache_path).unwrap();
        assert!(cache_bytes.starts_with(b"WWK1"));
        for secret in [
            b"SECRET_SHORT_DEF_TOKEN".as_slice(),
            b"SECRET_FULL_DEF_TOKEN".as_slice(),
            b"SECRET_EXAMPLE_SENTENCE_TOKEN".as_slice(),
        ] {
            assert!(
                !cache_bytes.windows(secret.len()).any(|w| w == secret),
                "WWK1 cache must contain zero bytes from definition/example columns"
            );
        }

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&cache_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "WWK1 cache must be written with mode 0o600");
        }

        let dict = LemmaDictionary::from_wwk1_bytes(&cache_bytes).expect("valid WWK1");
        assert_eq!(dict.len(), 5);
        assert_eq!(dict.lookup("abstruse", 3), Some((1, 1001)));
        assert_eq!(dict.lookup("zenith", 3), Some((2, 1002)));
        assert_eq!(dict.lookup("lucid", 3), Some((3, 1003)));
        assert_eq!(dict.lookup("unearth", 3), Some((4, 1004)));
        assert_eq!(dict.lookup("handbook", 3), Some((5, 1005)));
    }

    #[test]
    fn test_extract_klld_explicit_difficulty_and_readonly_file() {
        let tmp = tempfile::tempdir().unwrap();
        let klld_path = tmp.path().join("explicit.klld");
        create_synthetic_klld(&klld_path, true);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&klld_path, std::fs::Permissions::from_mode(0o444)).unwrap();
        }

        let dict = extract_klld_entries(&klld_path).expect("read-only extraction must succeed");
        assert_eq!(dict.lookup("abstruse", 3), Some((2, 1001)));
    }

    #[test]
    fn test_extract_klld_rejects_corrupt_missing_schema_and_empty() {
        let tmp = tempfile::tempdir().unwrap();

        let corrupt = tmp.path().join("corrupt.klld");
        std::fs::write(&corrupt, b"not a sqlite database").unwrap();
        assert!(matches!(
            extract_klld_entries(&corrupt),
            Err(DictionaryError::Sqlite(_))
        ));

        let bad_schema = tmp.path().join("bad_schema.klld");
        {
            let conn = Connection::open(&bad_schema).unwrap();
            conn.execute_batch("CREATE TABLE unrelated (id INTEGER);")
                .unwrap();
        }
        assert!(matches!(
            extract_klld_entries(&bad_schema),
            Err(DictionaryError::Sqlite(_))
        ));

        let empty_klld = tmp.path().join("empty.klld");
        {
            let conn = Connection::open(&empty_klld).unwrap();
            conn.execute_batch(
                "CREATE TABLE lemmas (id INTEGER PRIMARY KEY, lemma TEXT);
                 CREATE TABLE senses (id INTEGER PRIMARY KEY, term_lemma_id INTEGER);",
            )
            .unwrap();
        }
        let cache = tmp.path().join("empty_cache.wwk1");
        assert!(matches!(
            import_klld_to_cache(&empty_klld, &cache),
            Err(DictionaryError::InvalidFormat(_))
        ));
        assert!(!cache.exists());
    }

    #[cfg(unix)]
    #[test]
    fn test_import_klld_refuses_symlink_target_and_ancestor() {
        let tmp = tempfile::tempdir().unwrap();
        let klld_path = tmp.path().join("kll.en.en.klld");
        create_synthetic_klld(&klld_path, false);

        let real_target = tmp.path().join("victim.wwk1");
        std::fs::write(&real_target, b"ORIGINAL").unwrap();
        let sym_target = tmp.path().join("link.wwk1");
        std::os::unix::fs::symlink(&real_target, &sym_target).unwrap();

        assert!(matches!(
            import_klld_to_cache(&klld_path, &sym_target),
            Err(DictionaryError::UnsafePath(_))
        ));
        assert_eq!(std::fs::read(&real_target).unwrap(), b"ORIGINAL");

        let real_dir = tmp.path().join("real_dir");
        std::fs::create_dir(&real_dir).unwrap();
        let sym_dir = tmp.path().join("sym_dir");
        std::os::unix::fs::symlink(&real_dir, &sym_dir).unwrap();
        let cache_under_sym = sym_dir.join("wordwise_dict.wwk1");

        assert!(matches!(
            import_klld_to_cache(&klld_path, &cache_under_sym),
            Err(DictionaryError::UnsafePath(_))
        ));
        assert!(!real_dir.join("wordwise_dict.wwk1").exists());
    }

    #[test]
    fn test_find_kindle_klld_case_insensitive() {
        let tmp = tempfile::tempdir().unwrap();
        let kll_dir = tmp.path().join("SYSTEM").join("KLL");
        std::fs::create_dir_all(&kll_dir).unwrap();
        let klld_file = kll_dir.join("KLL.EN.EN.KLLD");
        std::fs::write(&klld_file, b"placeholder").unwrap();

        let found = find_kindle_klld(tmp.path()).expect("should find KLLD case-insensitively");
        assert!(found.is_file());
        assert_eq!(std::fs::read(&found).unwrap(), b"placeholder");
        assert!(
            found
                .to_string_lossy()
                .eq_ignore_ascii_case(&klld_file.to_string_lossy()),
            "expected path matching {klld_file:?} case-insensitively, got {found:?}"
        );
        assert_eq!(find_kindle_klld(&tmp.path().join("nonexistent")), None);
    }
}
