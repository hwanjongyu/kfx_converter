//! Kindle Companion SDR (.sdr) Sidecar & Thumbnail Deployment
//!
//! Provides a single unified implementation for generating Kindle companion `.sdr` directory
//! structures, including Word Wise SQLite database sidecars (`.kll`), 10-character canonical ASIN
//! aliases, and multi-identifier lockscreen thumbnails across both local conversions and USB sync.

use crate::sdr_fs::deploy_sdr;
use crate::storage::ensure_dir_exists_safe;
use std::path::Path;

pub struct SdrDeployer;

impl SdrDeployer {
    /// Ensures a target directory exists safely, using bounded `gio mkdir -p --` on GVFS/MTP paths
    /// and symlink-rejecting directory creation on local filesystems.
    pub fn ensure_dir_exists(dir: &Path) -> std::io::Result<()> {
        ensure_dir_exists_safe(dir)
    }

    /// Safely writes bytes to a file inside the `.sdr` directory, handling pre-existing read-only permissions
    /// and performing atomic file persistence via a staged temporary file (or bounded `gio copy` on GVFS MTP).
    #[cfg(all(test, unix))]
    fn write_file(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
        crate::storage::write_bytes_with_mtp(path, bytes, true)
    }

    /// Deploys all companion sidecar files into the target `.sdr` directory.
    #[allow(clippy::too_many_arguments)]
    pub fn deploy(
        sdr_dir: &Path,
        asin: &str,
        content_id: Option<&str>,
        cde_content_type: Option<&str>,
        book_language: Option<&str>,
        cover_jpeg: Option<&[u8]>,
        kll_bytes: Option<&[u8]>,
    ) -> std::io::Result<()> {
        deploy_sdr(
            sdr_dir,
            asin,
            content_id,
            cde_content_type,
            book_language,
            cover_jpeg,
            kll_bytes,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sdr_deployer_unified() {
        let temp = tempfile::tempdir().unwrap();
        let sdr_path = temp.path().join("SampleBook.sdr");

        let asin = "123456789ABCDEF0123456789ABCDEF0";
        let content_id = "CID_DIFFERENT_987654321";
        let cover_data = b"MOCK_JPEG_DATA";
        let kll_data = b"MOCK_SQLITE_KLL";

        SdrDeployer::deploy(
            &sdr_path,
            asin,
            Some(content_id),
            Some("EBOK"),
            Some("EN-CA"),
            Some(cover_data),
            Some(kll_data),
        )
        .unwrap();

        // 1. Verify primary, EN-CA, and alias .kll files
        assert!(
            sdr_path
                .join(format!("LanguageLayer.en.{}.kll", asin))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("LanguageLayer.EN-CA.{}.kll", asin))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("LanguageLayer.EN-CA.B{}.kll", &asin[..9]))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("LanguageLayer.en.B{}.kll", &asin[..9]))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("LanguageLayer.en.{}.kll", content_id))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("LanguageLayer.EN-CA.{}.kll", content_id))
                .is_file()
        );

        // 2. Verify cover.jpg and thumbnails
        assert!(sdr_path.join("cover.jpg").is_file());
        assert!(
            sdr_path
                .join(format!("thumbnail_{}_EBOK_portrait.jpg", asin))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("thumbnail_{}_PDOC_portrait.jpg", asin))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("thumbnail_{}_portrait.jpg", asin))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("thumbnail_{}_EBOK_portrait.jpg", content_id))
                .is_file()
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_sdr_write_file_rejects_symlink_destination() {
        use std::io::ErrorKind;
        use std::os::unix::fs::{PermissionsExt, symlink};

        // Isolated child branch for bare relative filename destination without mutating parent CWD
        if std::env::var_os("KFX_REL_SDR_CHILD").is_some() {
            assert_eq!(Path::new("rel_sidecar.kll").parent(), Some(Path::new("")));
            SdrDeployer::write_file(Path::new("rel_sidecar.kll"), b"REL_KLL_DATA").unwrap();
            assert_eq!(std::fs::read("rel_sidecar.kll").unwrap(), b"REL_KLL_DATA");
            return;
        }

        let temp = tempfile::tempdir().unwrap();

        // 1. Live symlink destination pointing to read-only victim file
        let victim = temp.path().join("sdr_victim.txt");
        std::fs::write(&victim, b"UNTOUCHED_SDR_VICTIM").unwrap();
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o444)).unwrap();

        let live_link = temp.path().join("cover.jpg");
        symlink(&victim, &live_link).unwrap();

        let err_live = SdrDeployer::write_file(&live_link, b"OVERWRITE").unwrap_err();
        assert_eq!(err_live.kind(), ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&victim).unwrap(), b"UNTOUCHED_SDR_VICTIM");
        assert_eq!(
            std::fs::metadata(&victim).unwrap().permissions().mode() & 0o777,
            0o444
        );

        // 2. Dangling symlink destination
        let missing = temp.path().join("missing_sdr_target.txt");
        let dangling_link = temp.path().join("dangling.kll");
        symlink(&missing, &dangling_link).unwrap();

        let err_dangling = SdrDeployer::write_file(&dangling_link, b"OVERWRITE").unwrap_err();
        assert_eq!(err_dangling.kind(), ErrorKind::PermissionDenied);
        assert!(!missing.exists());

        // 3. SdrDeployer::deploy propagates symlink rejection errors while leaving targets untouched
        let sdr_dir = temp.path().join("Book.sdr");
        std::fs::create_dir_all(&sdr_dir).unwrap();
        let deploy_victim = temp.path().join("deploy_victim.jpg");
        std::fs::write(&deploy_victim, b"DEPLOY_VICTIM").unwrap();
        symlink(&deploy_victim, sdr_dir.join("cover.jpg")).unwrap();

        let kll_victim = temp.path().join("kll_victim.db");
        std::fs::write(&kll_victim, b"KLL_VICTIM").unwrap();
        symlink(&kll_victim, sdr_dir.join("LanguageLayer.en.B00SYMLINK.kll")).unwrap();

        let err_deploy_kll = SdrDeployer::deploy(
            &sdr_dir,
            "B00SYMLINK",
            None,
            Some("EBOK"),
            Some("en"),
            Some(b"NEW_JPEG"),
            Some(b"NEW_KLL"),
        )
        .unwrap_err();
        assert_eq!(err_deploy_kll.kind(), ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&deploy_victim).unwrap(), b"DEPLOY_VICTIM");
        assert_eq!(std::fs::read(&kll_victim).unwrap(), b"KLL_VICTIM");

        // Cover-only deploy also rejects pre-planted cover.jpg symlink
        let err_deploy_cover = SdrDeployer::deploy(
            &sdr_dir,
            "B00SYMLINK",
            None,
            Some("EBOK"),
            Some("en"),
            Some(b"NEW_JPEG"),
            None,
        )
        .unwrap_err();
        assert_eq!(err_deploy_cover.kind(), ErrorKind::PermissionDenied);
        assert_eq!(std::fs::read(&deploy_victim).unwrap(), b"DEPLOY_VICTIM");

        // 4. Relative filename destination in isolated child process CWD
        let rel_dir = tempfile::tempdir().unwrap();
        let exe = std::env::current_exe().unwrap();
        let output = std::process::Command::new(exe)
            .args([
                "--exact",
                "enhancements::sdr::tests::test_sdr_write_file_rejects_symlink_destination",
            ])
            .current_dir(rel_dir.path())
            .env("KFX_REL_SDR_CHILD", "1")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "Relative SDR child failed: stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(
            std::fs::read(rel_dir.path().join("rel_sidecar.kll")).unwrap(),
            b"REL_KLL_DATA"
        );
    }

    #[test]
    fn test_sdr_deployer_sanitizes_tags_and_deduplicates_targets() {
        let temp = tempfile::tempdir().unwrap();
        let sdr_path = temp.path().join("Sanitize.sdr");

        // Malicious traversal tags and aliasing content_id ("B123456789")
        let asin = "123456789ABCDEF0123456789ABCDEF0";
        SdrDeployer::deploy(
            &sdr_path,
            asin,
            Some("b123456789"),
            Some("../../evil"),
            Some("../../etc/en-US"),
            Some(b"JPEG"),
            Some(b"KLL"),
        )
        .unwrap();

        // cde_content_type defaulted to EBOK/PDOC only
        assert!(
            sdr_path
                .join(format!("thumbnail_{}_EBOK_portrait.jpg", asin))
                .is_file()
        );
        assert!(
            sdr_path
                .join(format!("thumbnail_{}_PDOC_portrait.jpg", asin))
                .is_file()
        );
        // No file escaped into temp.path()
        assert!(!temp.path().join("evil").exists());
        assert!(sdr_path.join("LanguageLayer.en.B123456789.kll").is_file());
    }

    #[test]
    fn test_sdr_ensure_dir_exists_creates_nested_thumbnail_dirs() {
        let temp = tempfile::tempdir().unwrap();
        let dot_thumbs = temp.path().join(".system").join("thumbnails");
        let sys_thumbs = temp.path().join("system").join("thumbnails");

        SdrDeployer::ensure_dir_exists(&dot_thumbs).expect("create .system/thumbnails");
        SdrDeployer::ensure_dir_exists(&dot_thumbs).expect("idempotent .system/thumbnails");
        SdrDeployer::ensure_dir_exists(&sys_thumbs).expect("create system/thumbnails");

        assert!(dot_thumbs.is_dir());
        assert!(sys_thumbs.is_dir());
    }

    #[cfg(unix)]
    #[test]
    fn test_sdr_ensure_dir_exists_and_deploy_reject_symlinked_sdr_dir() {
        use std::io::ErrorKind;
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let outside_dir = temp.path().join("outside_target");
        std::fs::create_dir_all(&outside_dir).unwrap();
        let sdr_link = temp.path().join("Book.sdr");
        symlink(&outside_dir, &sdr_link).unwrap();

        let err_dir = SdrDeployer::ensure_dir_exists(&sdr_link).unwrap_err();
        assert_eq!(err_dir.kind(), ErrorKind::PermissionDenied);

        let err_nested = SdrDeployer::ensure_dir_exists(&sdr_link.join("nested")).unwrap_err();
        assert_eq!(err_nested.kind(), ErrorKind::PermissionDenied);

        let err_deploy = SdrDeployer::deploy(
            &sdr_link,
            "B00SYMLINKDIR",
            None,
            Some("EBOK"),
            Some("en"),
            Some(b"JPEG"),
            Some(b"KLL"),
        )
        .unwrap_err();
        assert_eq!(err_deploy.kind(), ErrorKind::PermissionDenied);
        assert!(
            std::fs::read_dir(&outside_dir).unwrap().next().is_none(),
            "Outside directory targeted by symlinked .sdr must remain untouched"
        );
    }

    #[test]
    fn test_plan_sidecar_targets_case_insensitive_deduplication() {
        let sdr_dir = Path::new("/mock/Kindle/documents/Book.sdr");
        let asin = "123456789ABCDEF0123456789ABCDEF0"; // yields 2 stems: full asin + B123456789

        // en-US with 2 stems: 5 case-sensitive tags x 2 = 10 writes vs 2 case-insensitive tags x 2 = 4 writes
        let cs_en_us = crate::sdr_fs::plan_sidecar_targets(
            sdr_dir,
            asin,
            None,
            Some("EBOK"),
            Some("en-US"),
            None,
            Some(b"KLL"),
            false,
        )
        .unwrap();
        let ci_en_us = crate::sdr_fs::plan_sidecar_targets(
            sdr_dir,
            asin,
            None,
            Some("EBOK"),
            Some("en-US"),
            None,
            Some(b"KLL"),
            true,
        )
        .unwrap();
        assert_eq!(cs_en_us.len(), 10);
        assert_eq!(ci_en_us.len(), 4);
        let ci_names: Vec<String> = ci_en_us
            .iter()
            .map(|t| t.path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            ci_names,
            vec![
                format!("LanguageLayer.en.{}.kll", asin),
                format!("LanguageLayer.en-US.{}.kll", asin),
                "LanguageLayer.en.B123456789.kll".to_string(),
                "LanguageLayer.en-US.B123456789.kll".to_string(),
            ]
        );

        // en with 2 stems: 2 case-sensitive tags x 2 = 4 writes vs 1 case-insensitive tag x 2 = 2 writes
        let cs_en = crate::sdr_fs::plan_sidecar_targets(
            sdr_dir,
            asin,
            None,
            Some("EBOK"),
            Some("en"),
            None,
            Some(b"KLL"),
            false,
        )
        .unwrap();
        let ci_en = crate::sdr_fs::plan_sidecar_targets(
            sdr_dir,
            asin,
            None,
            Some("EBOK"),
            Some("en"),
            None,
            Some(b"KLL"),
            true,
        )
        .unwrap();
        assert_eq!(cs_en.len(), 4);
        assert_eq!(ci_en.len(), 2);

        // MTP paths must always be treated as case-insensitive targets (live UID on Unix; never fake /tmp)
        #[cfg(unix)]
        {
            // SAFETY: `libc::geteuid` has no side effects and takes no pointer arguments.
            let uid = unsafe { libc::geteuid() };
            let gvfs_sdr = format!(
                "/run/user/{uid}/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents/Book.sdr"
            );
            assert!(crate::sdr_fs::is_case_insensitive_target(Path::new(
                &gvfs_sdr
            )));
        }
        assert!(!crate::storage::is_mtp_path(Path::new(
            "/tmp/fake/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents/Book.sdr"
        )));
        assert!(crate::sdr_fs::is_case_insensitive_target(Path::new(
            "mtp://Amazon_Kindle/documents/Book.sdr"
        )));
        assert!(crate::sdr_fs::is_case_insensitive_target(Path::new(
            "gio://mtp/Kindle/documents/Book.sdr"
        )));
    }

    #[test]
    fn test_local_sdr_deploy_without_kll_purges_stale_kll() {
        let temp = tempfile::tempdir().unwrap();
        let sdr_path = temp.path().join("Book.sdr");
        let asin = "B0STALEKLL01";

        SdrDeployer::deploy(
            &sdr_path,
            asin,
            None,
            Some("EBOK"),
            Some("en"),
            Some(b"JPEG1"),
            Some(b"KLL1"),
        )
        .unwrap();

        let kll_path = sdr_path.join(format!("LanguageLayer.en.{}.kll", asin));
        assert!(kll_path.is_file());

        // Mark existing .kll read-only to verify stale cleanup clears readonly before removing.
        crate::storage::set_readonly_non_symlink(&kll_path, true).unwrap();

        SdrDeployer::deploy(
            &sdr_path,
            asin,
            None,
            Some("EBOK"),
            Some("en"),
            Some(b"JPEG2"),
            None,
        )
        .unwrap();

        assert!(
            !kll_path.exists(),
            "Stale .kll must be purged when kll_bytes is None"
        );
        assert!(sdr_path.join("cover.jpg").is_file());
    }
}
