//! Level-1 Kindle `.sdr` Sidecar Filesystem Deployment
//!
//! Shared between `sync::transfer` and `enhancements::sdr` so `sync` remains strictly
//! decoupled from `enhancements`.

use crate::storage::{
    DEVICE_SYNC_LOCK, GioEntryKind, collect_sidecar_stems, collect_thumbnail_stems,
    ensure_dir_exists_safe, is_gio_uri, is_mtp_path, join_path_or_gio_uri, parse_gio_list_line,
    prepare_writable_non_symlink, run_gio_list_long_with_timeout, run_gio_remove_with_timeout,
    sanitize_asin, sanitize_cde_content_type, sanitize_sidecar_stem, validate_gio_uri_prefix,
    write_bytes_with_mtp,
};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) struct SdrSidecarTarget<'a> {
    pub(crate) path: PathBuf,
    pub(crate) bytes: &'a [u8],
}

/// Deduplicated target file plan for `.sdr` sidecar deployment.
struct SdrSidecarFiles<'a> {
    targets: Vec<SdrSidecarTarget<'a>>,
    seen_keys: HashSet<String>,
    case_insensitive: bool,
}

impl<'a> SdrSidecarFiles<'a> {
    fn new(case_insensitive: bool) -> Self {
        Self {
            targets: Vec::new(),
            seen_keys: HashSet::new(),
            case_insensitive,
        }
    }

    fn push(&mut self, path: PathBuf, bytes: &'a [u8]) {
        let key = if self.case_insensitive {
            path.to_string_lossy().to_ascii_lowercase()
        } else {
            path.to_string_lossy().into_owned()
        };
        if self.seen_keys.insert(key) {
            self.targets.push(SdrSidecarTarget { path, bytes });
        }
    }
}

/// Detects whether `dir` targets a case-insensitive or MTP filesystem where case-variant
/// sidecar filenames (e.g. `en` vs `EN`, `en-US` vs `EN-US`) alias to the exact same entry.
pub(crate) fn is_case_insensitive_target(dir: &Path) -> bool {
    if cfg!(any(target_os = "windows", target_os = "macos")) || is_mtp_path(dir) {
        return true;
    }

    #[cfg(target_os = "linux")]
    {
        use std::ffi::CString;
        use std::os::unix::ffi::OsStrExt;

        const MSDOS_SUPER_MAGIC: u64 = 0x4d44;
        const EXFAT_SUPER_MAGIC: u64 = 0x2011_bab0;
        const NTFS_SB_MAGIC: u64 = 0x5346_544e;
        const FUSE_SUPER_MAGIC: u64 = 0x6573_5546;

        let mut probe = dir;
        while !probe.exists() {
            match probe.parent() {
                Some(parent) if !parent.as_os_str().is_empty() => probe = parent,
                _ => {
                    probe = Path::new(".");
                    break;
                }
            }
        }

        if let Ok(c_path) = CString::new(probe.as_os_str().as_bytes()) {
            // SAFETY: `libc::statfs` is a C POD struct where all-zero bits is a valid initial state.
            let mut stat: libc::statfs = unsafe { std::mem::zeroed() };
            // SAFETY: `c_path` is a valid NUL-terminated `CString` and `stat` is a valid output buffer.
            if unsafe { libc::statfs(c_path.as_ptr(), &mut stat) } == 0 {
                return matches!(
                    stat.f_type as u64,
                    MSDOS_SUPER_MAGIC | EXFAT_SUPER_MAGIC | NTFS_SB_MAGIC | FUSE_SUPER_MAGIC
                );
            }
        }
    }

    false
}

/// Sanitizes an untrusted language tag into a safe filename token (`<= 32` ASCII bytes).
fn sanitize_language_tag(lang: &str) -> String {
    let mut clean: String = lang
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();
    clean = clean.trim_matches(['-', '_']).to_string();
    while clean.len() > 32 {
        clean.pop();
    }
    clean = clean.trim_end_matches(['-', '_']).to_string();
    if clean.is_empty() {
        "en".to_string()
    } else {
        clean
    }
}

/// Collects deduplicated sanitized language tag variants for `.kll` sidecar filenames.
fn collect_language_tags(book_language: Option<&str>) -> Vec<String> {
    let mut lang_tags = vec!["en".to_string(), "EN".to_string()];
    let Some(raw_lang) = book_language else {
        return lang_tags;
    };
    let clean = sanitize_language_tag(raw_lang);
    let upper = clean.to_ascii_uppercase();
    let lower = clean.to_ascii_lowercase();
    let parts: Vec<&str> = clean.split(['-', '_']).filter(|p| !p.is_empty()).collect();
    let bcp47 = if parts.len() == 2 {
        format!(
            "{}-{}",
            parts[0].to_ascii_lowercase(),
            parts[1].to_ascii_uppercase()
        )
    } else {
        clean.clone()
    };
    let primary = parts.first().copied().unwrap_or(clean.as_str());
    let primary_upper = primary.to_ascii_uppercase();
    let primary_lower = primary.to_ascii_lowercase();

    for tag in [clean, upper, lower, bcp47, primary_upper, primary_lower] {
        if !tag.is_empty() && !lang_tags.contains(&tag) {
            lang_tags.push(tag);
        }
    }
    lang_tags
}

/// Plans deduplicated `.kll`, `cover.jpg`, and thumbnail targets inside `sdr_dir`,
/// routing path joins through [`join_path_or_gio_uri`] so `mtp://`/`gio://` URIs are
/// properly percent-encoded.
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_sidecar_targets<'a>(
    sdr_dir: &Path,
    asin: &str,
    content_id: Option<&str>,
    cde_content_type: Option<&str>,
    book_language: Option<&str>,
    cover_jpeg: Option<&'a [u8]>,
    kll_bytes: Option<&'a [u8]>,
    case_insensitive: bool,
) -> io::Result<Vec<SdrSidecarTarget<'a>>> {
    let safe_asin = sanitize_asin(asin);
    let safe_cid = content_id.and_then(sanitize_sidecar_stem);
    let mut plan = SdrSidecarFiles::new(case_insensitive);

    // 1. Plan deduplicated Word Wise sidecars (.kll) across language tags and ID aliases
    if let Some(kll) = kll_bytes {
        let lang_tags = collect_language_tags(book_language);
        let kll_ids = collect_sidecar_stems(Some(&safe_asin), safe_cid.as_deref());
        for id in &kll_ids {
            for tag in &lang_tags {
                let filename = format!("LanguageLayer.{}.{}.kll", tag, id);
                plan.push(join_path_or_gio_uri(sdr_dir, &filename)?, kll);
            }
        }
    }

    // 2. Plan deduplicated Cover Thumbnails
    if let Some(jpeg) = cover_jpeg {
        plan.push(join_path_or_gio_uri(sdr_dir, "cover.jpg")?, jpeg);

        let cde = sanitize_cde_content_type(cde_content_type.unwrap_or("EBOK"));
        let alt_cde = if cde == "EBOK" { "PDOC" } else { "EBOK" };
        let thumb_ids = collect_thumbnail_stems(Some(&safe_asin), safe_cid.as_deref());

        for id in &thumb_ids {
            plan.push(
                join_path_or_gio_uri(sdr_dir, &format!("thumbnail_{}_{}_portrait.jpg", id, cde))?,
                jpeg,
            );
            plan.push(
                join_path_or_gio_uri(
                    sdr_dir,
                    &format!("thumbnail_{}_{}_portrait.jpg", id, alt_cde),
                )?,
                jpeg,
            );
            plan.push(
                join_path_or_gio_uri(sdr_dir, &format!("thumbnail_{}_portrait.jpg", id))?,
                jpeg,
            );
        }
    }

    Ok(plan.targets)
}

fn purge_stale_kll_non_symlink(sdr_dir: &Path) -> io::Result<()> {
    let dir_meta = match std::fs::symlink_metadata(sdr_dir) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };
    if dir_meta.file_type().is_symlink() || !dir_meta.is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("Refusing non-directory or symlink .sdr path: {:?}", sdr_dir),
        ));
    }

    for entry in std::fs::read_dir(sdr_dir)? {
        let entry = entry?;
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() || !meta.file_type().is_file() {
            continue;
        }
        let is_kll = path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(|n| n.to_ascii_lowercase().ends_with(".kll"));
        if !is_kll {
            continue;
        }
        prepare_writable_non_symlink(&path)?;
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

fn purge_stale_kll_gio(sdr_dir: &Path, lock_mtp: bool) -> io::Result<()> {
    let sdr_str = sdr_dir.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("GIO URI {:?} is not valid UTF-8", sdr_dir),
        )
    })?;
    validate_gio_uri_prefix(sdr_str.trim_end_matches('/'), true)?;

    let _guard = if lock_mtp {
        Some(DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner()))
    } else {
        None
    };

    let listing = match run_gio_list_long_with_timeout(sdr_dir, Duration::from_secs(10)) {
        Ok(out) => out,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    };

    for line in listing.lines() {
        let Some((entry_name, _, kind)) = parse_gio_list_line(line) else {
            continue;
        };
        if kind != GioEntryKind::Regular || !entry_name.to_ascii_lowercase().ends_with(".kll") {
            continue;
        }
        let Ok(child_uri) = join_path_or_gio_uri(sdr_dir, &entry_name) else {
            continue;
        };
        match run_gio_remove_with_timeout(&child_uri, Duration::from_secs(15)) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn deploy_sdr_inner(
    sdr_dir: &Path,
    asin: &str,
    content_id: Option<&str>,
    cde_content_type: Option<&str>,
    book_language: Option<&str>,
    cover_jpeg: Option<&[u8]>,
    kll_bytes: Option<&[u8]>,
    lock_mtp: bool,
) -> io::Result<()> {
    ensure_dir_exists_safe(sdr_dir)?;

    if kll_bytes.is_none() {
        if is_gio_uri(sdr_dir) {
            purge_stale_kll_gio(sdr_dir, lock_mtp)?;
        } else if is_mtp_path(sdr_dir) {
            let _guard = if lock_mtp {
                Some(DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner()))
            } else {
                None
            };
            purge_stale_kll_non_symlink(sdr_dir)?;
        } else {
            purge_stale_kll_non_symlink(sdr_dir)?;
        }
    }

    let case_insensitive = is_case_insensitive_target(sdr_dir);
    let targets = plan_sidecar_targets(
        sdr_dir,
        asin,
        content_id,
        cde_content_type,
        book_language,
        cover_jpeg,
        kll_bytes,
        case_insensitive,
    )?;

    for target in targets {
        write_bytes_with_mtp(&target.path, target.bytes, lock_mtp)?;
    }

    Ok(())
}

/// Deploys all companion sidecar files into `sdr_dir`, acquiring `DEVICE_SYNC_LOCK` on MTP targets.
#[allow(clippy::too_many_arguments)]
pub(crate) fn deploy_sdr(
    sdr_dir: &Path,
    asin: &str,
    content_id: Option<&str>,
    cde_content_type: Option<&str>,
    book_language: Option<&str>,
    cover_jpeg: Option<&[u8]>,
    kll_bytes: Option<&[u8]>,
) -> io::Result<()> {
    deploy_sdr_inner(
        sdr_dir,
        asin,
        content_id,
        cde_content_type,
        book_language,
        cover_jpeg,
        kll_bytes,
        true,
    )
}

/// Internal unlocked deployment helper for callers already holding `DEVICE_SYNC_LOCK`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn deploy_sdr_unlocked(
    sdr_dir: &Path,
    asin: &str,
    content_id: Option<&str>,
    cde_content_type: Option<&str>,
    book_language: Option<&str>,
    cover_jpeg: Option<&[u8]>,
    kll_bytes: Option<&[u8]>,
) -> io::Result<()> {
    deploy_sdr_inner(
        sdr_dir,
        asin,
        content_id,
        cde_content_type,
        book_language,
        cover_jpeg,
        kll_bytes,
        false,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_plan_sidecar_targets_percent_encodes_gio_uris() {
        for base in [
            "mtp://Amazon_Kindle/documents/Book%20%231%3F%20100%25%20caf%C3%A9.sdr",
            "gio://mtp/Kindle/documents/Book%20%231%3F%20100%25%20caf%C3%A9.sdr",
        ] {
            let sdr_dir = Path::new(base);
            assert!(is_case_insensitive_target(sdr_dir));
            let targets = plan_sidecar_targets(
                sdr_dir,
                "B00TEST123",
                None,
                Some("EBOK"),
                Some("en"),
                Some(b"JPEG"),
                Some(b"KLL"),
                true,
            )
            .unwrap();

            assert!(
                targets
                    .iter()
                    .any(|t| t.path == Path::new(&format!("{base}/cover.jpg")))
            );
            assert!(targets.iter().any(|t| {
                t.path == Path::new(&format!("{base}/LanguageLayer.en.B00TEST123.kll"))
            }));
            assert!(targets.iter().any(|t| {
                t.path == Path::new(&format!("{base}/thumbnail_B00TEST123_EBOK_portrait.jpg"))
            }));
        }

        // Unsafe unencoded base URI must fail validation rather than emitting raw #/?
        assert!(
            plan_sidecar_targets(
                Path::new("mtp://Amazon_Kindle/documents/Book #1.sdr"),
                "B00TEST123",
                None,
                Some("EBOK"),
                Some("en"),
                Some(b"JPEG"),
                None,
                true,
            )
            .is_err()
        );
    }

    #[test]
    fn test_purge_stale_kll_validation_and_local_cleanup() {
        // 1. purge_stale_kll_gio rejects bare/unsafe GIO URI prefixes before spawning gio
        let bad_uri = Path::new("mtp://Kindle");
        assert!(purge_stale_kll_gio(bad_uri, true).is_err());

        let unencoded_uri = Path::new("mtp://Kindle/documents/Book #1.sdr");
        assert!(purge_stale_kll_gio(unencoded_uri, false).is_err());

        // 2. deploy_sdr with kll_bytes: None purges stale .kll/.KLL files and preserves other files
        let tmp = tempfile::tempdir().unwrap();
        let sdr = tmp.path().join("Book.sdr");
        std::fs::create_dir_all(&sdr).unwrap();
        std::fs::write(sdr.join("LanguageLayer.en.OLD.kll"), b"OLD").unwrap();
        std::fs::write(sdr.join("LanguageLayer.EN.OLD.KLL"), b"OLD_UPPER").unwrap();
        std::fs::write(sdr.join("keep.txt"), b"KEEP").unwrap();

        deploy_sdr(
            &sdr,
            "B00NEW1234",
            None,
            Some("EBOK"),
            Some("en"),
            Some(b"JPG"),
            None,
        )
        .unwrap();

        assert!(!sdr.join("LanguageLayer.en.OLD.kll").exists());
        assert!(!sdr.join("LanguageLayer.EN.OLD.KLL").exists());
        assert!(sdr.join("keep.txt").exists());
        assert_eq!(std::fs::read(sdr.join("cover.jpg")).unwrap(), b"JPG");

        // 3. deploy_sdr_unlocked must complete without deadlocking when DEVICE_SYNC_LOCK is held
        std::fs::write(sdr.join("LanguageLayer.fr.STALE.kll"), b"STALE").unwrap();
        let _sync_guard = DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        deploy_sdr_unlocked(
            &sdr,
            "B00NEW1234",
            None,
            Some("EBOK"),
            Some("en"),
            None,
            None,
        )
        .unwrap();
        assert!(!sdr.join("LanguageLayer.fr.STALE.kll").exists());
    }
}
