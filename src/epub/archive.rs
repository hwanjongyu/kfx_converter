//! EPUB zip archive handling, path traversal protection, and decompression bomb defenses.

use quick_xml::Reader as XmlReader;
use quick_xml::events::Event;
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use zip::ZipArchive;

/// Transparent `Read + Seek` adapter that counts actual bytes pulled via `Read::read`
/// into a shared atomic counter (ignoring `Seek` offsets).
pub(crate) struct CountingReader<R> {
    inner: R,
    bytes_read: Arc<AtomicU64>,
}

impl<R> CountingReader<R> {
    pub(crate) fn new(inner: R, bytes_read: Arc<AtomicU64>) -> Self {
        Self { inner, bytes_read }
    }
}

impl<R: Read> Read for CountingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.bytes_read.fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

impl<R: Seek> Seek for CountingReader<R> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(pos)
    }
}

pub(crate) fn open_counted_zip_archive<R: Read + Seek>(
    reader: R,
) -> Result<(ZipArchive<CountingReader<R>>, Arc<AtomicU64>), EpubError> {
    let bytes_read = Arc::new(AtomicU64::new(0));
    let counting = CountingReader::new(reader, Arc::clone(&bytes_read));
    let archive = ZipArchive::new(counting)?;
    Ok((archive, bytes_read))
}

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
    read_entry_bytes_counted(entry, max_entry_bytes, budget, None)
}

/// Streams a ZIP entry in bounded 64 KiB chunks while metering actual compressed bytes pulled
/// through `stream_counter` (or falling back to the ZIP header `compressed_size()` when `None`).
pub(crate) fn read_entry_bytes_counted<R: Read + ?Sized>(
    entry: &mut zip::read::ZipFile<'_, R>,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
    stream_counter: Option<&AtomicU64>,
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
        stream_counter,
    )
}

fn read_bounded_stream<R: Read>(
    reader: &mut R,
    entry_name: &str,
    declared_size: u64,
    fallback_compressed: u64,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
    stream_counter: Option<&AtomicU64>,
) -> Result<Vec<u8>, EpubError> {
    if stream_counter.is_none() {
        budget.charge_compressed(fallback_compressed);
    }
    let mut prev_stream_bytes = stream_counter
        .map(|c| c.load(Ordering::Relaxed))
        .unwrap_or(0);
    let mut entry_compressed: u64 = if stream_counter.is_some() {
        0
    } else {
        fallback_compressed
    };

    let mut out = Vec::with_capacity(declared_size.min(max_entry_bytes).min(64 * 1024) as usize);
    let mut entry_read: u64 = 0;
    let mut buf = [0u8; 64 * 1024];

    loop {
        match reader.read(&mut buf) {
            Ok(0) => {
                if let Some(counter) = stream_counter {
                    let delta = counter
                        .load(Ordering::Relaxed)
                        .saturating_sub(prev_stream_bytes);
                    budget.charge_compressed(delta);
                }
                break;
            }
            Ok(n) => {
                if let Some(counter) = stream_counter {
                    let now = counter.load(Ordering::Relaxed);
                    let delta = now.saturating_sub(prev_stream_bytes);
                    prev_stream_bytes = now;
                    entry_compressed = entry_compressed.saturating_add(delta);
                    budget.charge_compressed(delta);
                }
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
                    if entry_compressed == 0 {
                        return Err(EpubError::Security(format!(
                            "Member '{}' exceeds {} byte limit with zero compressed size",
                            entry_name, MAX_ZERO_COMPRESSED_ENTRY_BYTES
                        )));
                    }
                    let ratio = (entry_read as f64) / (entry_compressed as f64);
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
    read_entry_string_counted(entry, max_entry_bytes, budget, None)
}

pub(crate) fn read_entry_string_counted<R: Read + ?Sized>(
    entry: &mut zip::read::ZipFile<'_, R>,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
    stream_counter: Option<&AtomicU64>,
) -> Result<String, EpubError> {
    let bytes = read_entry_bytes_counted(entry, max_entry_bytes, budget, stream_counter)?;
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
    read_entry_string_lossy_fallback_counted(
        entry,
        max_entry_bytes,
        budget,
        chapter_path,
        None,
        None,
    )
}

pub(crate) fn read_entry_string_lossy_fallback_counted<R: Read + ?Sized>(
    entry: &mut zip::read::ZipFile<'_, R>,
    max_entry_bytes: u64,
    budget: &mut DecompressionBudget,
    chapter_path: &str,
    stream_counter: Option<&AtomicU64>,
    warnings: Option<&mut Vec<String>>,
) -> Result<String, EpubError> {
    let bytes = read_entry_bytes_counted(entry, max_entry_bytes, budget, stream_counter)?;
    match String::from_utf8(bytes) {
        Ok(s) => Ok(s),
        Err(e) => {
            let warning = format!(
                "Chapter '{}' is not valid UTF-8; decoded using Windows-1252 fallback.",
                chapter_path
            );
            if let Some(collector) = warnings {
                collector.push(warning);
            } else {
                eprintln!("Warning: {}", warning);
            }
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
    find_opf_path_with_budget_counted(archive, budget, None)
}

pub(crate) fn find_opf_path_with_budget_counted<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    budget: &mut DecompressionBudget,
    stream_counter: Option<&AtomicU64>,
) -> Result<String, EpubError> {
    find_opf_path_with_budget_counted_and_warnings(archive, budget, stream_counter, None)
}

pub(crate) fn find_opf_path_with_budget_counted_and_warnings<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
    budget: &mut DecompressionBudget,
    stream_counter: Option<&AtomicU64>,
    warnings: Option<&mut Vec<String>>,
) -> Result<String, EpubError> {
    let mut entry = open_zip_entry(archive, "META-INF/container.xml")
        .map_err(|_| EpubError::Invalid("META-INF/container.xml not found".to_string()))?;

    let content =
        read_entry_string_counted(&mut entry, MAX_METADATA_BYTES, budget, stream_counter)?;

    let mut xml_reader = XmlReader::from_str(&content);
    let mut buf = Vec::new();
    let mut first_rootfile: Option<String> = None;
    let mut preferred_rootfile: Option<String> = None;
    let mut rootfile_count = 0usize;

    loop {
        match xml_reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) | Ok(Event::Empty(ref e)) => {
                let name = e.local_name();
                if name.as_ref() == "rootfile" {
                    let mut full_path: Option<String> = None;
                    let mut media_type: Option<String> = None;
                    for attr in e.attributes().flatten() {
                        match attr.key.as_ref() {
                            "full-path" => {
                                let p = crate::epub::unescape_attr_value(&attr);
                                if !p.trim().is_empty() {
                                    full_path = Some(p);
                                }
                            }
                            "media-type" => {
                                media_type = Some(crate::epub::unescape_attr_value(&attr));
                            }
                            _ => {}
                        }
                    }
                    if let Some(path) = full_path {
                        rootfile_count += 1;
                        if first_rootfile.is_none() {
                            first_rootfile = Some(path.clone());
                        }
                        if preferred_rootfile.is_none()
                            && media_type.as_deref().is_some_and(|m| {
                                m.trim()
                                    .eq_ignore_ascii_case("application/oebps-package+xml")
                            })
                        {
                            preferred_rootfile = Some(path);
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

    let selected = preferred_rootfile.or(first_rootfile).ok_or_else(|| {
        EpubError::Invalid("No rootfile element found in container.xml".to_string())
    })?;

    if rootfile_count > 1 {
        let msg = format!(
            "MULTI_RENDITION: container.xml declares {} rootfile entries; using '{}'",
            rootfile_count, selected
        );
        if let Some(w) = warnings {
            w.push(msg);
        }
    }

    Ok(selected)
}

/// Locates the package OPF file by parsing `META-INF/container.xml`.
pub fn find_opf_path<R: Read + std::io::Seek>(
    archive: &mut ZipArchive<R>,
) -> Result<String, EpubError> {
    let mut budget = DecompressionBudget::new(MAX_EPUB_UNCOMPRESSED_TOTAL);
    find_opf_path_with_budget(archive, &mut budget)
}

/// Patches the `compressed_size` (u32 LE) in every Local File Header (`PK\x03\x04`) and
/// Central Directory File Header (`PK\x01\x02`) whose entry name matches `target_name`.
#[cfg(test)]
pub(crate) fn spoof_zip_compressed_size(
    zip_bytes: &mut [u8],
    target_name: &str,
    spoofed_compressed: u32,
) {
    let name_bytes = target_name.as_bytes();
    let spoof_le = spoofed_compressed.to_le_bytes();
    let mut patched_lfh = 0usize;
    let mut patched_cd = 0usize;

    for i in 0..zip_bytes.len().saturating_sub(30) {
        if &zip_bytes[i..i + 4] == b"PK\x03\x04" {
            let name_len = u16::from_le_bytes([zip_bytes[i + 26], zip_bytes[i + 27]]) as usize;
            let start = i + 30;
            if start + name_len <= zip_bytes.len()
                && &zip_bytes[start..start + name_len] == name_bytes
            {
                zip_bytes[i + 18..i + 22].copy_from_slice(&spoof_le);
                patched_lfh += 1;
            }
        } else if i + 46 <= zip_bytes.len() && &zip_bytes[i..i + 4] == b"PK\x01\x02" {
            let name_len = u16::from_le_bytes([zip_bytes[i + 28], zip_bytes[i + 29]]) as usize;
            let start = i + 46;
            if start + name_len <= zip_bytes.len()
                && &zip_bytes[start..start + name_len] == name_bytes
            {
                zip_bytes[i + 20..i + 24].copy_from_slice(&spoof_le);
                patched_cd += 1;
            }
        }
    }
    assert_eq!(patched_lfh, 1, "Expected 1 LFH match for {target_name}");
    assert_eq!(patched_cd, 1, "Expected 1 CD match for {target_name}");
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
            None,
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
            None,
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
            None,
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

    #[test]
    fn test_counted_zip_archive_rejects_spoofed_compressed_size_deflate_bomb() {
        let payload = vec![b'A'; 256 * 1024];
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("OEBPS/bomb.xhtml", opts).unwrap();
            zip.write_all(&payload).unwrap();
            zip.finish().unwrap();
        }
        let mut zip_bytes = buf.into_inner();
        let spoofed_compressed: u32 = 50_000_000;
        spoof_zip_compressed_size(&mut zip_bytes, "OEBPS/bomb.xhtml", spoofed_compressed);

        let (mut archive, stream_counter) =
            open_counted_zip_archive(Cursor::new(zip_bytes)).unwrap();
        let mut entry = archive.by_index(0).unwrap();
        assert_eq!(entry.compressed_size(), u64::from(spoofed_compressed));

        let mut budget = DecompressionBudget::new(MAX_EPUB_UNCOMPRESSED_TOTAL);
        let err = read_entry_bytes_counted(
            &mut entry,
            MAX_CHAPTER_XHTML_BYTES,
            &mut budget,
            Some(&stream_counter),
        )
        .expect_err(
            "Counted ZIP read must reject deflate bomb despite spoofed header compressed_size",
        );
        assert!(
            matches!(err, EpubError::Security(ref msg) if msg.contains("actual compression ratio")),
            "Expected actual compression ratio Security error, got {:?}",
            err
        );
    }

    #[test]
    fn test_counted_zip_archive_catches_sub_threshold_spoofed_header_and_meters_stored_stream() {
        // 1. A 256 KiB deflated bomb (~250 compressed bytes) with header compressed_size spoofed
        //    to 3,000 bytes yields a header ratio of 87.4:1 (<= 100:1 MAX_COMPRESSION_RATIO),
        //    which would bypass header-only checks. CountingReader meters actual compressed bytes
        //    and rejects it.
        let bomb_payload = vec![b'A'; 256 * 1024];
        let mut bomb_buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut bomb_buf);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            zip.start_file("OEBPS/sneaky.xhtml", opts).unwrap();
            zip.write_all(&bomb_payload).unwrap();
            zip.finish().unwrap();
        }
        let mut bomb_zip = bomb_buf.into_inner();
        spoof_zip_compressed_size(&mut bomb_zip, "OEBPS/sneaky.xhtml", 3_000);

        let (mut archive, stream_counter) =
            open_counted_zip_archive(Cursor::new(bomb_zip)).unwrap();
        let mut entry = archive.by_index(0).unwrap();
        assert_eq!(entry.compressed_size(), 3_000);

        let mut budget = DecompressionBudget::new(MAX_EPUB_UNCOMPRESSED_TOTAL);
        let err = read_entry_bytes_counted(
            &mut entry,
            MAX_CHAPTER_XHTML_BYTES,
            &mut budget,
            Some(&stream_counter),
        )
        .expect_err("CountingReader must reject bomb even when spoofed header ratio is < 100:1");
        assert!(
            matches!(err, EpubError::Security(ref msg) if msg.contains("actual compression ratio")),
            "Expected actual compression ratio Security error, got {:?}",
            err
        );

        // 2. Valid Stored entry > 64 KiB meters exact compressed stream bytes into budget
        let stored_payload = vec![b'S'; 128 * 1024];
        let mut stored_buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut stored_buf);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            zip.start_file("OEBPS/image.bin", opts).unwrap();
            zip.write_all(&stored_payload).unwrap();
            zip.finish().unwrap();
        }
        let (mut stored_archive, stored_counter) =
            open_counted_zip_archive(Cursor::new(stored_buf.into_inner())).unwrap();
        let mut stored_entry = stored_archive.by_index(0).unwrap();
        let mut stored_budget = DecompressionBudget::new(MAX_EPUB_UNCOMPRESSED_TOTAL);
        let read_back = read_entry_bytes_counted(
            &mut stored_entry,
            MAX_CHAPTER_XHTML_BYTES,
            &mut stored_budget,
            Some(&stored_counter),
        )
        .expect("Valid Stored entry > 64 KiB must succeed under CountingReader");
        assert_eq!(read_back.len(), stored_payload.len());
        assert_eq!(stored_budget.total_compressed, stored_payload.len() as u64);
        assert_eq!(
            stored_budget.total_decompressed,
            stored_payload.len() as u64
        );
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;
    use std::io::{Cursor, Write};
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    proptest! {
        // INV: WEB-6, commit be7ab6b
        #[test]
        fn prop_decompression_budget_charge_no_overflow_and_bounds(
            max_total in 0u64..=(2 * MIN_AGGREGATE_RATIO_CHECK_BYTES),
            ops in prop::collection::vec((any::<bool>(), any::<u64>()), 0..=32),
        ) {
            let mut budget = DecompressionBudget::new(max_total);
            for (is_comp, bytes) in ops {
                if is_comp {
                    let prev = budget.total_compressed;
                    budget.charge_compressed(bytes);
                    prop_assert!(budget.total_compressed >= prev);
                } else {
                    let prev = budget.total_decompressed;
                    if budget.charge(bytes).is_ok() {
                        prop_assert!(budget.total_decompressed <= max_total);
                        prop_assert_eq!(budget.total_decompressed, prev.checked_add(bytes).unwrap());
                        if budget.total_decompressed > MIN_AGGREGATE_RATIO_CHECK_BYTES {
                            prop_assert!(budget.total_compressed > 0);
                            let ratio = (budget.total_decompressed as f64)
                                / (budget.total_compressed as f64);
                            prop_assert!(ratio <= MAX_COMPRESSION_RATIO);
                        }
                    } else {
                        // Rejected charge leaves total_decompressed unchanged.
                        prop_assert_eq!(budget.total_decompressed, prev);
                    }
                }
            }
        }

        // INV: WEB-7, commit 5d79461 (ZipEntryIndex::resolve parity & bounds)
        #[test]
        fn prop_zip_entry_index_exact_before_fallback_and_in_bounds(
            raw_keys in prop::collection::btree_set("[a-zA-Z]{2,8}/[a-zA-Z]{2,8}\\.xhtml", 1..=8),
            reverse in any::<bool>(),
        ) {
            let mut keys: Vec<String> = raw_keys.into_iter().collect();
            if reverse {
                keys.reverse();
            }
            let mut buf = Cursor::new(Vec::new());
            {
                let mut zip = ZipWriter::new(&mut buf);
                let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
                for k in &keys {
                    zip.start_file(k, opts).unwrap();
                    zip.write_all(b"x").unwrap();
                }
                zip.finish().unwrap();
            }
            let archive = ZipArchive::new(Cursor::new(buf.into_inner())).unwrap();
            let index = ZipEntryIndex::build(&archive);
            for k in &keys {
                let resolved = index.resolve(k);
                prop_assert!(resolved.is_some());
                let idx = resolved.unwrap();
                prop_assert!(idx < archive.len());
                prop_assert_eq!(resolved, archive.index_for_name(k));
            }
            prop_assert_eq!(index.resolve(""), None);
        }

        // INV: WEB-6, commit 55507b4 (CountingReader exact byte count ignoring Seek)
        #[test]
        fn prop_counting_reader_tracks_exact_bytes_read(
            data in prop::collection::vec(any::<u8>(), 0..=512),
            chunk_sz in 1usize..=64,
        ) {
            let counter = Arc::new(AtomicU64::new(0));
            let mut r = CountingReader::new(Cursor::new(data.clone()), Arc::clone(&counter));
            let mut buf = vec![0u8; chunk_sz];
            let mut total = 0u64;
            loop {
                let n = r.read(&mut buf).unwrap();
                if n == 0 {
                    break;
                }
                total += n as u64;
            }
            // Seek must not affect counted bytes.
            r.seek(SeekFrom::Start(0)).unwrap();
            prop_assert_eq!(counter.load(Ordering::Relaxed), data.len() as u64);
            prop_assert_eq!(total, data.len() as u64);
        }
    }

    #[test]
    fn test_find_opf_path_multi_rendition_prefers_epub_package_and_warns() {
        let mut buf = Cursor::new(Vec::new());
        {
            let mut zip = ZipWriter::new(&mut buf);
            let opts = SimpleFileOptions::default();
            zip.start_file("META-INF/container.xml", opts).unwrap();
            zip.write_all(
                br#"<?xml version="1.0"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/alt.xml" media-type="application/xml"/>
    <rootfile full-path="OEBPS/primary.opf" media-type="application/oebps-package+xml"/>
    <rootfile full-path="OEBPS/secondary.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
            )
            .unwrap();
            zip.finish().unwrap();
        }
        let mut archive = ZipArchive::new(Cursor::new(buf.into_inner())).unwrap();
        let mut budget = DecompressionBudget::new(MAX_EPUB_UNCOMPRESSED_TOTAL);
        let mut warnings = Vec::new();
        let selected = find_opf_path_with_budget_counted_and_warnings(
            &mut archive,
            &mut budget,
            None,
            Some(&mut warnings),
        )
        .unwrap();
        assert_eq!(selected, "OEBPS/primary.opf");
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("MULTI_RENDITION"));
    }
}
