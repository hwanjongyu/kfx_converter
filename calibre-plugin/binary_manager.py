"""Pure Python 3 stdlib binary locator, verifier, and installer for kfx-conv.

Zero Calibre or Qt imports. Compatible with Python 3.8 through 3.14+.
"""

from __future__ import annotations

import hashlib
import io
import os
import platform
import re
import shutil
import tarfile
import tempfile
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Tuple

DEFAULT_REPO = "hwanjongyu/kfx_converter"
ARCHIVE_PREFIX = "kfx-converter"
MAX_ARCHIVE_BYTES = 100 * 1024 * 1024  # 100 MiB
MAX_BINARY_BYTES = 100 * 1024 * 1024   # 100 MiB
MAX_CHECKSUMS_BYTES = 1 * 1024 * 1024  # 1 MiB
MAX_REDIRECTS = 5
DOWNLOAD_TIMEOUT_SECONDS = 60
_CHUNK_SIZE = 64 * 1024

ALLOWED_DOWNLOAD_HOSTS = frozenset(
    {
        "github.com",
        "objects.githubusercontent.com",
        "release-assets.githubusercontent.com",
    }
)

_SEMVER_RE = re.compile(r"\d+\.\d+\.\d+(?:[-.][0-9A-Za-z.]+)?")
_REPO_RE = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+")
_CHECKSUM_LINE_RE = re.compile(r"([0-9a-fA-F]{64}) [ *](.+)")
_SYMLINK_MODE = 0o120000
_MODE_TYPE_MASK = 0o170000


class BinaryResolutionError(RuntimeError):
    """Raised when kfx-conv cannot be located, verified, or installed safely."""


def _log_info(log: Any, message: str) -> None:
    if log is None:
        return
    if hasattr(log, "info") and callable(log.info):
        log.info(message)
    elif callable(log):
        log(message)


def detect_target(
    system: Optional[str] = None, machine: Optional[str] = None
) -> Tuple[str, str, str]:
    """Return (rust_target_triple, archive_ext, binary_name) for this platform."""
    sys_name = (platform.system() if system is None else system).strip().lower()
    arch_name = (platform.machine() if machine is None else machine).strip().lower()

    if sys_name == "linux" and arch_name in ("x86_64", "amd64"):
        return ("x86_64-unknown-linux-gnu", "tar.gz", "kfx-conv")
    if sys_name == "darwin" and arch_name in ("arm64", "aarch64"):
        return ("aarch64-apple-darwin", "tar.gz", "kfx-conv")
    if sys_name == "windows" and arch_name in ("amd64", "x86_64"):
        return ("x86_64-pc-windows-msvc", "zip", "kfx-conv.exe")

    raise BinaryResolutionError(
        "Unsupported platform ({0} / {1}) for automatic kfx-conv download. "
        "Install kfx-conv manually and set kfx_conv_path in plugin preferences "
        "or the KFX_CONV_PATH environment variable.".format(
            sys_name or "unknown", arch_name or "unknown"
        )
    )


def _validate_version(version: str) -> str:
    if not version or not _SEMVER_RE.fullmatch(version) or ".." in version:
        raise BinaryResolutionError(
            "Invalid version {!r}: expected bare semver X.Y.Z without leading 'v'.".format(
                version
            )
        )
    return version


def _validate_repo(repo: str) -> str:
    if not repo or not _REPO_RE.fullmatch(repo):
        raise BinaryResolutionError(
            "Invalid repository slug {!r}: expected 'owner/repo'.".format(repo)
        )
    owner, repo_name = repo.split("/", 1)
    if (
        ".." in owner
        or ".." in repo_name
        or owner in (".", "..")
        or repo_name in (".", "..")
    ):
        raise BinaryResolutionError(
            "Invalid repository slug {!r}: disallowed path segment.".format(repo)
        )
    return repo


def _validate_executable(path: str) -> str:
    """Validate that path refers to an existing executable regular file (follows shims)."""
    expanded = os.path.expanduser(path.strip())
    if not expanded:
        raise BinaryResolutionError("Executable path is empty.")
    if not os.path.isfile(expanded):
        raise BinaryResolutionError(
            "kfx-conv binary does not exist or is not a file: {}".format(expanded)
        )
    if os.name != "nt" and not os.access(expanded, os.X_OK):
        raise BinaryResolutionError(
            "kfx-conv binary is not executable (missing +x permission): {}".format(
                expanded
            )
        )
    return os.path.abspath(expanded)


def _candidate_system_paths(binary_name: str) -> List[str]:
    candidates: List[str] = []
    which_hit = shutil.which(binary_name)
    if which_hit:
        candidates.append(which_hit)

    if os.name == "nt":
        user_profile = os.environ.get("USERPROFILE", os.path.expanduser("~"))
        candidates.extend(
            [
                os.path.join(user_profile, "scoop", "shims", "kfx-conv.exe"),
                os.path.join(user_profile, ".cargo", "bin", "kfx-conv.exe"),
            ]
        )
    else:
        candidates.extend(
            [
                "/opt/homebrew/bin/kfx-conv",
                "/usr/local/bin/kfx-conv",
                os.path.expanduser("~/.cargo/bin/kfx-conv"),
            ]
        )
    return candidates


def _validate_download_url(url: str) -> str:
    if not url or any(ch.isspace() or ord(ch) < 32 for ch in url):
        raise BinaryResolutionError("Refusing invalid download URL.")
    parsed = urllib.parse.urlsplit(url)
    if parsed.scheme.lower() != "https":
        raise BinaryResolutionError(
            "Refusing non-HTTPS download URL scheme: {!r}".format(parsed.scheme)
        )
    if parsed.username is not None or parsed.password is not None:
        raise BinaryResolutionError("Refusing download URL containing embedded credentials.")
    hostname = parsed.hostname
    if not hostname or hostname.lower() not in ALLOWED_DOWNLOAD_HOSTS:
        raise BinaryResolutionError(
            "Refusing download URL for disallowed host: {!r}".format(hostname)
        )
    try:
        port = parsed.port
    except ValueError as exc:
        raise BinaryResolutionError("Refusing download URL with invalid port.") from exc
    if port not in (None, 443):
        raise BinaryResolutionError(
            "Refusing download URL on non-standard HTTPS port: {!r}".format(port)
        )
    return url


class _BlockedSchemeHandler(urllib.request.BaseHandler):
    """Explicitly block non-HTTPS schemes so urllib never attaches default handlers."""

    def http_open(self, req: urllib.request.Request) -> Any:
        raise BinaryResolutionError("Refusing plain HTTP request: {}".format(req.full_url))

    def file_open(self, req: urllib.request.Request) -> Any:
        raise BinaryResolutionError("Refusing file:// request.")

    def ftp_open(self, req: urllib.request.Request) -> Any:
        raise BinaryResolutionError("Refusing ftp:// request.")

    def data_open(self, req: urllib.request.Request) -> Any:
        raise BinaryResolutionError("Refusing data: request.")


class _StrictHttpsRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Enforce HTTPS-only allowlisted hosts and bounded redirect hops."""

    def __init__(self, max_redirects: int = MAX_REDIRECTS) -> None:
        super().__init__()
        self._max_redirects = max_redirects

    def redirect_request(
        self,
        req: urllib.request.Request,
        fp: Any,
        code: int,
        msg: str,
        headers: Any,
        newurl: str,
    ) -> Optional[urllib.request.Request]:
        resolved = urllib.parse.urljoin(req.full_url, newurl)
        _validate_download_url(resolved)
        hops = getattr(req, "_kfx_redirect_hops", 0) + 1
        if hops > self._max_redirects:
            raise BinaryResolutionError(
                "Download exceeded maximum redirect limit ({}).".format(
                    self._max_redirects
                )
            )
        next_req = super().redirect_request(req, fp, code, msg, headers, resolved)
        if next_req is not None:
            setattr(next_req, "_kfx_redirect_hops", hops)
        return next_req


def _build_https_opener() -> urllib.request.OpenerDirector:
    return urllib.request.build_opener(
        _BlockedSchemeHandler(),
        _StrictHttpsRedirectHandler(MAX_REDIRECTS),
        urllib.request.HTTPSHandler(),
    )


def _read_bounded_stream(stream: Any, max_bytes: int, label: str) -> bytes:
    buf = io.BytesIO()
    total = 0
    while True:
        chunk = stream.read(_CHUNK_SIZE)
        if not chunk:
            break
        total += len(chunk)
        if total > max_bytes:
            raise BinaryResolutionError(
                "{} exceeded maximum allowed size of {} bytes.".format(label, max_bytes)
            )
        buf.write(chunk)
    return buf.getvalue()


def _download_bytes(
    url: str,
    max_bytes: int,
    timeout: int = DOWNLOAD_TIMEOUT_SECONDS,
    opener: Optional[urllib.request.OpenerDirector] = None,
) -> bytes:
    _validate_download_url(url)
    active_opener = opener if opener is not None else _build_https_opener()
    req = urllib.request.Request(
        url,
        headers={"User-Agent": "kfx-converter-calibre-plugin"},
    )
    try:
        with active_opener.open(req, timeout=timeout) as resp:
            final_url = resp.geturl() if hasattr(resp, "geturl") else url
            if final_url:
                _validate_download_url(final_url)
            headers = getattr(resp, "headers", None)
            if headers is not None:
                content_length = headers.get("Content-Length")
                if content_length is not None:
                    try:
                        declared = int(content_length)
                    except ValueError:
                        declared = -1
                    if declared > max_bytes:
                        raise BinaryResolutionError(
                            "Download {} declares {} bytes, exceeding limit {}.".format(
                                url, declared, max_bytes
                            )
                        )
            return _read_bounded_stream(resp, max_bytes, "Download {}".format(url))
    except BinaryResolutionError:
        raise
    except (urllib.error.URLError, OSError, TimeoutError) as exc:
        raise BinaryResolutionError(
            "Failed to download {}: {}".format(url, exc)
        ) from exc


def _parse_checksums_text(text: str) -> Dict[str, str]:
    entries: Dict[str, str] = {}
    for line_no, line in enumerate(re.split(r"\r?\n", text), start=1):
        if not line.strip():
            continue
        match = _CHECKSUM_LINE_RE.fullmatch(line)
        if not match:
            raise BinaryResolutionError(
                "checksums.txt line {}: invalid SHA-256 entry format.".format(line_no)
            )
        digest = match.group(1).lower()
        filename = match.group(2)
        if (
            not filename
            or filename.strip() == ""
            or filename.startswith("-")
            or "\x00" in filename
            or "\r" in filename
            or "\n" in filename
            or "/" in filename
            or "\\" in filename
            or filename in (".", "..")
            or ".." in filename
        ):
            raise BinaryResolutionError(
                "checksums.txt line {}: unsafe filename {!r}.".format(line_no, filename)
            )
        if filename in entries:
            raise BinaryResolutionError(
                "checksums.txt line {}: duplicate filename {!r}.".format(
                    line_no, filename
                )
            )
        entries[filename] = digest
    return entries


def _normalize_archive_member(name: str) -> str:
    norm = name.replace("\\", "/")
    while norm.startswith("./"):
        norm = norm[2:]
    if not norm or norm.startswith("/"):
        raise BinaryResolutionError(
            "Archive contains unsafe absolute or empty member path: {!r}".format(name)
        )
    parts = norm.split("/")
    if any(part == ".." for part in parts):
        raise BinaryResolutionError(
            "Archive contains path traversal member: {!r}".format(name)
        )
    if parts and ":" in parts[0]:
        raise BinaryResolutionError(
            "Archive contains drive-qualified member path: {!r}".format(name)
        )
    return norm


def _extract_tar_gz_member(
    archive_bytes: bytes, expected_member: str, max_bytes: int
) -> bytes:
    try:
        tf = tarfile.open(fileobj=io.BytesIO(archive_bytes), mode="r:gz")
    except (tarfile.TarError, OSError, EOFError) as exc:
        raise BinaryResolutionError(
            "Failed to open tar.gz release archive: {}".format(exc)
        ) from exc

    with tf:
        matched: Optional[tarfile.TarInfo] = None
        for member in tf.getmembers():
            raw_name = member.name
            if raw_name in ("", "."):
                continue
            norm = _normalize_archive_member(raw_name.rstrip("/") if member.isdir() else raw_name)
            if member.issym() or member.islnk():
                raise BinaryResolutionError(
                    "Archive contains disallowed link member: {!r}".format(raw_name)
                )
            if norm == expected_member:
                if matched is not None:
                    raise BinaryResolutionError(
                        "Archive contains duplicate member: {!r}".format(expected_member)
                    )
                if not member.isfile():
                    raise BinaryResolutionError(
                        "Expected regular file for {!r} in archive.".format(
                            expected_member
                        )
                    )
                if member.size < 0 or member.size > max_bytes:
                    raise BinaryResolutionError(
                        "Archive member {!r} exceeds max binary size ({} bytes).".format(
                            expected_member, max_bytes
                        )
                    )
                matched = member
        if matched is None:
            raise BinaryResolutionError(
                "Release archive is missing expected binary member {!r}.".format(
                    expected_member
                )
            )
        extracted = tf.extractfile(matched)
        if extracted is None:
            raise BinaryResolutionError(
                "Unable to extract {!r} from tar.gz archive.".format(expected_member)
            )
        with extracted:
            return _read_bounded_stream(
                extracted, max_bytes, "Extracted binary {!r}".format(expected_member)
            )


def _extract_zip_member(
    archive_bytes: bytes, expected_member: str, max_bytes: int
) -> bytes:
    try:
        zf = zipfile.ZipFile(io.BytesIO(archive_bytes), mode="r")
    except (zipfile.BadZipFile, OSError, EOFError) as exc:
        raise BinaryResolutionError(
            "Failed to open zip release archive: {}".format(exc)
        ) from exc

    with zf:
        matched: Optional[zipfile.ZipInfo] = None
        for entry in zf.infolist():
            raw_name = entry.filename
            is_dir = entry.is_dir()
            if raw_name in ("", ".", "./"):
                continue
            norm = _normalize_archive_member(raw_name.rstrip("/") if is_dir else raw_name)
            unix_type = (entry.external_attr >> 16) & _MODE_TYPE_MASK
            if unix_type == _SYMLINK_MODE:
                raise BinaryResolutionError(
                    "Archive contains disallowed symlink member: {!r}".format(raw_name)
                )
            if norm == expected_member:
                if matched is not None:
                    raise BinaryResolutionError(
                        "Archive contains duplicate member: {!r}".format(expected_member)
                    )
                if is_dir:
                    raise BinaryResolutionError(
                        "Expected regular file for {!r} in zip archive.".format(
                            expected_member
                        )
                    )
                if entry.file_size > max_bytes:
                    raise BinaryResolutionError(
                        "Archive member {!r} exceeds max binary size ({} bytes).".format(
                            expected_member, max_bytes
                        )
                    )
                matched = entry
        if matched is None:
            raise BinaryResolutionError(
                "Release archive is missing expected binary member {!r}.".format(
                    expected_member
                )
            )
        with zf.open(matched, "r") as stream:
            return _read_bounded_stream(
                stream, max_bytes, "Extracted binary {!r}".format(expected_member)
            )


def _atomic_install_binary(dest_path: Path, data: bytes) -> str:
    dest_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path: Optional[str] = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="wb",
            dir=str(dest_path.parent),
            prefix=".kfx-conv-",
            delete=False,
        ) as tmp:
            tmp_path = tmp.name
            tmp.write(data)
            tmp.flush()
            try:
                os.fsync(tmp.fileno())
            except OSError:
                pass
        if os.name != "nt":
            os.chmod(tmp_path, 0o755)
        os.replace(tmp_path, str(dest_path))
        tmp_path = None
        return str(dest_path)
    finally:
        if tmp_path is not None:
            try:
                os.unlink(tmp_path)
            except OSError:
                pass


def _download_and_install(
    version: str,
    repo: str,
    target: str,
    ext: str,
    binary_name: str,
    dest_path: Path,
    log: Any = None,
    fetcher: Optional[Callable[[str, int], bytes]] = None,
) -> str:
    _validate_version(version)
    _validate_repo(repo)
    archive_name = "{}-{}.{}".format(ARCHIVE_PREFIX, target, ext)
    expected_member = "{}-{}/{}".format(ARCHIVE_PREFIX, target, binary_name)
    base_url = "https://github.com/{}/releases/download/v{}/".format(repo, version)
    checksums_url = base_url + "checksums.txt"
    archive_url = base_url + archive_name

    dl = fetcher if fetcher is not None else _download_bytes
    _log_info(log, "Downloading kfx-converter checksums from {}".format(checksums_url))
    checksums_raw = dl(checksums_url, MAX_CHECKSUMS_BYTES)
    try:
        checksums_text = checksums_raw.decode("utf-8", errors="strict")
    except UnicodeDecodeError as exc:
        raise BinaryResolutionError("Downloaded checksums.txt is not valid UTF-8.") from exc

    checksums = _parse_checksums_text(checksums_text)
    if archive_name not in checksums:
        raise BinaryResolutionError(
            "checksums.txt does not contain an entry for {!r}.".format(archive_name)
        )
    expected_sha256 = checksums[archive_name]

    _log_info(log, "Downloading kfx-conv binary archive from {}".format(archive_url))
    archive_bytes = dl(archive_url, MAX_ARCHIVE_BYTES)
    actual_sha256 = hashlib.sha256(archive_bytes).hexdigest().lower()
    if actual_sha256 != expected_sha256:
        raise BinaryResolutionError(
            "SHA-256 verification failed for {} (expected {}, got {}). Aborting before extraction.".format(
                archive_name, expected_sha256, actual_sha256
            )
        )

    if ext == "tar.gz":
        binary_bytes = _extract_tar_gz_member(
            archive_bytes, expected_member, MAX_BINARY_BYTES
        )
    elif ext == "zip":
        binary_bytes = _extract_zip_member(
            archive_bytes, expected_member, MAX_BINARY_BYTES
        )
    else:
        raise BinaryResolutionError("Unsupported archive format: {!r}".format(ext))

    if not binary_bytes:
        raise BinaryResolutionError(
            "Extracted binary {!r} is empty.".format(expected_member)
        )

    installed = _atomic_install_binary(dest_path, binary_bytes)
    _log_info(log, "Installed verified kfx-conv binary to {}".format(installed))
    return installed


def resolve_kfx_conv(
    version: str,
    explicit_path: str = "",
    auto_download: bool = True,
    cache_root: Optional[str] = None,
    repo: str = DEFAULT_REPO,
    log: Any = None,
) -> str:
    """Resolve a usable kfx-conv binary path following strict precedence rules.

    Precedence:
      1. explicit_path (strict; fails immediately if invalid)
      2. KFX_CONV_PATH environment variable (strict; fails immediately if invalid)
      3. System PATH and standard package-manager locations
      4. Plugin cache (<cache_root>/v<version>/<target>/<binary_name>)
      5. Verified HTTPS on-demand release download (when auto_download=True)
    """
    if explicit_path and explicit_path.strip():
        return _validate_executable(explicit_path)

    env_path = os.environ.get("KFX_CONV_PATH", "")
    if env_path and env_path.strip():
        return _validate_executable(env_path)

    target, ext, binary_name = detect_target()

    for candidate in _candidate_system_paths(binary_name):
        if candidate and os.path.isfile(candidate):
            try:
                return _validate_executable(candidate)
            except BinaryResolutionError:
                continue

    cached_path: Optional[Path] = None
    if cache_root:
        cached_path = Path(cache_root) / "v{}".format(version) / target / binary_name
        if cached_path.is_file():
            try:
                return _validate_executable(str(cached_path))
            except BinaryResolutionError:
                pass

    if auto_download and cached_path is not None:
        return _download_and_install(
            version=version,
            repo=repo,
            target=target,
            ext=ext,
            binary_name=binary_name,
            dest_path=cached_path,
            log=log,
        )

    raise BinaryResolutionError(
        "Could not locate kfx-conv. Install kfx-converter (via Homebrew, Scoop, WinGet, "
        "Cargo, or GitHub Releases), set kfx_conv_path / KFX_CONV_PATH, or enable auto_download."
    )


def build_kfx_conv_command(
    binary_path: str,
    input_epub: str,
    output_kfx: str,
    content_type: str = "EBOK",
    word_wise: bool = False,
    word_wise_dict: Optional[str] = None,
) -> List[str]:
    """Build the argument list for invoking kfx-conv without a shell."""
    normalized_type = str(content_type).strip().upper()
    if normalized_type not in ("EBOK", "PDOC"):
        raise ValueError(
            "Invalid content_type {!r}: expected 'EBOK' or 'PDOC'.".format(content_type)
        )
    if not isinstance(word_wise, bool):
        raise ValueError(
            "Invalid word_wise value {!r}: expected a bool.".format(word_wise)
        )
    cmd = [
        str(binary_path),
        str(input_epub),
        "-o",
        str(output_kfx),
        "-c",
        normalized_type,
        "--word-wise={}".format("true" if word_wise else "false"),
    ]
    if word_wise_dict is not None:
        cleaned_dict = str(word_wise_dict).strip()
        if cleaned_dict:
            cmd.extend(["--word-wise-dict", cleaned_dict])
    return cmd
