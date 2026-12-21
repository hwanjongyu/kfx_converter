//! Level-0 filesystem safety, bounded subprocess execution, MTP path detection,
//! and FAT32/sidecar sanitization primitives shared across `enhancements`, `sync`, `packager`, and `pipeline`.
//!
//! IMPORTANT: Local atomic write helpers in this module deliberately avoid per-file fsync/fdatasync
//! calls so USB mass-storage Kindle devices (fsg gadget driver) never hit SCSI SYNCHRONIZE CACHE stalls.

use std::collections::HashSet;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// Global mutual exclusion lock ensuring all write and deletion operations targeting
/// Kindle storage (VFAT FAT table allocations, companion .sdr writes, and MTP commands)
/// are strictly serialized to prevent filesystem corruption, USB FIFO stalls, and MTP deadlocks.
pub(crate) static DEVICE_SYNC_LOCK: Mutex<()> = Mutex::new(());

/// Returns `true` when `path` uses a GIO/MTP virtual URI scheme (`mtp://` or `gio://`).
pub(crate) fn is_gio_uri(path: &Path) -> bool {
    let s = path.to_string_lossy();
    s.starts_with("mtp://") || s.starts_with("gio://")
}

/// Pure component-anchored check verifying whether `path` resides under a live Linux GVFS
/// MTP mount (`/run/user/<uid>/gvfs/mtp:<mount>` or `$XDG_RUNTIME_DIR/gvfs/mtp:<mount>`).
#[cfg_attr(not(unix), allow(dead_code))]
pub(crate) fn is_gvfs_mtp_path_with(
    path: &Path,
    uid: u32,
    xdg_runtime_dir: Option<&std::ffi::OsStr>,
) -> bool {
    if path.components().any(|c| matches!(c, Component::ParentDir)) {
        return false;
    }

    let mut bases = Vec::with_capacity(2);
    if let Some(rt) = xdg_runtime_dir.filter(|v| !v.is_empty()) {
        let rt_path = Path::new(rt);
        let rt_is_absolute = rt_path.is_absolute() || (cfg!(windows) && rt_path.has_root());
        if rt_is_absolute
            && !rt_path
                .components()
                .any(|c| matches!(c, Component::ParentDir))
        {
            bases.push(rt_path.join("gvfs"));
        }
    }
    let run_user_gvfs = PathBuf::from(format!("/run/user/{uid}/gvfs"));
    if !bases.iter().any(|b| b == &run_user_gvfs) {
        bases.push(run_user_gvfs);
    }

    bases.into_iter().any(|gvfs_base| {
        let Ok(rel) = path.strip_prefix(&gvfs_base) else {
            return false;
        };
        let Some(Component::Normal(mount)) = rel.components().next() else {
            return false;
        };
        let mount_str = mount.to_string_lossy();
        mount_str.starts_with("mtp:") && mount_str.len() > "mtp:".len()
    })
}

fn is_gvfs_mtp_path(path: &Path) -> bool {
    #[cfg(unix)]
    {
        // SAFETY: `libc::geteuid` has no side effects and takes no pointer arguments.
        let uid = unsafe { libc::geteuid() } as u32;
        let xdg = std::env::var_os("XDG_RUNTIME_DIR");
        is_gvfs_mtp_path_with(path, uid, xdg.as_deref())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

/// Returns `true` when `path` targets a GVFS/MTP virtual filesystem mount or URI.
pub(crate) fn is_mtp_path(path: &Path) -> bool {
    is_gio_uri(path) || is_gvfs_mtp_path(path)
}

/// Percent-encodes a single validated path segment for `mtp://` / `gio://` URIs.
pub(crate) fn encode_gio_uri_segment(segment: &str) -> io::Result<String> {
    if segment.is_empty()
        || segment == "."
        || segment == ".."
        || segment.contains('/')
        || segment.contains('\\')
        || segment.contains('\0')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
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

/// Validates a raw (possibly already percent-encoded) GIO URI segment against traversal/separators.
pub(crate) fn validate_gio_uri_segment_raw(seg: &str) -> io::Result<()> {
    if seg.is_empty() || seg == "." || seg == ".." {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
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
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("Unsafe GIO URI segment {:?}", seg),
        ));
    }
    Ok(())
}

/// Validates a `mtp://` or `gio://` URI prefix, authority, and all path segments.
pub(crate) fn validate_gio_uri_prefix(uri: &str, require_path_segments: bool) -> io::Result<()> {
    if uri
        .chars()
        .any(|c| c == '\0' || c.is_control() || matches!(c, '?' | '#' | '\\'))
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("Forbidden character in GIO URI {:?}", uri),
        ));
    }
    let rest = uri
        .strip_prefix("mtp://")
        .or_else(|| uri.strip_prefix("gio://"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Unsupported GIO URI scheme {:?}", uri),
            )
        })?;
    let (authority, path_opt) = match rest.split_once('/') {
        Some((auth, path)) => (auth, Some(path)),
        None => (rest, None),
    };
    if authority.is_empty() || authority == "." || authority == ".." {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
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
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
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
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("GIO URI missing path segments: {:?}", uri),
            ));
        }
        None => {}
    }
    Ok(())
}

/// Joins a single validated path segment onto either a local filesystem `Path`
/// or a `mtp://` / `gio://` URI (percent-encoding the segment for GIO).
pub(crate) fn join_path_or_gio_uri(base: &Path, segment: &str) -> io::Result<PathBuf> {
    if is_gio_uri(base) {
        let base_str = base.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("GIO URI {:?} is not valid UTF-8", base),
            )
        })?;
        let base_trimmed = base_str.strip_suffix('/').unwrap_or(base_str);
        validate_gio_uri_prefix(base_trimmed, false)?;
        let encoded = encode_gio_uri_segment(segment)?;
        Ok(PathBuf::from(format!("{base_trimmed}/{encoded}")))
    } else {
        if segment.is_empty()
            || segment == "."
            || segment == ".."
            || segment.contains('/')
            || segment.contains('\\')
            || segment.contains('\0')
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Invalid path segment {:?}", segment),
            ));
        }
        Ok(base.join(segment))
    }
}

/// Folds multiple single segments through [`join_path_or_gio_uri`].
pub(crate) fn join_path_or_gio_uri_segments(base: &Path, segments: &[&str]) -> io::Result<PathBuf> {
    let mut cur = base.to_path_buf();
    for seg in segments {
        cur = join_path_or_gio_uri(&cur, seg)?;
    }
    Ok(cur)
}

const MAX_COMMAND_OUTPUT_BYTES: usize = 4 * 1024 * 1024;

fn read_bounded_pipe<R: Read>(mut reader: R, max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chunk = [0u8; 16 * 1024];
    loop {
        match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                if out.len() < max_bytes {
                    let remaining = max_bytes - out.len();
                    let take = n.min(remaining);
                    out.extend_from_slice(&chunk[..take]);
                }
            }
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
    out
}

fn format_timeout_duration(timeout: Duration) -> String {
    if timeout.as_secs() >= 1 && timeout.subsec_nanos() == 0 {
        let secs = timeout.as_secs();
        if secs == 1 {
            "1 second".to_string()
        } else {
            format!("{} seconds", secs)
        }
    } else {
        format!("{:.2} seconds", timeout.as_secs_f64())
    }
}

/// Runs an external command with concurrent stdout/stderr draining and an explicit watchdog timeout.
/// Prevents >64 KiB kernel pipe deadlocks and hung child processes from wedging callers or locks.
pub(crate) fn run_command_with_timeout(
    label: &str,
    cmd: &mut Command,
    timeout: Duration,
) -> Result<Output, String> {
    let mut child = cmd
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn {}: {}", label, e))?;

    let stdout_thread = child.stdout.take().map(|stdout| {
        std::thread::spawn(move || read_bounded_pipe(stdout, MAX_COMMAND_OUTPUT_BYTES))
    });

    let stderr_thread = child.stderr.take().map(|stderr| {
        std::thread::spawn(move || read_bounded_pipe(stderr, MAX_COMMAND_OUTPUT_BYTES))
    });

    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let stdout = stdout_thread
                    .and_then(|t| t.join().ok())
                    .unwrap_or_default();
                let stderr = stderr_thread
                    .and_then(|t| t.join().ok())
                    .unwrap_or_default();
                return Ok(Output {
                    status,
                    stdout,
                    stderr,
                });
            }
            Ok(None) => {
                let elapsed = start.elapsed();
                if elapsed >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    // Detach reader threads instead of joining: a grandchild process may still
                    // hold inherited stdout/stderr pipe FDs open after the direct child is killed.
                    drop(stdout_thread);
                    drop(stderr_thread);
                    return Err(format!(
                        "{} timed out after {}",
                        label,
                        format_timeout_duration(timeout)
                    ));
                }
                let remaining = timeout.saturating_sub(elapsed);
                std::thread::sleep(Duration::from_millis(50).min(remaining));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                drop(stdout_thread);
                drop(stderr_thread);
                return Err(format!("Failed waiting for {}: {}", label, e));
            }
        }
    }
}

/// Executes `gio copy -- <src> <dst>` under a bounded watchdog timeout.
pub(crate) fn execute_gio_copy_with_timeout(
    src: &Path,
    dst: &Path,
    timeout: Duration,
) -> Result<(), String> {
    let mut cmd = Command::new("gio");
    cmd.arg("copy").arg("--").arg(src).arg(dst);
    let output = run_command_with_timeout("gio copy", &mut cmd, timeout)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).into_owned())
    }
}

/// Executes `gio copy -- <src> <dst>` under a bounded watchdog timeout, returning `io::Result<()>`.
pub(crate) fn execute_gio_copy_with_timeout_io(
    src: &Path,
    dst: &Path,
    timeout: Duration,
) -> io::Result<()> {
    execute_gio_copy_with_timeout(src, dst, timeout).map_err(io::Error::other)
}

/// Executes `gio mkdir -p -- <dir>` under a bounded watchdog timeout.
pub(crate) fn run_gio_mkdir_with_timeout(dir: &Path, timeout: Duration) -> io::Result<()> {
    let mut cmd = Command::new("gio");
    cmd.arg("mkdir").arg("-p").arg("--").arg(dir);
    let output =
        run_command_with_timeout("gio mkdir", &mut cmd, timeout).map_err(io::Error::other)?;
    if output.status.success() || dir.is_dir() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::other(format!(
            "gio mkdir -p failed for {:?} (status {:?}): {}",
            dir,
            output.status.code(),
            stderr.trim()
        )))
    }
}

/// Executes `gio info -- <uri>` under a bounded watchdog timeout.
pub(crate) fn run_gio_info_with_timeout(uri: &Path, timeout: Duration) -> io::Result<()> {
    let mut cmd = Command::new("gio");
    cmd.arg("info").arg("--").arg(uri);
    let output =
        run_command_with_timeout("gio info", &mut cmd, timeout).map_err(io::Error::other)?;
    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "gio info failed for {:?} (status {:?}): {}",
                uri,
                output.status.code(),
                stderr.trim()
            ),
        ))
    }
}

fn classify_gio_remove_error(uri: &Path, status_code: Option<i32>, stderr: &[u8]) -> io::Error {
    let stderr_str = String::from_utf8_lossy(stderr);
    let stderr_lower = stderr_str.to_ascii_lowercase();
    let kind = if stderr_lower.contains("no such file")
        || stderr_lower.contains("doesn't exist")
        || stderr_lower.contains("does not exist")
        || stderr_lower.contains("not found")
    {
        io::ErrorKind::NotFound
    } else {
        io::ErrorKind::Other
    };
    io::Error::new(
        kind,
        format!(
            "gio remove failed for {:?} (status {:?}): {}",
            uri,
            status_code,
            stderr_str.trim()
        ),
    )
}

/// Executes `gio remove -- <uri>` under a bounded watchdog timeout.
pub(crate) fn run_gio_remove_with_timeout(uri: &Path, timeout: Duration) -> io::Result<()> {
    let mut cmd = Command::new("gio");
    cmd.arg("remove").arg("--").arg(uri);
    let output =
        run_command_with_timeout("gio remove", &mut cmd, timeout).map_err(io::Error::other)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(classify_gio_remove_error(
            uri,
            output.status.code(),
            &output.stderr,
        ))
    }
}

/// Executes `gio list -l -n -- <uri>` under a bounded watchdog timeout and returns stdout.
pub(crate) fn run_gio_list_long_with_timeout(uri: &Path, timeout: Duration) -> io::Result<String> {
    let mut cmd = Command::new("gio");
    cmd.arg("list").arg("-l").arg("-n").arg("--").arg(uri);
    let output =
        run_command_with_timeout("gio list", &mut cmd, timeout).map_err(io::Error::other)?;
    if output.status.success() {
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr);
        Err(io::Error::new(
            io::ErrorKind::NotFound,
            format!(
                "gio list failed for {:?} (status {:?}): {}",
                uri,
                output.status.code(),
                stderr.trim()
            ),
        ))
    }
}

/// Entry type parsed from `gio list -l -n` output.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum GioEntryKind {
    Directory,
    Regular,
    Other,
}

/// Parses a single tab-delimited line from `gio list -l -n` into `(name, size_bytes, kind)`.
pub(crate) fn parse_gio_list_line(line: &str) -> Option<(String, u64, GioEntryKind)> {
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

fn is_os_root_symlink(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        if path == Path::new("/tmp") || path == Path::new("/var") || path == Path::new("/etc") {
            return true;
        }
        let tmp = std::env::temp_dir();
        let tmp_str = tmp.to_string_lossy();
        let tmp_trimmed = Path::new(tmp_str.trim_end_matches('/'));
        if path == tmp || path == tmp_trimmed {
            return true;
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
    }
    false
}

/// Rejects a path if it already exists as a symbolic link (including dangling symlinks).
pub(crate) fn reject_symlink_path(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(m) if m.file_type().is_symlink() => Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("Refusing symlink path: {:?}", path),
        )),
        Ok(_) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}

/// Walks `path.components()` left-to-right and rejects any symbolic link component
/// (except verified OS root symlinks on macOS such as `/tmp`, `/var`, `/etc`, `temp_dir()`).
pub(crate) fn reject_symlink_ancestors_chain(path: &Path) -> io::Result<()> {
    let mut cur = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(_)
            | Component::RootDir
            | Component::CurDir
            | Component::ParentDir => {
                cur.push(comp);
            }
            Component::Normal(part) => {
                cur.push(part);
                match std::fs::symlink_metadata(&cur) {
                    Ok(meta) => {
                        if meta.file_type().is_symlink() {
                            if !(is_os_root_symlink(&cur)
                                && std::fs::metadata(&cur).is_ok_and(|m| m.is_dir()))
                            {
                                return Err(io::Error::new(
                                    io::ErrorKind::PermissionDenied,
                                    format!("Refusing symlink ancestor path: {:?}", cur),
                                ));
                            }
                        } else if !meta.file_type().is_dir() && cur != path {
                            return Err(io::Error::new(
                                io::ErrorKind::AlreadyExists,
                                format!("Ancestor path is not a directory: {:?}", cur),
                            ));
                        }
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => break,
                    Err(e) => return Err(e),
                }
            }
        }
    }
    Ok(())
}

/// Rejects `parent` or any ancestor component of `parent` if it is a symbolic link,
/// permitting OS root symlinks on macOS (`/tmp`, `/var`, `/etc`, `std::env::temp_dir()`) and `"."`.
pub(crate) fn reject_symlink_parent(parent: &Path) -> io::Result<()> {
    if parent != Path::new(".") {
        reject_symlink_ancestors_chain(parent)?;
    }
    Ok(())
}

/// Rejects any symbolic link component strictly below `root` along the path to `target`.
/// Does NOT inspect OS path components above `root` (safe on macOS `/var` -> `/private/var`).
pub(crate) fn reject_symlink_ancestors_under(root: &Path, target: &Path) -> io::Result<()> {
    let rel = target.strip_prefix(root).map_err(|_| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("Target {:?} is outside trusted root {:?}", target, root),
        )
    })?;
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::Normal(part) => {
                cur.push(part);
                reject_symlink_path(&cur)?;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Unsafe path component in {:?} under {:?}", target, root),
                ));
            }
        }
    }
    Ok(())
}

/// Ensures `dir` exists as a real (non-symlink) directory, creating missing subdirectories one by one
/// while rejecting symlink targets and symlinked ancestors.
pub(crate) fn ensure_non_symlink_dir(dir: &Path) -> io::Result<()> {
    if dir.as_os_str().is_empty() || dir == Path::new(".") {
        return Ok(());
    }

    reject_symlink_ancestors_chain(dir)?;

    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink directory: {:?}", dir),
                ));
            }
            if !meta.file_type().is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("Path exists and is not a directory: {:?}", dir),
                ));
            }
            return Ok(());
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }

    let mut missing: Vec<OsString> = Vec::new();
    let mut cur = dir.to_path_buf();

    while !cur.as_os_str().is_empty() {
        match std::fs::symlink_metadata(&cur) {
            Ok(meta) => {
                if meta.file_type().is_symlink() {
                    if !is_os_root_symlink(&cur) {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            format!("Refusing symlink ancestor directory: {:?}", cur),
                        ));
                    }
                    if !std::fs::metadata(&cur).is_ok_and(|m| m.is_dir()) {
                        return Err(io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            format!("Ancestor path is not a directory: {:?}", cur),
                        ));
                    }
                } else if !meta.file_type().is_dir() {
                    return Err(io::Error::new(
                        io::ErrorKind::AlreadyExists,
                        format!("Ancestor path is not a directory: {:?}", cur),
                    ));
                }
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let Some(name) = cur.file_name() else {
                    break;
                };
                missing.push(name.to_os_string());
                match cur.parent() {
                    Some(parent) => cur = parent.to_path_buf(),
                    None => {
                        cur = PathBuf::new();
                        break;
                    }
                }
            }
            Err(e) => return Err(e),
        }
    }

    for part in missing.into_iter().rev() {
        cur.push(part);
        match std::fs::create_dir(&cur) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let meta = std::fs::symlink_metadata(&cur)?;
                if meta.file_type().is_symlink() {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!("Refusing symlink directory created concurrently: {:?}", cur),
                    ));
                }
                if !meta.file_type().is_dir() {
                    return Err(e);
                }
            }
            Err(e) => return Err(e),
        }
    }

    let final_meta = std::fs::symlink_metadata(dir)?;
    if final_meta.file_type().is_symlink() {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("Refusing symlink directory: {:?}", dir),
        ));
    }
    if !final_meta.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!("Path exists and is not a directory: {:?}", dir),
        ));
    }
    Ok(())
}

#[cfg(windows)]
const INVALID_HANDLE_VALUE: *mut core::ffi::c_void = -1isize as *mut core::ffi::c_void;
#[cfg(windows)]
const FILE_READ_ATTRIBUTES: u32 = 0x0080;
#[cfg(windows)]
const FILE_WRITE_ATTRIBUTES: u32 = 0x0100;
#[cfg(windows)]
const FILE_SHARE_READ: u32 = 0x0001;
#[cfg(windows)]
const FILE_SHARE_WRITE: u32 = 0x0002;
#[cfg(windows)]
const FILE_SHARE_DELETE: u32 = 0x0004;
#[cfg(windows)]
const OPEN_EXISTING: u32 = 3;
#[cfg(windows)]
const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
#[cfg(windows)]
const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
#[cfg(windows)]
const FILE_ATTRIBUTE_READONLY: u32 = 0x0001;
#[cfg(windows)]
const FILE_ATTRIBUTE_NORMAL: u32 = 0x0080;
#[cfg(windows)]
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
#[cfg(windows)]
const FILE_BASIC_INFO_CLASS: i32 = 0;

#[cfg(windows)]
#[repr(C)]
struct FileBasicInfo {
    creation_time: i64,
    last_access_time: i64,
    last_write_time: i64,
    change_time: i64,
    file_attributes: u32,
}

#[cfg(windows)]
#[link(name = "kernel32")]
// SAFETY: Declarations match the Windows kernel32 ABI signatures for opening reparse-safe
// handles and querying/updating `FileBasicInfo` attributes.
unsafe extern "system" {
    fn CreateFileW(
        lpFileName: *const u16,
        dwDesiredAccess: u32,
        dwShareMode: u32,
        lpSecurityAttributes: *const core::ffi::c_void,
        dwCreationDisposition: u32,
        dwFlagsAndAttributes: u32,
        hTemplateFile: *mut core::ffi::c_void,
    ) -> *mut core::ffi::c_void;
    fn GetFileInformationByHandleEx(
        hFile: *mut core::ffi::c_void,
        FileInformationClass: i32,
        lpFileInformation: *mut core::ffi::c_void,
        dwBufferSize: u32,
    ) -> i32;
    fn SetFileInformationByHandle(
        hFile: *mut core::ffi::c_void,
        FileInformationClass: i32,
        lpFileInformation: *const core::ffi::c_void,
        dwBufferSize: u32,
    ) -> i32;
    fn CloseHandle(hObject: *mut core::ffi::c_void) -> i32;
}

#[cfg(windows)]
struct WinHandleGuard(*mut core::ffi::c_void);

#[cfg(windows)]
impl Drop for WinHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `self.0` is an open kernel32 handle owned exclusively by this guard.
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

/// Sets the read-only attribute on an existing non-symlink file or directory without following
/// symlinks/reparse points.
/// On Unix, uses `O_NOFOLLOW` + fd-based `set_permissions` (`fchmod`) to close the path TOCTOU window,
/// modifying only the owner write bit (`0o200`) when clearing read-only so VFAT (`fmask=0022`) succeeds.
/// On Windows, opens a handle with `FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS`
/// and updates `FileBasicInfo` directly on the open handle.
#[cfg_attr(
    all(not(unix), not(windows)),
    allow(clippy::permissions_set_readonly_false)
)]
pub(crate) fn set_readonly_non_symlink(path: &Path, readonly: bool) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
        let file = match std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW)
            .open(path)
        {
            Ok(f) => f,
            Err(e) if e.raw_os_error() == Some(libc::ELOOP) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink path: {:?}", path),
                ));
            }
            Err(e) => return Err(e),
        };
        let meta = file.metadata()?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Refusing symlink path: {:?}", path),
            ));
        }
        let perms = meta.permissions();
        let mode = perms.mode();
        let next_mode = if readonly {
            mode & !0o222
        } else {
            mode | 0o200
        };
        if next_mode != mode {
            file.set_permissions(std::fs::Permissions::from_mode(next_mode))?;
        }
        Ok(())
    }

    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        if path.as_os_str().encode_wide().any(|u| u == 0) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Path contains interior NUL: {:?}", path),
            ));
        }
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: `wide` is a valid NUL-terminated UTF-16 path buffer; null pointers are valid
        // for optional `lpSecurityAttributes` and `hTemplateFile`.
        let handle = unsafe {
            CreateFileW(
                wide.as_ptr(),
                FILE_READ_ATTRIBUTES | FILE_WRITE_ATTRIBUTES,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
                std::ptr::null_mut(),
            )
        };
        if handle.is_null() || handle == INVALID_HANDLE_VALUE {
            return Err(io::Error::last_os_error());
        }
        let _handle_guard = WinHandleGuard(handle);

        let mut info = FileBasicInfo {
            creation_time: 0,
            last_access_time: 0,
            last_write_time: 0,
            change_time: 0,
            file_attributes: 0,
        };
        // SAFETY: `_handle_guard` owns a valid open handle and `info` is an initialized
        // `FileBasicInfo` buffer of exact size `size_of::<FileBasicInfo>()`.
        let ok = unsafe {
            GetFileInformationByHandleEx(
                handle,
                FILE_BASIC_INFO_CLASS,
                (&mut info as *mut FileBasicInfo).cast::<core::ffi::c_void>(),
                std::mem::size_of::<FileBasicInfo>() as u32,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if info.file_attributes & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Refusing symlink/reparse point path: {:?}", path),
            ));
        }
        let is_ro = (info.file_attributes & FILE_ATTRIBUTE_READONLY) != 0;
        if is_ro == readonly {
            return Ok(());
        }
        let next_attrs = if readonly {
            info.file_attributes | FILE_ATTRIBUTE_READONLY
        } else {
            let cleared = info.file_attributes & !FILE_ATTRIBUTE_READONLY;
            if cleared == 0 {
                FILE_ATTRIBUTE_NORMAL
            } else {
                cleared
            }
        };
        let next_info = FileBasicInfo {
            creation_time: 0,
            last_access_time: 0,
            last_write_time: 0,
            change_time: 0,
            file_attributes: next_attrs,
        };
        // SAFETY: `_handle_guard` owns an open handle with `FILE_WRITE_ATTRIBUTES` and
        // `next_info` is a valid `FileBasicInfo` of exact size `size_of::<FileBasicInfo>()`.
        let set_ok = unsafe {
            SetFileInformationByHandle(
                handle,
                FILE_BASIC_INFO_CLASS,
                (&next_info as *const FileBasicInfo).cast::<core::ffi::c_void>(),
                std::mem::size_of::<FileBasicInfo>() as u32,
            )
        };
        if set_ok == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    #[cfg(all(not(unix), not(windows)))]
    {
        let meta = std::fs::symlink_metadata(path)?;
        if meta.file_type().is_symlink() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Refusing symlink path: {:?}", path),
            ));
        }
        let mut perms = meta.permissions();
        if perms.readonly() != readonly {
            perms.set_readonly(readonly);
            std::fs::set_permissions(path, perms)?;
        }
        Ok(())
    }
}

fn is_chmod_unsupported(err: &io::Error) -> bool {
    #[cfg(unix)]
    {
        err.kind() == io::ErrorKind::Unsupported
            || matches!(
                err.raw_os_error(),
                Some(libc::EOPNOTSUPP | libc::ENOSYS | libc::EINVAL)
            )
    }
    #[cfg(not(unix))]
    {
        err.kind() == io::ErrorKind::Unsupported
    }
}

/// Clears the read-only attribute on an existing non-symlink destination so atomic overwrite succeeds.
/// Returns `Ok(())` when `path` does not exist or when a non-symlink regular file on VFAT/FUSE
/// rejects `fchmod` with `PermissionDenied` or an unsupported chmod error (`EOPNOTSUPP`/`ENOSYS`/`EINVAL`);
/// returns `PermissionDenied` if `path` is a symlink.
pub(crate) fn prepare_writable_non_symlink(path: &Path) -> io::Result<()> {
    match set_readonly_non_symlink(path, false) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) if e.kind() == io::ErrorKind::PermissionDenied || is_chmod_unsupported(&e) => {
            let meta = std::fs::symlink_metadata(path)?;
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink path: {:?}", path),
                ));
            }
            if meta.file_type().is_file() {
                return Ok(());
            }
            Err(e)
        }
        Err(e) => Err(e),
    }
}

/// Ensures `dir` exists safely on both local filesystems (rejecting symlinks) and GVFS/MTP URIs
/// (bounded `gio mkdir -p`).
pub(crate) fn ensure_dir_exists_safe(dir: &Path) -> io::Result<()> {
    if is_gio_uri(dir) {
        let dir_str = dir.to_str().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("GIO URI {:?} is not valid UTF-8", dir),
            )
        })?;
        validate_gio_uri_prefix(dir_str, true)?;
        return run_gio_mkdir_with_timeout(dir, Duration::from_secs(15));
    }
    match ensure_non_symlink_dir(dir) {
        Ok(()) => Ok(()),
        Err(err)
            if is_gvfs_mtp_path(dir)
                && !matches!(
                    err.kind(),
                    io::ErrorKind::PermissionDenied | io::ErrorKind::AlreadyExists
                ) =>
        {
            run_gio_mkdir_with_timeout(dir, Duration::from_secs(15))
        }
        Err(err) => Err(err),
    }
}

#[cfg(unix)]
mod unix_fd {
    use super::{is_chmod_unsupported, is_os_root_symlink};
    use std::ffi::{CStr, CString, OsStr};
    use std::io;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::io::{AsRawFd, FromRawFd, OwnedFd, RawFd};
    use std::path::{Component, Path, PathBuf};
    use std::sync::atomic::{AtomicU64, Ordering};

    static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

    struct DirGuard(*mut libc::DIR);

    impl Drop for DirGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` was returned by `fdopendir` and is owned exclusively here.
                unsafe {
                    libc::closedir(self.0);
                }
            }
        }
    }

    #[inline]
    fn clear_errno() -> bool {
        #[cfg(any(target_os = "linux", target_os = "android", target_os = "emscripten"))]
        {
            // SAFETY: `__errno_location` returns a valid thread-local `errno` pointer.
            unsafe {
                *libc::__errno_location() = 0;
            }
            true
        }
        #[cfg(any(target_vendor = "apple", target_os = "freebsd"))]
        {
            // SAFETY: `__error` returns a valid thread-local `errno` pointer.
            unsafe {
                *libc::__error() = 0;
            }
            true
        }
        #[cfg(not(any(
            target_os = "linux",
            target_os = "android",
            target_os = "emscripten",
            target_vendor = "apple",
            target_os = "freebsd"
        )))]
        {
            false
        }
    }

    fn read_dir_names_fd(dir_fd: &OwnedFd) -> io::Result<Vec<CString>> {
        // SAFETY: `dir_fd` is a valid open directory fd; `F_DUPFD_CLOEXEC` creates a new fd.
        let dup_fd = unsafe { libc::fcntl(dir_fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 0) };
        if dup_fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: `dup_fd` is an open directory fd exclusively owned by `fdopendir` on success.
        let dir_ptr = unsafe { libc::fdopendir(dup_fd) };
        if dir_ptr.is_null() {
            let err = io::Error::last_os_error();
            // SAFETY: `fdopendir` failed so `dup_fd` remains open and must be closed here.
            unsafe {
                libc::close(dup_fd);
            }
            return Err(err);
        }
        let guard = DirGuard(dir_ptr);
        let mut names = Vec::new();
        loop {
            let cleared = clear_errno();
            // SAFETY: `guard.0` is an exclusively owned open `DIR*`.
            let entry = unsafe { libc::readdir(guard.0) };
            if entry.is_null() {
                if cleared {
                    let err = io::Error::last_os_error();
                    if err.raw_os_error().unwrap_or(0) != 0 {
                        return Err(err);
                    }
                }
                break;
            }
            // SAFETY: `entry` is non-null and `d_name` is a NUL-terminated C string in `dirent`.
            let name_cstr = unsafe { CStr::from_ptr((*entry).d_name.as_ptr()) };
            let bytes = name_cstr.to_bytes();
            if bytes == b"." || bytes == b".." {
                continue;
            }
            names.push(name_cstr.to_owned());
        }
        Ok(names)
    }

    pub(super) struct UnlinkOnDrop<'a> {
        pub(super) dir_fd: &'a OwnedFd,
        pub(super) name: CString,
        pub(super) armed: bool,
    }

    impl Drop for UnlinkOnDrop<'_> {
        fn drop(&mut self) {
            if self.armed {
                // SAFETY: `self.dir_fd` is an open directory fd and `self.name` is a valid `CString`.
                unsafe {
                    libc::unlinkat(self.dir_fd.as_raw_fd(), self.name.as_ptr(), 0);
                }
            }
        }
    }

    pub(super) fn open_dir_at(
        base_fd: RawFd,
        c_name: &CStr,
        follow_symlink: bool,
    ) -> io::Result<OwnedFd> {
        let mut flags = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_CLOEXEC;
        if !follow_symlink {
            flags |= libc::O_NOFOLLOW;
        }
        // SAFETY: `base_fd` is `AT_FDCWD` or an open dir fd, and `c_name` is NUL-terminated.
        let fd = unsafe { libc::openat(base_fd, c_name.as_ptr(), flags) };
        if fd < 0 {
            let err = io::Error::last_os_error();
            return Err(match err.raw_os_error() {
                Some(libc::ELOOP) => io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink directory component: {:?}", c_name),
                ),
                Some(libc::ENOTDIR) => {
                    // On Linux, `openat(..., O_DIRECTORY | O_NOFOLLOW)` on a symlink may return
                    // `ENOTDIR` instead of `ELOOP`; disambiguate via `fstatat(AT_SYMLINK_NOFOLLOW)`.
                    if let Ok(Some(st)) = fstatat_nofollow(base_fd, c_name)
                        && (st.st_mode & libc::S_IFMT) == libc::S_IFLNK
                    {
                        io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            format!("Refusing symlink directory component: {:?}", c_name),
                        )
                    } else {
                        io::Error::new(
                            io::ErrorKind::AlreadyExists,
                            format!("Ancestor path is not a directory: {:?}", c_name),
                        )
                    }
                }
                _ => err,
            });
        }
        // SAFETY: `fd` was just opened by `openat` and is exclusively owned here.
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        if follow_symlink {
            // SAFETY: `libc::stat` is a C POD struct valid when zero-initialized.
            let mut st: libc::stat = unsafe { std::mem::zeroed() };
            // SAFETY: `owned.as_raw_fd()` is valid and `st` is writable.
            if unsafe { libc::fstat(owned.as_raw_fd(), &mut st) } != 0 {
                return Err(io::Error::last_os_error());
            }
            if (st.st_mode & libc::S_IFMT) != libc::S_IFDIR {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    format!("OS root symlink target is not a directory: {:?}", c_name),
                ));
            }
        }
        Ok(owned)
    }

    pub(super) fn open_non_symlink_dir_fd(parent: &Path) -> io::Result<OwnedFd> {
        let effective = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        let (mut cur_fd, mut cur_path) = if effective.is_absolute() {
            (
                open_dir_at(libc::AT_FDCWD, c"/", false)?,
                PathBuf::from("/"),
            )
        } else {
            (open_dir_at(libc::AT_FDCWD, c".", false)?, PathBuf::new())
        };

        for comp in effective.components() {
            match comp {
                Component::RootDir | Component::CurDir => {}
                Component::ParentDir => {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!("Refusing parent-dir traversal in path: {:?}", parent),
                    ));
                }
                Component::Prefix(_) => {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidInput,
                        format!("Unsupported path prefix in {:?}", parent),
                    ));
                }
                Component::Normal(part) => {
                    cur_path.push(part);
                    let c_part = CString::new(part.as_bytes()).map_err(|_| {
                        io::Error::new(io::ErrorKind::InvalidInput, "Path component contains NUL")
                    })?;
                    let follow = is_os_root_symlink(&cur_path);
                    cur_fd = open_dir_at(cur_fd.as_raw_fd(), &c_part, follow)?;
                }
            }
        }
        Ok(cur_fd)
    }

    pub(super) fn fstatat_nofollow(
        dir_fd: RawFd,
        name_cstr: &CStr,
    ) -> io::Result<Option<libc::stat>> {
        // SAFETY: `libc::stat` is a C POD struct valid when zero-initialized.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: `dir_fd` is an open directory fd, `name_cstr` is valid NUL-terminated `CStr`,
        // and `st` is writable.
        let rc = unsafe {
            libc::fstatat(
                dir_fd,
                name_cstr.as_ptr(),
                &mut st,
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if rc == 0 {
            Ok(Some(st))
        } else {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::NotFound {
                Ok(None)
            } else {
                Err(err)
            }
        }
    }

    pub(super) fn clear_readonly_fd_at(
        dir_fd: RawFd,
        leaf_cstr: &CStr,
        display_path: &Path,
    ) -> io::Result<()> {
        // SAFETY: `dir_fd` is an open directory fd and `leaf_cstr` is valid NUL-terminated `CStr`.
        let fd = unsafe {
            libc::openat(
                dir_fd,
                leaf_cstr.as_ptr(),
                libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
            )
        };
        if fd < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::NotFound {
                return Ok(());
            }
            if err.raw_os_error() == Some(libc::ELOOP) {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink path: {:?}", display_path),
                ));
            }
            if (err.kind() == io::ErrorKind::PermissionDenied || is_chmod_unsupported(&err))
                && let Some(st) = fstatat_nofollow(dir_fd, leaf_cstr)?
            {
                let ftype = st.st_mode & libc::S_IFMT;
                if ftype == libc::S_IFLNK {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        format!("Refusing symlink path: {:?}", display_path),
                    ));
                }
                if ftype == libc::S_IFREG {
                    return Ok(());
                }
            }
            if err.kind() != io::ErrorKind::PermissionDenied && !is_chmod_unsupported(&err) {
                return Err(err);
            }
            return Ok(());
        }
        // SAFETY: `fd` was just opened by `openat` and is exclusively owned here.
        let owned = unsafe { OwnedFd::from_raw_fd(fd) };
        // SAFETY: `libc::stat` is a C POD struct valid when zero-initialized.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: `owned.as_raw_fd()` is valid and `st` is writable.
        if unsafe { libc::fstat(owned.as_raw_fd(), &mut st) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let ftype = st.st_mode & libc::S_IFMT;
        if ftype == libc::S_IFLNK {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Refusing symlink path: {:?}", display_path),
            ));
        }
        if ftype != libc::S_IFREG {
            return Ok(());
        }
        let mode = st.st_mode & (0o7777 as libc::mode_t);
        let next_mode = mode | (0o200 as libc::mode_t);
        if next_mode != mode {
            // SAFETY: `owned.as_raw_fd()` is an open regular file descriptor.
            if unsafe { libc::fchmod(owned.as_raw_fd(), next_mode) } != 0 {
                let err = io::Error::last_os_error();
                if !(err.kind() == io::ErrorKind::PermissionDenied || is_chmod_unsupported(&err)) {
                    return Err(err);
                }
            }
        }
        Ok(())
    }

    pub(super) fn clear_dir_readonly_fd(dir_fd: &OwnedFd) {
        // SAFETY: `libc::stat` is a C POD struct valid when zero-initialized.
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: `dir_fd.as_raw_fd()` is an open directory fd and `st` is writable.
        if unsafe { libc::fstat(dir_fd.as_raw_fd(), &mut st) } != 0 {
            return;
        }
        let mode = st.st_mode & (0o7777 as libc::mode_t);
        let next_mode = mode | (0o200 as libc::mode_t);
        if next_mode != mode {
            // SAFETY: `dir_fd.as_raw_fd()` is an open directory fd.
            let _ = unsafe { libc::fchmod(dir_fd.as_raw_fd(), next_mode) };
        }
    }

    pub(super) fn unlinkat_checked(dir_fd: RawFd, name_cstr: &CStr, flags: i32) -> io::Result<()> {
        // SAFETY: `dir_fd` is an open directory fd and `name_cstr` is a valid `CStr`.
        if unsafe { libc::unlinkat(dir_fd, name_cstr.as_ptr(), flags) } == 0 {
            return Ok(());
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(err)
        }
    }

    pub(super) fn open_unique_staging_file<'a>(
        parent_fd: &'a OwnedFd,
    ) -> io::Result<(std::fs::File, UnlinkOnDrop<'a>)> {
        let pid = std::process::id();
        for _ in 0..128 {
            let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
            let tmp_name = format!(".kfx_tmp.{pid}.{seq}.part");
            let tmp_cstr = CString::new(tmp_name).map_err(|_| {
                io::Error::new(io::ErrorKind::InvalidInput, "Invalid staging file name")
            })?;
            // SAFETY: `parent_fd` is an open directory fd and `tmp_cstr` is NUL-terminated.
            let fd = unsafe {
                libc::openat(
                    parent_fd.as_raw_fd(),
                    tmp_cstr.as_ptr(),
                    libc::O_WRONLY
                        | libc::O_CREAT
                        | libc::O_EXCL
                        | libc::O_NOFOLLOW
                        | libc::O_CLOEXEC,
                    0o600 as libc::c_uint,
                )
            };
            if fd < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::AlreadyExists {
                    continue;
                }
                return Err(err);
            }
            // SAFETY: `fd` was just returned by `openat` and is exclusively owned here.
            let file = unsafe { std::fs::File::from_raw_fd(fd) };
            let guard = UnlinkOnDrop {
                dir_fd: parent_fd,
                name: tmp_cstr,
                armed: true,
            };
            return Ok((file, guard));
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Failed to allocate unique staging file",
        ))
    }

    pub(super) fn validate_leaf_cstr(dst: &Path) -> io::Result<CString> {
        let leaf = dst.file_name().ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Destination path {:?} has no file name", dst),
            )
        })?;
        let bytes = leaf.as_bytes();
        if bytes.is_empty() || bytes == b"." || bytes == b".." || bytes.contains(&b'/') {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Invalid destination file name in {:?}", dst),
            ));
        }
        CString::new(bytes).map_err(|_| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("Destination file name contains NUL: {:?}", dst),
            )
        })
    }

    pub(super) fn remove_dir_fd_recursive(
        dir_fd: OwnedFd,
        dir_path: &Path,
        max_depth: usize,
    ) -> io::Result<()> {
        clear_dir_readonly_fd(&dir_fd);
        let entry_names = match read_dir_names_fd(&dir_fd) {
            Ok(names) => names,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };

        for name_cstr in entry_names {
            let entry_path = dir_path.join(OsStr::from_bytes(name_cstr.as_bytes()));

            let Some(st) = fstatat_nofollow(dir_fd.as_raw_fd(), &name_cstr)? else {
                continue;
            };
            let ftype = st.st_mode & libc::S_IFMT;
            if ftype == libc::S_IFLNK {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink inside directory: {:?}", entry_path),
                ));
            } else if ftype == libc::S_IFDIR {
                if max_depth == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Maximum directory recursion depth exceeded",
                    ));
                }
                let sub_fd = open_dir_at(dir_fd.as_raw_fd(), &name_cstr, false)?;
                remove_dir_fd_recursive(sub_fd, &entry_path, max_depth - 1)?;
                unlinkat_checked(dir_fd.as_raw_fd(), &name_cstr, libc::AT_REMOVEDIR)?;
            } else if ftype == libc::S_IFREG {
                clear_readonly_fd_at(dir_fd.as_raw_fd(), &name_cstr, &entry_path)?;
                unlinkat_checked(dir_fd.as_raw_fd(), &name_cstr, 0)?;
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "Refusing non-regular entry inside directory: {:?}",
                        entry_path
                    ),
                ));
            }
        }
        Ok(())
    }
}

/// Atomically writes staged content produced by `write_fn` to a local non-symlink destination `dst`.
/// On Unix, pins the parent directory with `open_non_symlink_dir_fd` and uses `openat`, `O_NOFOLLOW`,
/// `fstatat`, and `renameat` to close ancestor and leaf TOCTOU windows.
///
/// Deliberately omits per-file fsync/fdatasync for USB mass-storage Kindle gadget compatibility.
pub(crate) fn write_staged_local_safe<F>(dst: &Path, write_fn: F) -> io::Result<()>
where
    F: FnOnce(&mut std::fs::File) -> io::Result<()>,
{
    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;

        let leaf_cstr = unix_fd::validate_leaf_cstr(dst)?;
        let parent = match dst.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let parent_fd = unix_fd::open_non_symlink_dir_fd(parent)?;

        if let Some(st) = unix_fd::fstatat_nofollow(parent_fd.as_raw_fd(), &leaf_cstr)? {
            let ftype = st.st_mode & libc::S_IFMT;
            if ftype == libc::S_IFLNK {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink path: {:?}", dst),
                ));
            }
            if ftype == libc::S_IFREG {
                unix_fd::clear_readonly_fd_at(parent_fd.as_raw_fd(), &leaf_cstr, dst)?;
            }
        }

        let (mut tmp_file, mut unlink_guard) = unix_fd::open_unique_staging_file(&parent_fd)?;
        write_fn(&mut tmp_file)?;
        tmp_file.flush()?;
        drop(tmp_file);

        if let Some(st) = unix_fd::fstatat_nofollow(parent_fd.as_raw_fd(), &leaf_cstr)?
            && (st.st_mode & libc::S_IFMT) == libc::S_IFLNK
        {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("Refusing symlink path: {:?}", dst),
            ));
        }

        // SAFETY: `parent_fd` is an open directory fd; `unlink_guard.name` and `leaf_cstr`
        // are valid NUL-terminated `CStr`s within `parent_fd`.
        if unsafe {
            libc::renameat(
                parent_fd.as_raw_fd(),
                unlink_guard.name.as_ptr(),
                parent_fd.as_raw_fd(),
                leaf_cstr.as_ptr(),
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        unlink_guard.armed = false;
        Ok(())
    }

    #[cfg(not(unix))]
    {
        reject_symlink_path(dst)?;
        let parent = match dst.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        reject_symlink_parent(parent)?;

        let mut tmp = tempfile::Builder::new()
            .prefix(".kfx_tmp.")
            .suffix(".part")
            .tempfile_in(parent)?;
        write_fn(tmp.as_file_mut())?;
        tmp.as_file_mut().flush()?;

        prepare_writable_non_symlink(dst)?;
        reject_symlink_path(dst)?;
        tmp.persist(dst).map_err(|e| e.error)?;
        Ok(())
    }
}

/// Atomically writes `data` to a local non-symlink destination `dst` via a staged tempfile.
/// Rejects symlink leaf and symlink parent; clears read-only via `O_NOFOLLOW` before persist.
/// Deliberately omits per-file fsync/fdatasync for USB mass-storage Kindle gadget compatibility.
pub(crate) fn write_bytes_local_safe(dst: &Path, data: &[u8]) -> io::Result<()> {
    write_staged_local_safe(dst, |f| f.write_all(data))
}

/// Recursively deletes a non-symlink directory tree up to `max_depth`, failing closed on any
/// encountered symbolic link or non-regular/non-directory entry.
pub(crate) fn remove_dir_all_non_symlink(dir: &Path, max_depth: usize) -> io::Result<()> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink directory: {:?}", dir),
                ));
            }
            if !meta.file_type().is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!("Path is not a directory: {:?}", dir),
                ));
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e),
    }

    #[cfg(unix)]
    {
        use std::os::unix::io::AsRawFd;

        let leaf_cstr = unix_fd::validate_leaf_cstr(dir)?;
        let parent = match dir.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        let parent_fd = match unix_fd::open_non_symlink_dir_fd(parent) {
            Ok(fd) => fd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        let dir_fd = match unix_fd::open_dir_at(parent_fd.as_raw_fd(), &leaf_cstr, false) {
            Ok(fd) => fd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        unix_fd::remove_dir_fd_recursive(dir_fd, dir, max_depth)?;
        unix_fd::unlinkat_checked(parent_fd.as_raw_fd(), &leaf_cstr, libc::AT_REMOVEDIR)
    }

    #[cfg(not(unix))]
    {
        match set_readonly_non_symlink(dir, false) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        }
        let entries = match std::fs::read_dir(dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        };
        for entry_res in entries {
            let entry = entry_res?;
            let entry_path = entry.path();
            let meta = match std::fs::symlink_metadata(&entry_path) {
                Ok(m) => m,
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };
            if meta.file_type().is_symlink() {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink inside directory: {:?}", entry_path),
                ));
            }
            if meta.file_type().is_dir() {
                if max_depth == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::PermissionDenied,
                        "Maximum directory recursion depth exceeded",
                    ));
                }
                remove_dir_all_non_symlink(&entry_path, max_depth - 1)?;
            } else if meta.file_type().is_file() {
                prepare_writable_non_symlink(&entry_path)?;
                match std::fs::remove_file(&entry_path) {
                    Ok(()) => {}
                    Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                    Err(e) => return Err(e),
                }
            } else {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    format!(
                        "Refusing non-regular entry inside directory: {:?}",
                        entry_path
                    ),
                ));
            }
        }
        match std::fs::symlink_metadata(dir) {
            Ok(meta) if meta.file_type().is_symlink() => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("Refusing symlink directory: {:?}", dir),
                ));
            }
            Ok(_) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e),
        }
        match std::fs::remove_dir(dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }
}

/// Writes `data` to `dst`, using a bounded `gio copy` on MTP/GVFS paths (optionally acquiring
/// `DEVICE_SYNC_LOCK`) or `write_bytes_local_safe` on local filesystems.
pub(crate) fn write_bytes_with_mtp(dst: &Path, data: &[u8], lock_mtp: bool) -> io::Result<()> {
    if is_mtp_path(dst) {
        let _guard = if lock_mtp {
            Some(DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner()))
        } else {
            None
        };
        let mut tmp = tempfile::NamedTempFile::new()?;
        tmp.write_all(data)?;
        tmp.flush()?;
        execute_gio_copy_with_timeout_io(tmp.path(), dst, Duration::from_secs(60))
    } else {
        write_bytes_local_safe(dst, data)
    }
}

// ============================================================================
// FAT32 / VFAT Filename & Sidecar Identifier Sanitization
// ============================================================================

/// Returns `true` if `name` has a Windows/FAT32 DOS reserved device stem
/// (`CON`, `PRN`, `AUX`, `NUL`, `COM1..=COM9`, `LPT1..=LPT9`) before the first `.`.
fn is_dos_reserved(name: &str) -> bool {
    const DOS_DEVICES: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end_matches(|c: char| {
            c.is_whitespace() || matches!(c, '\u{200B}'..='\u{200D}' | '\u{FEFF}') || c == '.'
        });
    DOS_DEVICES.iter().any(|dev| stem.eq_ignore_ascii_case(dev))
}

/// Truncates `s` on UTF-8 char boundaries to at most `max_bytes` and trims
/// trailing FAT32-unsafe characters (`'.'`, `'_'`, and Unicode whitespace).
fn clamp_and_trim_filename(s: &mut String, max_bytes: usize) {
    while s.len() > max_bytes {
        s.pop();
    }
    let trimmed_len = s
        .trim_end_matches(|c: char| c == '.' || c == '_' || c.is_whitespace())
        .len();
    s.truncate(trimmed_len);
}

/// Sanitizes an e-book title to be completely safe for FAT32 / VFAT storage
/// and prevents directory traversal attacks (CWE-22 / CWE-73).
pub fn sanitize_filename(name: &str) -> String {
    const MAX_FILENAME_BYTES: usize = 128;
    let forbidden = ['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\0'];
    let mut clean: String = name
        .chars()
        .map(|c| {
            if forbidden.contains(&c) || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();

    // Disallow relative directory traversal sequences
    while clean.contains("..") {
        clean = clean.replace("..", "_");
    }

    let mut clean = clean
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .trim_end_matches(|c: char| c == '.' || c == '_' || c.is_whitespace())
        .to_string();
    if clean.is_empty() {
        clean = "book".to_string();
    }

    // Guard against FAT32 DOS device names (CON, PRN, AUX, NUL, COM1-9, LPT1-9)
    if is_dos_reserved(&clean) {
        clean = format!("book_{}", clean);
    }

    // Clamp UTF-8 byte length to <= 128 bytes, re-trim tail, and re-verify invariants
    clamp_and_trim_filename(&mut clean, MAX_FILENAME_BYTES);
    clean = clean
        .trim_start_matches(|c: char| c == '.' || c.is_whitespace())
        .to_string();
    if clean.is_empty() {
        clean = "book".to_string();
    }
    if is_dos_reserved(&clean) {
        clean = format!("book_{}", clean);
        clamp_and_trim_filename(&mut clean, MAX_FILENAME_BYTES);
    }
    clean
}

/// Sanitizes an untrusted sidecar stem (`asin` or `content_id`) by trimming whitespace,
/// removing path separators, dots, NULs, and control characters, clamping to 64 chars and
/// 128 UTF-8 bytes, and guarding DOS reserved names. Returns `None` if nothing remains.
pub fn sanitize_sidecar_stem(raw: &str) -> Option<String> {
    const MAX_STEM_CHARS: usize = 64;
    const MAX_STEM_BYTES: usize = 128;
    let forbidden = ['\\', '/', ':', '*', '?', '"', '<', '>', '|', '\0', ' ', '.'];
    let mut clean: String = raw
        .trim()
        .chars()
        .filter(|c| !forbidden.contains(c) && !c.is_control())
        .collect();
    let trimmed = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.len() != clean.len() {
        clean = trimmed.to_string();
    }
    if clean.is_empty() {
        return None;
    }
    if let Some((idx, _)) = clean.char_indices().nth(MAX_STEM_CHARS) {
        clean.truncate(idx);
    }
    while clean.len() > MAX_STEM_BYTES {
        clean.pop();
    }
    let trimmed = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if trimmed.len() != clean.len() {
        clean = trimmed.to_string();
    }
    if is_dos_reserved(&clean) {
        clean = format!("id_{}", clean);
        if let Some((idx, _)) = clean.char_indices().nth(MAX_STEM_CHARS) {
            clean.truncate(idx);
        }
        while clean.len() > MAX_STEM_BYTES {
            clean.pop();
        }
    }
    if clean.is_empty() { None } else { Some(clean) }
}

/// Sanitizes an ASIN identifier against path traversal and special characters.
pub fn sanitize_asin(asin: &str) -> String {
    sanitize_sidecar_stem(asin).unwrap_or_else(|| "UNKNOWN_ASIN".to_string())
}

/// Normalizes and validates a Kindle CDE content type (`"EBOK"` or `"PDOC"`).
///
/// Accepts `"EBOK"` and `"PDOC"` (ASCII case-insensitive), defaulting any invalid
/// or unrecognized input to `"EBOK"`.
pub fn sanitize_cde_content_type(cde: &str) -> &'static str {
    if cde.trim().eq_ignore_ascii_case("PDOC") {
        "PDOC"
    } else {
        "EBOK"
    }
}

/// Computes the normalized 10-character Kindle ASIN alias (`B` + 9 ASCII alphanumeric chars)
/// from `asin` when distinct (case-insensitively) from `asin`.
pub fn normalize_asin_10(asin: &str) -> Option<String> {
    let clean = sanitize_sidecar_stem(asin)?;
    if clean.len() == 10
        && clean.as_bytes()[0].eq_ignore_ascii_case(&b'B')
        && clean.chars().all(|c| c.is_ascii_alphanumeric())
    {
        return None;
    }
    let prefix: String = clean.chars().take(9).collect();
    if prefix.chars().count() == 9 && prefix.chars().all(|c| c.is_ascii_alphanumeric()) {
        let candidate = format!("B{}", prefix.to_ascii_uppercase());
        if !candidate.eq_ignore_ascii_case(&clean) {
            return Some(candidate);
        }
    }
    None
}

fn push_unique_stem(stems: &mut Vec<String>, seen_lower: &mut HashSet<String>, stem: String) {
    if seen_lower.insert(stem.to_lowercase()) {
        stems.push(stem);
    }
}

/// Collects case-insensitively deduplicated sanitized stems for sidecars
/// (`(asin, asin_10, content_id)`).
pub fn collect_sidecar_stems(asin: Option<&str>, content_id: Option<&str>) -> Vec<String> {
    let mut stems = Vec::new();
    let mut seen_lower = HashSet::new();
    if let Some(safe_asin) = asin.and_then(sanitize_sidecar_stem) {
        let asin_10 = normalize_asin_10(&safe_asin);
        push_unique_stem(&mut stems, &mut seen_lower, safe_asin);
        if let Some(alias) = asin_10 {
            push_unique_stem(&mut stems, &mut seen_lower, alias);
        }
    }
    if let Some(safe_cid) = content_id.and_then(sanitize_sidecar_stem) {
        push_unique_stem(&mut stems, &mut seen_lower, safe_cid);
    }
    stems
}

/// Collects case-insensitively deduplicated sanitized stems for thumbnail files
/// (`(asin, content_id)`).
pub fn collect_thumbnail_stems(asin: Option<&str>, content_id: Option<&str>) -> Vec<String> {
    let mut stems = Vec::new();
    let mut seen_lower = HashSet::new();
    if let Some(safe_asin) = asin.and_then(sanitize_sidecar_stem) {
        push_unique_stem(&mut stems, &mut seen_lower, safe_asin);
    }
    if let Some(safe_cid) = content_id.and_then(sanitize_sidecar_stem) {
        push_unique_stem(&mut stems, &mut seen_lower, safe_cid);
    }
    stems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_is_mtp_path_unified_schemes() {
        #[cfg(unix)]
        {
            // SAFETY: `libc::geteuid` has no side effects and takes no pointer arguments.
            let uid = unsafe { libc::geteuid() };
            let live_gvfs =
                format!("/run/user/{uid}/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents");
            assert!(is_mtp_path(Path::new(&live_gvfs)));
            assert!(!is_gio_uri(Path::new(&live_gvfs)));
        }

        assert!(is_mtp_path(Path::new("mtp://Amazon_Kindle/documents")));
        assert!(is_gio_uri(Path::new("mtp://Amazon_Kindle/documents")));
        assert!(is_mtp_path(Path::new("gio://mtp/kindle/documents")));
        assert!(is_gio_uri(Path::new("gio://mtp/kindle/documents")));
        assert!(!is_mtp_path(Path::new("/media/user/Kindle/documents")));
        assert!(!is_gio_uri(Path::new("/media/user/Kindle/documents")));
        assert!(!is_mtp_path(Path::new(
            "/tmp/evil/gvfs/mtp:host=Amazon_Kindle/documents"
        )));
        assert!(!is_mtp_path(Path::new("/tmp/fake/gvfs/mtp:Book")));
    }

    #[test]
    fn test_is_gvfs_mtp_path_with_validation() {
        use std::ffi::OsStr;

        // Matching UID
        assert!(is_gvfs_mtp_path_with(
            Path::new("/run/user/1000/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents"),
            1000,
            None,
        ));
        // Mismatched UID
        assert!(!is_gvfs_mtp_path_with(
            Path::new("/run/user/1000/gvfs/mtp:host=Amazon_Kindle/Internal Storage/documents"),
            1001,
            None,
        ));
        // Valid XDG_RUNTIME_DIR
        assert!(is_gvfs_mtp_path_with(
            Path::new("/tmp/xdg-1001/gvfs/mtp:host=Kindle/documents"),
            1001,
            Some(OsStr::new("/tmp/xdg-1001")),
        ));
        // Empty, relative, or ..-containing XDG_RUNTIME_DIR must not match custom base
        assert!(!is_gvfs_mtp_path_with(
            Path::new("rel/gvfs/mtp:host=Kindle/documents"),
            1000,
            Some(OsStr::new("rel")),
        ));
        assert!(!is_gvfs_mtp_path_with(
            Path::new("/tmp/a/../b/gvfs/mtp:host=Kindle/documents"),
            1000,
            Some(OsStr::new("/tmp/a/../b")),
        ));
        assert!(!is_gvfs_mtp_path_with(
            Path::new("/gvfs/mtp:host=Kindle/documents"),
            1000,
            Some(OsStr::new("")),
        ));
        // ParentDir traversal rejection
        assert!(!is_gvfs_mtp_path_with(
            Path::new("/run/user/1000/gvfs/mtp:host=Kindle/../../../tmp/evil"),
            1000,
            None,
        ));
        // Bare `mtp:` without mount name must be rejected
        assert!(!is_gvfs_mtp_path_with(
            Path::new("/run/user/1000/gvfs/mtp:"),
            1000,
            None,
        ));
        // Arbitrary /gvfs/mtp: substring must be rejected
        assert!(!is_gvfs_mtp_path_with(
            Path::new("/tmp/fake/gvfs/mtp:host=Kindle/documents"),
            1000,
            Some(OsStr::new("/run/user/1000")),
        ));
    }

    #[test]
    fn test_ensure_dir_exists_safe_no_gio_fallback_on_collisions_or_local_paths() {
        let temp = tempfile::tempdir().unwrap();

        // 1. Regular file collision returns AlreadyExists without spawning gio mkdir
        let file_collision = temp.path().join("not_a_dir");
        std::fs::write(&file_collision, b"file").unwrap();
        let err = ensure_dir_exists_safe(&file_collision).unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);

        // 2. Local path under non-directory ancestor returns AlreadyExists, never falls back to gio
        let nested_under_file = file_collision.join("sub");
        let err_nested = ensure_dir_exists_safe(&nested_under_file).unwrap_err();
        assert_eq!(err_nested.kind(), io::ErrorKind::AlreadyExists);

        // 3. GIO URI validation rejects unsafe URIs before spawning gio
        assert_eq!(
            ensure_dir_exists_safe(Path::new("mtp://Kindle"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );
        assert!(ensure_dir_exists_safe(Path::new("mtp://Kindle/documents/../evil")).is_err());

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let outside = temp.path().join("outside");
            std::fs::create_dir_all(&outside).unwrap();
            let sym_dir = temp.path().join("sym_dir");
            symlink(&outside, &sym_dir).unwrap();
            let err_sym = ensure_dir_exists_safe(&sym_dir).unwrap_err();
            assert_eq!(err_sym.kind(), io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn test_join_path_or_gio_uri_and_segments() {
        // Local path joining
        let local_base = Path::new("/mnt/kindle");
        assert_eq!(
            join_path_or_gio_uri_segments(local_base, &[".system", "thumbnails"]).unwrap(),
            local_base.join(".system").join("thumbnails")
        );
        for bad_seg in ["", ".", "..", "a/b", "a\\b", "a\0b"] {
            assert_eq!(
                join_path_or_gio_uri(local_base, bad_seg)
                    .unwrap_err()
                    .kind(),
                io::ErrorKind::InvalidInput
            );
        }

        // GIO URI joining percent-encodes #, ?, %, spaces, and non-ASCII
        let mtp_base = Path::new("mtp://Amazon_Kindle");
        let joined = join_path_or_gio_uri_segments(
            mtp_base,
            &["documents", "Book #1? 100% café.sdr", "cover.jpg"],
        )
        .unwrap();
        assert_eq!(
            joined,
            PathBuf::from(
                "mtp://Amazon_Kindle/documents/Book%20%231%3F%20100%25%20caf%C3%A9.sdr/cover.jpg"
            )
        );

        let gio_base = Path::new("gio://mtp/Kindle/");
        assert_eq!(
            join_path_or_gio_uri(gio_base, "A & B #2.kfx").unwrap(),
            PathBuf::from("gio://mtp/Kindle/A%20%26%20B%20%232.kfx")
        );

        // Traversal/bad base URI is rejected
        assert!(
            join_path_or_gio_uri(Path::new("mtp://Kindle/documents/../evil"), "Book.kfx").is_err()
        );
        assert!(
            join_path_or_gio_uri(Path::new("mtp://Kindle/documents#frag"), "Book.kfx").is_err()
        );
    }

    #[test]
    fn test_remove_dir_all_non_symlink_behavior() {
        let temp = tempfile::tempdir().unwrap();

        // Missing directory returns Ok(())
        remove_dir_all_non_symlink(&temp.path().join("missing"), 4).unwrap();

        // Regular file returns InvalidInput
        let file_path = temp.path().join("file.txt");
        std::fs::write(&file_path, b"hello").unwrap();
        assert_eq!(
            remove_dir_all_non_symlink(&file_path, 4)
                .unwrap_err()
                .kind(),
            io::ErrorKind::InvalidInput
        );

        // Nested tree with read-only files and read-only subdirs is removed cleanly
        let sdr = temp.path().join("Book.sdr");
        let nested = sdr.join("data").join(".pagination.cache");
        std::fs::create_dir_all(&nested).unwrap();
        let ro_file = nested.join("cache.bin");
        std::fs::write(&ro_file, b"CACHE").unwrap();
        set_readonly_non_symlink(&ro_file, true).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&nested, std::fs::Permissions::from_mode(0o555)).unwrap();
        }
        remove_dir_all_non_symlink(&sdr, 8).unwrap();
        assert!(!sdr.exists());

        // Max depth exceeded fails closed
        let deep = temp.path().join("deep");
        std::fs::create_dir_all(deep.join("a").join("b")).unwrap();
        let err_depth = remove_dir_all_non_symlink(&deep, 1).unwrap_err();
        assert_eq!(err_depth.kind(), io::ErrorKind::PermissionDenied);
        assert!(deep.join("a").join("b").exists());
        remove_dir_all_non_symlink(&deep, 2).unwrap();
        assert!(!deep.exists());

        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let outside = temp.path().join("outside");
            std::fs::create_dir_all(&outside).unwrap();
            let victim = outside.join("victim.txt");
            std::fs::write(&victim, b"KEEP").unwrap();

            // Symlink root dir refused
            let sym_root = temp.path().join("sym_root.sdr");
            symlink(&outside, &sym_root).unwrap();
            assert_eq!(
                remove_dir_all_non_symlink(&sym_root, 4).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
            assert_eq!(std::fs::read(&victim).unwrap(), b"KEEP");

            // Symlink inside directory fails closed and preserves outside target
            let trap_dir = temp.path().join("trap.sdr");
            std::fs::create_dir_all(&trap_dir).unwrap();
            symlink(&victim, trap_dir.join("link.kll")).unwrap();
            assert_eq!(
                remove_dir_all_non_symlink(&trap_dir, 4).unwrap_err().kind(),
                io::ErrorKind::PermissionDenied
            );
            assert_eq!(std::fs::read(&victim).unwrap(), b"KEEP");
        }
    }

    #[cfg(unix)]
    #[test]
    fn test_run_command_with_timeout_kills_hung_child() {
        let mut cmd = Command::new("sh");
        cmd.arg("-c").arg("sleep 10");
        let start = Instant::now();
        let err = run_command_with_timeout("test sleep", &mut cmd, Duration::from_millis(100))
            .expect_err("hung child must time out");
        assert!(err.contains("timed out"), "unexpected error: {}", err);
        assert!(
            !err.contains("after 0 seconds") && err.contains("0.10 seconds"),
            "sub-second timeout must format fractional seconds, not 0 seconds: {}",
            err
        );
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "timeout took too long (blocked on grandchild pipe?): {:?}",
            start.elapsed()
        );

        // Happy-path fast child captures both stdout and stderr cleanly
        let mut ok_cmd = Command::new("sh");
        ok_cmd.arg("-c").arg("printf 'out_ok'; printf 'err_ok' >&2");
        let output =
            run_command_with_timeout("test ok", &mut ok_cmd, Duration::from_secs(2)).unwrap();
        assert!(output.status.success());
        assert_eq!(output.stdout, b"out_ok");
        assert_eq!(output.stderr, b"err_ok");
    }

    #[cfg(unix)]
    #[test]
    fn test_run_command_with_timeout_caps_large_output_without_deadlock() {
        let mut cmd = Command::new("sh");
        cmd.arg("-c")
            .arg("dd if=/dev/zero bs=65536 count=80 2>/dev/null");
        let output = run_command_with_timeout("test noisy child", &mut cmd, Duration::from_secs(5))
            .expect("large output child must drain cleanly without deadlock");
        assert!(output.status.success());
        assert_eq!(output.stdout.len(), MAX_COMMAND_OUTPUT_BYTES);
    }

    #[cfg(unix)]
    #[test]
    fn test_symlink_helpers_and_atomic_write_safe() {
        use std::os::unix::fs::{PermissionsExt, symlink};

        let temp = tempfile::tempdir().unwrap();
        let real_dir = temp.path().join("real_dir");
        std::fs::create_dir_all(&real_dir).unwrap();
        let link_dir = temp.path().join("link_dir");
        symlink(&real_dir, &link_dir).unwrap();

        // Reject symlink dir & symlink ancestor
        reject_symlink_parent(Path::new(".")).unwrap();
        reject_symlink_parent(&real_dir).unwrap();
        assert_eq!(
            reject_symlink_parent(&link_dir).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            ensure_non_symlink_dir(&link_dir).unwrap_err().kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            ensure_non_symlink_dir(&link_dir.join("child"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(
            reject_symlink_ancestors_under(temp.path(), &link_dir.join("file.kfx"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );

        // Reject writing through symlink parent or symlink leaf
        let victim = temp.path().join("victim.txt");
        std::fs::write(&victim, b"SAFE").unwrap();
        std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o444)).unwrap();
        let leaf_link = real_dir.join("leaf.txt");
        symlink(&victim, &leaf_link).unwrap();

        assert_eq!(
            write_bytes_local_safe(&leaf_link, b"PWNED")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        let dangling_target = temp.path().join("dangling_target.txt");
        let dangling_leaf = real_dir.join("dangling_leaf.txt");
        symlink(&dangling_target, &dangling_leaf).unwrap();
        assert_eq!(
            write_bytes_local_safe(&dangling_leaf, b"PWNED")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert!(!dangling_target.exists());
        assert_eq!(
            write_bytes_local_safe(&link_dir.join("out.txt"), b"PWNED")
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        assert_eq!(std::fs::read(&victim).unwrap(), b"SAFE");

        // Writable atomic overwrite on real read-only file succeeds via O_NOFOLLOW
        let ro_file = real_dir.join("ro.txt");
        write_bytes_local_safe(&ro_file, b"v1").unwrap();
        set_readonly_non_symlink(&ro_file, true).unwrap();
        assert!(
            std::fs::metadata(&ro_file)
                .unwrap()
                .permissions()
                .readonly()
        );
        write_bytes_local_safe(&ro_file, b"v2").unwrap();
        assert_eq!(std::fs::read(&ro_file).unwrap(), b"v2");
    }

    #[cfg(unix)]
    #[test]
    fn test_ensure_non_symlink_dir_rejects_symlink_grandparent_with_existing_child() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let real_a = temp.path().join("real_a");
        let existing_b = real_a.join("existing_b");
        std::fs::create_dir_all(&existing_b).unwrap();

        let link_a = temp.path().join("link_a");
        symlink(&real_a, &link_a).unwrap();

        // Existing child under symlinked grandparent must be rejected
        assert_eq!(
            ensure_non_symlink_dir(&link_a.join("existing_b"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
        // New child under existing child of symlinked grandparent must be rejected
        assert_eq!(
            ensure_non_symlink_dir(&link_a.join("existing_b").join("new_c"))
                .unwrap_err()
                .kind(),
            io::ErrorKind::PermissionDenied
        );
    }

    #[cfg(unix)]
    #[test]
    fn test_write_bytes_local_safe_rejects_symlink_grandparent() {
        use std::os::unix::fs::symlink;

        let temp = tempfile::tempdir().unwrap();
        let real_a = temp.path().join("real_a");
        let existing_b = real_a.join("existing_b");
        std::fs::create_dir_all(&existing_b).unwrap();

        let link_a = temp.path().join("link_a");
        symlink(&real_a, &link_a).unwrap();

        let err = write_bytes_local_safe(&link_a.join("existing_b").join("out.kfx"), b"data")
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);
        assert!(!existing_b.join("out.kfx").exists());
    }

    #[test]
    fn test_reject_symlink_ancestors_chain_rejects_non_dir_ancestor() {
        let temp = tempfile::tempdir().unwrap();
        let file_ancestor = temp.path().join("not_a_dir");
        std::fs::write(&file_ancestor, b"file").unwrap();

        let err = reject_symlink_ancestors_chain(&file_ancestor.join("child").join("out.kfx"))
            .unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert!(reject_symlink_ancestors_chain(Path::new(".")).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn test_set_readonly_false_only_sets_owner_write_bit_on_unix() {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let file_path = temp.path().join("vfat_like.kfx");
        std::fs::write(&file_path, b"kfx").unwrap();
        std::fs::set_permissions(&file_path, std::fs::Permissions::from_mode(0o444)).unwrap();

        set_readonly_non_symlink(&file_path, false).unwrap();
        let mode = std::fs::metadata(&file_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(
            mode, 0o644,
            "clearing read-only on Unix must set only owner write bit (0o644), not 0o666"
        );
    }

    #[test]
    fn test_sanitize_sidecar_stem_byte_limit_and_dos_reserved() {
        assert_eq!(sanitize_sidecar_stem("CON").as_deref(), Some("id_CON"));
        assert_eq!(sanitize_sidecar_stem("nul").as_deref(), Some("id_nul"));
        assert_eq!(sanitize_sidecar_stem("...   "), None);

        let clamped_whitespace = format!("{}\u{a0}𐀀", "a".repeat(63));
        let sanitized_whitespace = sanitize_sidecar_stem(&clamped_whitespace).unwrap();
        assert_eq!(sanitized_whitespace, "a".repeat(63));
        assert_eq!(
            sanitize_sidecar_stem(&sanitized_whitespace),
            Some(sanitized_whitespace)
        );

        let emojis = "📚".repeat(40); // 40 chars * 4 bytes = 160 bytes
        let sanitized = sanitize_sidecar_stem(&emojis).unwrap();
        assert!(sanitized.chars().count() <= 64);
        assert!(
            sanitized.len() <= 128,
            "sidecar stem byte length must be <= 128, got {}",
            sanitized.len()
        );
        assert_eq!(sanitized.len(), 128);

        assert_eq!(sanitize_filename(".hidden"), "hidden");
        assert_eq!(sanitize_filename("..hidden.. "), "_hidden");
        assert_eq!(sanitize_filename(". .hidden"), "hidden");
        assert_eq!(sanitize_filename(".CON"), "book_CON");
    }

    #[test]
    fn test_prepare_writable_non_symlink_handles_missing_readonly_and_symlinks() {
        let temp = tempfile::tempdir().unwrap();
        let missing = temp.path().join("missing.kfx");
        prepare_writable_non_symlink(&missing).expect("missing destination must return Ok(())");

        let writable = temp.path().join("writable.kfx");
        std::fs::write(&writable, b"KFX").unwrap();
        prepare_writable_non_symlink(&writable).expect("writable regular file must return Ok(())");

        let regular = temp.path().join("readonly.kfx");
        std::fs::write(&regular, b"KFX").unwrap();
        set_readonly_non_symlink(&regular, true).unwrap();
        assert!(
            std::fs::metadata(&regular)
                .unwrap()
                .permissions()
                .readonly()
        );
        prepare_writable_non_symlink(&regular).expect("read-only regular file must succeed");

        #[cfg(unix)]
        {
            use std::os::unix::fs::{PermissionsExt, symlink};
            let mode = std::fs::metadata(&regular).unwrap().permissions().mode() & 0o777;
            assert_ne!(mode & 0o200, 0, "owner write bit must be restored");

            // 0o000 file where open() fails with EACCES still returns Ok(()) for regular non-symlinks
            let unreadable = temp.path().join("unreadable.kfx");
            std::fs::write(&unreadable, b"KFX").unwrap();
            std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o000)).unwrap();
            let res = prepare_writable_non_symlink(&unreadable);
            let _ = std::fs::set_permissions(&unreadable, std::fs::Permissions::from_mode(0o644));
            res.expect("non-symlink regular file rejecting open/chmod must still allow overwrite");

            let link_path = temp.path().join("symlink.kfx");
            symlink(&regular, &link_path).unwrap();
            let err = prepare_writable_non_symlink(&link_path).unwrap_err();
            assert_eq!(err.kind(), io::ErrorKind::PermissionDenied);

            // Non-file directory rejecting open/chmod must not be mistaken for a regular file
            let locked_dir = temp.path().join("locked_dir");
            std::fs::create_dir(&locked_dir).unwrap();
            std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o000)).unwrap();
            let dir_res = prepare_writable_non_symlink(&locked_dir);
            let _ = std::fs::set_permissions(&locked_dir, std::fs::Permissions::from_mode(0o755));
            // SAFETY: `geteuid` has no side effects and takes no pointer arguments.
            if unsafe { libc::geteuid() } != 0 {
                assert!(
                    dir_res.is_err(),
                    "unreadable directory must not pass regular-file fallback"
                );
            }
        }
    }

    #[test]
    fn test_is_chmod_unsupported_and_gio_remove_error_classification() {
        assert!(is_chmod_unsupported(&io::Error::new(
            io::ErrorKind::Unsupported,
            "unsupported"
        )));
        assert!(!is_chmod_unsupported(&io::Error::new(
            io::ErrorKind::PermissionDenied,
            "denied"
        )));

        #[cfg(unix)]
        {
            for errno in [libc::EOPNOTSUPP, libc::ENOSYS, libc::EINVAL] {
                assert!(
                    is_chmod_unsupported(&io::Error::from_raw_os_error(errno)),
                    "errno {errno} must be treated as unsupported chmod"
                );
            }
            assert!(!is_chmod_unsupported(&io::Error::from_raw_os_error(
                libc::EIO
            )));
        }

        let uri = Path::new("mtp://Kindle/documents/Book.kfx");
        for msg in [
            b"gio: mtp://Kindle/documents/Book.kfx: No such file or directory".as_slice(),
            b"Error removing file: File doesn't exist".as_slice(),
            b"Error removing file: Target does not exist".as_slice(),
            b"gio: Object not found".as_slice(),
        ] {
            let err = classify_gio_remove_error(uri, Some(1), msg);
            assert_eq!(err.kind(), io::ErrorKind::NotFound);
        }

        let other = classify_gio_remove_error(uri, Some(2), b"gio: Directory not empty");
        assert_eq!(other.kind(), io::ErrorKind::Other);
    }

    #[test]
    fn test_parse_gio_list_line_edge_cases() {
        assert_eq!(
            parse_gio_list_line("Dune.kfx\t204800\t(regular)\n"),
            Some(("Dune.kfx".to_string(), 204800, GioEntryKind::Regular))
        );
        assert_eq!(
            parse_gio_list_line("Frank Herbert\t4096\t(directory)\r\n"),
            Some(("Frank Herbert".to_string(), 4096, GioEntryKind::Directory))
        );
        assert_eq!(
            parse_gio_list_line("odd\tname.kfx\t123\t(regular)"),
            Some(("odd\tname.kfx".to_string(), 123, GioEntryKind::Regular))
        );
        assert_eq!(
            parse_gio_list_line("bad_link\tnot_a_num\t(symlink)"),
            Some(("bad_link".to_string(), 0, GioEntryKind::Other))
        );
        assert_eq!(parse_gio_list_line(""), None);
        assert_eq!(parse_gio_list_line("\r\n"), None);
        assert_eq!(parse_gio_list_line("\t123\t(regular)"), None);
        assert_eq!(parse_gio_list_line("only_two\t(regular)"), None);
    }
}

#[cfg(test)]
mod prop_tests {
    use super::*;
    use proptest::prelude::*;
    use std::ffi::OsStr;

    proptest! {
        // INV: SYS-5, commits 025a7d0, 55507b4
        #[test]
        fn prop_is_gvfs_mtp_path_with_component_anchoring(
            uid in 0u32..=65535,
            host in "[a-zA-Z0-9_=-]{1,24}",
            prefix in "[a-zA-Z0-9_]{1,12}",
        ) {
            // Valid anchored GVFS MTP path under /run/user/{uid}/gvfs/mtp:{host}
            let valid = PathBuf::from(format!("/run/user/{uid}/gvfs/mtp:{host}/Internal Storage"));
            prop_assert!(is_gvfs_mtp_path_with(&valid, uid, None));

            // Arbitrary substring spoofing must NOT match.
            let spoofed = PathBuf::from(format!("/{prefix}/gvfs/mtp:{host}/documents"));
            prop_assert!(!is_gvfs_mtp_path_with(&spoofed, uid, None));

            // Parent traversal escape must NOT match.
            let traversal = PathBuf::from(format!("/run/user/{uid}/gvfs/mtp:{host}/../other"));
            prop_assert!(!is_gvfs_mtp_path_with(&traversal, uid, None));

            // Empty mtp: mount name must NOT match.
            let empty_mount = PathBuf::from(format!("/run/user/{uid}/gvfs/mtp:/docs"));
            prop_assert!(!is_gvfs_mtp_path_with(&empty_mount, uid, None));

            // Validated XDG_RUNTIME_DIR anchor works.
            let xdg = format!("/tmp/rt_{prefix}");
            let xdg_valid = PathBuf::from(format!("{xdg}/gvfs/mtp:{host}/docs"));
            prop_assert!(is_gvfs_mtp_path_with(&xdg_valid, uid, Some(OsStr::new(&xdg))));

            // Relative XDG_RUNTIME_DIR is ignored.
            let rel_xdg = format!("relative/{prefix}");
            let rel_path = PathBuf::from(format!("{rel_xdg}/gvfs/mtp:{host}/docs"));
            prop_assert!(!is_gvfs_mtp_path_with(&rel_path, uid, Some(OsStr::new(&rel_xdg))));
        }

        // INV: SYS-6, commits 5d79461, 55507b4
        #[test]
        fn prop_gio_uri_segment_encoding_and_validation(seg in ".{0,64}") {
            let res = encode_gio_uri_segment(&seg);
            let must_reject = seg.is_empty()
                || seg == "."
                || seg == ".."
                || seg.contains('/')
                || seg.contains('\\')
                || seg.contains('\0');
            if must_reject {
                prop_assert!(res.is_err());
            } else {
                let encoded = res.expect("valid segment must encode");
                prop_assert!(
                    encoded.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'%')),
                    "unexpected char in encoded GIO segment: {encoded:?}"
                );
                prop_assert_eq!(crate::util::decode_percent(&encoded), seg);
                prop_assert!(validate_gio_uri_segment_raw(&encoded).is_ok());
            }
        }

        // INV: SYS-6, commit 55507b4
        #[test]
        fn prop_validate_gio_uri_prefix_and_join(
            scheme in prop_oneof![Just("mtp://"), Just("gio://"), Just("http://"), Just("file://"), Just("")],
            authority in "[a-zA-Z0-9_=-]{0,16}",
            seg in "[a-zA-Z0-9 _#?-]{1,20}",
        ) {
            let uri = format!("{scheme}{authority}");
            let ok = validate_gio_uri_prefix(&uri, false);
            if matches!(scheme, "mtp://" | "gio://") && !authority.is_empty() {
                prop_assert!(ok.is_ok());
                let joined = join_path_or_gio_uri(Path::new(&uri), &seg).expect("join valid segment");
                let joined_str = joined.to_string_lossy();
                prop_assert!(joined_str.starts_with(scheme));
                prop_assert!(!joined_str.contains(' '));
                prop_assert!(!joined_str.contains('#'));
                prop_assert!(!joined_str.contains('?'));
            } else {
                prop_assert!(ok.is_err());
            }
        }

        // INV: SYS-7, commit 164f441 (actual contract: parse_gio_list_line never panics;
        // defaults non-numeric size to 0 and unknown kind to GioEntryKind::Other)
        #[test]
        fn prop_parse_gio_list_line_total_safety(line in ".{0,128}") {
            if let Some((name, _bytes, _kind)) = parse_gio_list_line(&line) {
                prop_assert!(!name.is_empty());
            }
        }

        // INV: SYS-GAP-1 (probe is_dos_reserved ASCII whitespace & clamp_and_trim_filename UTF-8 boundary)
        #[test]
        fn probe_sys_gap_1_clamp_and_dos_reserved_unicode_ws(
            mut s in ".{0,200}",
            max_bytes in 0usize..=160,
        ) {
            clamp_and_trim_filename(&mut s, max_bytes);
            prop_assert!(s.len() <= max_bytes);
            prop_assert!(std::str::from_utf8(s.as_bytes()).is_ok());
            prop_assert!(!s.ends_with('.') && !s.ends_with('_') && !s.ends_with(' '));
        }
    }

    // INV: SYS-GAP-1 (Unicode whitespace and zero-width format chars in is_dos_reserved)
    #[test]
    fn probe_sys_gap_1_is_dos_reserved_ascii_vs_unicode_ws() {
        assert!(is_dos_reserved("CON "));
        assert!(is_dos_reserved("CON\t.txt"));
        assert!(is_dos_reserved("CON\u{00A0}.txt"));
        assert!(is_dos_reserved("CON\u{200B}"));
        assert_eq!(sanitize_filename("CON\u{00A0}.txt"), "book_CON\u{00A0}.txt");
        assert_eq!(sanitize_filename("CON\u{200B}"), "book_CON\u{200B}");
        assert_eq!(
            sanitize_filename("book_CON\u{00A0}.txt"),
            "book_CON\u{00A0}.txt"
        );
        assert_eq!(sanitize_filename("book_CON\u{200B}"), "book_CON\u{200B}");
        assert_eq!(
            sanitize_sidecar_stem("CON\u{200B}"),
            Some("id_CON\u{200B}".to_string())
        );
        assert_eq!(
            sanitize_sidecar_stem("id_CON\u{200B}"),
            Some("id_CON\u{200B}".to_string())
        );
    }
}
