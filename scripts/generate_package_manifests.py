#!/usr/bin/env python3
"""Generate and validate Homebrew, Scoop, and WinGet manifests from release checksums.

Pure Python 3 (>=3.11) standard-library implementation. PyYAML is used
opportunistically inside --validate when installed, but is never required.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Any

DEFAULT_REPO = "hwanjongyu/kfx_converter"
ARCHIVE_PREFIX = "kfx-converter"
DESCRIPTION = "High-performance native EPUB to Amazon KFX converter written in Rust"
LICENSE = "MIT"
PACKAGE_DISPLAY_NAME = "KFX Converter"
WINGET_SCHEMA_VERSION = "1.6.0"
WINGET_TAGS = ("epub", "kfx", "kindle", "ebook", "converter", "word-wise")

REQUIRED_TARGETS: dict[str, str] = {
    "aarch64-apple-darwin": "tar.gz",
    "x86_64-unknown-linux-gnu": "tar.gz",
    "x86_64-pc-windows-msvc": "zip",
}

OPTIONAL_TARGETS: dict[str, str] = {
    "x86_64-apple-darwin": "tar.gz",
    "aarch64-unknown-linux-gnu": "tar.gz",
}

SEMVER_RE = re.compile(r"\d+\.\d+\.\d+(?:[-.][0-9A-Za-z.]+)?")
REPO_RE = re.compile(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+")
CHECKSUM_LINE_RE = re.compile(r"([0-9a-fA-F]{64}) [ *](.+)")
LOWER_HEX64_RE = re.compile(r"[0-9a-f]{64}")
UPPER_HEX64_RE = re.compile(r"[0-9A-F]{64}")
ASCII_ALNUM_RE = re.compile(r"[a-z0-9]")
RUBY_OPEN_RE = re.compile(
    r"^(?:class\s+\S+|def\s+\S+|on_macos\s+do|on_linux\s+do|on_arm\s+do|on_intel\s+do|test\s+do)\b"
)
RUBY_END_RE = re.compile(r"^end\b")
RUBY_SHA256_RE = re.compile(r'sha256\s+"([^"]*)"')


class ManifestError(ValueError):
    """Raised when input arguments, checksums, or generated manifests are invalid."""


def archive_filename(target: str, ext: str) -> str:
    """Return the canonical release archive filename for a target triple."""
    return f"{ARCHIVE_PREFIX}-{target}.{ext}"


def download_url(repo: str, version: str, target: str, ext: str) -> str:
    """Return the GitHub Release asset download URL."""
    filename = archive_filename(target, ext)
    return f"https://github.com/{repo}/releases/download/v{version}/{filename}"


def homepage_url(repo: str) -> str:
    """Return the repository homepage URL."""
    return f"https://github.com/{repo}"


def validate_version(version: str) -> str:
    """Validate bare semver without a leading 'v'."""
    if not version or not SEMVER_RE.fullmatch(version):
        raise ManifestError(
            f"Invalid --version {version!r}: expected bare semver X.Y.Z without leading 'v'"
        )
    if ".." in version:
        raise ManifestError(f"Invalid --version {version!r}: must not contain '..'")
    return version


def validate_repo(repo: str) -> tuple[str, str]:
    """Validate owner/repo slug and return (owner, repo_name)."""
    if not REPO_RE.fullmatch(repo):
        raise ManifestError(
            f"Invalid --repo {repo!r}: expected 'owner/repo' using [A-Za-z0-9_.-]"
        )
    owner, repo_name = repo.split("/", 1)
    if ".." in owner or ".." in repo_name or owner in (".", "..") or repo_name in (".", ".."):
        raise ManifestError(f"Invalid --repo {repo!r}: must not contain '..' segments")
    if not ASCII_ALNUM_RE.fullmatch(owner[0].lower()):
        raise ManifestError(
            f"Invalid --repo {repo!r}: owner must start with an ASCII alphanumeric character"
        )
    return owner, repo_name


def derive_winget_identity(repo: str) -> tuple[str, str, str, str]:
    """Return (first_letter, publisher, package_name, package_id) for WinGet."""
    owner, repo_name = validate_repo(repo)
    publisher = owner
    first_letter = publisher[0].lower()
    package_name = "".join(
        part[:1].upper() + part[1:] for part in re.split(r"[-_.]+", repo_name) if part
    )
    if not package_name:
        raise ManifestError(
            f"Invalid --repo {repo!r}: repository name yields an empty WinGet PackageName"
        )
    package_id = f"{publisher}.{package_name}"
    return first_letter, publisher, package_name, package_id


def _validate_filename(filename: str, line_no: int) -> None:
    if not filename or filename.strip() == "":
        raise ManifestError(f"checksums.txt line {line_no}: empty filename")
    if filename.startswith("-"):
        raise ManifestError(f"checksums.txt line {line_no}: filename must not start with '-': {filename!r}")
    if "\x00" in filename or "\r" in filename or "\n" in filename:
        raise ManifestError(f"checksums.txt line {line_no}: filename contains control characters")
    if "/" in filename or "\\" in filename:
        raise ManifestError(
            f"checksums.txt line {line_no}: filename must not contain path separators: {filename!r}"
        )
    if filename in (".", "..") or ".." in filename:
        raise ManifestError(
            f"checksums.txt line {line_no}: filename must not contain '..': {filename!r}"
        )


def parse_checksums(path: Path) -> dict[str, str]:
    """Parse a SHA-256 checksums file into {filename: lowercase_sha256}."""
    if not path.is_file():
        raise ManifestError(f"Checksums file does not exist or is not a file: {path}")
    try:
        raw = path.read_text(encoding="utf-8", errors="strict")
    except OSError as exc:
        raise ManifestError(f"Failed to read checksums file {path}: {exc}") from exc
    except UnicodeDecodeError as exc:
        raise ManifestError(f"Checksums file {path} is not valid UTF-8: {exc}") from exc

    entries: dict[str, str] = {}
    for line_no, line in enumerate(re.split(r"\r?\n", raw), start=1):
        if not line.strip():
            continue
        match = CHECKSUM_LINE_RE.fullmatch(line)
        if not match:
            raise ManifestError(
                f"checksums.txt line {line_no}: invalid SHA-256 entry format: {line!r}"
            )
        digest, filename = match.group(1).lower(), match.group(2)
        _validate_filename(filename, line_no)
        if filename in entries:
            raise ManifestError(
                f"checksums.txt line {line_no}: duplicate entry for {filename!r}"
            )
        entries[filename] = digest
    return entries


def resolve_target_checksums(entries: dict[str, str]) -> dict[str, str]:
    """Validate required targets exist and return {target: lowercase_sha256}."""
    resolved: dict[str, str] = {}
    missing: list[str] = []
    for target, ext in REQUIRED_TARGETS.items():
        filename = archive_filename(target, ext)
        if filename not in entries:
            missing.append(f"{target} ({filename})")
        else:
            resolved[target] = entries[filename]
    if missing:
        raise ManifestError(
            "Missing required target checksum(s): " + ", ".join(missing)
        )
    for target, ext in OPTIONAL_TARGETS.items():
        filename = archive_filename(target, ext)
        if filename in entries:
            resolved[target] = entries[filename]
    return resolved


def _escape_ruby_string(value: str) -> str:
    """Safely escape a value for interpolation inside a Ruby double-quoted string."""
    return (
        value.replace("\\", "\\\\")
        .replace('"', '\\"')
        .replace("#{", "\\#{")
    )


def render_homebrew_formula(version: str, repo: str, checksums: dict[str, str]) -> str:
    """Render the Homebrew Formula Ruby file for kfx-conv."""
    desc = _escape_ruby_string(DESCRIPTION)
    home = _escape_ruby_string(homepage_url(repo))
    ver = _escape_ruby_string(version)
    lic = _escape_ruby_string(LICENSE)

    lines = [
        "class KfxConverter < Formula",
        f'  desc "{desc}"',
        f'  homepage "{home}"',
        f'  version "{ver}"',
        f'  license "{lic}"',
        "",
        "  on_macos do",
        "    on_arm do",
        f'      url "{_escape_ruby_string(download_url(repo, version, "aarch64-apple-darwin", REQUIRED_TARGETS["aarch64-apple-darwin"]))}"',
        f'      sha256 "{checksums["aarch64-apple-darwin"].lower()}"',
        "    end",
    ]
    if "x86_64-apple-darwin" in checksums:
        lines.extend([
            "    on_intel do",
            f'      url "{_escape_ruby_string(download_url(repo, version, "x86_64-apple-darwin", OPTIONAL_TARGETS["x86_64-apple-darwin"]))}"',
            f'      sha256 "{checksums["x86_64-apple-darwin"].lower()}"',
            "    end",
        ])
    lines.extend([
        "  end",
        "",
        "  on_linux do",
        "    on_intel do",
        f'      url "{_escape_ruby_string(download_url(repo, version, "x86_64-unknown-linux-gnu", REQUIRED_TARGETS["x86_64-unknown-linux-gnu"]))}"',
        f'      sha256 "{checksums["x86_64-unknown-linux-gnu"].lower()}"',
        "    end",
    ])
    if "aarch64-unknown-linux-gnu" in checksums:
        lines.extend([
            "    on_arm do",
            f'      url "{_escape_ruby_string(download_url(repo, version, "aarch64-unknown-linux-gnu", OPTIONAL_TARGETS["aarch64-unknown-linux-gnu"]))}"',
            f'      sha256 "{checksums["aarch64-unknown-linux-gnu"].lower()}"',
            "    end",
        ])
    lines.extend([
        "  end",
        "",
        "  def install",
        '    bin.install "kfx-conv"',
        '    doc.install "README.md" if File.exist?("README.md")',
        "  end",
        "",
        "  test do",
        '    assert_match version.to_s, shell_output("#{bin}/kfx-conv --version")',
        "  end",
        "end",
        "",
    ])
    return "\n".join(lines)


def render_scoop_manifest(version: str, repo: str, checksums: dict[str, str]) -> str:
    """Render the Scoop bucket JSON manifest."""
    win_target = "x86_64-pc-windows-msvc"
    win_ext = REQUIRED_TARGETS[win_target]
    win_zip = archive_filename(win_target, win_ext)
    manifest: dict[str, Any] = {
        "version": version,
        "description": DESCRIPTION,
        "homepage": homepage_url(repo),
        "license": LICENSE,
        "architecture": {
            "64bit": {
                "url": download_url(repo, version, win_target, win_ext),
                "hash": checksums[win_target].lower(),
                "extract_dir": f"{ARCHIVE_PREFIX}-{win_target}",
            }
        },
        "bin": [
            "kfx-conv.exe",
            "kfx-studio.exe",
        ],
        "shortcuts": [
            [
                "kfx-studio.exe",
                "KFX Studio",
            ]
        ],
        "checkver": "github",
        "autoupdate": {
            "architecture": {
                "64bit": {
                    "url": (
                        f"https://github.com/{repo}/releases/download/"
                        f"v$version/{win_zip}"
                    )
                }
            },
            "hash": {
                "url": "$baseurl/checksums.txt",
                "find": rf"([0-9a-fA-F]{{64}})\s+{win_zip.replace('.', r'\.')}",
            },
        },
    }
    return json.dumps(manifest, indent=2) + "\n"


def render_winget_manifests(
    version: str, repo: str, checksums: dict[str, str]
) -> dict[str, str]:
    """Render the three WinGet v1.6.0 YAML manifests keyed by filename."""
    _, publisher, _, package_id = derive_winget_identity(repo)
    win_target = "x86_64-pc-windows-msvc"
    win_ext = REQUIRED_TARGETS[win_target]
    win_url = download_url(repo, version, win_target, win_ext)
    win_sha_upper = checksums[win_target].upper()
    home = homepage_url(repo)

    version_yaml = "\n".join([
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.{WINGET_SCHEMA_VERSION}.schema.json",
        f"PackageIdentifier: {package_id}",
        f"PackageVersion: {version}",
        "DefaultLocale: en-US",
        "ManifestType: version",
        f"ManifestVersion: {WINGET_SCHEMA_VERSION}",
        "",
    ])

    locale_lines = [
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.{WINGET_SCHEMA_VERSION}.schema.json",
        f"PackageIdentifier: {package_id}",
        f"PackageVersion: {version}",
        "PackageLocale: en-US",
        f"Publisher: {publisher}",
        f"PackageName: {PACKAGE_DISPLAY_NAME}",
        f"License: {LICENSE}",
        f"ShortDescription: {DESCRIPTION}",
        f"PackageUrl: {home}",
        "Tags:",
    ]
    locale_lines.extend(f"  - {tag}" for tag in WINGET_TAGS)
    locale_lines.extend([
        "ManifestType: defaultLocale",
        f"ManifestVersion: {WINGET_SCHEMA_VERSION}",
        "",
    ])
    locale_yaml = "\n".join(locale_lines)

    installer_yaml = "\n".join([
        f"# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.{WINGET_SCHEMA_VERSION}.schema.json",
        f"PackageIdentifier: {package_id}",
        f"PackageVersion: {version}",
        "InstallerType: zip",
        "NestedInstallerType: portable",
        "NestedInstallerFiles:",
        f"  - RelativeFilePath: '{ARCHIVE_PREFIX}-{win_target}\\kfx-conv.exe'",
        "    PortableCommandAlias: kfx-conv",
        f"  - RelativeFilePath: '{ARCHIVE_PREFIX}-{win_target}\\kfx-studio.exe'",
        "    PortableCommandAlias: kfx-studio",
        "Installers:",
        "  - Architecture: x64",
        f"    InstallerUrl: {win_url}",
        f"    InstallerSha256: {win_sha_upper}",
        "ManifestType: installer",
        f"ManifestVersion: {WINGET_SCHEMA_VERSION}",
        "",
    ])

    return {
        f"{package_id}.yaml": version_yaml,
        f"{package_id}.locale.en-US.yaml": locale_yaml,
        f"{package_id}.installer.yaml": installer_yaml,
    }


def _check_balanced_ruby_quotes(content: str) -> bool:
    """Return True if double-quoted strings in non-comment Ruby code are balanced."""
    in_string = False
    escaped = False
    for line in content.split("\n"):
        i = 0
        while i < len(line):
            ch = line[i]
            if in_string:
                if escaped:
                    escaped = False
                elif ch == "\\":
                    escaped = True
                elif ch == '"':
                    in_string = False
            else:
                if ch == "#":
                    break
                if ch == '"':
                    in_string = True
            i += 1
        if in_string and not escaped:
            return False
    return not in_string


def _validate_homebrew(formula_path: Path, version: str) -> None:
    if not formula_path.is_file():
        raise ManifestError(f"Missing Homebrew formula: {formula_path}")
    content = formula_path.read_text(encoding="utf-8", errors="strict")

    open_count = 0
    end_count = 0
    for raw_line in content.split("\n"):
        stripped = raw_line.strip()
        if not stripped or stripped.startswith("#"):
            continue
        if RUBY_OPEN_RE.match(stripped):
            open_count += 1
        elif RUBY_END_RE.match(stripped):
            end_count += 1
    if open_count == 0 or open_count != end_count:
        raise ManifestError(
            f"Homebrew formula has unbalanced blocks: {open_count} openers vs {end_count} 'end' statements"
        )
    if not _check_balanced_ruby_quotes(content):
        raise ManifestError("Homebrew formula has unbalanced double-quoted strings")

    required_tokens = [
        "class KfxConverter < Formula",
        f'license "{_escape_ruby_string(LICENSE)}"',
        'bin.install "kfx-conv"',
        'shell_output("#{bin}/kfx-conv --version")',
        f'version "{_escape_ruby_string(version)}"',
    ]
    for token in required_tokens:
        if token not in content:
            raise ManifestError(f"Homebrew formula missing required token: {token!r}")

    sha_matches = RUBY_SHA256_RE.findall(content)
    if not sha_matches:
        raise ManifestError("Homebrew formula contains no sha256 entries")
    for digest in sha_matches:
        if not LOWER_HEX64_RE.fullmatch(digest):
            raise ManifestError(
                f"Homebrew formula contains non-lowercase or invalid sha256: {digest!r}"
            )

    ruby_bin = shutil.which("ruby")
    if ruby_bin:
        proc = subprocess.run(
            [ruby_bin, "-c", str(formula_path.resolve())],
            check=False,
            capture_output=True,
            text=True,
        )
        if proc.returncode != 0:
            detail = (proc.stderr or proc.stdout).strip()
            raise ManifestError(f"ruby -c failed for {formula_path}: {detail}")


def _validate_scoop(scoop_path: Path, version: str) -> None:
    if not scoop_path.is_file():
        raise ManifestError(f"Missing Scoop manifest: {scoop_path}")
    try:
        data = json.loads(scoop_path.read_text(encoding="utf-8", errors="strict"))
    except json.JSONDecodeError as exc:
        raise ManifestError(f"Scoop manifest is not valid JSON: {exc}") from exc

    if not isinstance(data, dict):
        raise ManifestError("Scoop manifest root must be a JSON object")

    for key in ("version", "description", "homepage", "license", "architecture", "bin", "shortcuts", "checkver", "autoupdate"):
        if key not in data:
            raise ManifestError(f"Scoop manifest missing required key: {key!r}")

    if data["version"] != version:
        raise ManifestError(
            f"Scoop manifest version mismatch: {data['version']!r} != {version!r}"
        )

    try:
        arch64 = data["architecture"]["64bit"]
        for key in ("url", "hash", "extract_dir"):
            if key not in arch64:
                raise ManifestError(f"Scoop manifest missing architecture.64bit.{key}")
        digest = arch64["hash"]
    except (KeyError, TypeError) as exc:
        raise ManifestError(f"Scoop manifest has invalid architecture.64bit structure: {exc}") from exc

    if not isinstance(digest, str) or not LOWER_HEX64_RE.fullmatch(digest):
        raise ManifestError(
            f"Scoop manifest architecture.64bit.hash must be lowercase 64-hex: {digest!r}"
        )

    try:
        au = data["autoupdate"]
        if "url" not in au["architecture"]["64bit"]:
            raise ManifestError("Scoop manifest missing autoupdate.architecture.64bit.url")
        if "url" not in au["hash"]:
            raise ManifestError("Scoop manifest missing autoupdate.hash.url")
    except (KeyError, TypeError) as exc:
        raise ManifestError(f"Scoop manifest has invalid autoupdate structure: {exc}") from exc


def _validate_winget(winget_dir: Path, version: str, package_id: str) -> None:
    expected_files = [
        (
            winget_dir / f"{package_id}.yaml",
            "version",
            [
                f"PackageIdentifier: {package_id}",
                f"PackageVersion: {version}",
                "DefaultLocale: en-US",
                "ManifestType: version",
                f"ManifestVersion: {WINGET_SCHEMA_VERSION}",
            ],
        ),
        (
            winget_dir / f"{package_id}.locale.en-US.yaml",
            "defaultLocale",
            [
                f"PackageIdentifier: {package_id}",
                f"PackageVersion: {version}",
                "PackageLocale: en-US",
                "Publisher:",
                "PackageName:",
                f"License: {LICENSE}",
                "ShortDescription:",
                "PackageUrl:",
                "Tags:",
                "ManifestType: defaultLocale",
                f"ManifestVersion: {WINGET_SCHEMA_VERSION}",
            ],
        ),
        (
            winget_dir / f"{package_id}.installer.yaml",
            "installer",
            [
                f"PackageIdentifier: {package_id}",
                f"PackageVersion: {version}",
                "InstallerType: zip",
                "NestedInstallerType: portable",
                "NestedInstallerFiles:",
                "Installers:",
                "Architecture: x64",
                "InstallerUrl:",
                "InstallerSha256:",
                "ManifestType: installer",
                f"ManifestVersion: {WINGET_SCHEMA_VERSION}",
            ],
        ),
    ]

    try:
        import yaml  # type: ignore[import-not-found]
    except ImportError:
        yaml = None

    win_dir_name = f"{ARCHIVE_PREFIX}-x86_64-pc-windows-msvc"
    expected_nested = [
        (f"{win_dir_name}\\kfx-conv.exe", "kfx-conv"),
        (f"{win_dir_name}\\kfx-studio.exe", "kfx-studio"),
    ]

    for path, manifest_type, required_tokens in expected_files:
        if not path.is_file():
            raise ManifestError(f"Missing WinGet manifest: {path}")
        content = path.read_text(encoding="utf-8", errors="strict")
        lines = content.split("\n")
        expected_header = (
            f"# yaml-language-server: $schema=https://aka.ms/"
            f"winget-manifest.{manifest_type}.{WINGET_SCHEMA_VERSION}.schema.json"
        )
        if not lines or lines[0] != expected_header:
            raise ManifestError(
                f"WinGet manifest {path.name} has invalid schema header: "
                f"got {lines[0] if lines else ''!r}, expected {expected_header!r}"
            )
        for token in required_tokens:
            if token not in content:
                raise ManifestError(f"WinGet manifest {path.name} missing required token: {token!r}")

        if manifest_type == "installer":
            sha_match = re.search(r"^\s*InstallerSha256:\s*(\S+)\s*$", content, re.MULTILINE)
            if not sha_match or not UPPER_HEX64_RE.fullmatch(sha_match.group(1)):
                got = sha_match.group(1) if sha_match else None
                raise ManifestError(
                    f"WinGet InstallerSha256 must be strictly uppercase 64-hex, got {got!r}"
                )
            for rel_path, alias in expected_nested:
                if f"RelativeFilePath: '{rel_path}'" not in content:
                    raise ManifestError(
                        f"WinGet installer manifest missing RelativeFilePath '{rel_path}'"
                    )
                if f"PortableCommandAlias: {alias}" not in content:
                    raise ManifestError(
                        f"WinGet installer manifest missing PortableCommandAlias {alias}"
                    )

        if yaml is not None:
            try:
                parsed = yaml.safe_load(content)
            except Exception as exc:
                raise ManifestError(f"PyYAML failed to parse {path.name}: {exc}") from exc
            if not isinstance(parsed, dict):
                raise ManifestError(f"WinGet manifest {path.name} did not parse to a YAML mapping")
            if parsed.get("PackageVersion") != version:
                raise ManifestError(
                    f"WinGet {path.name} PackageVersion mismatch: {parsed.get('PackageVersion')!r} != {version!r}"
                )
            if parsed.get("ManifestVersion") != WINGET_SCHEMA_VERSION:
                raise ManifestError(
                    f"WinGet {path.name} ManifestVersion mismatch: "
                    f"{parsed.get('ManifestVersion')!r} != {WINGET_SCHEMA_VERSION!r}"
                )
            if parsed.get("ManifestType") != manifest_type:
                raise ManifestError(
                    f"WinGet {path.name} ManifestType mismatch: "
                    f"{parsed.get('ManifestType')!r} != {manifest_type!r}"
                )
            if manifest_type == "installer":
                installers = parsed.get("Installers")
                if not isinstance(installers, list) or not installers:
                    raise ManifestError("WinGet installer manifest has invalid Installers list")
                sha = installers[0].get("InstallerSha256")
                if not isinstance(sha, str) or not UPPER_HEX64_RE.fullmatch(sha):
                    raise ManifestError(
                        f"WinGet parsed InstallerSha256 must be strictly uppercase 64-hex, got {sha!r}"
                    )
                nested = parsed.get("NestedInstallerFiles")
                if not isinstance(nested, list):
                    raise ManifestError("WinGet NestedInstallerFiles must be a list")
                actual_pairs = {
                    (entry.get("RelativeFilePath"), entry.get("PortableCommandAlias"))
                    for entry in nested
                    if isinstance(entry, dict)
                }
                for pair in expected_nested:
                    if pair not in actual_pairs:
                        raise ManifestError(
                            f"WinGet parsed NestedInstallerFiles missing {pair!r}"
                        )


def validate_outputs(out_dir: Path, version: str, repo: str) -> None:
    """Run built-in validation on generated Homebrew, Scoop, and WinGet manifests."""
    first_letter, publisher, package_name, package_id = derive_winget_identity(repo)
    _validate_homebrew(out_dir / "homebrew" / "Formula" / "kfx-converter.rb", version)
    _validate_scoop(out_dir / "scoop" / "bucket" / "kfx-converter.json", version)
    _validate_winget(
        out_dir / "winget" / "manifests" / first_letter / publisher / package_name / version,
        version,
        package_id,
    )


def _write_utf8_lf(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="\n") as fh:
        fh.write(content)


def generate_manifests(
    version: str,
    repo: str,
    checksums_path: Path,
    out_dir: Path,
    validate: bool = False,
) -> list[Path]:
    """Generate all package-manager manifests and return the written file paths."""
    validate_version(version)
    first_letter, publisher, package_name, _ = derive_winget_identity(repo)
    entries = parse_checksums(checksums_path)
    target_checksums = resolve_target_checksums(entries)

    out_dir.mkdir(parents=True, exist_ok=True)
    written: list[Path] = []

    homebrew_path = out_dir / "homebrew" / "Formula" / "kfx-converter.rb"
    _write_utf8_lf(homebrew_path, render_homebrew_formula(version, repo, target_checksums))
    written.append(homebrew_path)

    scoop_path = out_dir / "scoop" / "bucket" / "kfx-converter.json"
    _write_utf8_lf(scoop_path, render_scoop_manifest(version, repo, target_checksums))
    written.append(scoop_path)

    winget_dir = out_dir / "winget" / "manifests" / first_letter / publisher / package_name / version
    for filename, content in render_winget_manifests(version, repo, target_checksums).items():
        path = winget_dir / filename
        _write_utf8_lf(path, content)
        written.append(path)

    if validate:
        validate_outputs(out_dir, version, repo)

    return written


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Generate Homebrew, Scoop, and WinGet package manifests from checksums.txt."
    )
    parser.add_argument(
        "--version",
        required=True,
        help="Bare semver version without leading 'v' (e.g. 0.1.4).",
    )
    parser.add_argument(
        "--repo",
        default=DEFAULT_REPO,
        help=f"GitHub repository slug owner/repo (default: {DEFAULT_REPO}).",
    )
    parser.add_argument(
        "--checksums",
        required=True,
        type=Path,
        help="Path to checksums.txt file.",
    )
    parser.add_argument(
        "--out-dir",
        required=True,
        type=Path,
        help="Output root directory for generated manifests.",
    )
    parser.add_argument(
        "--validate",
        action="store_true",
        help="Run built-in validation on generated manifests.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        written = generate_manifests(
            version=args.version,
            repo=args.repo,
            checksums_path=args.checksums,
            out_dir=args.out_dir,
            validate=args.validate,
        )
    except ManifestError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    for path in written:
        print(f"wrote {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
