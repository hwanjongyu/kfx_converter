#!/usr/bin/env python3
"""Pure Python 3 stdlib EPUB 3.3 conformance corpus harness for kfx-converter.

Subcommands:
  fetch  Download pinned corpora (HTTPS-only, SHA-256 verified), safely extract,
         and deterministically pack unpacked EPUB directories into .epub files.
  run    Run kfx-conv (+ --inspect) over packed corpus EPUBs and emit JSON
         report, Markdown scorecard, and optional compact baseline JSON.
  diff   Compare a corpus JSON report against a committed baseline JSON and
         exit non-zero on any regression.
"""

from __future__ import annotations

import argparse
import datetime as dt
import hashlib
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from collections import Counter
from pathlib import Path
from typing import Any, Callable

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_MANIFEST_PATH = REPO_ROOT / "tests" / "fixtures" / "epub3_corpus_manifest.json"
DEFAULT_CACHE_DIR = REPO_ROOT / ".cache" / "epub3-corpus"
DEFAULT_REPORT_PATH = REPO_ROOT / "logs" / "corpus-report.json"

SCHEMA_VERSION = 1
USER_AGENT = "kfx-converter-epub3-corpus/1.0 (+https://github.com/hwanjongyu/kfx_converter)"

MAX_DOWNLOAD_BYTES = 600_000_000
MAX_TAR_ENTRIES = 20_000
MAX_TAR_UNPACKED_BYTES = 1_000_000_000
MAX_ZIP_ENTRIES = 5_000
MAX_ZIP_UNPACKED_BYTES = 250_000_000
DEFAULT_TIMEOUT_SECS = 60
MAX_HTTP_RETRIES = 3
MAX_RETRY_AFTER_SECS = 10.0
COPY_CHUNK_SIZE = 1024 * 1024
FIXED_ZIP_DATE_TIME = (1980, 1, 1, 0, 0, 0)

VALID_STATUSES = (
    "PASS",
    "PASS_WITH_WARNINGS",
    "EXPECTED_UNSUPPORTED",
    "FAIL",
    "PANIC",
)
VALID_TIERS = (1, 2, 3)

SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
COMMIT_SHA_RE = re.compile(r"^[0-9a-f]{40}$")
DRIVE_LETTER_RE = re.compile(r"^[A-Za-z]:")
PANIC_RE = re.compile(
    r"(thread\s+'.+'\s+panicked|panicked\s+at\b|stack\s+overflow|"
    r"fatal\s+runtime\s+error|\bSIGABRT\b|\bSIGSEGV\b)",
    re.IGNORECASE,
)
UNSUPPORTED_RE = re.compile(
    r"(FXL_NOT_SUPPORTED|MEDIA_OVERLAY_UNSUPPORTED|SCRIPTING_UNSUPPORTED|"
    r"REMOTE_RESOURCES_SKIPPED|MEDIA_ELEMENT_UNSUPPORTED|EXPECTED_UNSUPPORTED|"
    r"unsupported\s+feature|fixed[- ]layout\s+not\s+supported|"
    r"pre[- ]paginated\s+not\s+supported)",
    re.IGNORECASE,
)
WARNING_CODE_RE = re.compile(r"\b([A-Z][A-Z0-9]*(?:_[A-Z0-9]+)+)\b")
WARNING_LINE_RE = re.compile(
    r"(?:\[\s*WARN(?:ING)?\s*\]|\bWARNING:|\bWARN:|\bwarning:)",
    re.IGNORECASE,
)
ERROR_LINE_RE = re.compile(
    r"(?:\[\s*ERROR\s*\]|\bERROR:|\berror:|\bError:)",
    re.IGNORECASE,
)

# Exact ordered prefix/name rules for W3C epub-tests directory names.
W3C_CATEGORY_RULES: tuple[tuple[str, str, int], ...] = (
    ("cnt-css-fonts_", "fonts", 2),
    ("cnt-mathml-", "svg-mathml", 2),
    ("cnt-svg-", "svg-mathml", 2),
    ("cnt-xhtml-", "content-xhtml", 1),
    ("css-epub-writing-mode", "i18n-rtl-cjk-ruby", 1),
    ("css-epub-text-orientation", "i18n-rtl-cjk-ruby", 2),
    ("css-epub-text-combine-horizontal", "i18n-rtl-cjk-ruby", 2),
    ("css-", "css", 1),
    ("fxl-", "fxl", 3),
    ("lay-fxl-", "fxl", 3),
    ("lay-pp-", "fxl", 3),
    ("lay-page-layout-", "fxl", 3),
    ("lay-rendition-flow-pre-pag", "fxl", 3),
    ("lay-viewport-meta-prop", "fxl", 3),
    ("lay-pkg-flow-paginated", "content-xhtml", 1),
    ("lay-pkg-flow-scrolled-", "fxl", 3),
    ("lay-reflow-", "content-xhtml", 1),
    ("lay-roll-", "fxl", 3),
    ("mol-", "media-overlays", 3),
    ("nav-", "nav", 1),
    ("ocf-font_obfuscation", "fonts", 2),
    ("ocf-", "pkg-opf", 1),
    ("pkg-dir", "i18n-rtl-cjk-ruby", 1),
    ("pkg-lang", "i18n-rtl-cjk-ruby", 1),
    ("pkg-spine-progression", "i18n-rtl-cjk-ruby", 1),
    ("pkg-", "pkg-opf", 1),
    ("pss-", "footnotes-semantics", 1),
    ("pub-cmt-mp3", "core-media-types", 3),
    ("pub-cmt-mp4", "core-media-types", 3),
    ("pub-cmt-opus", "core-media-types", 3),
    ("pub-cmt-svg", "svg-mathml", 2),
    ("pub-cmt-", "core-media-types", 1),
    ("pub-external-links", "core-media-types", 3),
    ("pub-data-urls", "scripting", 3),
    ("pub-file-urls", "core-media-types", 3),
    ("pub-foreign_", "core-media-types", 1),
    ("pub-xml-", "pkg-opf", 1),
    ("scr-", "scripting", 3),
    ("sec-", "scripting", 3),
    ("xx-", "template", 1),
)

IDPF_SAMPLE_CATEGORY_MAP: dict[str, tuple[str, int]] = {
    "GhV-oeb-page": ("a11y", 1),
    "WCAG": ("a11y", 1),
    "accessible_epub_3": ("a11y", 1),
    "cc-shared-culture": ("media-overlays", 3),
    "childrens-literature": ("content-xhtml", 1),
    "childrens-media-query": ("fxl", 3),
    "cole-voyage-of-life": ("scripting", 3),
    "cole-voyage-of-life-tol": ("scripting", 3),
    "epub30-spec": ("content-xhtml", 2),
    "figure-gallery-bindings": ("scripting", 3),
    "georgia-cfi": ("scripting", 3),
    "georgia-pls-ssml": ("media-overlays", 3),
    "haruko-ahl": ("fxl", 3),
    "haruko-html-jpeg": ("fxl", 3),
    "haruko-jpeg": ("fxl", 3),
    "hefty-water": ("content-xhtml", 2),
    "horizontally-scrollable-emakimono": ("fxl", 3),
    "indexing-for-eds-and-auths-3f": ("footnotes-semantics", 2),
    "indexing-for-eds-and-auths-3md": ("footnotes-semantics", 2),
    "internallinks": ("content-xhtml", 1),
    "israelsailing": ("fxl", 3),
    "jlreq-in-english": ("i18n-rtl-cjk-ruby", 2),
    "jlreq-in-japanese": ("i18n-rtl-cjk-ruby", 2),
    "kusamakura-japanese-vertical-writing": ("i18n-rtl-cjk-ruby", 1),
    "kusamakura-preview": ("i18n-rtl-cjk-ruby", 1),
    "kusamakura-preview-embedded": ("fonts", 2),
    "linear-algebra": ("svg-mathml", 2),
    "mahabharata": ("i18n-rtl-cjk-ruby", 2),
    "moby-dick": ("content-xhtml", 1),
    "moby-dick-mo": ("media-overlays", 3),
    "mymedia_lite": ("media-overlays", 3),
    "page-blanche": ("fxl", 3),
    "page-blanche-bitmaps-in-spine": ("fxl", 3),
    "quiz-bindings": ("scripting", 3),
    "regime-anticancer-arabic": ("i18n-rtl-cjk-ruby", 1),
    "sous-le-vent": ("fxl", 3),
    "sous-le-vent_svg-in-spine": ("fxl", 3),
    "svg-in-spine": ("svg-mathml", 2),
    "trees": ("svg-mathml", 2),
    "vertically-scrollable-manga": ("fxl", 3),
    "wasteland": ("content-xhtml", 1),
    "wasteland-otf": ("fonts", 2),
    "wasteland-otf-obf": ("fonts", 2),
    "wasteland-woff": ("fonts", 2),
    "wasteland-woff-obf": ("fonts", 2),
}


class CorpusError(RuntimeError):
    """Raised on manifest, download, checksum, extraction, or packing errors."""


def validate_https_url(url: str) -> str:
    """Ensure URL is well-formed HTTPS without embedded credentials."""
    if not isinstance(url, str) or not url.strip():
        raise CorpusError("URL must be a non-empty string")
    parsed = urllib.parse.urlsplit(url)
    if parsed.scheme.lower() != "https":
        raise CorpusError(f"Only HTTPS URLs are permitted (got {parsed.scheme!r}): {url}")
    if not parsed.hostname:
        raise CorpusError(f"HTTPS URL is missing hostname: {url}")
    if parsed.username is not None or parsed.password is not None:
        raise CorpusError(f"Credentials are not permitted in corpus URLs: {url}")
    return url


class _HttpsOnlyRedirectHandler(urllib.request.HTTPRedirectHandler):
    """Reject any HTTP redirect targeting a non-HTTPS URL."""

    def redirect_request(
        self,
        req: urllib.request.Request,
        fp: Any,
        code: int,
        msg: str,
        headers: Any,
        newurl: str,
    ) -> urllib.request.Request | None:
        resolved = urllib.parse.urljoin(req.full_url, newurl)
        validate_https_url(resolved)
        return super().redirect_request(req, fp, code, msg, headers, resolved)


def build_https_opener() -> urllib.request.OpenerDirector:
    return urllib.request.build_opener(_HttpsOnlyRedirectHandler())


def validate_member_path(member_name: str, dest_root: Path) -> Path:
    """Validate an archive member path and return its resolved target path."""
    if not isinstance(member_name, str) or not member_name:
        raise CorpusError("Archive contains empty member path")
    if "\x00" in member_name:
        raise CorpusError(f"Archive member contains NUL byte: {member_name!r}")
    if "\\" in member_name:
        raise CorpusError(f"Archive member contains backslash path separator: {member_name!r}")
    if member_name.startswith("/"):
        raise CorpusError(f"Archive member uses absolute path: {member_name!r}")
    if DRIVE_LETTER_RE.match(member_name):
        raise CorpusError(f"Archive member uses drive letter: {member_name!r}")

    pure_parts = member_name.split("/")
    if any(part == ".." for part in pure_parts):
        raise CorpusError(f"Archive member contains path traversal '..': {member_name!r}")

    dest_resolved = dest_root.resolve()
    target = (dest_resolved / member_name).resolve()
    try:
        common = os.path.commonpath([str(dest_resolved), str(target)])
    except ValueError as exc:
        raise CorpusError(f"Archive member escapes destination root: {member_name!r}") from exc
    if common != str(dest_resolved):
        raise CorpusError(f"Archive member escapes destination root: {member_name!r}")
    return target


def safe_extract_tar(
    archive_path: Path,
    dest_dir: Path,
    *,
    max_entries: int = MAX_TAR_ENTRIES,
    max_unpacked_bytes: int = MAX_TAR_UNPACKED_BYTES,
) -> tuple[int, int]:
    """Safely extract a tarball after enforcing path, link, count, and size limits."""
    dest_dir.mkdir(parents=True, exist_ok=True)
    dest_resolved = dest_dir.resolve()
    extracted_entries = 0
    extracted_bytes = 0

    with tarfile.open(archive_path, mode="r:*") as tf:
        for member in tf:
            extracted_entries += 1
            if extracted_entries > max_entries:
                raise CorpusError(
                    f"Tar archive {archive_path.name} exceeds entry limit ({max_entries})"
                )

            if member.issym() or member.islnk():
                raise CorpusError(
                    f"Tar archive {archive_path.name} contains disallowed link entry: {member.name!r}"
                )
            if not (member.isdir() or member.isfile()):
                raise CorpusError(
                    f"Tar archive {archive_path.name} contains disallowed special entry: {member.name!r}"
                )

            target = validate_member_path(member.name, dest_resolved)
            if member.isdir():
                target.mkdir(parents=True, exist_ok=True)
                continue

            if member.size < 0 or extracted_bytes + member.size > max_unpacked_bytes:
                raise CorpusError(
                    f"Tar archive {archive_path.name} exceeds unpacked byte limit ({max_unpacked_bytes})"
                )

            target.parent.mkdir(parents=True, exist_ok=True)
            src = tf.extractfile(member)
            if src is None:
                raise CorpusError(f"Unable to read tar member {member.name!r}")
            with src, target.open("wb") as dst:
                while True:
                    chunk = src.read(COPY_CHUNK_SIZE)
                    if not chunk:
                        break
                    extracted_bytes += len(chunk)
                    if extracted_bytes > max_unpacked_bytes:
                        raise CorpusError(
                            f"Tar archive {archive_path.name} exceeds unpacked byte limit ({max_unpacked_bytes})"
                        )
                    dst.write(chunk)

    return extracted_entries, extracted_bytes


def safe_extract_zip(
    archive_path: Path,
    dest_dir: Path,
    *,
    max_entries: int = MAX_ZIP_ENTRIES,
    max_unpacked_bytes: int = MAX_ZIP_UNPACKED_BYTES,
) -> tuple[int, int]:
    """Safely extract a ZIP archive after enforcing path, link, count, and size limits."""
    dest_dir.mkdir(parents=True, exist_ok=True)
    dest_resolved = dest_dir.resolve()
    extracted_entries = 0
    extracted_bytes = 0

    with zipfile.ZipFile(archive_path, mode="r") as zf:
        for info in zf.infolist():
            extracted_entries += 1
            if extracted_entries > max_entries:
                raise CorpusError(
                    f"ZIP archive {archive_path.name} exceeds entry limit ({max_entries})"
                )

            unix_mode = info.external_attr >> 16
            file_type = stat.S_IFMT(unix_mode)
            if file_type not in (0, stat.S_IFREG, stat.S_IFDIR):
                raise CorpusError(
                    f"ZIP archive {archive_path.name} contains disallowed non-regular entry: {info.filename!r}"
                )

            target = validate_member_path(info.filename, dest_resolved)
            if info.is_dir():
                target.mkdir(parents=True, exist_ok=True)
                continue

            if info.file_size < 0 or extracted_bytes + info.file_size > max_unpacked_bytes:
                raise CorpusError(
                    f"ZIP archive {archive_path.name} exceeds unpacked byte limit ({max_unpacked_bytes})"
                )

            target.parent.mkdir(parents=True, exist_ok=True)
            with zf.open(info, mode="r") as src, target.open("wb") as dst:
                while True:
                    chunk = src.read(COPY_CHUNK_SIZE)
                    if not chunk:
                        break
                    extracted_bytes += len(chunk)
                    if extracted_bytes > max_unpacked_bytes:
                        raise CorpusError(
                            f"ZIP archive {archive_path.name} exceeds unpacked byte limit ({max_unpacked_bytes})"
                        )
                    dst.write(chunk)

    return extracted_entries, extracted_bytes


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        while True:
            chunk = fh.read(COPY_CHUNK_SIZE)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def verify_sha256(path: Path, expected_sha256: str) -> None:
    expected = expected_sha256.lower()
    if not SHA256_RE.fullmatch(expected):
        raise CorpusError(f"Invalid expected SHA-256 digest: {expected_sha256!r}")
    actual = sha256_file(path)
    if actual != expected:
        raise CorpusError(
            f"SHA-256 mismatch for {path}: expected {expected}, got {actual}"
        )


def download_https_verified(
    url: str,
    dest_path: Path,
    expected_sha256: str,
    *,
    max_bytes: int = MAX_DOWNLOAD_BYTES,
    timeout: int = DEFAULT_TIMEOUT_SECS,
    opener: urllib.request.OpenerDirector | None = None,
) -> Path:
    """Download URL over HTTPS only, enforce size limit, verify SHA-256 atomically."""
    validate_https_url(url)
    expected = expected_sha256.lower()
    if not SHA256_RE.fullmatch(expected):
        raise CorpusError(f"Invalid or missing pinned SHA-256 for {url}: {expected_sha256!r}")

    if dest_path.exists():
        verify_sha256(dest_path, expected)
        return dest_path

    dest_path.parent.mkdir(parents=True, exist_ok=True)
    http_opener = opener if opener is not None else build_https_opener()
    part_path = dest_path.with_suffix(dest_path.suffix + ".part")

    last_error: Exception | None = None
    for attempt in range(1, MAX_HTTP_RETRIES + 1):
        req = urllib.request.Request(url, headers={"User-Agent": USER_AGENT})
        digest = hashlib.sha256()
        total_bytes = 0
        try:
            with http_opener.open(req, timeout=timeout) as resp:
                final_url = resp.geturl()
                if final_url:
                    validate_https_url(final_url)
                with part_path.open("wb") as out:
                    while True:
                        chunk = resp.read(COPY_CHUNK_SIZE)
                        if not chunk:
                            break
                        total_bytes += len(chunk)
                        if total_bytes > max_bytes:
                            raise CorpusError(
                                f"Download from {url} exceeds max byte limit ({max_bytes})"
                            )
                        digest.update(chunk)
                        out.write(chunk)
            actual = digest.hexdigest()
            if actual != expected:
                part_path.unlink(missing_ok=True)
                raise CorpusError(
                    f"SHA-256 mismatch for download {url}: expected {expected}, got {actual}"
                )
            os.replace(part_path, dest_path)
            return dest_path
        except urllib.error.HTTPError as exc:
            part_path.unlink(missing_ok=True)
            last_error = exc
            if exc.code in (429, 503) and attempt < MAX_HTTP_RETRIES:
                retry_after_raw = exc.headers.get("Retry-After") if exc.headers else None
                wait_secs = min(float(attempt * 2), MAX_RETRY_AFTER_SECS)
                if retry_after_raw:
                    try:
                        wait_secs = min(max(float(retry_after_raw), 0.1), MAX_RETRY_AFTER_SECS)
                    except ValueError:
                        pass
                time.sleep(wait_secs)
                continue
            raise CorpusError(f"HTTP {exc.code} downloading {url}: {exc.reason}") from exc
        except CorpusError:
            part_path.unlink(missing_ok=True)
            raise
        except Exception as exc:
            part_path.unlink(missing_ok=True)
            last_error = exc
            if attempt < MAX_HTTP_RETRIES:
                time.sleep(min(float(attempt), MAX_RETRY_AFTER_SECS))
                continue
            raise CorpusError(f"Failed downloading {url}: {exc}") from exc

    raise CorpusError(f"Failed downloading {url}: {last_error}")


def validate_manifest(data: Any) -> dict[str, Any]:
    """Validate EPUB 3 corpus manifest structure and security invariants."""
    if not isinstance(data, dict):
        raise CorpusError("Manifest root must be a JSON object")
    if data.get("schema_version") != SCHEMA_VERSION:
        raise CorpusError(
            f"Unsupported manifest schema_version: {data.get('schema_version')!r} (expected {SCHEMA_VERSION})"
        )
    corpora = data.get("corpora")
    if not isinstance(corpora, list) or not corpora:
        raise CorpusError("Manifest 'corpora' must be a non-empty list")

    seen_ids: set[str] = set()
    for corpus in corpora:
        if not isinstance(corpus, dict):
            raise CorpusError("Each corpus entry must be a JSON object")
        cid = corpus.get("id")
        if not isinstance(cid, str) or not cid or not re.fullmatch(r"[a-z0-9_-]+", cid):
            raise CorpusError(f"Invalid corpus id: {cid!r}")
        if cid in seen_ids:
            raise CorpusError(f"Duplicate corpus id in manifest: {cid!r}")
        seen_ids.add(cid)

        if not isinstance(corpus.get("name"), str) or not corpus["name"].strip():
            raise CorpusError(f"Corpus {cid!r} is missing non-empty 'name'")
        if not isinstance(corpus.get("license"), str) or not corpus["license"].strip():
            raise CorpusError(f"Corpus {cid!r} is missing non-empty 'license'")
        if not isinstance(corpus.get("opt_in", False), bool):
            raise CorpusError(f"Corpus {cid!r} field 'opt_in' must be a boolean")

        ctype = corpus.get("type")
        if ctype == "tarball":
            validate_https_url(corpus.get("url", ""))
            commit = corpus.get("commit", "")
            if not isinstance(commit, str) or not COMMIT_SHA_RE.fullmatch(commit):
                raise CorpusError(
                    f"Corpus {cid!r} must pin a 40-char lowercase hex 'commit' SHA"
                )
            sha = corpus.get("sha256", "")
            if not isinstance(sha, str) or not SHA256_RE.fullmatch(sha):
                raise CorpusError(
                    f"Corpus {cid!r} must pin a 64-char lowercase hex 'sha256'"
                )
            source_subdir = corpus.get("source_subdir", "")
            if not isinstance(source_subdir, str) or ".." in source_subdir.split("/"):
                raise CorpusError(f"Corpus {cid!r} has invalid 'source_subdir': {source_subdir!r}")
            overrides = corpus.get("tier_overrides", {})
            if not isinstance(overrides, dict):
                raise CorpusError(f"Corpus {cid!r} 'tier_overrides' must be an object")
            for k, v in overrides.items():
                if not isinstance(k, str) or v not in VALID_TIERS:
                    raise CorpusError(f"Invalid tier override in {cid!r}: {k!r}={v!r}")
        elif ctype == "epub_list":
            items = corpus.get("items")
            if not isinstance(items, list) or not items:
                raise CorpusError(f"Corpus {cid!r} 'items' must be a non-empty list")
            seen_items: set[str] = set()
            for item in items:
                if not isinstance(item, dict):
                    raise CorpusError(f"Corpus {cid!r} item must be an object")
                iid = item.get("id")
                if not isinstance(iid, str) or not iid or iid in seen_items:
                    raise CorpusError(f"Corpus {cid!r} has invalid or duplicate item id: {iid!r}")
                seen_items.add(iid)
                validate_https_url(item.get("url", ""))
                sha = item.get("sha256")
                if sha is not None and (not isinstance(sha, str) or not SHA256_RE.fullmatch(sha)):
                    raise CorpusError(f"Item {iid!r} in {cid!r} has invalid 'sha256': {sha!r}")
                if not corpus.get("opt_in", False) and sha is None:
                    raise CorpusError(f"Non-opt-in item {iid!r} in {cid!r} must pin 'sha256'")
                tier = item.get("expected_tier", 1)
                if tier not in VALID_TIERS:
                    raise CorpusError(f"Item {iid!r} in {cid!r} has invalid expected_tier: {tier!r}")
        else:
            raise CorpusError(f"Corpus {cid!r} has unsupported type: {ctype!r}")

    return data


def load_manifest(manifest_path: Path) -> dict[str, Any]:
    with manifest_path.open("r", encoding="utf-8") as fh:
        raw = json.load(fh)
    return validate_manifest(raw)


def categorize_case(corpus_id: str, case_name: str, overrides: dict[str, int] | None = None) -> tuple[str, int]:
    """Map corpus entry name to (category, expected_tier)."""
    if corpus_id == "w3c-epub-tests":
        for prefix, category, tier in W3C_CATEGORY_RULES:
            if case_name.startswith(prefix):
                final_tier = overrides.get(case_name, tier) if overrides else tier
                return category, final_tier
        final_tier = overrides.get(case_name, 1) if overrides else 1
        return "uncategorized", final_tier

    if corpus_id == "idpf-epub3-samples":
        category, tier = IDPF_SAMPLE_CATEGORY_MAP.get(case_name, ("content-xhtml", 1))
        final_tier = overrides.get(case_name, tier) if overrides else tier
        return category, final_tier

    final_tier = overrides.get(case_name, 1) if overrides else 1
    return "real-world-reflowable", final_tier


def discover_epub_dirs(root_dir: Path) -> list[Path]:
    """Discover unpacked EPUB directories containing mimetype or META-INF/container.xml."""
    if not root_dir.exists():
        return []
    discovered: list[Path] = []
    for dirpath, dirnames, filenames in os.walk(root_dir, followlinks=False):
        dirnames.sort()
        cur = Path(dirpath)
        has_mimetype = "mimetype" in filenames
        has_container = (cur / "META-INF" / "container.xml").is_file()
        if has_mimetype or has_container:
            discovered.append(cur)
            dirnames[:] = []  # Do not descend inside a discovered EPUB directory.
    return sorted(discovered)


def pack_epub_dir(
    epub_dir: Path,
    out_epub: Path,
    *,
    max_entries: int = MAX_ZIP_ENTRIES,
    max_unpacked_bytes: int = MAX_ZIP_UNPACKED_BYTES,
) -> Path:
    """Deterministically pack an unpacked EPUB directory into a compliant .epub file.

    `mimetype` is always the first entry using ZIP_STORED; remaining files are
    sorted by POSIX relative path and written using ZIP_DEFLATED.
    """
    epub_root = epub_dir.resolve()
    if not epub_root.is_dir():
        raise CorpusError(f"EPUB source directory does not exist: {epub_dir}")

    rel_files: list[str] = []
    total_bytes = 0
    for dirpath, dirnames, filenames in os.walk(epub_root, followlinks=False):
        dirnames.sort()
        for fname in sorted(filenames):
            fpath = Path(dirpath) / fname
            if fpath.is_symlink():
                raise CorpusError(f"Refusing to pack symlink inside EPUB dir: {fpath}")
            resolved = fpath.resolve()
            if os.path.commonpath([str(epub_root), str(resolved)]) != str(epub_root):
                raise CorpusError(f"Refusing to pack file outside EPUB root: {fpath}")
            rel = resolved.relative_to(epub_root).as_posix()
            rel_files.append(rel)
            if len(rel_files) > max_entries:
                raise CorpusError(f"EPUB directory {epub_dir.name} exceeds entry limit ({max_entries})")
            total_bytes += resolved.stat().st_size
            if total_bytes > max_unpacked_bytes:
                raise CorpusError(
                    f"EPUB directory {epub_dir.name} exceeds unpacked byte limit ({max_unpacked_bytes})"
                )

    rel_files.sort()
    mimetype_path = epub_root / "mimetype"
    if mimetype_path.is_file() and not mimetype_path.is_symlink():
        mimetype_bytes = mimetype_path.read_bytes()
    else:
        mimetype_bytes = b"application/epub+zip"

    out_epub.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(prefix=".pack-", suffix=".epub.tmp", dir=str(out_epub.parent))
    os.close(fd)
    tmp_path = Path(tmp_name)
    try:
        with zipfile.ZipFile(tmp_path, mode="w") as zf:
            mime_info = zipfile.ZipInfo("mimetype", date_time=FIXED_ZIP_DATE_TIME)
            mime_info.compress_type = zipfile.ZIP_STORED
            mime_info.external_attr = 0o644 << 16
            zf.writestr(mime_info, mimetype_bytes, compress_type=zipfile.ZIP_STORED)

            for rel in rel_files:
                if rel == "mimetype":
                    continue
                src = epub_root / rel
                info = zipfile.ZipInfo(rel, date_time=FIXED_ZIP_DATE_TIME)
                info.compress_type = zipfile.ZIP_DEFLATED
                info.external_attr = 0o644 << 16
                zf.writestr(info, src.read_bytes(), compress_type=zipfile.ZIP_DEFLATED)
        os.replace(tmp_path, out_epub)
    except Exception:
        tmp_path.unlink(missing_ok=True)
        raise

    return out_epub


def _find_extracted_source_dir(extract_dir: Path, source_subdir: str) -> Path:
    """Resolve `<extract_dir>/<top_level_repo_dir>/<source_subdir>` safely."""
    children = [p for p in sorted(extract_dir.iterdir()) if p.is_dir()]
    if len(children) == 1:
        base = children[0]
    else:
        base = extract_dir
    if not source_subdir:
        return base
    target = validate_member_path(source_subdir, base)
    if not target.is_dir():
        raise CorpusError(f"Expected source_subdir {source_subdir!r} not found under {base}")
    return target


def selected_corpora(manifest: dict[str, Any], include_standard_ebooks: bool) -> list[dict[str, Any]]:
    chosen: list[dict[str, Any]] = []
    for corpus in manifest["corpora"]:
        if corpus.get("opt_in", False):
            if corpus["id"] == "standard-ebooks" and include_standard_ebooks:
                chosen.append(corpus)
            continue
        chosen.append(corpus)
    return chosen


def cmd_fetch(
    manifest_path: Path,
    cache_dir: Path,
    *,
    include_standard_ebooks: bool = False,
    opener: urllib.request.OpenerDirector | None = None,
) -> dict[str, Any]:
    manifest = load_manifest(manifest_path)
    downloads_dir = cache_dir / "downloads"
    raw_dir = cache_dir / "raw"
    packed_dir = cache_dir / "packed"
    summary: dict[str, Any] = {"corpora": {}}

    for corpus in selected_corpora(manifest, include_standard_ebooks):
        cid = corpus["id"]
        if corpus["type"] == "tarball":
            archive_path = downloads_dir / f"{cid}.tar.gz"
            print(f"[fetch] {cid}: ensuring pinned archive ({corpus['commit'][:12]})...")
            download_https_verified(
                corpus["url"],
                archive_path,
                corpus["sha256"],
                opener=opener,
            )

            corpus_raw = raw_dir / cid
            corpus_packed = packed_dir / cid
            marker = corpus_raw / ".verified_sha256"
            if not marker.is_file() or marker.read_text(encoding="utf-8").strip() != corpus["sha256"]:
                if corpus_raw.exists():
                    shutil.rmtree(corpus_raw)
                if corpus_packed.exists():
                    shutil.rmtree(corpus_packed)
                print(f"[fetch] {cid}: safely extracting archive...")
                entries, nbytes = safe_extract_tar(archive_path, corpus_raw)
                marker.write_text(corpus["sha256"] + "\n", encoding="utf-8")
                print(f"[fetch] {cid}: extracted {entries} entries ({nbytes / 1_000_000:.1f} MB)")

            source_root = _find_extracted_source_dir(corpus_raw, corpus.get("source_subdir", ""))
            epub_dirs = discover_epub_dirs(source_root)
            if not epub_dirs:
                raise CorpusError(f"No unpacked EPUB directories found for {cid} under {source_root}")

            corpus_packed.mkdir(parents=True, exist_ok=True)
            packed_count = 0
            for ed in epub_dirs:
                out_epub = corpus_packed / f"{ed.name}.epub"
                if not out_epub.is_file() or out_epub.stat().st_size == 0:
                    pack_epub_dir(ed, out_epub)
                packed_count += 1
            print(f"[fetch] {cid}: ready ({packed_count} packed EPUBs)")
            summary["corpora"][cid] = {"count": packed_count, "packed_dir": str(corpus_packed)}
        elif corpus["type"] == "epub_list":
            corpus_packed = packed_dir / cid
            corpus_packed.mkdir(parents=True, exist_ok=True)
            count = 0
            for item in corpus["items"]:
                sha = item.get("sha256")
                if not sha:
                    raise CorpusError(
                        f"Opt-in corpus item {cid}/{item['id']} has no pinned sha256 in manifest; "
                        "pin a verified SHA-256 before downloading."
                    )
                out_epub = corpus_packed / f"{item['id']}.epub"
                download_https_verified(item["url"], out_epub, sha, opener=opener)
                count += 1
            print(f"[fetch] {cid}: ready ({count} EPUBs)")
            summary["corpora"][cid] = {"count": count, "packed_dir": str(corpus_packed)}

    return summary


def _parse_cli_json(stdout: str) -> dict[str, Any] | None:
    stripped = stdout.strip()
    if not (stripped.startswith("{") and stripped.endswith("}")):
        return None
    try:
        payload = json.loads(stripped)
    except json.JSONDecodeError:
        return None
    if not isinstance(payload, dict):
        return None
    if "status" not in payload or not isinstance(payload.get("warnings"), list):
        return None
    return payload


def _extract_warning_codes_from_lines(lines: list[str]) -> list[str]:
    codes: list[str] = []
    for line in lines:
        found = WARNING_CODE_RE.findall(line)
        if found:
            codes.extend(found)
        else:
            normalized = re.sub(r"[^A-Za-z0-9]+", "_", line.strip().upper()).strip("_")
            if normalized:
                codes.append(normalized[:64])
        for match in UNSUPPORTED_RE.findall(line):
            token = match.upper().replace("-", "_").replace(" ", "_")
            if token.startswith(("FXL_", "MEDIA_", "SCRIPTING_", "REMOTE_", "EXPECTED_")):
                codes.append(token)
    return sorted(set(codes))


def extract_warnings(stdout: str, stderr: str) -> tuple[list[str], int]:
    """Extract normalized warning codes and count from kfx-conv JSON or text output."""
    payload = _parse_cli_json(stdout)
    if payload is not None:
        raw_warnings = [str(w) for w in payload.get("warnings", [])]
        raw_count = payload.get("warning_count")
        warn_count = raw_count if isinstance(raw_count, int) else len(raw_warnings)
        codes = _extract_warning_codes_from_lines(raw_warnings)
        return codes, warn_count

    combined_lines = (stdout + "\n" + stderr).splitlines()
    codes: list[str] = []
    warn_lines = 0

    for line in combined_lines:
        if not WARNING_LINE_RE.search(line):
            continue
        warn_lines += 1
        found = WARNING_CODE_RE.findall(line)
        if found:
            codes.extend(found)
        else:
            normalized = re.sub(r"[^A-Za-z0-9]+", "_", line.strip().upper()).strip("_")
            if normalized:
                codes.append(normalized[:64])

    # Also capture explicit structured degradation codes even without a WARN prefix.
    for match in UNSUPPORTED_RE.findall(stdout + "\n" + stderr):
        token = match.upper().replace("-", "_").replace(" ", "_")
        if token.startswith(("FXL_", "MEDIA_", "SCRIPTING_", "REMOTE_", "EXPECTED_")):
            codes.append(token)

    unique_sorted = sorted(set(codes))
    return unique_sorted, warn_lines


def _first_error_excerpt(stdout: str, stderr: str, max_len: int = 240) -> str:
    payload = _parse_cli_json(stdout)
    if payload is not None and isinstance(payload.get("error"), str) and payload["error"].strip():
        return payload["error"].strip()[:max_len]
    lines = [ln.strip() for ln in (stderr + "\n" + stdout).splitlines() if ln.strip()]
    for ln in lines:
        if PANIC_RE.search(ln) or ERROR_LINE_RE.search(ln):
            return ln[:max_len]
    return lines[-1][:max_len] if lines else ""


def classify_result(
    *,
    expected_tier: int,
    convert_exit: int | None,
    convert_stdout: str,
    convert_stderr: str,
    timed_out: bool,
    output_bytes: int,
    inspect_exit: int | None,
    inspect_stdout: str,
    inspect_stderr: str,
) -> tuple[str, list[str], int, str]:
    """Classify a single corpus conversion into one of the 5 spec statuses."""
    payload = _parse_cli_json(convert_stdout)
    combined_out = "\n".join([convert_stdout, convert_stderr, inspect_stdout, inspect_stderr])
    warning_codes, warning_count = extract_warnings(convert_stdout, convert_stderr)

    if timed_out:
        return "PANIC", warning_codes, warning_count, "TIMEOUT_EXCEEDED"
    if convert_exit is not None and convert_exit < 0:
        return "PANIC", warning_codes, warning_count, f"SIGNAL_{-convert_exit}"
    if inspect_exit is not None and inspect_exit < 0:
        return "PANIC", warning_codes, warning_count, f"INSPECT_SIGNAL_{-inspect_exit}"
    if PANIC_RE.search(combined_out):
        return "PANIC", warning_codes, warning_count, _first_error_excerpt(convert_stdout + inspect_stdout, convert_stderr + inspect_stderr)

    json_warnings_text = (
        "\n".join(str(w) for w in payload.get("warnings", []))
        if payload is not None
        else ""
    )
    json_error_text = (
        str(payload.get("error") or "") if payload is not None else ""
    )
    has_unsupported_marker = bool(
        UNSUPPORTED_RE.search(
            "\n".join([convert_stdout, convert_stderr, json_warnings_text, json_error_text])
        )
    )
    preflight_ok = True if payload is None else bool(payload.get("preflight_ok", False))

    if convert_exit == 0 and output_bytes > 0 and inspect_exit == 0 and preflight_ok:
        if expected_tier == 3 and (has_unsupported_marker or warning_count > 0):
            return "EXPECTED_UNSUPPORTED", warning_codes, warning_count, ""
        if warning_count > 0:
            return "PASS_WITH_WARNINGS", warning_codes, warning_count, ""
        return "PASS", warning_codes, warning_count, ""

    if expected_tier == 3 and has_unsupported_marker:
        return (
            "EXPECTED_UNSUPPORTED",
            warning_codes,
            warning_count,
            _first_error_excerpt(convert_stdout, convert_stderr),
        )

    if convert_exit != 0:
        excerpt = _first_error_excerpt(convert_stdout, convert_stderr) or f"EXIT_{convert_exit}"
        return "FAIL", warning_codes, warning_count, excerpt
    if output_bytes <= 0:
        return "FAIL", warning_codes, warning_count, "EMPTY_OUTPUT_KFX"
    if inspect_exit != 0:
        excerpt = _first_error_excerpt(inspect_stdout, inspect_stderr) or f"INSPECT_EXIT_{inspect_exit}"
        return "FAIL", warning_codes, warning_count, f"INSPECT_FAILED: {excerpt}"

    return "FAIL", warning_codes, warning_count, "UNKNOWN_FAILURE"


def get_kfx_conv_version(kfx_conv: Path) -> str:
    try:
        proc = subprocess.run(
            [str(kfx_conv), "--version"],
            shell=False,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=10,
            check=False,
        )
        return (proc.stdout.strip() or proc.stderr.strip() or "unknown").splitlines()[0]
    except Exception:
        return "unknown"


def run_single_case(
    *,
    kfx_conv: Path,
    epub_path: Path,
    case_id: str,
    corpus_id: str,
    category: str,
    expected_tier: int,
    tmp_dir: Path,
    timeout: int = DEFAULT_TIMEOUT_SECS,
    epubcheck_bin: str | None = None,
) -> dict[str, Any]:
    input_bytes = epub_path.stat().st_size
    out_kfx = tmp_dir / "output.kfx"
    if out_kfx.exists():
        out_kfx.unlink()

    timed_out = False
    convert_exit: int | None = None
    convert_stdout = ""
    convert_stderr = ""
    inspect_exit: int | None = None
    inspect_stdout = ""
    inspect_stderr = ""
    output_bytes = 0

    start = time.perf_counter()
    try:
        proc = subprocess.run(
            [str(kfx_conv), str(epub_path), "-o", str(out_kfx), "--word-wise=false", "--json"],
            shell=False,
            capture_output=True,
            text=True,
            errors="replace",
            timeout=timeout,
            check=False,
        )
        convert_exit = proc.returncode
        convert_stdout = proc.stdout
        convert_stderr = proc.stderr
    except subprocess.TimeoutExpired as exc:
        timed_out = True
        convert_stdout = exc.stdout if isinstance(exc.stdout, str) else ""
        convert_stderr = exc.stderr if isinstance(exc.stderr, str) else ""

    if not timed_out and convert_exit == 0 and out_kfx.is_file():
        output_bytes = out_kfx.stat().st_size
        if output_bytes > 0:
            try:
                iproc = subprocess.run(
                    [str(kfx_conv), str(out_kfx), "--inspect"],
                    shell=False,
                    capture_output=True,
                    text=True,
                    errors="replace",
                    timeout=timeout,
                    check=False,
                )
                inspect_exit = iproc.returncode
                inspect_stdout = iproc.stdout
                inspect_stderr = iproc.stderr
            except subprocess.TimeoutExpired:
                timed_out = True

    duration_ms = round((time.perf_counter() - start) * 1000.0, 2)
    # Clean up generated sidecars/output immediately to keep disk usage tiny.
    for p in list(tmp_dir.iterdir()):
        if p.is_dir():
            shutil.rmtree(p, ignore_errors=True)
        else:
            p.unlink(missing_ok=True)

    status, warning_codes, warning_count, error_excerpt = classify_result(
        expected_tier=expected_tier,
        convert_exit=convert_exit,
        convert_stdout=convert_stdout,
        convert_stderr=convert_stderr,
        timed_out=timed_out,
        output_bytes=output_bytes,
        inspect_exit=inspect_exit,
        inspect_stdout=inspect_stdout,
        inspect_stderr=inspect_stderr,
    )

    epubcheck_status: str | None = None
    if epubcheck_bin:
        try:
            eproc = subprocess.run(
                [epubcheck_bin, str(epub_path)],
                shell=False,
                capture_output=True,
                text=True,
                errors="replace",
                timeout=timeout,
                check=False,
            )
            epubcheck_status = "VALID" if eproc.returncode == 0 else "INVALID"
        except Exception:
            epubcheck_status = "ERROR"

    return {
        "id": case_id,
        "corpus": corpus_id,
        "category": category,
        "expected_tier": expected_tier,
        "status": status,
        "exit_code": convert_exit,
        "duration_ms": duration_ms,
        "input_bytes": input_bytes,
        "output_bytes": output_bytes,
        "warning_codes": warning_codes,
        "warning_count": warning_count,
        "epubcheck_status": epubcheck_status,
        "error_excerpt": error_excerpt,
    }


def _normalize_reason(excerpt: str) -> str:
    if not excerpt:
        return "(no error message)"
    text = re.sub(r"(/[^ \t:\"']+)", "<path>", excerpt)
    text = re.sub(r"\b[0-9a-f]{16,}\b", "<hex>", text)
    return text[:140]


def summarize_results(results: list[dict[str, Any]]) -> dict[str, Any]:
    total = len(results)
    by_status = {s: 0 for s in VALID_STATUSES}
    by_corpus: dict[str, dict[str, int]] = {}
    by_category: dict[str, dict[str, int]] = {}
    by_tier: dict[str, dict[str, int]] = {}
    warn_counter: Counter[str] = Counter()
    fail_reason_counter: Counter[str] = Counter()
    panics: list[dict[str, Any]] = []

    for r in results:
        st = r["status"]
        by_status[st] = by_status.get(st, 0) + 1

        c_bucket = by_corpus.setdefault(r["corpus"], {s: 0 for s in VALID_STATUSES})
        c_bucket[st] += 1

        cat_bucket = by_category.setdefault(r["category"], {s: 0 for s in VALID_STATUSES})
        cat_bucket[st] += 1

        t_key = f"tier_{r['expected_tier']}"
        t_bucket = by_tier.setdefault(t_key, {s: 0 for s in VALID_STATUSES})
        t_bucket[st] += 1

        for code in r["warning_codes"]:
            warn_counter[code] += 1

        if st == "FAIL":
            fail_reason_counter[_normalize_reason(r.get("error_excerpt", ""))] += 1
        elif st == "PANIC":
            panics.append(
                {
                    "id": r["id"],
                    "corpus": r["corpus"],
                    "category": r["category"],
                    "expected_tier": r["expected_tier"],
                    "exit_code": r["exit_code"],
                    "error_excerpt": r.get("error_excerpt", ""),
                }
            )

    slowest = sorted(results, key=lambda item: item["duration_ms"], reverse=True)[:10]
    return {
        "total": total,
        "by_status": by_status,
        "by_corpus": dict(sorted(by_corpus.items())),
        "by_category": dict(sorted(by_category.items())),
        "by_tier": dict(sorted(by_tier.items())),
        "top_warnings": [{"code": k, "count": v} for k, v in warn_counter.most_common(10)],
        "top_fail_reasons": [
            {"reason": k, "count": v} for k, v in fail_reason_counter.most_common(15)
        ],
        "panics": panics,
        "slowest_cases": [
            {
                "id": item["id"],
                "corpus": item["corpus"],
                "category": item["category"],
                "status": item["status"],
                "duration_ms": item["duration_ms"],
                "input_bytes": item["input_bytes"],
                "output_bytes": item["output_bytes"],
            }
            for item in slowest
        ],
    }


def build_baseline(report: dict[str, Any]) -> dict[str, Any]:
    return {
        "schema_version": SCHEMA_VERSION,
        "generated_at": report["generated_at"],
        "kfx_conv_version": report["kfx_conv_version"],
        "manifest_sha256": report["manifest_sha256"],
        "summary": {
            "total": report["summary"]["total"],
            "by_status": report["summary"]["by_status"],
            "by_corpus": report["summary"]["by_corpus"],
            "by_category": report["summary"]["by_category"],
            "by_tier": report["summary"]["by_tier"],
        },
        "cases": {
            r["id"]: {
                "corpus": r["corpus"],
                "category": r["category"],
                "expected_tier": r["expected_tier"],
                "status": r["status"],
                "warning_codes": r["warning_codes"],
            }
            for r in report["results"]
        },
    }


def render_scorecard_markdown(
    report: dict[str, Any],
    *,
    baseline: dict[str, Any] | None = None,
) -> str:
    s = report["summary"]
    total = s["total"] or 1
    lines: list[str] = [
        "# EPUB 3.3 Corpus Conformance Scorecard",
        "",
        f"- **Generated:** `{report['generated_at']}`",
        f"- **Binary:** `{report['kfx_conv_version']}`",
        f"- **Manifest SHA-256:** `{report['manifest_sha256']}`",
        f"- **Total Test Cases:** **{s['total']}**",
        "",
        "## Overall Status Summary",
        "",
        "| Status | Count | Percent |",
        "| :--- | ---: | ---: |",
    ]
    for st in VALID_STATUSES:
        cnt = s["by_status"].get(st, 0)
        lines.append(f"| `{st}` | {cnt} | {cnt * 100.0 / total:.1f}% |")

    if baseline is not None:
        base_status = baseline.get("summary", {}).get("by_status", {})
        lines.extend(["", "### Delta vs Baseline", "", "| Status | Baseline | Current | Delta |", "| :--- | ---: | ---: | ---: |"])
        for st in VALID_STATUSES:
            b_cnt = base_status.get(st, 0)
            c_cnt = s["by_status"].get(st, 0)
            delta = c_cnt - b_cnt
            lines.append(f"| `{st}` | {b_cnt} | {c_cnt} | {delta:+d} |")

    lines.extend(["", "## Breakdown by Corpus", "", "| Corpus | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |", "| :--- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    for cid, counts in s["by_corpus"].items():
        c_total = sum(counts.values())
        lines.append(
            f"| `{cid}` | {c_total} | {counts['PASS']} | {counts['PASS_WITH_WARNINGS']} | "
            f"{counts['EXPECTED_UNSUPPORTED']} | {counts['FAIL']} | {counts['PANIC']} |"
        )

    lines.extend(["", "## Breakdown by Expected Tier", "", "| Tier | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |", "| :--- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    for t_key, counts in s["by_tier"].items():
        t_total = sum(counts.values())
        lines.append(
            f"| `{t_key}` | {t_total} | {counts['PASS']} | {counts['PASS_WITH_WARNINGS']} | "
            f"{counts['EXPECTED_UNSUPPORTED']} | {counts['FAIL']} | {counts['PANIC']} |"
        )

    lines.extend(["", "## Breakdown by W3C Category", "", "| Category | Total | PASS | PASS_WITH_WARNINGS | EXPECTED_UNSUPPORTED | FAIL | PANIC |", "| :--- | ---: | ---: | ---: | ---: | ---: | ---: |"])
    for cat, counts in s["by_category"].items():
        cat_total = sum(counts.values())
        lines.append(
            f"| `{cat}` | {cat_total} | {counts['PASS']} | {counts['PASS_WITH_WARNINGS']} | "
            f"{counts['EXPECTED_UNSUPPORTED']} | {counts['FAIL']} | {counts['PANIC']} |"
        )

    lines.extend(["", "## PANICs (P0 Blockers)", ""])
    if s["panics"]:
        lines.extend(["| Case ID | Corpus | Category | Tier | Exit | Excerpt |", "| :--- | :--- | :--- | :---: | ---: | :--- |"])
        for p in s["panics"]:
            excerpt = p["error_excerpt"].replace("|", "\\|")
            lines.append(
                f"| `{p['id']}` | `{p['corpus']}` | `{p['category']}` | {p['expected_tier']} | {p['exit_code']} | `{excerpt}` |"
            )
    else:
        lines.append("None (0 panics across all tested corpus cases).")

    lines.extend(["", "## Top FAIL Reasons", ""])
    if s["top_fail_reasons"]:
        lines.extend(["| Count | Error Excerpt |", "| ---: | :--- |"])
        for item in s["top_fail_reasons"]:
            reason = item["reason"].replace("|", "\\|")
            lines.append(f"| {item['count']} | `{reason}` |")
    else:
        lines.append("None.")

    lines.extend(["", "## Top 10 Warning Codes", ""])
    if s["top_warnings"]:
        lines.extend(["| Warning Code | Cases |", "| :--- | ---: |"])
        for item in s["top_warnings"]:
            lines.append(f"| `{item['code']}` | {item['count']} |")
    else:
        lines.append("None emitted (structured warnings are planned for M1–M3).")

    lines.extend(["", "## Slowest 10 Conversions", "", "| Case ID | Category | Status | Duration (ms) | Input (B) | Output (B) |", "| :--- | :--- | :--- | ---: | ---: | ---: |"])
    for item in s["slowest_cases"]:
        lines.append(
            f"| `{item['id']}` | `{item['category']}` | `{item['status']}` | "
            f"{item['duration_ms']:.1f} | {item['input_bytes']} | {item['output_bytes']} |"
        )

    lines.append("")
    return "\n".join(lines)


def diff_reports(report: dict[str, Any], baseline: dict[str, Any]) -> dict[str, Any]:
    """Compare report against baseline and return structured regressions & improvements."""
    base_cases: dict[str, dict[str, Any]] = baseline.get("cases", {})
    regressions: list[dict[str, Any]] = []
    improvements: list[dict[str, Any]] = []
    new_cases: list[dict[str, Any]] = []

    for r in report.get("results", []):
        cid = r["id"]
        cur_status = r["status"]
        cur_warns = set(r.get("warning_codes", []))
        if cid not in base_cases:
            new_cases.append({"id": cid, "status": cur_status})
            if cur_status in ("PANIC", "FAIL"):
                regressions.append(
                    {
                        "id": cid,
                        "kind": f"NEW_{cur_status}",
                        "from": None,
                        "to": cur_status,
                        "new_warnings": sorted(cur_warns),
                    }
                )
            continue

        prev = base_cases[cid]
        prev_status = prev["status"]
        prev_warns = set(prev.get("warning_codes", []))
        added_warns = sorted(cur_warns - prev_warns)

        is_regression = False
        kind = ""
        if cur_status == "PANIC" and prev_status != "PANIC":
            is_regression, kind = True, "NEW_PANIC"
        elif cur_status == "FAIL" and prev_status not in ("FAIL", "PANIC"):
            is_regression, kind = True, "NEW_FAIL"
        elif prev_status == "PASS" and cur_status != "PASS":
            is_regression, kind = True, "PASS_DEGRADED"
        elif prev_status == "PASS_WITH_WARNINGS" and cur_status == "PASS_WITH_WARNINGS" and added_warns:
            is_regression, kind = True, "NEW_WARNING_CODE"

        if is_regression:
            regressions.append(
                {
                    "id": cid,
                    "kind": kind,
                    "from": prev_status,
                    "to": cur_status,
                    "new_warnings": added_warns,
                }
            )
        elif (prev_status in ("PANIC", "FAIL") and cur_status not in ("PANIC", "FAIL")) or (
            prev_status == "PASS_WITH_WARNINGS" and cur_status == "PASS"
        ):
            improvements.append({"id": cid, "from": prev_status, "to": cur_status})

    return {
        "regressions": regressions,
        "improvements": improvements,
        "new_cases": new_cases,
        "ok": len(regressions) == 0,
    }


def cmd_run(
    *,
    manifest_path: Path,
    cache_dir: Path,
    kfx_conv: Path,
    report_path: Path,
    scorecard_path: Path | None = None,
    save_baseline_path: Path | None = None,
    baseline_path: Path | None = None,
    include_standard_ebooks: bool = False,
    timeout: int = DEFAULT_TIMEOUT_SECS,
    use_epubcheck: bool = False,
    no_fail_on_baseline: bool = False,
    progress_cb: Callable[[str], None] | None = None,
) -> tuple[dict[str, Any], int]:
    if not kfx_conv.is_file():
        raise CorpusError(f"kfx-conv binary not found: {kfx_conv}")
    manifest = load_manifest(manifest_path)
    manifest_sha256 = sha256_file(manifest_path)
    packed_root = cache_dir / "packed"
    epubcheck_bin = shutil.which("epubcheck") if use_epubcheck else None

    results: list[dict[str, Any]] = []
    with tempfile.TemporaryDirectory(prefix="kfx-corpus-run-") as tmp_root:
        tmp_dir = Path(tmp_root)
        for corpus in selected_corpora(manifest, include_standard_ebooks):
            cid = corpus["id"]
            corpus_packed = packed_root / cid
            if not corpus_packed.is_dir():
                raise CorpusError(
                    f"Packed corpus directory missing for {cid}: {corpus_packed}. Run 'fetch' first."
                )
            epubs = sorted(p for p in corpus_packed.glob("*.epub") if p.is_file())
            if not epubs:
                raise CorpusError(f"No packed .epub files found in {corpus_packed}")
            overrides = corpus.get("tier_overrides", {})
            item_tiers = {
                item["id"]: item.get("expected_tier", 1)
                for item in corpus.get("items", [])
            }
            for epub_path in epubs:
                case_name = epub_path.stem
                case_id = f"{cid}/{case_name}"
                category, expected_tier = categorize_case(cid, case_name, overrides)
                if case_name in item_tiers:
                    expected_tier = item_tiers[case_name]
                res = run_single_case(
                    kfx_conv=kfx_conv,
                    epub_path=epub_path,
                    case_id=case_id,
                    corpus_id=cid,
                    category=category,
                    expected_tier=expected_tier,
                    tmp_dir=tmp_dir,
                    timeout=timeout,
                    epubcheck_bin=epubcheck_bin,
                )
                results.append(res)
                if progress_cb:
                    progress_cb(f"{res['status']:20s} {case_id} ({res['duration_ms']:.1f}ms)")

    report = {
        "schema_version": SCHEMA_VERSION,
        "generated_at": dt.datetime.now(dt.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "kfx_conv_version": get_kfx_conv_version(kfx_conv),
        "manifest_sha256": manifest_sha256,
        "summary": summarize_results(results),
        "results": results,
    }

    report_path.parent.mkdir(parents=True, exist_ok=True)
    report_path.write_text(json.dumps(report, indent=2, sort_keys=False) + "\n", encoding="utf-8")

    baseline_data: dict[str, Any] | None = None
    if baseline_path and baseline_path.is_file():
        baseline_data = json.loads(baseline_path.read_text(encoding="utf-8"))

    if scorecard_path is not None:
        scorecard_path.parent.mkdir(parents=True, exist_ok=True)
        scorecard_path.write_text(
            render_scorecard_markdown(report, baseline=baseline_data),
            encoding="utf-8",
        )

    if save_baseline_path is not None:
        save_baseline_path.parent.mkdir(parents=True, exist_ok=True)
        save_baseline_path.write_text(
            json.dumps(build_baseline(report), indent=2, sort_keys=True) + "\n",
            encoding="utf-8",
        )

    s = report["summary"]["by_status"]
    exit_code = 0
    if not no_fail_on_baseline and save_baseline_path is None:
        if s.get("PANIC", 0) > 0 or s.get("FAIL", 0) > 0:
            exit_code = 1
    return report, exit_code


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="EPUB 3.3 standard conformance corpus harness for kfx-converter"
    )
    sub = parser.add_subparsers(dest="command", required=True)

    p_fetch = sub.add_parser("fetch", help="Download, verify, extract, and pack pinned corpora")
    p_fetch.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST_PATH)
    p_fetch.add_argument("--cache-dir", type=Path, default=DEFAULT_CACHE_DIR)
    p_fetch.add_argument("--include-standard-ebooks", action="store_true")

    p_run = sub.add_parser("run", help="Run kfx-conv over packed corpus EPUBs")
    p_run.add_argument("--manifest", type=Path, default=DEFAULT_MANIFEST_PATH)
    p_run.add_argument("--cache-dir", type=Path, default=DEFAULT_CACHE_DIR)
    p_run.add_argument("--kfx-conv", type=Path, required=True)
    p_run.add_argument("--report", type=Path, default=DEFAULT_REPORT_PATH)
    p_run.add_argument("--scorecard", type=Path, default=None)
    p_run.add_argument("--save-baseline", type=Path, default=None)
    p_run.add_argument("--baseline", type=Path, default=None)
    p_run.add_argument("--timeout", type=int, default=DEFAULT_TIMEOUT_SECS)
    p_run.add_argument("--epubcheck", action="store_true")
    p_run.add_argument("--include-standard-ebooks", action="store_true")
    p_run.add_argument(
        "--no-fail-on-baseline",
        action="store_true",
        help="Exit 0 even when FAIL/PANIC entries are present (for baseline capture / CI diff step).",
    )

    p_diff = sub.add_parser("diff", help="Compare report JSON against baseline JSON")
    p_diff.add_argument("--report", type=Path, required=True)
    p_diff.add_argument("--baseline", type=Path, required=True)

    return parser


def main(argv: list[str] | None = None) -> int:
    args = build_parser().parse_args(argv)
    try:
        if args.command == "fetch":
            cmd_fetch(
                args.manifest,
                args.cache_dir,
                include_standard_ebooks=args.include_standard_ebooks,
            )
            return 0
        if args.command == "run":
            report, code = cmd_run(
                manifest_path=args.manifest,
                cache_dir=args.cache_dir,
                kfx_conv=args.kfx_conv,
                report_path=args.report,
                scorecard_path=args.scorecard,
                save_baseline_path=args.save_baseline,
                baseline_path=args.baseline,
                include_standard_ebooks=args.include_standard_ebooks,
                timeout=args.timeout,
                use_epubcheck=args.epubcheck,
                no_fail_on_baseline=args.no_fail_on_baseline,
                progress_cb=print,
            )
            s = report["summary"]["by_status"]
            print(
                f"\n[summary] total={report['summary']['total']} "
                f"PASS={s['PASS']} WARN={s['PASS_WITH_WARNINGS']} "
                f"UNSUPPORTED={s['EXPECTED_UNSUPPORTED']} FAIL={s['FAIL']} PANIC={s['PANIC']}"
            )
            return code
        if args.command == "diff":
            report = json.loads(args.report.read_text(encoding="utf-8"))
            baseline = json.loads(args.baseline.read_text(encoding="utf-8"))
            delta = diff_reports(report, baseline)
            print(
                f"[diff] regressions={len(delta['regressions'])} "
                f"improvements={len(delta['improvements'])} new_cases={len(delta['new_cases'])}"
            )
            for reg in delta["regressions"]:
                print(
                    f"  REGRESSION [{reg['kind']}] {reg['id']}: "
                    f"{reg['from']} -> {reg['to']}"
                    + (f" (+warnings: {', '.join(reg['new_warnings'])})" if reg["new_warnings"] else "")
                )
            for imp in delta["improvements"]:
                print(f"  IMPROVEMENT {imp['id']}: {imp['from']} -> {imp['to']}")
            return 0 if delta["ok"] else 1
    except CorpusError as exc:
        print(f"[ERROR] {exc}", file=sys.stderr)
        return 1
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
