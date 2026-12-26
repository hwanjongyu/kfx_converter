//! EPUB Archive and Package Reader
//!
//! Provides safe inspection, zip bomb guards, OPF/NCX parsing,
//! and transformation of EPUB 2/3 documents into `BookIR`.

use std::collections::{HashMap, HashSet};
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
#[cfg(not(target_arch = "wasm32"))]
use std::io::BufReader;
use std::io::{Cursor, Read, Seek};
use std::path::Path;
use std::sync::atomic::AtomicU64;
use thiserror::Error;
use zip::ZipArchive;

use crate::css::CssStylesheet;
#[cfg(not(target_arch = "wasm32"))]
use crate::ir::BookMetadata;
use crate::ir::{Block, BookIR, PageEntry, ResourceAsset, Section, TocItem};

fn normalized_base_mime(mime_type: &str) -> String {
    mime_type
        .split(';')
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
}

fn is_xhtml_manifest_item(item: &opf::ManifestItem) -> bool {
    let mime = normalized_base_mime(&item.media_type);
    if matches!(mime.as_str(), "application/xhtml+xml" | "text/html") {
        return true;
    }
    let href_lc = item.href.to_ascii_lowercase();
    (mime.is_empty() || mime == "application/xml" || mime == "text/xml")
        && (href_lc.ends_with(".xhtml") || href_lc.ends_with(".html") || href_lc.ends_with(".htm"))
}

fn is_supported_spine_raster_mime(mime_type: &str) -> bool {
    matches!(
        normalized_base_mime(mime_type).as_str(),
        "image/jpeg" | "image/jpg" | "image/png" | "image/gif"
    )
}

fn is_unsupported_raster_mime(mime_type: &str) -> bool {
    matches!(
        normalized_base_mime(mime_type).as_str(),
        "image/avif" | "image/jxl" | "image/webp" | "image/tiff" | "image/tif"
    )
}

const MAX_FALLBACK_HOPS: usize = 16;

fn resolve_spine_fallback<'a>(
    start_id: &'a str,
    manifest: &'a HashMap<String, opf::ManifestItem>,
    warnings: &mut Option<&mut Vec<String>>,
) -> Option<&'a opf::ManifestItem> {
    let mut visited: HashSet<&'a str> = HashSet::new();
    let mut current_id = start_id;
    let mut hops = 0usize;

    loop {
        if !visited.insert(current_id) {
            if let Some(w) = warnings.as_deref_mut() {
                w.push(format!(
                    "FALLBACK_CYCLE: cyclic manifest fallback chain detected involving '{}'",
                    current_id
                ));
            }
            return None;
        }
        if hops >= MAX_FALLBACK_HOPS {
            if let Some(w) = warnings.as_deref_mut() {
                w.push(format!(
                    "FALLBACK_LIMIT: manifest fallback chain starting at '{}' exceeded {} hops",
                    start_id, MAX_FALLBACK_HOPS
                ));
            }
            return None;
        }
        hops += 1;
        let item = manifest.get(current_id)?;
        if is_xhtml_manifest_item(item) || is_supported_spine_raster_mime(&item.media_type) {
            return Some(item);
        }
        match item.fallback.as_deref() {
            Some(fb_id) => {
                if !manifest.contains_key(fb_id) {
                    if let Some(w) = warnings.as_deref_mut() {
                        w.push(format!(
                            "FALLBACK_MISSING: manifest item '{}' references missing fallback '{}'",
                            item.id, fb_id
                        ));
                    }
                    return None;
                }
                current_id = fb_id;
            }
            None => {
                if let Some(w) = warnings.as_deref_mut() {
                    w.push(format!(
                        "FOREIGN_SPINE_SKIPPED: spine item '{}' ({}) has no supported fallback and was skipped",
                        item.id, item.media_type
                    ));
                }
                return None;
            }
        }
    }
}

pub mod archive;
pub(crate) mod css_style;
pub(crate) mod dropcap;
pub mod nav;
pub mod opf;
pub(crate) mod ruby;
pub mod xhtml;

pub use archive::*;
pub use nav::*;
pub use opf::*;
pub use xhtml::*;

pub(crate) use crate::util::{decode_general_ref, unescape_attr_value};
pub use crate::util::{decode_html_entities, unescape_xml_or_html};

#[derive(Error, Debug)]
pub enum EpubError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP format error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Security error: {0}")]
    Security(String),
    #[error("Invalid EPUB: {0}")]
    Invalid(String),
    #[error("XML parse error: {0}")]
    Xml(String),
}

/// Output of reading an EPUB file, pairing the unnormalized `BookIR` with any
/// non-fatal parsing or character-decoding warnings.
#[derive(Debug, Clone)]
pub struct EpubReadOutcome {
    pub book: BookIR,
    pub warnings: Vec<String>,
}

/// Reads an EPUB archive and constructs a `BookIR`.
pub struct EpubReader;

impl EpubReader {
    /// Fast-path to extract only metadata (title, author, identifier, language) without parsing chapters or assets.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_metadata_from_file<P: AsRef<Path>>(path: P) -> Result<BookMetadata, EpubError> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        let (mut archive, stream_counter) = archive::open_counted_zip_archive(reader)?;

        let num_files = archive.len();
        if num_files > MAX_EPUB_FILES {
            return Err(EpubError::Security(format!(
                "Archive contains {} files, exceeding limit of {}",
                num_files, MAX_EPUB_FILES
            )));
        }

        let mut budget = DecompressionBudget::new(MAX_EPUB_UNCOMPRESSED_TOTAL);
        let opf_path = archive::find_opf_path_with_budget_counted(
            &mut archive,
            &mut budget,
            Some(&stream_counter),
        )?;
        let opf_content = {
            let mut entry = archive::open_zip_entry(&mut archive, &opf_path)
                .map_err(|_| EpubError::Invalid(format!("OPF file not found: {}", opf_path)))?;
            archive::read_entry_string_counted(
                &mut entry,
                MAX_METADATA_BYTES,
                &mut budget,
                Some(&stream_counter),
            )?
        };

        let (metadata, _, _) = Self::parse_opf(&opf_content)?;
        Ok(metadata)
    }

    /// Opens and parses an EPUB file into an unnormalized `BookIR`.
    /// Callers should invoke [`BookIR::normalize`] before packaging or Word Wise generation.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_from_file<P: AsRef<Path>>(path: P) -> Result<BookIR, EpubError> {
        Self::read_from_file_with_warnings(path).map(|o| o.book)
    }

    /// Opens and parses an EPUB file into an unnormalized `BookIR` alongside any non-fatal warnings.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn read_from_file_with_warnings<P: AsRef<Path>>(
        path: P,
    ) -> Result<EpubReadOutcome, EpubError> {
        Self::read_from_file_with_total_limit_and_warnings(path, MAX_EPUB_UNCOMPRESSED_TOTAL)
    }

    /// Opens and parses an EPUB file enforcing a caller-specified cumulative uncompressed budget.
    #[cfg(all(test, not(target_arch = "wasm32")))]
    pub(crate) fn read_from_file_with_total_limit<P: AsRef<Path>>(
        path: P,
        max_total_bytes: u64,
    ) -> Result<BookIR, EpubError> {
        Self::read_from_file_with_total_limit_and_warnings(path, max_total_bytes).map(|o| o.book)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn read_from_file_with_total_limit_and_warnings<P: AsRef<Path>>(
        path: P,
        max_total_bytes: u64,
    ) -> Result<EpubReadOutcome, EpubError> {
        let file = File::open(path)?;
        let reader = BufReader::new(file);
        Self::read_from_reader_with_total_limit_and_warnings(reader, max_total_bytes)
    }

    /// Parses an EPUB archive from any seekable reader alongside any non-fatal warnings.
    pub fn read_from_reader_with_warnings<R: Read + Seek>(
        reader: R,
    ) -> Result<EpubReadOutcome, EpubError> {
        Self::read_from_reader_with_total_limit_and_warnings(reader, MAX_EPUB_UNCOMPRESSED_TOTAL)
    }

    /// Parses an EPUB archive from any seekable reader under an explicit cumulative budget.
    pub(crate) fn read_from_reader_with_total_limit_and_warnings<R: Read + Seek>(
        reader: R,
        max_total_bytes: u64,
    ) -> Result<EpubReadOutcome, EpubError> {
        let (mut archive, stream_counter) = archive::open_counted_zip_archive(reader)?;
        let mut warnings = Vec::new();
        let book = Self::read_from_archive_inner(
            &mut archive,
            Some(&stream_counter),
            max_total_bytes,
            false,
            Some(&mut warnings),
        )?;
        Ok(EpubReadOutcome { book, warnings })
    }

    /// Parses an EPUB archive directly from an in-memory byte slice alongside any non-fatal warnings.
    pub fn read_from_bytes_with_warnings(bytes: &[u8]) -> Result<EpubReadOutcome, EpubError> {
        Self::read_from_reader_with_warnings(Cursor::new(bytes))
    }

    /// Parses a counted EPUB `ZipArchive` under an explicit cumulative decompression budget.
    #[cfg(test)]
    pub(crate) fn read_from_counted_archive_with_limit<R: Read + std::io::Seek>(
        archive: &mut ZipArchive<archive::CountingReader<R>>,
        stream_counter: &AtomicU64,
        max_total_bytes: u64,
        skip_prescan: bool,
    ) -> Result<BookIR, EpubError> {
        Self::read_from_archive_inner(
            archive,
            Some(stream_counter),
            max_total_bytes,
            skip_prescan,
            None,
        )
    }

    /// Parses an opened EPUB `ZipArchive` under an explicit cumulative decompression budget.
    #[cfg(test)]
    pub(crate) fn read_from_archive_with_limit<R: Read + std::io::Seek>(
        archive: &mut ZipArchive<R>,
        max_total_bytes: u64,
        skip_prescan: bool,
    ) -> Result<BookIR, EpubError> {
        Self::read_from_archive_inner(archive, None, max_total_bytes, skip_prescan, None)
    }

    fn read_from_archive_inner<R: Read + std::io::Seek>(
        archive: &mut ZipArchive<R>,
        stream_counter: Option<&AtomicU64>,
        max_total_bytes: u64,
        skip_prescan: bool,
        mut warnings: Option<&mut Vec<String>>,
    ) -> Result<BookIR, EpubError> {
        // 1. Zip bomb & security guardrails
        let mut deferred_ratio_errors: HashMap<usize, String> = HashMap::new();
        let mut entry_sizes: Vec<(u64, u64)> = Vec::new();
        let mut deferred_aggregate_ratio_error: Option<String> = None;
        if !skip_prescan {
            let num_files = archive.len();
            if num_files > MAX_EPUB_FILES {
                return Err(EpubError::Security(format!(
                    "Archive contains {} files, exceeding limit of {}",
                    num_files, MAX_EPUB_FILES
                )));
            }

            entry_sizes.reserve(num_files);
            let mut total_uncompressed: u64 = 0;
            let mut total_compressed: u64 = 0;
            for i in 0..num_files {
                let entry = archive.by_index_raw(i)?;
                let entry_name = entry
                    .name()
                    .unwrap_or(std::borrow::Cow::Borrowed("<invalid-name>"));
                let size = entry.size();
                let compressed = entry.compressed_size();
                entry_sizes.push((size, compressed));

                if size > MAX_EPUB_FILE_SIZE {
                    return Err(EpubError::Security(format!(
                        "Member '{}' exceeds maximum file size limit",
                        entry_name
                    )));
                }

                if size > archive::MAX_ZERO_COMPRESSED_ENTRY_BYTES {
                    if compressed == 0 {
                        return Err(EpubError::Security(format!(
                            "Member '{}' declares {} bytes with zero compressed size",
                            entry_name, size
                        )));
                    }
                    let ratio = (size as f64) / (compressed as f64);
                    if ratio > MAX_COMPRESSION_RATIO {
                        deferred_ratio_errors.insert(
                            i,
                            format!(
                                "Member '{}' has compression ratio {:.1}:1 exceeding limit",
                                entry_name, ratio
                            ),
                        );
                    }
                }

                total_compressed = total_compressed.saturating_add(compressed);
                total_uncompressed = total_uncompressed.checked_add(size).ok_or_else(|| {
                    EpubError::Security("Total uncompressed size overflows u64 limit".to_string())
                })?;
                if total_uncompressed > max_total_bytes {
                    return Err(EpubError::Security(format!(
                        "Total uncompressed size ({} bytes) exceeds {} byte limit",
                        total_uncompressed, max_total_bytes
                    )));
                }
                if total_uncompressed > archive::MIN_AGGREGATE_RATIO_CHECK_BYTES {
                    if total_compressed == 0 {
                        return Err(EpubError::Security(format!(
                            "Total uncompressed size ({} bytes) exceeds 1 MiB with zero compressed size",
                            total_uncompressed
                        )));
                    }
                    let total_ratio = (total_uncompressed as f64) / (total_compressed as f64);
                    if total_ratio > MAX_COMPRESSION_RATIO
                        && deferred_aggregate_ratio_error.is_none()
                    {
                        deferred_aggregate_ratio_error = Some(format!(
                            "Aggregate archive compression ratio {:.1}:1 exceeds {:.1}:1 limit",
                            total_ratio, MAX_COMPRESSION_RATIO
                        ));
                    }
                }
            }
        }

        // 2. Locate OPF file via META-INF/container.xml and build ZipEntryIndex once
        let mut budget = DecompressionBudget::new(max_total_bytes);
        let zip_index = archive::ZipEntryIndex::build(archive);

        if let Some(container_idx) = zip_index.resolve("META-INF/container.xml")
            && let Some(msg) = deferred_ratio_errors.get(&container_idx)
        {
            return Err(EpubError::Security(msg.clone()));
        }

        let opf_path = match archive::find_opf_path_with_budget_counted_and_warnings(
            archive,
            &mut budget,
            stream_counter,
            warnings.as_deref_mut(),
        ) {
            Ok(p) => p,
            Err(e) => {
                if let Some((_, msg)) = deferred_ratio_errors.iter().min_by_key(|(k, _)| **k) {
                    return Err(EpubError::Security(msg.clone()));
                }
                return Err(e);
            }
        };
        let opf_norm = opf_path.replace('\\', "/");
        let opf_dir = Path::new(&opf_norm)
            .parent()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default();

        if let Some(opf_idx) = zip_index.resolve(&opf_path)
            && let Some(msg) = deferred_ratio_errors.get(&opf_idx)
        {
            return Err(EpubError::Security(msg.clone()));
        }

        // 3. Read and parse OPF file
        let opf_content = {
            let mut entry = archive::open_zip_entry_indexed(archive, &zip_index, &opf_path)
                .map_err(|_| EpubError::Invalid(format!("OPF file not found: {}", opf_path)))?;
            archive::read_entry_string_counted(
                &mut entry,
                MAX_METADATA_BYTES,
                &mut budget,
                stream_counter,
            )?
        };

        let opf::OpfPackage {
            mut metadata,
            manifest,
            spine,
            guide,
        } = opf::parse_opf_full(&opf_content)?;
        let mut manifest_items: Vec<&opf::ManifestItem> = manifest.values().collect();
        manifest_items.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.href.cmp(&b.href)));

        // Emit structured warnings for Tier 3 / unsupported OPF features.
        if metadata.rendition_layout.as_deref() == Some("pre-paginated")
            && let Some(w) = warnings.as_deref_mut()
        {
            w.push(
                "FXL_NOT_SUPPORTED: rendition:layout=\"pre-paginated\" is not natively supported in reflowable KFX"
                    .to_string(),
            );
        }
        let mut warned_scripted = false;
        let mut warned_media_overlay = false;
        let mut warned_remote_resources = false;
        for item in &manifest_items {
            let props = item.properties.as_deref().unwrap_or("");
            if !warned_scripted && props.split_whitespace().any(|p| p == "scripted") {
                warned_scripted = true;
                if let Some(w) = warnings.as_deref_mut() {
                    w.push(format!(
                        "SCRIPTING_UNSUPPORTED: manifest item '{}' declares 'scripted'",
                        item.id
                    ));
                }
            }
            if !warned_media_overlay
                && (item.media_overlay.is_some()
                    || normalized_base_mime(&item.media_type) == "application/smil+xml")
            {
                warned_media_overlay = true;
                if let Some(w) = warnings.as_deref_mut() {
                    w.push(format!(
                        "MEDIA_OVERLAY_UNSUPPORTED: manifest item '{}' uses media overlays / SMIL",
                        item.id
                    ));
                }
            }
            if !warned_remote_resources && props.split_whitespace().any(|p| p == "remote-resources")
            {
                warned_remote_resources = true;
                if let Some(w) = warnings.as_deref_mut() {
                    w.push(format!(
                        "REMOTE_RESOURCES_SKIPPED: manifest item '{}' declares 'remote-resources'",
                        item.id
                    ));
                }
            }
            if is_unsupported_raster_mime(&item.media_type)
                && let Some(w) = warnings.as_deref_mut()
            {
                w.push(format!(
                    "UNSUPPORTED_IMAGE_FORMAT: manifest item '{}' uses unsupported image format '{}'",
                    item.id, item.media_type
                ));
            }
        }

        // Resolve spine fallback chains before checking deferred prescan ratio errors so
        // unreferenced/foreign binary members (e.g. .dmg/.psd) are never decompressed or
        // falsely rejected as zip bombs, while every actually extracted member remains
        // strictly protected by both header prescan and CountingReader streaming checks.
        let mut resolved_spine: Vec<(usize, &opf::SpineItem, &opf::ManifestItem)> =
            Vec::with_capacity(spine.len());
        for (idx, sp) in spine.iter().enumerate() {
            if let Some(resolved_item) = resolve_spine_fallback(&sp.idref, &manifest, &mut warnings)
            {
                resolved_spine.push((idx, sp, resolved_item));
            }
        }

        if !deferred_ratio_errors.is_empty() || deferred_aggregate_ratio_error.is_some() {
            let mut extracted_indices: HashSet<usize> = HashSet::new();
            if let Some(idx) = zip_index.resolve("META-INF/container.xml") {
                extracted_indices.insert(idx);
            }
            if let Some(idx) = zip_index.resolve(&opf_path) {
                extracted_indices.insert(idx);
            }
            for item in &manifest_items {
                let is_css = item.media_type == "text/css"
                    || item.href.to_ascii_lowercase().ends_with(".css");
                let is_nav = item
                    .properties
                    .as_deref()
                    .is_some_and(|p| p.split_whitespace().any(|t| t == "nav"))
                    || item.id == "nav"
                    || item.href.to_ascii_lowercase().ends_with("nav.xhtml");
                let is_ncx = item.media_type == "application/x-dtbncx+xml"
                    || item.id == "ncx"
                    || item.href.to_ascii_lowercase().ends_with(".ncx");
                let is_raster =
                    crate::ir::ResourceAsset::is_supported_raster_mime(&item.media_type);
                if is_css || is_nav || is_ncx || is_raster {
                    let full_path =
                        Self::resolve_zip_path(&opf_dir, &Self::decode_percent(&item.href));
                    if let Some(idx) = zip_index.resolve(&full_path) {
                        extracted_indices.insert(idx);
                    }
                }
            }
            for (_, _, resolved_item) in &resolved_spine {
                let full_path =
                    Self::resolve_zip_path(&opf_dir, &Self::decode_percent(&resolved_item.href));
                if let Some(idx) = zip_index.resolve(&full_path) {
                    extracted_indices.insert(idx);
                }
            }

            if let Some((_, msg)) = deferred_ratio_errors
                .iter()
                .filter(|(idx, _)| extracted_indices.contains(idx))
                .min_by_key(|(k, _)| **k)
            {
                return Err(EpubError::Security(msg.clone()));
            }
            if let Some(ref agg_msg) = deferred_aggregate_ratio_error {
                let mut ext_uncomp: u64 = 0;
                let mut ext_comp: u64 = 0;
                for &idx in &extracted_indices {
                    if let Some(&(s, c)) = entry_sizes.get(idx) {
                        ext_uncomp = ext_uncomp.saturating_add(s);
                        ext_comp = ext_comp.saturating_add(c);
                    }
                }
                if ext_uncomp > archive::MIN_AGGREGATE_RATIO_CHECK_BYTES
                    && (ext_comp == 0
                        || (ext_uncomp as f64) / (ext_comp as f64) > MAX_COMPRESSION_RATIO)
                {
                    return Err(EpubError::Security(agg_msg.clone()));
                }
            }
        }

        // 3b. Load manifest CSS files once in deterministic order and compile the fallback stylesheet
        let mut css_raw_by_path: HashMap<String, String> = HashMap::new();
        let mut css_lc_to_canonical: HashMap<String, String> = HashMap::new();
        let mut fallback_book_css = CssStylesheet::new();
        for item in &manifest_items {
            if item.media_type == "text/css" || item.href.to_ascii_lowercase().ends_with(".css") {
                let full_path = Self::resolve_zip_path(&opf_dir, &Self::decode_percent(&item.href));
                if let Ok(mut entry) =
                    archive::open_zip_entry_indexed(archive, &zip_index, &full_path)
                {
                    match archive::read_entry_string_counted(
                        &mut entry,
                        MAX_METADATA_BYTES,
                        &mut budget,
                        stream_counter,
                    ) {
                        Ok(s) => {
                            let decoded_path = Self::decode_percent(&full_path);
                            fallback_book_css.add_css(&s);
                            css_lc_to_canonical
                                .entry(full_path.to_lowercase())
                                .or_insert_with(|| full_path.clone());
                            if decoded_path != full_path {
                                css_lc_to_canonical
                                    .entry(decoded_path.to_lowercase())
                                    .or_insert_with(|| decoded_path.clone());
                                css_raw_by_path.insert(decoded_path, s.clone());
                            }
                            css_raw_by_path.insert(full_path, s);
                        }
                        Err(e @ EpubError::Security(_)) => return Err(e),
                        Err(_) => {}
                    }
                }
            }
        }
        let fallback_cache = crate::css::ElementStyleCache::new();
        let mut warned_font_face = false;
        if fallback_book_css.has_font_face() {
            warned_font_face = true;
            if let Some(w) = warnings.as_deref_mut() {
                w.push(
                    "EMBEDDED_FONT_SKIPPED: @font-face rule detected; using Kindle system fonts (Option A)"
                        .to_string(),
                );
            }
        }
        let mut linked_css_cache: HashMap<
            Vec<String>,
            (CssStylesheet, crate::css::ElementStyleCache),
        > = HashMap::new();

        // 4. Extract resources (images, fonts) and build href -> item_id lookup map
        let mut resources = HashMap::new();
        let mut href_to_id = HashMap::new();
        let mut href_lc_to_id = HashMap::new();
        for item in &manifest_items {
            let decoded_href = Self::decode_percent(&item.href);
            let full_path = Self::resolve_zip_path(&opf_dir, &decoded_href);
            let decoded_full_path = Self::decode_percent(&full_path);
            let clean_href = item.href.trim_start_matches("./").to_string();
            let decoded_clean_href = Self::decode_percent(&clean_href);

            for key in [
                full_path.as_str(),
                decoded_full_path.as_str(),
                item.href.as_str(),
                clean_href.as_str(),
                decoded_href.as_str(),
                decoded_clean_href.as_str(),
                item.id.as_str(),
            ] {
                href_lc_to_id.insert(key.to_lowercase(), item.id.clone());
            }

            href_to_id.insert(full_path.clone(), item.id.clone());
            href_to_id.insert(decoded_full_path, item.id.clone());
            href_to_id.insert(item.href.clone(), item.id.clone());
            href_to_id.insert(clean_href, item.id.clone());
            href_to_id.insert(decoded_href, item.id.clone());
            href_to_id.insert(decoded_clean_href, item.id.clone());
            href_to_id.insert(item.id.clone(), item.id.clone());

            if crate::ir::ResourceAsset::is_supported_raster_mime(&item.media_type)
                && let Ok(mut entry) =
                    archive::open_zip_entry_indexed(archive, &zip_index, &full_path)
            {
                match archive::read_entry_bytes_counted(
                    &mut entry,
                    MAX_EPUB_FILE_SIZE,
                    &mut budget,
                    stream_counter,
                ) {
                    Ok(data) => {
                        resources.insert(
                            item.id.clone(),
                            ResourceAsset {
                                id: item.id.clone(),
                                mime_type: item.media_type.clone(),
                                data,
                            },
                        );
                    }
                    Err(e @ EpubError::Security(_)) => return Err(e),
                    Err(_) => {}
                }
            }
        }
        // Insert bare filenames only as fallbacks so colliding filenames never overwrite exact paths.
        for item in &manifest_items {
            let file_name = Path::new(&item.href)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| item.href.clone());
            let decoded_file_name = Self::decode_percent(&file_name);
            href_lc_to_id
                .entry(file_name.to_lowercase())
                .or_insert_with(|| item.id.clone());
            href_lc_to_id
                .entry(decoded_file_name.to_lowercase())
                .or_insert_with(|| item.id.clone());
            href_to_id
                .entry(file_name)
                .or_insert_with(|| item.id.clone());
            href_to_id
                .entry(decoded_file_name)
                .or_insert_with(|| item.id.clone());
        }

        // 5a. Build complete spine section & href maps BEFORE parsing XHTML so forward and relative
        // chapter links resolve deterministically without colliding filenames overwriting full paths.
        let mut spine_entries = Vec::with_capacity(resolved_spine.len());
        let mut href_to_section = HashMap::new();
        let mut href_lc_to_section = HashMap::new();

        for (idx, sp, item) in resolved_spine {
            let sec_id = format!("section_{}", idx + 1);
            let decoded_href = Self::decode_percent(&item.href);
            let full_path = Self::resolve_zip_path(&opf_dir, &decoded_href);
            let clean_href = item.href.trim_start_matches("./").to_string();
            let decoded_clean_href = Self::decode_percent(&clean_href);
            let decoded_full_path = Self::decode_percent(&full_path);

            for key in [
                item.href.clone(),
                clean_href,
                decoded_href,
                decoded_clean_href,
                full_path.clone(),
                decoded_full_path,
            ] {
                if !key.is_empty() {
                    href_lc_to_section.insert(key.to_lowercase(), sec_id.clone());
                    href_to_section.insert(key, sec_id.clone());
                }
            }
            if let Some(orig_item) = manifest.get(&sp.idref)
                && orig_item.id != item.id
            {
                let orig_decoded = Self::decode_percent(&orig_item.href);
                let orig_full = Self::resolve_zip_path(&opf_dir, &orig_decoded);
                for key in [orig_item.href.clone(), orig_decoded, orig_full] {
                    if !key.is_empty() {
                        href_lc_to_section
                            .entry(key.to_lowercase())
                            .or_insert_with(|| sec_id.clone());
                        href_to_section.entry(key).or_insert_with(|| sec_id.clone());
                    }
                }
            }

            let file_name = Path::new(&item.href)
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();

            spine_entries.push((idx, sec_id, full_path, item, file_name, sp.linear));
        }

        // Insert bare filenames only as fallbacks so colliding filenames never overwrite exact paths.
        for (_, sec_id, _, _, file_name, _) in &spine_entries {
            if !file_name.is_empty() {
                let decoded_file_name = Self::decode_percent(file_name);
                href_to_section
                    .entry(file_name.clone())
                    .or_insert_with(|| sec_id.clone());
                href_to_section
                    .entry(decoded_file_name.clone())
                    .or_insert_with(|| sec_id.clone());
                href_lc_to_section
                    .entry(file_name.to_lowercase())
                    .or_insert_with(|| sec_id.clone());
                href_lc_to_section
                    .entry(decoded_file_name.to_lowercase())
                    .or_insert_with(|| sec_id.clone());
            }
        }

        // 5b. Parse spine chapters with complete XhtmlLinkContext (or wrap bitmap spine items)
        let mut sections = Vec::with_capacity(spine_entries.len());
        let mut all_footnotes = HashMap::new();
        let mut inline_pagebreaks: Vec<PageEntry> = Vec::new();

        for (idx, sec_id, full_path, item, file_name, linear) in spine_entries {
            if is_supported_spine_raster_mime(&item.media_type) {
                if !resources.contains_key(&item.id) {
                    continue;
                }
                let title = Path::new(&file_name)
                    .file_stem()
                    .map(|s| s.to_string_lossy().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| format!("Page {}", idx + 1));
                sections.push(Section {
                    id: sec_id.clone(),
                    title: title.clone(),
                    blocks: vec![Block::Image {
                        id: format!("{}_img", sec_id),
                        resource_id: item.id.clone(),
                        alt: Some(title),
                        width: None,
                        height: None,
                        href: None,
                    }],
                    linear,
                });
                continue;
            }
            if let Ok(mut entry) = archive::open_zip_entry_indexed(archive, &zip_index, &full_path)
            {
                let xhtml = match archive::read_entry_string_lossy_fallback_counted(
                    &mut entry,
                    MAX_CHAPTER_XHTML_BYTES,
                    &mut budget,
                    &full_path,
                    stream_counter,
                    warnings.as_deref_mut(),
                ) {
                    Ok(s) => s,
                    Err(e @ EpubError::Security(_)) => return Err(e),
                    Err(_) => continue,
                };
                let chapter_dir = Path::new(&full_path)
                    .parent()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                let link_ctx = xhtml::XhtmlLinkContext {
                    current_section_id: &sec_id,
                    current_chapter_dir: &chapter_dir,
                    href_to_section: &href_to_section,
                    href_lc_to_section: Some(&href_lc_to_section),
                };
                let linked_hrefs = crate::css::extract_linked_stylesheets(&xhtml);
                let mut resolved_css_paths: Vec<String> = Vec::new();
                for raw_href in linked_hrefs {
                    let cleaned_href = raw_href
                        .split(['?', '#'])
                        .next()
                        .unwrap_or(&raw_href)
                        .trim();
                    if cleaned_href.is_empty() {
                        continue;
                    }
                    let decoded = Self::decode_percent(cleaned_href);
                    let resolved = Self::resolve_zip_path(&chapter_dir, &decoded);
                    let canonical = if css_raw_by_path.contains_key(&resolved) {
                        Some(resolved)
                    } else {
                        css_lc_to_canonical.get(&resolved.to_lowercase()).cloned()
                    };
                    if let Some(canon_path) = canonical
                        && !resolved_css_paths.iter().any(|p| p == &canon_path)
                    {
                        resolved_css_paths.push(canon_path);
                    }
                }
                let (blocks, sec_footnotes, sec_pagebreaks, doc_meta) =
                    if !resolved_css_paths.is_empty() {
                        let (chapter_sheet, chapter_cache) = linked_css_cache
                            .entry(resolved_css_paths.clone())
                            .or_insert_with(|| {
                                let mut sheet = CssStylesheet::new();
                                for css_path in &resolved_css_paths {
                                    if let Some(raw_css) = css_raw_by_path.get(css_path) {
                                        sheet.add_css(raw_css);
                                    }
                                }
                                (sheet, crate::css::ElementStyleCache::new())
                            });
                        xhtml::parse_xhtml_with_css_context_cache_warnings_and_doc_meta(
                            &xhtml,
                            &href_to_id,
                            Some(&href_lc_to_id),
                            chapter_sheet,
                            Some(&link_ctx),
                            Some(chapter_cache),
                            warnings.as_deref_mut(),
                        )
                    } else {
                        xhtml::parse_xhtml_with_css_context_cache_warnings_and_doc_meta(
                            &xhtml,
                            &href_to_id,
                            Some(&href_lc_to_id),
                            &fallback_book_css,
                            Some(&link_ctx),
                            Some(&fallback_cache),
                            warnings.as_deref_mut(),
                        )
                    };
                if metadata.writing_mode.is_none()
                    && let Some(wm) = doc_meta.writing_mode
                {
                    metadata.writing_mode = Some(wm);
                }
                if metadata.direction.is_none()
                    && let Some(dir) = doc_meta.direction
                {
                    metadata.direction = Some(dir);
                }
                if !warned_font_face && doc_meta.has_font_face {
                    warned_font_face = true;
                    if let Some(w) = warnings.as_deref_mut() {
                        w.push(
                            "EMBEDDED_FONT_SKIPPED: @font-face rule detected; using Kindle system fonts (Option A)"
                                .to_string(),
                        );
                    }
                }
                for (label, anchor_id) in sec_pagebreaks {
                    inline_pagebreaks.push(PageEntry {
                        page_number: label,
                        target_section: sec_id.clone(),
                        target_anchor: Some(anchor_id),
                    });
                }
                let mut sorted_footnotes: Vec<(String, String)> =
                    sec_footnotes.into_iter().collect();
                sorted_footnotes.sort_by(|a, b| a.0.cmp(&b.0));
                for (fn_id, fn_text) in sorted_footnotes {
                    all_footnotes.insert(format!("{}#{}", item.href, fn_id), fn_text.clone());
                    if !file_name.is_empty() {
                        all_footnotes.insert(format!("{}#{}", file_name, fn_id), fn_text.clone());
                    }
                    all_footnotes.insert(format!("{}#{}", sec_id, fn_id), fn_text.clone());
                    all_footnotes.entry(fn_id).or_insert(fn_text);
                }
                let detected_title = blocks
                    .iter()
                    .find_map(|b| {
                        if let Block::Heading { spans, .. } = b {
                            let t = spans
                                .iter()
                                .map(|s| s.text.as_str())
                                .collect::<Vec<_>>()
                                .join(" ")
                                .trim()
                                .to_string();
                            if !t.is_empty() { Some(t) } else { None }
                        } else {
                            None
                        }
                    })
                    .unwrap_or_else(|| format!("Chapter {}", idx + 1));

                sections.push(Section {
                    id: sec_id,
                    title: detected_title,
                    blocks,
                    linear,
                });
            }
        }

        // 6. Extract Table of Contents, Page List, and Landmarks (NCX, NAV, Guide, or Fallback)
        let (toc, mut page_list, landmarks) = nav::extract_navigation_full_with_budget_counted(
            archive,
            Some(&zip_index),
            &opf_dir,
            &manifest,
            &href_to_section,
            Some(&href_lc_to_section),
            &sections,
            &guide,
            &mut budget,
            stream_counter,
        )?;
        if page_list.is_empty() && !inline_pagebreaks.is_empty() {
            let mut seen = HashSet::new();
            for entry in inline_pagebreaks {
                if seen.insert((entry.target_section.clone(), entry.target_anchor.clone())) {
                    page_list.push(entry);
                }
            }
        }

        Ok(BookIR {
            metadata,
            sections,
            resources,
            toc,
            page_list,
            landmarks,
            footnotes: all_footnotes,
        })
    }

    pub fn find_opf_path<R: Read + std::io::Seek>(
        archive: &mut ZipArchive<R>,
    ) -> Result<String, EpubError> {
        archive::find_opf_path(archive)
    }

    pub fn parse_opf(opf_xml: &str) -> Result<ParsedOpf, EpubError> {
        opf::parse_opf(opf_xml)
    }

    pub fn extract_navigation<R: Read + std::io::Seek>(
        archive: &mut ZipArchive<R>,
        opf_dir: &str,
        manifest: &HashMap<String, ManifestItem>,
        href_to_section: &HashMap<String, String>,
        sections: &[Section],
    ) -> (Vec<TocItem>, Vec<PageEntry>) {
        nav::extract_navigation(archive, opf_dir, manifest, href_to_section, sections)
    }

    pub fn parse_ncx(
        ncx_xml: &str,
        href_to_section: &HashMap<String, String>,
    ) -> (Vec<TocItem>, Vec<PageEntry>) {
        nav::parse_ncx(ncx_xml, href_to_section)
    }

    pub fn parse_nav_xhtml(
        nav_xml: &str,
        href_to_section: &HashMap<String, String>,
    ) -> (Vec<TocItem>, Vec<PageEntry>) {
        nav::parse_nav_xhtml(nav_xml, href_to_section)
    }

    pub fn resolve_href_target(
        raw_href: &str,
        href_to_section: &HashMap<String, String>,
    ) -> (String, Option<String>) {
        nav::resolve_href_target(raw_href, href_to_section)
    }

    pub fn parse_xhtml_blocks(xhtml: &str) -> Vec<Block> {
        xhtml::parse_xhtml_blocks(xhtml)
    }

    pub fn parse_xhtml_blocks_with_manifest(
        xhtml: &str,
        href_to_id: &HashMap<String, String>,
    ) -> Vec<Block> {
        xhtml::parse_xhtml_blocks_with_manifest(xhtml, href_to_id)
    }

    pub fn parse_xhtml_with_manifest(
        xhtml: &str,
        href_to_id: &HashMap<String, String>,
    ) -> (Vec<Block>, HashMap<String, String>) {
        xhtml::parse_xhtml_with_manifest(xhtml, href_to_id)
    }

    pub fn parse_xhtml_with_css(
        xhtml: &str,
        href_to_id: &HashMap<String, String>,
        book_css: &CssStylesheet,
    ) -> (Vec<Block>, HashMap<String, String>) {
        xhtml::parse_xhtml_with_css(xhtml, href_to_id, book_css)
    }

    pub fn parse_xhtml_with_css_and_context(
        xhtml: &str,
        href_to_id: &HashMap<String, String>,
        book_css: &CssStylesheet,
        link_ctx: Option<&xhtml::XhtmlLinkContext<'_>>,
    ) -> (Vec<Block>, HashMap<String, String>) {
        xhtml::parse_xhtml_with_css_and_context(xhtml, href_to_id, book_css, link_ctx)
    }

    pub fn resolve_zip_path(base_dir: &str, relative_path: &str) -> String {
        archive::resolve_zip_path(base_dir, relative_path)
    }

    pub fn decode_percent(s: &str) -> String {
        archive::decode_percent(s)
    }

    pub fn sanitize_css_style(style_str: &str) -> Vec<String> {
        xhtml::sanitize_css_style(style_str)
    }
}

#[cfg(test)]
mod tests;
