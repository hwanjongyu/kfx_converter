//! EPUB zip archive handling, path traversal protection, and decompression bomb defenses.

use quick_xml::Reader as XmlReader;
use quick_xml::events::Event;
use std::collections::HashMap;
use std::io::Read;
use zip::ZipArchive;

use crate::epub::EpubError;
pub use crate::util::{collapse_zip_path, decode_percent, resolve_zip_path};

pub const MAX_EPUB_FILES: usize = 10_000;
pub const MAX_EPUB_UNCOMPRESSED_TOTAL: u64 = 1024 * 1024 * 1024; // 1 GB
pub const MAX_EPUB_FILE_SIZE: u64 = 500 * 1024 * 1024; // 500 MB
pub const MAX_CHAPTER_XHTML_BYTES: u64 = 20 * 1024 * 1024; // 20 MB limit for single chapter XHTML
pub const MAX_METADATA_BYTES: u64 = 10 * 1024 * 1024; // 10 MB limit for XML/NCX/NAV metadata
pub const MAX_COMPRESSION_RATIO: f64 = 100.0;
pub const MAX_ZERO_COMPRESSED_ENTRY_BYTES: u64 = 64 * 1024; // 64 KiB
pub const MIN_AGGREGATE_RATIO_CHECK_BYTES: u64 = 1024 * 1024; // 1 MiB

/// Tracks cumulative decompressed and compressed bytes read from an EPUB archive against hard limits.
#[derive(Debug, Clone, Copy)]
pub struct DecompressionBudget {
    pub total_decompressed: u64,
    pub total_compressed: u64,
    pub max_total: u64,
}

impl DecompressionBudget {
    pub fn new(max_total: u64) -> Self {
        Self {
            total_decompressed: 0,
            total_compressed: 0,
            max_total,
        }
    }

    pub fn charge_compressed(&mut self, compressed_bytes: u64) {
        self.total_compressed = self.total_compressed.saturating_add(compressed_bytes);
    }

    pub fn charge(&mut self, bytes: u64) -> Result<(), EpubError> {
        let next = self.total_decompressed.checked_add(bytes).ok_or_else(|| {
            EpubError::Security(
                "Total cumulative decompressed payload overflows budget".to_string(),
            )
        })?;
        if next > self.max_total {
            return Err(EpubError::Security(format!(
                "Total cumulative decompressed payload ({} bytes) exceeds {} byte limit",
                next, self.max_total
            )));
        }
        if next > MIN_AGGREGATE_RATIO_CHECK_BYTES {
            if self.total_compressed == 0 {
                return Err(EpubError::Security(format!(
                    "Total cumulative decompressed payload ({} bytes) exceeds 1 MiB with zero compressed size",
                    next
                )));
            }
            let ratio = (next as f64) / (self.total_compressed as f64);
            if ratio > MAX_COMPRESSION_RATIO {
                return Err(EpubError::Security(format!(
                    "Aggregate archive compression ratio {:.1}:1 exceeds {:.1}:1 limit",
                    ratio, MAX_COMPRESSION_RATIO
                )));
            }
        }
        self.total_decompressed = next;
        Ok(())
    }
}

/// Streams a ZIP entry in bounded 64 KiB chunks while enforcing per-entry limits,
/// cumulative decompression budgets, and live compression ratio checks.
pub fn read_entry_bytes<R: Read + ?Sized>(
    entry: &mut zip::read::ZipFile<'_, R>,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
) -> Result<Vec<u8>, EpubError> {
    let entry_name = entry.name()?.into_owned();
    let declared_size = entry.size();
    let compressed = entry.compressed_size();
    read_bounded_stream(
        entry,
        &entry_name,
        declared_size,
        compressed,
        max_entry_bytes,
        budget,
    )
}

fn read_bounded_stream<R: Read>(
    reader: &mut R,
    entry_name: &str,
    declared_size: u64,
    compressed: u64,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
) -> Result<Vec<u8>, EpubError> {
    budget.charge_compressed(compressed);
    let mut out = Vec::with_capacity(declared_size.min(max_entry_bytes).min(64 * 1024) as usize);
    let mut entry_read: u64 = 0;
    let mut buf = [0u8; 64 * 1024];

    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                entry_read = entry_read.checked_add(n as u64).ok_or_else(|| {
                    EpubError::Security(format!(
                        "Member '{}' decompressed size overflows u64",
                        entry_name
                    ))
                })?;
                if entry_read > max_entry_bytes {
                    return Err(EpubError::Security(format!(
                        "Member '{}' exceeds {} byte entry limit",
                        entry_name, max_entry_bytes
                    )));
                }
                budget.charge(n as u64)?;
                if entry_read > MAX_ZERO_COMPRESSED_ENTRY_BYTES {
                    if compressed == 0 {
                        return Err(EpubError::Security(format!(
                            "Member '{}' exceeds {} byte limit with zero compressed size",
                            entry_name, MAX_ZERO_COMPRESSED_ENTRY_BYTES
                        )));
                    }
                    let ratio = (entry_read as f64) / (compressed as f64);
                    if ratio > MAX_COMPRESSION_RATIO {
                        return Err(EpubError::Security(format!(
                            "Member '{}' actual compression ratio {:.1}:1 exceeds limit",
                            entry_name, ratio
                        )));
                    }
                }
                out.extend_from_slice(&buf[..n]);
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(EpubError::Io(e)),
        }
    }

    Ok(out)
}

/// Decodes raw bytes as Windows-1252 (`0x80..=0x9F` CP1252 table, `0xA0..=0xFF` Latin-1).
fn decode_windows_1252(bytes: &[u8]) -> String {
    const CP1252_HIGH: [char; 32] = [
        '\u{20AC}', '\u{FFFD}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}',
        '\u{2021}', '\u{02C6}', '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{FFFD}',
        '\u{017D}', '\u{FFFD}', '\u{FFFD}', '\u{2018}', '\u{2019}', '\u{201C}', '\u{201D}',
        '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}', '\u{203A}',
        '\u{0153}', '\u{FFFD}', '\u{017E}', '\u{0178}',
    ];
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            0x00..=0x7F | 0xA0..=0xFF => out.push(b as char),
            0x80..=0x9F => out.push(CP1252_HIGH[(b - 0x80) as usize]),
        }
    }
    out
}

/// Streams a UTF-8 text entry from an EPUB archive under entry and cumulative budget limits.
pub fn read_entry_string<R: Read + ?Sized>(
    entry: &mut zip::read::ZipFile<'_, R>,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
) -> Result<String, EpubError> {
    let bytes = read_entry_bytes(entry, max_entry_bytes, budget)?;
    String::from_utf8(bytes)
        .map_err(|e| EpubError::Invalid(format!("Invalid UTF-8 in EPUB entry: {}", e)))
}

/// Streams a spine chapter text entry from an EPUB archive, falling back to Windows-1252
/// decoding with a warning when the entry is not valid UTF-8.
pub fn read_entry_string_lossy_fallback<R: Read + ?Sized>(
    entry: &mut zip::read::ZipFile<'_, R>,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
    chapter_path: &str,
) -> Result<String, EpubError> {
    let bytes = read_entry_bytes(entry, max_entry_bytes, budget)?;
    match String::from_utf8(bytes) {
        Ok(s) => Ok(s),
        Err(e) => {
            eprintln!(
                "Warning: Chapter '{}' is not valid UTF-8; decoded using Windows-1252 fallback.",
                chapter_path
            );
            Ok(decode_windows_1252(&e.into_bytes()))
        }
    }
}

fn resolve_zip_entry_index<R: Read + std::io::Seek>(
    archive: &ZipArchive<R>,
    raw_path: &str,
) -> Option<usize> {
    if raw_path.is_empty() {
        return None;
    }

    // 1. Exact path match
    if let Some(idx) = archive.index_for_name(raw_path) {
        return Some(idx);
    }

    // 2. Backslash-to-slash & stripped leading '/'
    let norm = raw_path.replace('\\', "/");
    let trimmed = norm.trim_start_matches('/');
    if !trimmed.is_empty()
        && let Some(idx) = archive.index_for_name(trimmed)
    {
        return Some(idx);
    }

    // 3. Collapsed '.' / '..' segments
    let collapsed = collapse_zip_path(trimmed);
    if !collapsed.is_empty()
        && let Some(idx) = archive.index_for_name(&collapsed)
    {
        return Some(idx);
    }

    // 4. Percent-decoded variants
    let decoded_raw = decode_percent(raw_path);
    if !decoded_raw.is_empty()
        && let Some(idx) = archive.index_for_name(&decoded_raw)
    {
        return Some(idx);
    }
    let decoded_norm = decode_percent(trimmed).replace('\\', "/");
    let decoded_trimmed = decoded_norm.trim_start_matches('/');
    if !decoded_trimmed.is_empty()
        && let Some(idx) = archive.index_for_name(decoded_trimmed)
    {
        return Some(idx);
    }
    let decoded_collapsed = collapse_zip_path(decoded_trimmed);
    if !decoded_collapsed.is_empty()
        && let Some(idx) = archive.index_for_name(&decoded_collapsed)
    {
        return Some(idx);
    }

    // 5. Case-insensitive fallback scan over archive entry names
    let mut lc_candidates: Vec<String> = Vec::with_capacity(4);
    for cand in [trimmed, &collapsed, decoded_trimmed, &decoded_collapsed] {
        if !cand.is_empty() {
            let lc = cand.to_lowercase();
            if !lc_candidates.contains(&lc) {
                lc_candidates.push(lc);
            }
        }
    }
    if lc_candidates.is_empty() {
        return None;
    }

    let matched_name = archive
        .file_names()
        .flatten()
        .find(|name| {
            let entry_norm = name.replace('\\', "/");
            let entry_trimmed = entry_norm.trim_start_matches('/');
            let entry_collapsed = collapse_zip_path(entry_trimmed);
            let e1 = entry_trimmed.to_lowercase();
            let e2 = entry_collapsed.to_lowercase();
            lc_candidates.iter().any(|c| c == &e1 || c == &e2)
        })
        .map(std::borrow::Cow::into_owned)?;

    archive.index_for_name(&matched_name)
}

/// Pre-built O(1) lookup index for ZIP archive entry names, matching `resolve_zip_entry_index`
/// normalization and case-insensitive fallback rules without scanning `archive.file_names()` per lookup.
#[derive(Debug, Default)]
pub(crate) struct ZipEntryIndex {
    exact: HashMap<String, usize>,
    lc_normalized: HashMap<String, usize>,
}

impl ZipEntryIndex {
    pub(crate) fn build<R: Read + std::io::Seek>(archive: &ZipArchive<R>) -> Self {
        let len = archive.len();
        let mut exact = HashMap::with_capacity(len);
        let mut lc_normalized = HashMap::with_capacity(len * 2);

        for name in archive.file_names().flatten() {
            let Some(idx) = archive.index_for_name(&name) else {
                continue;
            };
            exact.entry(name.as_ref().to_string()).or_insert(idx);
            let entry_norm = name.replace('\\', "/");
            let entry_trimmed = entry_norm.trim_start_matches('/');
            let entry_collapsed = collapse_zip_path(entry_trimmed);
            lc_normalized
                .entry(entry_trimmed.to_lowercase())
                .or_insert(idx);
            lc_normalized
                .entry(entry_collapsed.to_lowercase())
                .or_insert(idx);
        }

        Self {
            exact,
            lc_normalized,
        }
    }

    pub(crate) fn resolve(&self, raw_path: &str) -> Option<usize> {
        if raw_path.is_empty() {
            return None;
        }
        if let Some(&idx) = self.exact.get(raw_path) {
            return Some(idx);
        }

        let norm = raw_path.replace('\\', "/");
        let trimmed = norm.trim_start_matches('/');
        if !trimmed.is_empty()
            && let Some(&idx) = self.exact.get(trimmed)
        {
            return Some(idx);
        }

        let collapsed = collapse_zip_path(trimmed);
        if !collapsed.is_empty()
            && let Some(&idx) = self.exact.get(&collapsed)
        {
            return Some(idx);
        }

        let decoded_raw = decode_percent(raw_path);
        if !decoded_raw.is_empty()
            && let Some(&idx) = self.exact.get(&decoded_raw)
        {
            return Some(idx);
        }
        let decoded_norm = decode_percent(trimmed).replace('\\', "/");
        let decoded_trimmed = decoded_norm.trim_start_matches('/');
        if !decoded_trimmed.is_empty()
            && let Some(&idx) = self.exact.get(decoded_trimmed)
        {
            return Some(idx);
        }
        let decoded_collapsed = collapse_zip_path(decoded_trimmed);
        if !decoded_collapsed.is_empty()
            && let Some(&idx) = self.exact.get(&decoded_collapsed)
        {
            return Some(idx);
        }

        let mut best_idx: Option<usize> = None;
        for cand in [trimmed, &collapsed, decoded_trimmed, &decoded_collapsed] {
            if !cand.is_empty()
                && let Some(&idx) = self.lc_normalized.get(&cand.to_lowercase())
            {
                best_idx = Some(best_idx.map_or(idx, |b| b.min(idx)));
            }
        }
        best_idx
    }
}

/// Opens a ZIP entry using a pre-built `ZipEntryIndex` in O(1) while preserving exact
/// normalization and case-insensitive fallback semantics.
pub(crate) fn open_zip_entry_indexed<'a, R: Read + std::io::Seek>(
    archive: &'a mut ZipArchive<R>,
    index: &ZipEntryIndex,
    raw_path: &str,
) -> zip::result::ZipResult<zip::read::ZipFile<'a, R>> {
    match index.resolve(raw_path) {
        Some(idx) => archive.by_index(idx),
        None => Err(zip::result::ZipError::FileNotFound),
    }
}

/// Opens a ZIP entry with tolerant path normalization: exact match -> backslash/leading-slash
/// normalization -> `.`/`..` collapse -> percent-decoding -> case-insensitive scan.
pub(crate) fn open_zip_entry<'a, R: Read + std::io::Seek>(
    archive: &'a mut ZipArchive<R>,
    raw_path: &str,
) -> zip::result::ZipResult<zip::read::ZipFile<'a, R>> {
    match resolve_zip_entry_index(archive, raw_path) {
        Some(idx) => archive.by_index(idx),
        None => Err(zip::result::ZipError::FileNotFound),
    }
}

/// Locates the package OPF file by parsing `META-INF/container.xml` under a shared decompression budget.
pub fn find_opf_path_with_budget<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    budget: &mut DecompressionBudget,
) -> Result<String, EpubError> {
    let mut entry = open_zip_entry(archive, "META-INF/container.xml")
        .map_err(|_| EpubError::Invalid("META-INF/container.xml not found".to_string()))?;

    let content = read_entry_string(&mut entry, MAX_METADATA_BYTES, budget)?;

    let mut xml_reader = XmlReader::from_str(&content);
    let mut buf = Vec::new();

    loop {
        match xml_reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let name = e.local_name();
                if name.as_ref() == "rootfile" {
                    for attr in e.attributes().flatten() {
                        if attr.key.as_ref() == "full-path" {
                            let path = crate::epub::unescape_attr_value(&attr);
                            return Ok(path);
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(EpubError::Xml(e.to_string())),
            _ => {}
        }
        buf.clear();
    }

    Err(EpubError::Invalid(
        "No rootfile element found in container.xml".to_string(),
    ))
}

/// Locates the package OPF file by parsing `META-INF/container.xml`.
pub fn find_opf_path<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<String, EpubError> {
    let mut budget = DecompressionBudget::new(MAX_EPUB_UNCOMPRESSED_TOTAL);
    find_opf_path_with_budget(archive, &mut budget)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Cursor, Write};
    use zip::write::{SimpleFileOptions, ZipWriter};

    #[test]
    fn test_resolve_zip_path_root_relative_and_parent_segments() {
        assert_eq!(
            resolve_zip_path("OEBPS", "/Images/cover.jpg"),
            "Images/cover.jpg"
        );
        assert_eq!(
            resolve_zip_path("OEBPS/Text", "\\OEBPS\\Styles\\main.css"),
            "OEBPS/Styles/main.css"
        );
        assert_eq!(resolve_zip_path("OEBPS", "../Images/a.jpg"), "Images/a.jpg");
        assert_eq!(
            resolve_zip_path("OEBPS/Text", "../Images/a.jpg"),
            "OEBPS/Images/a.jpg"
        );
    }

    #[test]
    fn test_open_zip_entry_tolerant_lookup() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            zip.start_file("OEBPS/Text/My Chapter.xhtml", opts).unwrap();
            zip.write_all(b"<html/>").unwrap();
            zip.start_file("OEBPS/Images/Cover.JPG", opts).unwrap();
            zip.write_all(b"img").unwrap();
            zip.finish().unwrap();
        }
        let mut archive = ZipArchive::new(Cursor::new(buf.into_inner())).unwrap();

        assert!(open_zip_entry(&mut archive, "OEBPS/Text/My Chapter.xhtml").is_ok());
        assert!(open_zip_entry(&mut archive, "/OEBPS/Text/My%20Chapter.xhtml").is_ok());
        assert!(open_zip_entry(&mut archive, "OEBPS\\Text\\./sub/../My%20Chapter.xhtml").is_ok());
        assert!(open_zip_entry(&mut archive, "oebps/images/cover.jpg").is_ok());
        assert!(open_zip_entry(&mut archive, "missing/file.xhtml").is_err());
    }

    #[test]
    fn test_p2_16_read_entry_bytes_rejects_zero_compressed_size_over_1mib() {
        // <= 1 MiB with compressed == 0 is allowed (e.g. tiny synthetic fixtures)
        let small = vec![b'a'; 64 * 1024];
        let mut small_cursor = Cursor::new(&small);
        let mut budget = DecompressionBudget::new(10 * 1024 * 1024);
        let ok = read_bounded_stream(
            &mut small_cursor,
            "small.xhtml",
            small.len() as u64,
            0,
            MAX_CHAPTER_XHTML_BYTES,
            &mut budget,
        )
        .expect("<= 1 MiB entry with zero compressed size must be allowed");
        assert_eq!(ok.len(), small.len());

        // > 1 MiB with compressed == 0 must be rejected with EpubError::Security
        let over_limit = vec![b'b'; (MAX_ZERO_COMPRESSED_ENTRY_BYTES as usize) + 1024];
        let mut over_cursor = Cursor::new(&over_limit);
        let mut budget2 = DecompressionBudget::new(10 * 1024 * 1024);
        let err = read_bounded_stream(
            &mut over_cursor,
            "bomb.xhtml",
            over_limit.len() as u64,
            0,
            MAX_CHAPTER_XHTML_BYTES,
            &mut budget2,
        )
        .expect_err("> 1 MiB entry with zero compressed size must be rejected");
        match err {
            EpubError::Security(msg) => {
                assert!(
                    msg.contains("zero compressed size"),
                    "Unexpected security message: {}",
                    msg
                );
            }
            other => panic!("Expected EpubError::Security, got {:?}", other),
        }
    }

    #[test]
    fn test_read_bounded_stream_rejects_sub_1mib_high_ratio_and_aggregate_budget() {
        // 1. Sub-1 MiB entry (> 64 KiB) with compressed > 0 but ratio > 100:1 is rejected
        let sub_1mib = vec![b'A'; 128 * 1024];
        let mut cursor = Cursor::new(&sub_1mib);
        let mut budget = DecompressionBudget::new(10 * 1024 * 1024);
        let err = read_bounded_stream(
            &mut cursor,
            "sub1mib_bomb.xhtml",
            sub_1mib.len() as u64,
            100,
            MAX_CHAPTER_XHTML_BYTES,
            &mut budget,
        )
        .expect_err("128 KiB entry with 100-byte compressed size (>100:1) must be rejected");
        assert!(matches!(
            err,
            EpubError::Security(ref msg) if msg.contains("compression ratio")
        ));

        // 2. Aggregate DecompressionBudget rejects > 1 MiB with zero compressed size
        let mut agg_zero = DecompressionBudget::new(10 * 1024 * 1024);
        assert!(agg_zero.charge(MIN_AGGREGATE_RATIO_CHECK_BYTES).is_ok());
        assert!(matches!(
            agg_zero.charge(1),
            Err(EpubError::Security(ref msg)) if msg.contains("zero compressed size")
        ));

        // 3. Aggregate DecompressionBudget rejects > 1 MiB when aggregate ratio > 100:1, allows <= 100:1
        let mut agg_ratio_bad = DecompressionBudget::new(10 * 1024 * 1024);
        agg_ratio_bad.charge_compressed(1024);
        assert!(matches!(
            agg_ratio_bad.charge(2 * 1024 * 1024),
            Err(EpubError::Security(ref msg)) if msg.contains("Aggregate archive compression ratio")
        ));

        let mut agg_ratio_ok = DecompressionBudget::new(10 * 1024 * 1024);
        agg_ratio_ok.charge_compressed(32 * 1024);
        assert!(agg_ratio_ok.charge(2 * 1024 * 1024).is_ok());
    }

    #[test]
    fn test_zip_entry_index_parity() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            for path in [
                "META-INF/container.xml",
                "OEBPS/Text/My Chapter.xhtml",
                "OEBPS/Images/Cover.JPG",
                "OEBPS/Styles/main.css",
                "OEBPS/Text/alt_CASE.xhtml",
                "OEBPS/Text/ALT_case.xhtml",
            ] {
                zip.start_file(path, opts).unwrap();
                zip.write_all(path.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
        }
        let archive = ZipArchive::new(Cursor::new(buf.into_inner())).unwrap();
        let index = ZipEntryIndex::build(&archive);

        for query in [
            "META-INF/container.xml",
            "OEBPS/Text/My Chapter.xhtml",
            "/OEBPS/Text/My%20Chapter.xhtml",
            "OEBPS\\Text\\./sub/../My%20Chapter.xhtml",
            "oebps/images/cover.jpg",
            "oebps/styles/../Styles/MAIN.CSS",
            "oebps/text/alt_case.xhtml",
            "OEBPS/Text/ALT_case.xhtml",
            "missing/file.xhtml",
            "",
        ] {
            assert_eq!(
                index.resolve(query),
                resolve_zip_entry_index(&archive, query),
                "ZipEntryIndex mismatch for {query:?}"
            );
        }
    }
}
