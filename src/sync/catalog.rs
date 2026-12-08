//! On-Device Catalog & Maintenance for Amazon Kindle
//!
//! Handles scanning documents directories for e-books, verifying companion `.sdr` sidecars,
//! enforcing whitelist-safe deletion, and purging stale or corrupt files.

use super::DEVICE_SYNC_LOCK;
use super::sanitize::collect_sidecar_stems;
use super::types::{KindleBookFile, SyncError};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Duration;

fn format_size_bytes(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{} KB", bytes / 1024)
    }
}

fn derive_title_author_from_rel(rel_parts: &[&str], file_stem: &str) -> (String, String) {
    if rel_parts.len() > 1 {
        let first_dir = rel_parts[0];
        if first_dir.eq_ignore_ascii_case("downloads") || first_dir.eq_ignore_ascii_case("system") {
            if let Some((t, a)) = file_stem.split_once(" - ") {
                (t.trim().to_string(), a.trim().to_string())
            } else {
                (file_stem.to_string(), "Unknown".to_string())
            }
        } else {
            (file_stem.to_string(), first_dir.to_string())
        }
    } else if let Some((t, a)) = file_stem.split_once(" - ") {
        (t.trim().to_string(), a.trim().to_string())
    } else {
        (file_stem.to_string(), "Unknown".to_string())
    }
}

#[derive(Debug, PartialEq, Eq)]
enum GioEntryKind {
    Directory,
    Regular,
    Other,
}

fn parse_gio_list_line(line: &str) -> Option<(String, u64, GioEntryKind)> {
    let trimmed = line.trim_end_matches(['\r', '\n']);
    if trimmed.is_empty() {
        return None;
    }
    let mut parts = trimmed.rsplitn(3, '\t');
    let kind_raw = parts.next()?.trim();
    let size_raw = parts.next()?.trim();
    let name = parts.next()?;
    if name.is_empty() {
        return None;
    }
    let bytes = size_raw.parse::<u64>().unwrap_or(0);
    let kind = match kind_raw {
        "(directory)" => GioEntryKind::Directory,
        "(regular)" => GioEntryKind::Regular,
        _ => GioEntryKind::Other,
    };
    Some((name.to_string(), bytes, kind))
}

fn encode_gio_uri_segment(segment: &str) -> Result<String, std::io::Error> {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.contains('/')
        || segment.contains('\\')
        || segment.contains('\0')
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Invalid GIO URI segment {:?}", segment),
        ));
    }

    let mut out = String::with_capacity(segment.len());
    for &b in segment.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    Ok(out)
}

fn resolve_gio_sdr_uri(
    base_trimmed: &str,
    file_stem: &str,
    dir_names_by_lower: &HashMap<String, String>,
) -> Option<String> {
    let sdr_lower = format!("{}.sdr", file_stem).to_lowercase();
    let actual_sdr_name = dir_names_by_lower.get(&sdr_lower)?;
    let encoded_sdr = encode_gio_uri_segment(actual_sdr_name).ok()?;
    Some(format!("{}/{}", base_trimmed, encoded_sdr))
}

fn scan_gio_uri_recursive(
    dir_uri: &str,
    rel_dirs: &[String],
    depth: usize,
    max_depth: usize,
    files: &mut Vec<KindleBookFile>,
) {
    if depth > max_depth {
        return;
    }
    let Ok(listing) =
        crate::storage::run_gio_list_long_with_timeout(Path::new(dir_uri), Duration::from_secs(10))
    else {
        return;
    };

    let valid_exts = ["kfx", "azw3", "mobi", "pdf", "txt"];
    let mut parsed_entries = Vec::new();
    let mut dir_names_by_lower: HashMap<String, String> = HashMap::new();
    for line in listing.lines() {
        if let Some((name, bytes, kind)) = parse_gio_list_line(line) {
            if kind == GioEntryKind::Directory {
                dir_names_by_lower
                    .entry(name.to_lowercase())
                    .or_insert_with(|| name.clone());
            }
            parsed_entries.push((name, bytes, kind));
        }
    }

    let base_trimmed = dir_uri.trim_end_matches('/');
    for (name, bytes, kind) in parsed_entries {
        let lower = name.to_lowercase();
        if name.starts_with('.') {
            continue;
        }
        let Ok(encoded_name) = encode_gio_uri_segment(&name) else {
            continue;
        };
        let child_uri = format!("{}/{}", base_trimmed, encoded_name);
        match kind {
            GioEntryKind::Directory => {
                if !lower.ends_with(".sdr") {
                    let mut next_rel = rel_dirs.to_vec();
                    next_rel.push(name);
                    scan_gio_uri_recursive(&child_uri, &next_rel, depth + 1, max_depth, files);
                }
            }
            GioEntryKind::Regular => {
                let raw_name_path = Path::new(&name);
                let ext = raw_name_path
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_lowercase())
                    .unwrap_or_default();
                if !valid_exts.contains(&ext.as_str()) {
                    continue;
                }
                let file_stem = raw_name_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or_default();
                let mut rel_parts: Vec<&str> = rel_dirs.iter().map(String::as_str).collect();
                rel_parts.push(&name);
                let (title, author) = derive_title_author_from_rel(&rel_parts, file_stem);

                let sdr_uri_opt = resolve_gio_sdr_uri(base_trimmed, file_stem, &dir_names_by_lower);
                let has_sdr = sdr_uri_opt.is_some();
                let mut has_word_wise = false;
                if let Some(sdr_uri) = sdr_uri_opt
                    && let Ok(sdr_listing) = crate::storage::run_gio_list_long_with_timeout(
                        Path::new(&sdr_uri),
                        Duration::from_secs(10),
                    )
                {
                    for sdr_line in sdr_listing.lines() {
                        if let Some((sdr_entry, _, GioEntryKind::Regular)) =
                            parse_gio_list_line(sdr_line)
                            && sdr_entry.to_lowercase().ends_with(".kll")
                        {
                            has_word_wise = true;
                            break;
                        }
                    }
                }

                files.push(KindleBookFile {
                    name,
                    title,
                    author,
                    format: ext.to_uppercase(),
                    size_formatted: format_size_bytes(bytes),
                    size_bytes: bytes,
                    modified: "MTP".into(),
                    modified_timestamp: 0,
                    full_path: PathBuf::from(&child_uri),
                    has_word_wise,
                    has_sdr,
                });
            }
            GioEntryKind::Other => {}
        }
    }
}

/// Scans the Kindle documents directory (including author subfolders up to max_depth 3) for valid e-book files.
/// Lock-free read-only scan so slow MTP/FUSE reads do not block sync or eject mutations.
pub fn scan_device_files(doc_path: &Path) -> Vec<KindleBookFile> {
    let mut files = Vec::new();
    if crate::storage::is_gio_uri(doc_path) {
        if crate::storage::run_gio_info_with_timeout(doc_path, Duration::from_secs(10)).is_err() {
            return files;
        }
        let root_uri = doc_path.to_string_lossy();
        scan_gio_uri_recursive(&root_uri, &[], 0, 3, &mut files);
        files.sort_by_key(|a| a.name.to_lowercase());
        return files;
    }

    let Ok(root_meta) = std::fs::symlink_metadata(doc_path) else {
        return files;
    };
    if root_meta.file_type().is_symlink() || !root_meta.is_dir() {
        return files;
    }

    fn scan_dir_recursive(
        doc_path: &Path,
        dir: &Path,
        depth: usize,
        max_depth: usize,
        files: &mut Vec<KindleBookFile>,
    ) {
        if depth > max_depth {
            return;
        }
        let valid_exts = ["kfx", "azw3", "mobi", "pdf", "txt"];
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                let Ok(meta) = std::fs::symlink_metadata(&path) else {
                    continue;
                };
                if meta.file_type().is_symlink() {
                    continue;
                }
                if meta.is_dir() {
                    let name = path
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    if !name.starts_with('.') && !name.ends_with(".sdr") {
                        scan_dir_recursive(doc_path, &path, depth + 1, max_depth, files);
                    }
                } else if meta.is_file() {
                    let ext = path
                        .extension()
                        .and_then(|s| s.to_str())
                        .map(|s| s.to_lowercase())
                        .unwrap_or_default();

                    if valid_exts.contains(&ext.as_str()) {
                        let name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string();
                        let format = ext.to_uppercase();
                        let bytes = meta.len();
                        let size_formatted = if bytes >= 1024 * 1024 {
                            format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
                        } else {
                            format!("{} KB", bytes / 1024)
                        };

                        let (modified_timestamp, modified) = match meta.modified() {
                            Ok(time) => {
                                let ts = time
                                    .duration_since(std::time::UNIX_EPOCH)
                                    .map(|d| d.as_secs())
                                    .unwrap_or(0);
                                let duration = time.elapsed().unwrap_or_default();
                                let s = if duration.as_secs() < 60 {
                                    "Just now".into()
                                } else if duration.as_secs() < 3600 {
                                    format!("{}m ago", duration.as_secs() / 60)
                                } else if duration.as_secs() < 86400 {
                                    format!("{}h ago", duration.as_secs() / 3600)
                                } else {
                                    format!("{}d ago", duration.as_secs() / 86400)
                                };
                                (ts, s)
                            }
                            Err(_) => (0, "Unknown".into()),
                        };

                        let (title, author) = if let Ok(rel) = path.strip_prefix(doc_path) {
                            let components: Vec<_> = rel.iter().collect();
                            if components.len() > 1 {
                                let first_dir = components[0].to_string_lossy();
                                if first_dir.eq_ignore_ascii_case("downloads")
                                    || first_dir.eq_ignore_ascii_case("system")
                                {
                                    let stem =
                                        path.file_stem().unwrap_or_default().to_string_lossy();
                                    if let Some((t, a)) = stem.split_once(" - ") {
                                        (t.trim().to_string(), a.trim().to_string())
                                    } else {
                                        (stem.to_string(), "Unknown".to_string())
                                    }
                                } else {
                                    let author_str = first_dir.to_string();
                                    let title_str = path
                                        .file_stem()
                                        .unwrap_or_default()
                                        .to_string_lossy()
                                        .to_string();
                                    (title_str, author_str)
                                }
                            } else {
                                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                                if let Some((t, a)) = stem.split_once(" - ") {
                                    (t.trim().to_string(), a.trim().to_string())
                                } else {
                                    (stem.to_string(), "Unknown".to_string())
                                }
                            }
                        } else {
                            (
                                path.file_stem()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .to_string(),
                                "Unknown".to_string(),
                            )
                        };

                        let file_stem = path.file_stem().unwrap_or_default().to_string_lossy();
                        let parent = path.parent().unwrap_or(dir);
                        let sdr_path = parent.join(format!("{}.sdr", file_stem));
                        let has_sdr = std::fs::symlink_metadata(&sdr_path)
                            .is_ok_and(|m| !m.file_type().is_symlink() && m.is_dir());
                        let mut has_word_wise = false;
                        if has_sdr && let Ok(sdr_entries) = std::fs::read_dir(&sdr_path) {
                            for sdr_entry in sdr_entries.flatten() {
                                let sdr_name =
                                    sdr_entry.file_name().to_string_lossy().to_lowercase();
                                if sdr_name.ends_with(".kll")
                                    && std::fs::symlink_metadata(sdr_entry.path())
                                        .is_ok_and(|m| !m.file_type().is_symlink() && m.is_file())
                                {
                                    has_word_wise = true;
                                    break;
                                }
                            }
                        }

                        files.push(KindleBookFile {
                            name,
                            title,
                            author,
                            format,
                            size_formatted,
                            size_bytes: bytes,
                            modified,
                            modified_timestamp,
                            full_path: path,
                            has_word_wise,
                            has_sdr,
                        });
                    }
                }
            }
        }
    }

    scan_dir_recursive(doc_path, doc_path, 0, 3, &mut files);
    files.sort_by_key(|a| a.name.to_lowercase());
    files
}

fn verify_non_symlink_parent(raw_parent: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(raw_parent)?;
    if meta.file_type().is_symlink() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "Refusing to delete inside symlinked parent directory {:?}",
                raw_parent
            ),
        ));
    }
    if !meta.file_type().is_dir() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Parent path {:?} is not a directory", raw_parent),
        ));
    }
    Ok(())
}

fn clear_readonly_recursive_non_symlink(dir: &Path, max_depth: usize) -> std::io::Result<()> {
    let meta = match std::fs::symlink_metadata(dir) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if meta.file_type().is_symlink() || !meta.file_type().is_dir() {
        return Ok(());
    }

    // Best-effort clear read-only on directory so Unix 0o555 dirs allow unlinking children.
    let _ = crate::storage::set_readonly_non_symlink(dir, false);

    let entries = match std::fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };

    for entry in entries.flatten() {
        let entry_path = entry.path();
        let entry_meta = match std::fs::symlink_metadata(&entry_path) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        if entry_meta.file_type().is_symlink() {
            continue;
        }
        if entry_meta.file_type().is_dir() {
            if max_depth > 0 {
                clear_readonly_recursive_non_symlink(&entry_path, max_depth - 1)?;
            }
        } else if entry_meta.file_type().is_file() {
            crate::storage::prepare_writable_non_symlink(&entry_path)?;
        }
    }
    Ok(())
}

fn validate_gio_uri_segment_raw(seg: &str) -> Result<(), std::io::Error> {
    if seg.is_empty() || seg == "." || seg == ".." {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Invalid GIO URI segment {:?}", seg),
        ));
    }
    let decoded = crate::util::decode_percent(seg);
    if decoded.is_empty()
        || decoded == "."
        || decoded == ".."
        || decoded.contains('/')
        || decoded.contains('\\')
        || decoded.contains('\0')
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("Unsafe GIO URI segment {:?}", seg),
        ));
    }
    Ok(())
}

fn validate_gio_uri_prefix(uri: &str, require_path_segments: bool) -> Result<(), std::io::Error> {
    if uri
        .chars()
        .any(|c| c == '\0' || c.is_control() || matches!(c, '?' | '#' | '\\'))
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Forbidden character in GIO URI {:?}", uri),
        ));
    }
    let rest = uri
        .strip_prefix("mtp://")
        .or_else(|| uri.strip_prefix("gio://"))
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Unsupported GIO URI scheme {:?}", uri),
            )
        })?;
    let (authority, path_opt) = match rest.split_once('/') {
        Some((auth, path)) => (auth, Some(path)),
        None => (rest, None),
    };
    if authority.is_empty() || authority == "." || authority == ".." {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Invalid GIO URI authority in {:?}", uri),
        ));
    }
    let decoded_auth = crate::util::decode_percent(authority);
    if decoded_auth.is_empty()
        || decoded_auth == "."
        || decoded_auth == ".."
        || decoded_auth.contains('/')
        || decoded_auth.contains('\\')
        || decoded_auth.contains('\0')
    {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("Unsafe GIO URI authority in {:?}", uri),
        ));
    }
    match path_opt {
        Some(path_part) => {
            for seg in path_part.split('/') {
                validate_gio_uri_segment_raw(seg)?;
            }
        }
        None if require_path_segments => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("GIO URI missing path segments: {:?}", uri),
            ));
        }
        None => {}
    }
    Ok(())
}

fn validate_gio_delete_target(
    allowed_root: Option<&Path>,
    full_path: &Path,
) -> Result<(String, String, String), std::io::Error> {
    let full_str = full_path.to_str().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("GIO URI {:?} is not valid UTF-8", full_path),
        )
    })?;
    validate_gio_uri_prefix(full_str, true)?;

    if let Some(root) = allowed_root {
        if !crate::storage::is_gio_uri(root) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "Allowed root {:?} is not a GIO URI for target {:?}",
                    root, full_path
                ),
            ));
        }
        let root_str = root.to_str().ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Allowed root {:?} is not valid UTF-8", root),
            )
        })?;
        if root_str
            .chars()
            .any(|c| c == '\0' || c.is_control() || matches!(c, '?' | '#' | '\\'))
        {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Invalid characters in GIO allowed root {:?}", root),
            ));
        }
        let root_prefix = root_str.trim_end_matches('/');
        validate_gio_uri_prefix(root_prefix, false)?;
        let boundary = format!("{root_prefix}/");
        let Some(rel_after_root) = full_str.strip_prefix(&boundary) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "Target GIO URI {:?} is outside allowed directory {:?}",
                    full_path, root
                ),
            ));
        };
        if rel_after_root.is_empty() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "Target GIO URI {:?} equals allowed root {:?}",
                    full_path, root
                ),
            ));
        }
        for seg in rel_after_root.split('/') {
            validate_gio_uri_segment_raw(seg)?;
        }
    }

    let (parent_uri, encoded_file_name) = full_str.rsplit_once('/').ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("GIO URI {:?} has no parent path", full_path),
        )
    })?;
    let raw_file_name = crate::util::decode_percent(encoded_file_name);
    let raw_stem = Path::new(&raw_file_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("GIO URI {:?} has no file stem", full_path),
            )
        })?;

    Ok((
        full_str.to_string(),
        parent_uri.to_string(),
        raw_stem.to_string(),
    ))
}

fn remove_gio_dir_recursive_inner(dir_uri: &str, max_depth: usize) -> std::io::Result<()> {
    let listing = match crate::storage::run_gio_list_long_with_timeout(
        Path::new(dir_uri),
        Duration::from_secs(10),
    ) {
        Ok(out) => out,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };

    let dir_trimmed = dir_uri.trim_end_matches('/');
    for line in listing.lines() {
        let Some((entry_name, _, kind)) = parse_gio_list_line(line) else {
            continue;
        };
        let Ok(encoded) = encode_gio_uri_segment(&entry_name) else {
            continue;
        };
        let child_uri = format!("{dir_trimmed}/{encoded}");
        if kind == GioEntryKind::Directory {
            if max_depth > 0 {
                remove_gio_dir_recursive_inner(&child_uri, max_depth - 1)?;
            }
        } else {
            match crate::storage::run_gio_remove_with_timeout(
                Path::new(&child_uri),
                Duration::from_secs(15),
            ) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
    }

    match crate::storage::run_gio_remove_with_timeout(
        Path::new(dir_trimmed),
        Duration::from_secs(15),
    ) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

fn remove_gio_dir_recursive_safe(dir_uri: &str, max_depth: usize) -> std::io::Result<()> {
    let dir_trimmed = dir_uri.trim_end_matches('/');
    validate_gio_uri_prefix(dir_trimmed, true)?;
    let lower = dir_trimmed.to_ascii_lowercase();
    if !lower.ends_with(".sdr") && !dir_trimmed.ends_with("/.pagination.cache") {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!(
                "Refusing recursive GIO removal for non-sidecar directory {:?}",
                dir_uri
            ),
        ));
    }
    remove_gio_dir_recursive_inner(dir_trimmed, max_depth)
}

/// Deletes an e-book file and its companion `.sdr` directory from the device safely.
///
/// # Security Guardrails:
/// - Rejects non-ebook files (only allows .kfx, .azw3, .azw, .mobi, .epub, .pdf, .txt, .prc).
/// - If `allowed_root` is provided, ensures `full_path` is strictly contained within `allowed_root`.
/// - Verifies `.sdr` directory extension before recursive removal to prevent path traversal.
pub fn delete_book_file_safe(
    allowed_root: Option<&Path>,
    full_path: &Path,
) -> Result<(), std::io::Error> {
    let _sync_lock = DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());

    let ext = full_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_lowercase();
    let allowed_exts = ["kfx", "azw3", "azw", "mobi", "epub", "pdf", "txt", "prc"];
    if !allowed_exts.contains(&ext.as_str()) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Refusing to delete non-ebook file {:?}", full_path),
        ));
    }

    if crate::storage::is_gio_uri(full_path) {
        let (full_str, parent_uri, raw_stem) = validate_gio_delete_target(allowed_root, full_path)?;

        let target_exists =
            match crate::storage::run_gio_info_with_timeout(full_path, Duration::from_secs(10)) {
                Ok(()) => true,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && allowed_root.is_none() => {
                    false
                }
                Err(e) => return Err(e),
            };

        if target_exists {
            match crate::storage::run_gio_remove_with_timeout(full_path, Duration::from_secs(15)) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound && allowed_root.is_none() => {}
                Err(e) => return Err(e),
            }
        }

        let part_uri = format!("{full_str}.part");
        match crate::storage::run_gio_remove_with_timeout(
            Path::new(&part_uri),
            Duration::from_secs(15),
        ) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }

        let sdr_uri_opt = match crate::storage::run_gio_list_long_with_timeout(
            Path::new(&parent_uri),
            Duration::from_secs(10),
        ) {
            Ok(listing) => {
                let mut dir_names_by_lower: HashMap<String, String> = HashMap::new();
                for line in listing.lines() {
                    if let Some((name, _, GioEntryKind::Directory)) = parse_gio_list_line(line) {
                        dir_names_by_lower
                            .entry(name.to_lowercase())
                            .or_insert(name);
                    }
                }
                resolve_gio_sdr_uri(&parent_uri, &raw_stem, &dir_names_by_lower)
            }
            Err(_) => encode_gio_uri_segment(&format!("{raw_stem}.sdr"))
                .ok()
                .map(|enc| format!("{parent_uri}/{enc}")),
        };

        if let Some(sdr_uri) = sdr_uri_opt {
            remove_gio_dir_recursive_safe(&sdr_uri, 8)?;
        }

        return Ok(());
    }

    let file_name = full_path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Target path {:?} has no file name", full_path),
        )
    })?;
    let file_stem = full_path.file_stem().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("Target path {:?} has no file stem", full_path),
        )
    })?;
    let raw_parent = match full_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };

    let target_exists = match std::fs::symlink_metadata(full_path) {
        Ok(meta) if meta.file_type().is_symlink() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("Refusing to delete symlink target {:?}", full_path),
            ));
        }
        Ok(meta) if !meta.file_type().is_file() => {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Refusing to delete non-regular target {:?}", full_path),
            ));
        }
        Ok(_) => true,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && allowed_root.is_none() => false,
        Err(e) => return Err(e),
    };

    let (target_path, effective_parent, canon_root_opt) = if let Some(root) = allowed_root {
        let canon_root = root.canonicalize()?;
        let canon_parent = raw_parent.canonicalize()?;
        if !canon_parent.starts_with(&canon_root) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "Target parent {:?} is outside allowed directory {:?}",
                    raw_parent, root
                ),
            ));
        }
        let target_path = canon_parent.join(file_name);
        let re_meta = std::fs::symlink_metadata(&target_path)?;
        if re_meta.file_type().is_symlink() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("Refusing to delete symlink target {:?}", target_path),
            ));
        }
        if !re_meta.file_type().is_file() {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Refusing to delete non-regular target {:?}", target_path),
            ));
        }
        let canon_target = target_path.canonicalize()?;
        if !canon_target.starts_with(&canon_root) {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "Target path {:?} is outside allowed directory {:?}",
                    full_path, root
                ),
            ));
        }
        (target_path, canon_parent, Some(canon_root))
    } else {
        verify_non_symlink_parent(raw_parent)?;
        (full_path.to_path_buf(), raw_parent.to_path_buf(), None)
    };

    let mut part_name = std::ffi::OsString::from(file_name);
    part_name.push(".part");
    let part_path = effective_parent.join(part_name);

    let mut sdr_name = std::ffi::OsString::from(file_stem);
    sdr_name.push(".sdr");
    let sdr_path = effective_parent.join(sdr_name);

    if target_exists {
        if canon_root_opt.is_none() {
            verify_non_symlink_parent(&effective_parent)?;
        }
        crate::storage::prepare_writable_non_symlink(&target_path)?;
        match std::fs::remove_file(&target_path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }

    if let Ok(part_meta) = std::fs::symlink_metadata(&part_path)
        && part_meta.file_type().is_file()
    {
        if let Some(ref canon_root) = canon_root_opt {
            let canon_part = part_path.canonicalize()?;
            if !canon_part.starts_with(canon_root) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "Part path {:?} is outside allowed directory {:?}",
                        part_path, canon_root
                    ),
                ));
            }
        } else {
            verify_non_symlink_parent(&effective_parent)?;
        }
        crate::storage::prepare_writable_non_symlink(&part_path)?;
        match std::fs::remove_file(&part_path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }

    if let Ok(sdr_meta) = std::fs::symlink_metadata(&sdr_path)
        && sdr_meta.file_type().is_dir()
        && sdr_path.extension() == Some(std::ffi::OsStr::new("sdr"))
    {
        if let Some(ref canon_root) = canon_root_opt {
            let canon_sdr = sdr_path.canonicalize()?;
            if !canon_sdr.starts_with(canon_root) {
                return Err(std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    format!(
                        "SDR path {:?} is outside allowed directory {:?}",
                        sdr_path, canon_root
                    ),
                ));
            }
        } else {
            verify_non_symlink_parent(&effective_parent)?;
        }
        clear_readonly_recursive_non_symlink(&sdr_path, 8)?;
        match std::fs::remove_dir_all(&sdr_path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }

    Ok(())
}

/// Deletes an e-book file and its companion `.sdr` directory from the device.
pub fn delete_book_file(full_path: &Path) -> Result<(), std::io::Error> {
    delete_book_file_safe(None, full_path)
}

/// Internal unlocked helper for [`clean_stale_sdr_files_with_content_id`].
/// Caller must already hold `DEVICE_SYNC_LOCK`.
pub(crate) fn clean_stale_sdr_files_unlocked(
    sdr_dir: &Path,
    current_asin: Option<&str>,
    current_content_id: Option<&str>,
    purge_word_wise: bool,
) -> Result<(), SyncError> {
    if crate::storage::is_gio_uri(sdr_dir) {
        let sdr_uri = sdr_dir.to_string_lossy();
        let sdr_base = sdr_uri.trim_end_matches('/');
        let listing = match crate::storage::run_gio_list_long_with_timeout(
            sdr_dir,
            Duration::from_secs(10),
        ) {
            Ok(out) => out,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(SyncError::GioFailed(e.to_string())),
        };

        let stale_exts = [
            ".han", ".tan", ".pdr", ".mbp1", ".phl", ".bdr", ".ea", ".yjf", ".yjr", ".part",
        ];
        let valid_stems: HashSet<String> = collect_sidecar_stems(current_asin, current_content_id)
            .into_iter()
            .map(|s| s.to_lowercase())
            .collect();

        for line in listing.lines() {
            let Some((entry_name, _, kind)) = parse_gio_list_line(line) else {
                continue;
            };
            let Ok(encoded) = encode_gio_uri_segment(&entry_name) else {
                continue;
            };
            let child_uri = format!("{sdr_base}/{encoded}");
            if kind == GioEntryKind::Regular {
                let fname_lower = entry_name.to_lowercase();
                if fname_lower.contains(".bad_file")
                    || stale_exts.iter().any(|ext| fname_lower.ends_with(ext))
                    || (purge_word_wise && fname_lower.ends_with(".kll"))
                {
                    let _ = crate::storage::run_gio_remove_with_timeout(
                        Path::new(&child_uri),
                        Duration::from_secs(15),
                    );
                } else if (fname_lower.ends_with(".kll") || fname_lower.ends_with(".asc"))
                    && !valid_stems.is_empty()
                {
                    let stem_id = Path::new(&entry_name)
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .and_then(|s| s.rsplit('.').next())
                        .map(|s| s.to_lowercase());
                    if !stem_id.is_some_and(|id| valid_stems.contains(&id)) {
                        let _ = crate::storage::run_gio_remove_with_timeout(
                            Path::new(&child_uri),
                            Duration::from_secs(15),
                        );
                    }
                }
            } else if kind == GioEntryKind::Directory && entry_name == "data" {
                let pag_cache_uri = format!("{child_uri}/.pagination.cache");
                let _ = remove_gio_dir_recursive_safe(&pag_cache_uri, 4);
            }
        }

        return Ok(());
    }

    let Ok(dir_meta) = std::fs::symlink_metadata(sdr_dir) else {
        return Ok(());
    };
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return Ok(());
    }

    let stale_exts = [
        ".han", ".tan", ".pdr", ".mbp1", ".phl", ".bdr", ".ea", ".yjf", ".yjr", ".part",
    ];
    let valid_stems: HashSet<String> = collect_sidecar_stems(current_asin, current_content_id)
        .into_iter()
        .map(|s| s.to_lowercase())
        .collect();

    for entry in std::fs::read_dir(sdr_dir)?.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_file() {
            let fname_lower = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(|s| s.to_lowercase())
                .unwrap_or_default();

            let is_stale = fname_lower.contains(".bad_file")
                || stale_exts.iter().any(|ext| fname_lower.ends_with(ext))
                || (purge_word_wise && fname_lower.ends_with(".kll"));

            let is_orphaned_sidecar = !is_stale
                && (fname_lower.ends_with(".kll") || fname_lower.ends_with(".asc"))
                && !valid_stems.is_empty()
                && {
                    let stem_id = path
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .and_then(|s| s.rsplit('.').next())
                        .map(|s| s.to_lowercase());
                    !stem_id.is_some_and(|id| valid_stems.contains(&id))
                };

            if (is_stale || is_orphaned_sidecar)
                && crate::storage::prepare_writable_non_symlink(&path).is_ok()
            {
                let _ = std::fs::remove_file(&path);
            }
        } else if meta.is_dir() && path.file_name().is_some_and(|n| n == "data") {
            let pag_cache = path.join(".pagination.cache");
            if let Ok(cache_meta) = std::fs::symlink_metadata(&pag_cache)
                && !cache_meta.file_type().is_symlink()
                && cache_meta.is_dir()
            {
                let _ = std::fs::remove_dir_all(&pag_cache);
            }
        }
    }

    Ok(())
}

/// Purges `.bad_file` markers, incompatible serialized state files, and orphaned enhancement
/// sidecars while preserving `.kll`/`.asc` entries matching `current_asin` (including its
/// 10-character canonical ASIN alias) or `current_content_id` when `purge_word_wise == false`.
pub fn clean_stale_sdr_files_with_content_id(
    sdr_dir: &Path,
    current_asin: Option<&str>,
    current_content_id: Option<&str>,
    purge_word_wise: bool,
) -> Result<(), SyncError> {
    let _sync_lock = DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    clean_stale_sdr_files_unlocked(sdr_dir, current_asin, current_content_id, purge_word_wise)
}

/// Purges .bad_file markers, incompatible serialized state files, and orphaned enhancement sidecars.
pub fn clean_stale_sdr_files(sdr_dir: &Path, current_asin: Option<&str>, purge_word_wise: bool) {
    let _ = clean_stale_sdr_files_with_content_id(sdr_dir, current_asin, None, purge_word_wise);
}

#[cfg(test)]
mod tests {
    use crate::sync::KindleSync;

    #[test]
    fn test_sync_scan_device_files_and_delete() {
        let temp_dir = tempfile::tempdir().unwrap();
        let doc_root = temp_dir.path();

        let book1_kfx = doc_root.join("Novel.kfx");
        std::fs::write(&book1_kfx, b"KFX_DATA").unwrap();

        let sdr_dir = doc_root.join("Novel.sdr");
        std::fs::create_dir_all(&sdr_dir).unwrap();
        std::fs::write(sdr_dir.join("Novel.kll"), b"SQLITE_KLL_DATA").unwrap();

        let sub_dir = doc_root.join("Author Name");
        std::fs::create_dir_all(&sub_dir).unwrap();
        let book2_mobi = sub_dir.join("Story.mobi");
        std::fs::write(&book2_mobi, b"MOBI_DATA").unwrap();

        let scanned = KindleSync::scan_device_files(doc_root);
        assert_eq!(scanned.len(), 2, "Expected 2 scanned books");

        let kfx_item = scanned
            .iter()
            .find(|b| b.name == "Novel.kfx")
            .expect("Novel.kfx found");
        assert_eq!(kfx_item.format, "KFX");
        assert!(kfx_item.has_word_wise);
        assert!(kfx_item.has_sdr);

        let mobi_item = scanned
            .iter()
            .find(|b| b.name == "Story.mobi")
            .expect("Story.mobi found");
        assert_eq!(mobi_item.format, "MOBI");
        assert!(!mobi_item.has_word_wise);

        // Delete book1 and its sidecar
        KindleSync::delete_book_file(&book1_kfx).expect("Delete book file");
        assert!(!book1_kfx.exists());
        assert!(!sdr_dir.exists());

        let scanned_after = KindleSync::scan_device_files(doc_root);
        assert_eq!(scanned_after.len(), 1);
        assert_eq!(scanned_after[0].name, "Story.mobi");
    }

    #[test]
    fn test_delete_book_file_safe_guards() {
        let temp = tempfile::tempdir().unwrap();
        let docs = temp.path().join("documents");
        std::fs::create_dir_all(&docs).unwrap();

        // 1. Valid ebook deletion
        let book_kfx = docs.join("SafeBook.kfx");
        let book_kfx_part = docs.join("SafeBook.kfx.part");
        let book_sdr = docs.join("SafeBook.sdr");
        std::fs::write(&book_kfx, b"dummy kfx").unwrap();
        std::fs::write(&book_kfx_part, b"part data").unwrap();
        std::fs::create_dir_all(&book_sdr).unwrap();
        std::fs::write(book_sdr.join("cache.bin"), b"cache").unwrap();

        assert!(KindleSync::delete_book_file_safe(Some(&docs), &book_kfx).is_ok());
        assert!(!book_kfx.exists());
        assert!(!book_kfx_part.exists());
        assert!(!book_sdr.exists());

        // 2. Reject non-ebook files (e.g. .rs or .sh)
        let script = docs.join("run.sh");
        std::fs::write(&script, b"echo hello").unwrap();
        let res = KindleSync::delete_book_file_safe(Some(&docs), &script);
        assert!(res.is_err());
        assert!(script.exists()); // must not be deleted

        // 3. Reject file outside allowed_root
        let outside_dir = temp.path().join("outside");
        std::fs::create_dir_all(&outside_dir).unwrap();
        let outside_book = outside_dir.join("Outside.kfx");
        std::fs::write(&outside_book, b"outside").unwrap();
        let res = KindleSync::delete_book_file_safe(Some(&docs), &outside_book);
        assert!(res.is_err());
        assert!(outside_book.exists()); // must not be deleted

        // 4. Fail-closed: non-existent file path outside root must return error
        let non_existent = outside_dir.join("NonExistent.kfx");
        let res_missing = KindleSync::delete_book_file_safe(Some(&docs), &non_existent);
        assert!(
            res_missing.is_err(),
            "Missing file with allowed_root must fail closed"
        );
    }

    #[test]
    fn test_clean_stale_sdr_files() {
        let temp = tempfile::tempdir().unwrap();
        let sdr = temp.path().join("TestBook.sdr");
        std::fs::create_dir_all(&sdr).unwrap();

        std::fs::write(sdr.join("test.han"), b"stale_han").unwrap();
        std::fs::write(sdr.join("test.tan"), b"stale_tan").unwrap();
        std::fs::write(sdr.join("test.pdr"), b"stale_pdr").unwrap();
        std::fs::write(sdr.join("test.mbp1"), b"stale_mbp1").unwrap();
        std::fs::write(sdr.join("test.phl"), b"stale_phl").unwrap();
        std::fs::write(sdr.join("test.bdr"), b"stale_bdr").unwrap();
        std::fs::write(sdr.join("test.ea"), b"stale_ea").unwrap();
        std::fs::write(sdr.join("test.yjf"), b"stale_yjf").unwrap();
        std::fs::write(sdr.join("test.yjr"), b"stale_yjr").unwrap();
        std::fs::write(sdr.join("aborted_transfer.part"), b"stale_part").unwrap();
        let pag_cache = sdr.join("data").join(".pagination.cache");
        std::fs::create_dir_all(&pag_cache).unwrap();
        std::fs::write(pag_cache.join("cache.bin"), b"stale_pag").unwrap();
        std::fs::write(sdr.join("old.mbp1.bad_file"), b"bad_file").unwrap();
        std::fs::write(sdr.join("corrupted.han.BAD_FILE"), b"bad_file_caps").unwrap();
        std::fs::write(sdr.join("XRAY.entities.OLDASIN.asc"), b"orphaned_xray").unwrap();
        std::fs::write(sdr.join("LanguageLayer.en.OLDASIN.kll"), b"orphaned_ww").unwrap();
        std::fs::write(sdr.join("LanguageLayer.en.NEWASIN.kll"), b"valid_ww").unwrap();
        std::fs::write(sdr.join("XRAY.entities.NEWASIN.asc"), b"valid_xray").unwrap();

        KindleSync::clean_stale_sdr_files(&sdr, Some("NEWASIN"), false);

        assert!(!sdr.join("test.han").exists());
        assert!(!sdr.join("test.tan").exists());
        assert!(!sdr.join("test.pdr").exists());
        assert!(!sdr.join("test.mbp1").exists());
        assert!(!sdr.join("test.phl").exists());
        assert!(!sdr.join("test.bdr").exists());
        assert!(!sdr.join("test.ea").exists());
        assert!(!sdr.join("test.yjf").exists());
        assert!(!sdr.join("test.yjr").exists());
        assert!(!sdr.join("aborted_transfer.part").exists());
        assert!(!sdr.join("data").join(".pagination.cache").exists());
        assert!(!sdr.join("old.mbp1.bad_file").exists());
        assert!(!sdr.join("corrupted.han.BAD_FILE").exists());
        assert!(!sdr.join("XRAY.entities.OLDASIN.asc").exists());
        assert!(!sdr.join("LanguageLayer.en.OLDASIN.kll").exists());

        assert!(sdr.join("LanguageLayer.en.NEWASIN.kll").exists());
        assert!(sdr.join("XRAY.entities.NEWASIN.asc").exists());

        // Test with purge_word_wise = true: should purge valid_ww as well
        KindleSync::clean_stale_sdr_files(&sdr, Some("NEWASIN"), true);
        assert!(!sdr.join("LanguageLayer.en.NEWASIN.kll").exists());
        assert!(sdr.join("XRAY.entities.NEWASIN.asc").exists());
    }

    #[test]
    fn test_clean_stale_sdr_files_preserves_content_id_sidecars() {
        let temp = tempfile::tempdir().unwrap();
        let sdr = temp.path().join("Book.sdr");
        std::fs::create_dir_all(&sdr).unwrap();

        let asin = "123456789ABCDEF0123456789ABCDEF0";
        let asin_10 = "B123456789";
        let cid = "CID_DIFFERENT_987654321";

        let keep_asin_kll = sdr.join(format!("LanguageLayer.en.{}.kll", asin));
        let keep_asin10_kll = sdr.join(format!("LanguageLayer.en.{}.kll", asin_10));
        let keep_cid_kll = sdr.join(format!("LanguageLayer.en.{}.kll", cid));
        let keep_cid_asc = sdr.join(format!("XRAY.entities.{}.asc", cid));
        let stale_kll = sdr.join("LanguageLayer.en.OLDSTALE.kll");
        let stale_asc = sdr.join("XRAY.entities.OLDSTALE.asc");

        for p in [
            &keep_asin_kll,
            &keep_asin10_kll,
            &keep_cid_kll,
            &keep_cid_asc,
            &stale_kll,
            &stale_asc,
        ] {
            std::fs::write(p, b"data").unwrap();
        }

        KindleSync::clean_stale_sdr_files_with_content_id(&sdr, Some(asin), Some(cid), false)
            .unwrap();

        assert!(keep_asin_kll.exists());
        assert!(keep_asin10_kll.exists());
        assert!(keep_cid_kll.exists());
        assert!(keep_cid_asc.exists());
        assert!(!stale_kll.exists());
        assert!(!stale_asc.exists());
    }

    #[test]
    fn test_clean_stale_sdr_files_removes_readonly_stale_and_preserves_symlinks() {
        let temp = tempfile::tempdir().unwrap();
        let sdr = temp.path().join("ReadonlyBook.sdr");
        std::fs::create_dir_all(&sdr).unwrap();

        let stale_han = sdr.join("stale.han");
        let orphaned_kll = sdr.join("LanguageLayer.en.OLDASIN.kll");
        let valid_kll = sdr.join("LanguageLayer.en.NEWASIN.kll");

        std::fs::write(&stale_han, b"stale_han").unwrap();
        std::fs::write(&orphaned_kll, b"orphaned_kll").unwrap();
        std::fs::write(&valid_kll, b"valid_kll").unwrap();

        for p in [&stale_han, &orphaned_kll, &valid_kll] {
            let mut perms = std::fs::metadata(p).unwrap().permissions();
            perms.set_readonly(true);
            std::fs::set_permissions(p, perms).unwrap();
        }

        #[cfg(unix)]
        let (outside_target_kll, outside_target_han, link_kll, link_han) = {
            let outside = temp.path().join("outside");
            std::fs::create_dir_all(&outside).unwrap();
            let target_kll = outside.join("target.kll");
            let target_han = outside.join("target.han");
            std::fs::write(&target_kll, b"keep_kll").unwrap();
            std::fs::write(&target_han, b"keep_han").unwrap();
            let sym_kll = sdr.join("LanguageLayer.en.OLDASIN.symlink.kll");
            let sym_han = sdr.join("linked.han");
            std::os::unix::fs::symlink(&target_kll, &sym_kll).unwrap();
            std::os::unix::fs::symlink(&target_han, &sym_han).unwrap();
            (target_kll, target_han, sym_kll, sym_han)
        };

        KindleSync::clean_stale_sdr_files(&sdr, Some("NEWASIN"), false);

        assert!(
            !stale_han.exists(),
            "Read-only stale .han file must be removed"
        );
        assert!(
            !orphaned_kll.exists(),
            "Read-only orphaned .kll file must be removed"
        );
        assert!(
            valid_kll.exists(),
            "Read-only valid sidecar .kll must be preserved"
        );

        #[cfg(unix)]
        {
            assert!(
                std::fs::symlink_metadata(&link_kll).is_ok(),
                "Symlinked .kll in .sdr must be preserved"
            );
            assert!(
                std::fs::symlink_metadata(&link_han).is_ok(),
                "Symlinked .han in .sdr must be preserved"
            );
            assert!(outside_target_kll.exists());
            assert!(outside_target_han.exists());
        }

        // Restore writable permissions on preserved valid file for clean tempdir cleanup on Windows
        crate::storage::prepare_writable_non_symlink(&valid_kll).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn test_delete_book_file_safe_symlink_and_jail_hardening() {
        use std::io::ErrorKind;
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let docs = temp.path().join("documents");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        // 1. Symlink outside allowed_root pointing to a .kfx inside allowed_root
        let inside_target = docs.join("InsideTarget.kfx");
        std::fs::write(&inside_target, b"INSIDE_DATA").unwrap();
        let outside_link = outside.join("AliasToInside.kfx");
        symlink(&inside_target, &outside_link).unwrap();
        let outside_link_part = outside.join("AliasToInside.kfx.part");
        std::fs::write(&outside_link_part, b"OUTSIDE_PART").unwrap();

        let err1 = KindleSync::delete_book_file_safe(Some(&docs), &outside_link).unwrap_err();
        assert_eq!(err1.kind(), ErrorKind::PermissionDenied);
        assert!(outside_link.symlink_metadata().is_ok());
        assert!(outside_link_part.exists());
        assert_eq!(std::fs::read(&inside_target).unwrap(), b"INSIDE_DATA");

        // 2. Symlink inside allowed_root pointing to a file outside allowed_root
        let outside_victim = outside.join("Victim.kfx");
        std::fs::write(&outside_victim, b"KEEP_OUTSIDE").unwrap();
        let inside_escape_link = docs.join("Escape.kfx");
        symlink(&outside_victim, &inside_escape_link).unwrap();

        let err2 = KindleSync::delete_book_file_safe(Some(&docs), &inside_escape_link).unwrap_err();
        assert_eq!(err2.kind(), ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&outside_victim).unwrap(), b"KEEP_OUTSIDE");

        let err2_unjailed = KindleSync::delete_book_file(&inside_escape_link).unwrap_err();
        assert_eq!(err2_unjailed.kind(), ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&outside_victim).unwrap(), b"KEEP_OUTSIDE");

        // 3. Symlinked intermediate parent directory inside allowed_root pointing outside
        let outside_subdir = outside.join("escaped_dir");
        std::fs::create_dir_all(&outside_subdir).unwrap();
        let outside_nested_file = outside_subdir.join("Nested.kfx");
        std::fs::write(&outside_nested_file, b"NESTED_VICTIM").unwrap();
        let inside_dir_link = docs.join("dir_escape");
        symlink(&outside_subdir, &inside_dir_link).unwrap();

        let err3 =
            KindleSync::delete_book_file_safe(Some(&docs), &inside_dir_link.join("Nested.kfx"))
                .unwrap_err();
        assert_eq!(err3.kind(), ErrorKind::PermissionDenied);
        assert_eq!(
            std::fs::read(&outside_nested_file).unwrap(),
            b"NESTED_VICTIM"
        );

        // 4. .sdr symlink and .part symlink inside allowed_root pointing outside must never touch outside targets
        let victim_sdr_dir = outside.join("VictimSdr");
        std::fs::create_dir_all(&victim_sdr_dir).unwrap();
        let victim_sdr_file = victim_sdr_dir.join("keep.txt");
        std::fs::write(&victim_sdr_file, b"KEEP_SDR").unwrap();

        let victim_part_file = outside.join("VictimPart.bin");
        std::fs::write(&victim_part_file, b"KEEP_PART").unwrap();

        let real_book = docs.join("CleanBook.kfx");
        std::fs::write(&real_book, b"CLEAN_KFX").unwrap();
        symlink(&victim_sdr_dir, docs.join("CleanBook.sdr")).unwrap();
        symlink(&victim_part_file, docs.join("CleanBook.kfx.part")).unwrap();

        KindleSync::delete_book_file_safe(Some(&docs), &real_book).unwrap();
        assert!(!real_book.exists());
        assert_eq!(std::fs::read(&victim_sdr_file).unwrap(), b"KEEP_SDR");
        assert_eq!(std::fs::read(&victim_part_file).unwrap(), b"KEEP_PART");

        // 5. Directory named fake.kfx/ must return InvalidInput and preserve fake.kfx/ and fake.sdr/
        let fake_kfx_dir = docs.join("fake.kfx");
        let fake_sdr_dir = docs.join("fake.sdr");
        std::fs::create_dir_all(&fake_kfx_dir).unwrap();
        std::fs::create_dir_all(&fake_sdr_dir).unwrap();
        std::fs::write(fake_sdr_dir.join("notes.txt"), b"KEEP").unwrap();

        let err5 = KindleSync::delete_book_file_safe(Some(&docs), &fake_kfx_dir).unwrap_err();
        assert_eq!(err5.kind(), ErrorKind::InvalidInput);
        assert!(fake_kfx_dir.is_dir());
        assert!(fake_sdr_dir.is_dir());
        assert!(fake_sdr_dir.join("notes.txt").is_file());

        // 6. Missing target with Some(allowed_root) fails closed and leaves companion Missing.sdr intact
        let missing_book = docs.join("Missing.kfx");
        let missing_sdr = docs.join("Missing.sdr");
        std::fs::create_dir_all(&missing_sdr).unwrap();
        let err6 = KindleSync::delete_book_file_safe(Some(&docs), &missing_book).unwrap_err();
        assert_eq!(err6.kind(), ErrorKind::NotFound);
        assert!(missing_sdr.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn test_scan_device_files_and_clean_stale_sdr_skip_symlinks() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let docs = temp.path().join("documents");
        let outside = temp.path().join("outside");
        std::fs::create_dir_all(&docs).unwrap();
        std::fs::create_dir_all(&outside).unwrap();

        // Outside files that must NEVER be surfaced or deleted via symlinks
        let outside_kfx = outside.join("Outside.kfx");
        std::fs::write(&outside_kfx, b"OUTSIDE_KFX").unwrap();
        let outside_dir = outside.join("OutsideAuthor");
        std::fs::create_dir_all(&outside_dir).unwrap();
        std::fs::write(outside_dir.join("Hidden.mobi"), b"OUTSIDE_MOBI").unwrap();
        let outside_sdr = outside.join("OutsideSdr");
        std::fs::create_dir_all(&outside_sdr).unwrap();
        std::fs::write(outside_sdr.join("stale.han"), b"KEEP_OUTSIDE_HAN").unwrap();
        std::fs::write(outside_sdr.join("LanguageLayer.en.TEST.kll"), b"KLL").unwrap();

        // Legit book with symlinked .sdr directory and another legit book with symlinked .kll
        let legit1 = docs.join("LegitOne.kfx");
        std::fs::write(&legit1, b"LEGIT1").unwrap();
        symlink(&outside_sdr, docs.join("LegitOne.sdr")).unwrap();

        let legit2 = docs.join("LegitTwo.kfx");
        std::fs::write(&legit2, b"LEGIT2").unwrap();
        let legit2_sdr = docs.join("LegitTwo.sdr");
        std::fs::create_dir_all(&legit2_sdr).unwrap();
        symlink(
            outside_sdr.join("LanguageLayer.en.TEST.kll"),
            legit2_sdr.join("LanguageLayer.en.TEST.kll"),
        )
        .unwrap();

        // Symlinked .kfx and symlinked subdirectory inside docs
        symlink(&outside_kfx, docs.join("SymBook.kfx")).unwrap();
        symlink(&outside_dir, docs.join("SymAuthor")).unwrap();

        let scanned = KindleSync::scan_device_files(&docs);
        let names: Vec<&str> = scanned.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, vec!["LegitOne.kfx", "LegitTwo.kfx"]);

        let one = scanned.iter().find(|f| f.name == "LegitOne.kfx").unwrap();
        assert!(!one.has_sdr, "Symlinked .sdr directory must be ignored");
        assert!(!one.has_word_wise);

        let two = scanned.iter().find(|f| f.name == "LegitTwo.kfx").unwrap();
        assert!(two.has_sdr);
        assert!(
            !two.has_word_wise,
            "Symlinked .kll inside .sdr must be ignored"
        );

        // clean_stale_sdr_files_with_content_id must ignore symlinked .sdr directory
        KindleSync::clean_stale_sdr_files_with_content_id(
            &docs.join("LegitOne.sdr"),
            Some("NEW"),
            None,
            true,
        )
        .unwrap();
        assert!(outside_sdr.join("stale.han").exists());
        assert!(outside_sdr.join("LanguageLayer.en.TEST.kll").exists());
    }

    #[cfg(unix)]
    #[test]
    fn test_delete_book_file_safe_none_root_rejects_symlinked_parent_dir() {
        use std::io::ErrorKind;
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let victim_dir = temp.path().join("victim_dir");
        std::fs::create_dir_all(&victim_dir).unwrap();

        let victim_kfx = victim_dir.join("Book.kfx");
        let victim_part = victim_dir.join("Book.kfx.part");
        let victim_sdr = victim_dir.join("Book.sdr");
        std::fs::write(&victim_kfx, b"KEEP_KFX").unwrap();
        std::fs::write(&victim_part, b"KEEP_PART").unwrap();
        std::fs::create_dir_all(&victim_sdr).unwrap();
        std::fs::write(victim_sdr.join("cover.jpg"), b"KEEP_COVER").unwrap();

        let link_parent = temp.path().join("link_parent");
        symlink(&victim_dir, &link_parent).unwrap();

        let err =
            KindleSync::delete_book_file_safe(None, &link_parent.join("Book.kfx")).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&victim_kfx).unwrap(), b"KEEP_KFX");
        assert_eq!(std::fs::read(&victim_part).unwrap(), b"KEEP_PART");
        assert_eq!(
            std::fs::read(victim_sdr.join("cover.jpg")).unwrap(),
            b"KEEP_COVER"
        );
    }

    #[test]
    fn test_parse_gio_list_line() {
        use super::{GioEntryKind, parse_gio_list_line};
        assert_eq!(
            parse_gio_list_line("Dune.kfx\t204800\t(regular)\n"),
            Some(("Dune.kfx".to_string(), 204800, GioEntryKind::Regular))
        );
        assert_eq!(
            parse_gio_list_line("Frank Herbert\t4096\t(directory)\r\n"),
            Some(("Frank Herbert".to_string(), 4096, GioEntryKind::Directory))
        );
        assert_eq!(
            parse_gio_list_line("bad_link\t0\t(symlink)"),
            Some(("bad_link".to_string(), 0, GioEntryKind::Other))
        );
        assert_eq!(parse_gio_list_line(""), None);
    }

    #[test]
    fn test_scan_device_files_does_not_block_on_device_sync_lock() {
        use super::{DEVICE_SYNC_LOCK, scan_device_files};
        let temp = tempfile::tempdir().unwrap();
        let docs_dir = temp.path().join("documents");
        std::fs::create_dir_all(&docs_dir).unwrap();
        std::fs::write(docs_dir.join("Visible.kfx"), b"KFX").unwrap();
        std::fs::write(docs_dir.join("InFlight.kfx.part"), b"PART").unwrap();

        // Hold DEVICE_SYNC_LOCK on the same thread; scan_device_files must complete lock-free
        // without deadlocking and must skip .part staging files.
        let _sync_guard = DEVICE_SYNC_LOCK.lock().unwrap();
        let files = scan_device_files(&docs_dir);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "Visible.kfx");
    }

    #[test]
    fn test_encode_gio_uri_segment_and_case_preserving_sdr_resolution() {
        use super::{encode_gio_uri_segment, resolve_gio_sdr_uri};
        use std::collections::HashMap;
        use std::path::Path;

        for bad in ["", ".", "..", "foo/bar", "foo\\bar", "foo\0bar"] {
            assert_eq!(
                encode_gio_uri_segment(bad).unwrap_err().kind(),
                std::io::ErrorKind::InvalidInput,
                "segment {bad:?} must be rejected"
            );
        }

        assert_eq!(
            encode_gio_uri_segment("Book_Name-1.2~test.kfx").unwrap(),
            "Book_Name-1.2~test.kfx"
        );
        assert_eq!(
            encode_gio_uri_segment("Book #1? 100% (v2).kfx").unwrap(),
            "Book%20%231%3F%20100%25%20%28v2%29.kfx"
        );

        let raw_name = "Book #1? 100% (v2).kfx";
        let raw_path = Path::new(raw_name);
        let raw_stem = raw_path.file_stem().and_then(|s| s.to_str()).unwrap();
        let raw_ext = raw_path.extension().and_then(|s| s.to_str()).unwrap();
        assert_eq!(raw_stem, "Book #1? 100% (v2)");
        assert_eq!(raw_ext, "kfx");

        let mut dirs = HashMap::new();
        dirs.insert(
            "book #1? 100% (v2).sdr".to_string(),
            "Book #1? 100% (v2).SDR".to_string(),
        );
        assert_eq!(
            resolve_gio_sdr_uri("mtp://Kindle/documents", raw_stem, &dirs).as_deref(),
            Some("mtp://Kindle/documents/Book%20%231%3F%20100%25%20%28v2%29.SDR")
        );
    }

    #[test]
    fn test_gio_delete_validation_rejects_unsafe_uris_without_spawning_gio() {
        use std::io::ErrorKind;
        use std::path::Path;

        let root = Path::new("mtp://Kindle/documents");

        let err_ext = KindleSync::delete_book_file_safe(
            Some(root),
            Path::new("mtp://Kindle/documents/run.sh"),
        )
        .unwrap_err();
        assert_eq!(err_ext.kind(), ErrorKind::InvalidInput);

        let err_outside = KindleSync::delete_book_file_safe(
            Some(root),
            Path::new("mtp://Kindle/documents2/Book.kfx"),
        )
        .unwrap_err();
        assert_eq!(err_outside.kind(), ErrorKind::PermissionDenied);

        for traversal in [
            "mtp://Kindle/documents/../secret.kfx",
            "mtp://Kindle/documents/%2e%2e/secret.kfx",
            "mtp://Kindle/documents/foo%2fbar.kfx",
        ] {
            assert!(
                KindleSync::delete_book_file_safe(Some(root), Path::new(traversal)).is_err(),
                "traversal URI {traversal:?} must be rejected"
            );
        }

        for bad_chars in [
            "mtp://Kindle/documents/Book#1.kfx",
            "mtp://Kindle/documents/Book?a=1.kfx",
            "mtp://Kindle/documents\\Book.kfx",
        ] {
            let err =
                KindleSync::delete_book_file_safe(Some(root), Path::new(bad_chars)).unwrap_err();
            assert_eq!(
                err.kind(),
                ErrorKind::InvalidInput,
                "URI {bad_chars:?} must be rejected with InvalidInput"
            );
        }

        // Non-GIO allowed_root must be rejected for GIO URI targets
        let err_non_gio_root = KindleSync::delete_book_file_safe(
            Some(Path::new("/mnt/kindle/documents")),
            Path::new("mtp://Kindle/documents/Book.kfx"),
        )
        .unwrap_err();
        assert_eq!(err_non_gio_root.kind(), ErrorKind::PermissionDenied);

        // gio:// scheme enforces identical jail and traversal validation
        let gio_root = Path::new("gio://mtp/Kindle/documents");
        assert_eq!(
            KindleSync::delete_book_file_safe(
                Some(gio_root),
                Path::new("gio://mtp/Kindle/documents2/Book.kfx"),
            )
            .unwrap_err()
            .kind(),
            ErrorKind::PermissionDenied
        );
        assert!(
            KindleSync::delete_book_file_safe(
                Some(gio_root),
                Path::new("gio://mtp/Kindle/documents/%2e%2e/Book.kfx"),
            )
            .is_err()
        );

        // remove_gio_dir_recursive_safe must refuse non-.sdr / non-.pagination.cache directories
        for non_sidecar_dir in [
            "mtp://Kindle/documents",
            "mtp://Kindle/documents/Book",
            "gio://mtp/Kindle/documents/data",
        ] {
            let err = super::remove_gio_dir_recursive_safe(non_sidecar_dir, 4).unwrap_err();
            assert_eq!(
                err.kind(),
                ErrorKind::PermissionDenied,
                "non-sidecar dir {non_sidecar_dir:?} must be refused"
            );
        }
    }
}
