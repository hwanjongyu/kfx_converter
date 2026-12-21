#!/usr/bin/env python3
"""Build and validate a deterministic, bytecode-free Calibre plugin ZIP.

Pure Python 3 (>=3.11) standard-library implementation. Never executes plugin code
during packaging or version-parity checks (uses AST literal inspection).
"""

from __future__ import annotations

import argparse
import ast
import os
import re
import sys
import tempfile
import tomllib
import zipfile
from pathlib import Path
from typing import Tuple

REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_CARGO_TOML = REPO_ROOT / "Cargo.toml"
DEFAULT_SOURCE_DIR = REPO_ROOT / "calibre-plugin"
DEFAULT_OUT = Path("kfx-converter-calibre-plugin.zip")

REQUIRED_ENTRIES = (
    "__init__.py",
    "plugin-import-name-kfx_converter_output.txt",
    "binary_manager.py",
    "config.py",
)

EXCLUDED_DIRS = frozenset({"__pycache__"})
EXCLUDED_FILENAMES = frozenset({".DS_Store", "Thumbs.db"})
EXCLUDED_SUFFIXES = (".pyc", ".pyo")

SEMVER_RE = re.compile(r"\d+\.\d+\.\d+(?:[-.][0-9A-Za-z.]+)?")
FIXED_DATE_TIME = (1980, 1, 1, 0, 0, 0)
REGULAR_FILE_ATTR = 0o100644 << 16


class PluginBuildError(ValueError):
    """Raised when version parity, packaging, or archive validation fails."""


def validate_version(version: str) -> str:
    if not version or not SEMVER_RE.fullmatch(version) or ".." in version:
        raise PluginBuildError(
            f"Invalid --version {version!r}: expected bare semver X.Y.Z without leading 'v'"
        )
    return version


def read_cargo_version(cargo_toml: Path = DEFAULT_CARGO_TOML) -> str:
    if not cargo_toml.is_file():
        raise PluginBuildError(f"Cargo.toml not found: {cargo_toml}")
    try:
        with cargo_toml.open("rb") as fh:
            data = tomllib.load(fh)
        version = data["package"]["version"]
    except (OSError, tomllib.TOMLDecodeError, KeyError, TypeError) as exc:
        raise PluginBuildError(f"Failed to read package version from {cargo_toml}: {exc}") from exc
    if not isinstance(version, str):
        raise PluginBuildError(f"Cargo.toml package.version must be a string, got {type(version).__name__}")
    return validate_version(version)


def extract_plugin_versions(init_py: Path) -> Tuple[Tuple[int, ...], str]:
    """Extract literal PLUGIN_VERSION tuple and PLUGIN_VERSION_STR via AST only."""
    if not init_py.is_file():
        raise PluginBuildError(f"Plugin __init__.py not found: {init_py}")
    try:
        source = init_py.read_text(encoding="utf-8", errors="strict")
        tree = ast.parse(source, filename=str(init_py))
    except (OSError, UnicodeDecodeError, SyntaxError) as exc:
        raise PluginBuildError(f"Failed to parse {init_py}: {exc}") from exc

    plugin_version = None
    plugin_version_str = None
    for node in tree.body:
        target_name = None
        value_node = None
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            target_name = node.targets[0].id
            value_node = node.value
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name) and node.value is not None:
            target_name = node.target.id
            value_node = node.value
        if target_name in ("PLUGIN_VERSION", "PLUGIN_VERSION_STR") and value_node is not None:
            try:
                value = ast.literal_eval(value_node)
            except (ValueError, TypeError) as exc:
                raise PluginBuildError(
                    f"{target_name} in {init_py} must be a literal constant"
                ) from exc
            if target_name == "PLUGIN_VERSION":
                plugin_version = value
            else:
                plugin_version_str = value

    if not (
        isinstance(plugin_version, tuple)
        and len(plugin_version) >= 3
        and all(isinstance(part, int) and not isinstance(part, bool) and part >= 0 for part in plugin_version)
    ):
        raise PluginBuildError(
            f"PLUGIN_VERSION in {init_py} must be a tuple of non-negative ints (got {plugin_version!r})"
        )
    if not isinstance(plugin_version_str, str):
        raise PluginBuildError(
            f"PLUGIN_VERSION_STR in {init_py} must be a string literal (got {plugin_version_str!r})"
        )
    return plugin_version, plugin_version_str


def verify_version_parity(
    target_version: str,
    cargo_version: str,
    plugin_version: Tuple[int, ...],
    plugin_version_str: str,
) -> None:
    if target_version != cargo_version:
        raise PluginBuildError(
            f"Requested version {target_version!r} does not match Cargo.toml version {cargo_version!r}"
        )
    if plugin_version_str != target_version:
        raise PluginBuildError(
            f"PLUGIN_VERSION_STR ({plugin_version_str!r}) does not match target version {target_version!r}"
        )
    numeric_prefix = target_version.split("-", 1)[0]
    tuple_str = ".".join(str(part) for part in plugin_version)
    if tuple_str != numeric_prefix:
        raise PluginBuildError(
            f"PLUGIN_VERSION ({plugin_version!r} -> {tuple_str!r}) does not match "
            f"numeric prefix of {target_version!r} ({numeric_prefix!r})"
        )


def collect_plugin_files(source_dir: Path) -> list[Tuple[str, Path]]:
    """Collect sorted (arcname_posix, absolute_path) entries excluding bytecode/junk."""
    if not source_dir.is_dir():
        raise PluginBuildError(f"Source directory does not exist: {source_dir}")
    entries: list[Tuple[str, Path]] = []
    for root, dirs, files in os.walk(source_dir, followlinks=False):
        dirs[:] = sorted(d for d in dirs if d not in EXCLUDED_DIRS)
        for filename in sorted(files):
            if filename in EXCLUDED_FILENAMES or filename.endswith(EXCLUDED_SUFFIXES):
                continue
            full_path = Path(root) / filename
            if full_path.is_symlink() or not full_path.is_file():
                raise PluginBuildError(f"Refusing non-regular or symlink file in plugin source: {full_path}")
            rel_posix = full_path.relative_to(source_dir).as_posix()
            entries.append((rel_posix, full_path))
    entries.sort(key=lambda pair: pair[0])
    return entries


def validate_plugin_zip(zip_path: Path) -> None:
    if not zip_path.is_file():
        raise PluginBuildError(f"Plugin archive does not exist: {zip_path}")
    try:
        zf = zipfile.ZipFile(zip_path, mode="r")
    except (zipfile.BadZipFile, OSError) as exc:
        raise PluginBuildError(f"Invalid plugin ZIP archive {zip_path}: {exc}") from exc

    with zf:
        names = zf.namelist()
        seen: set[str] = set()
        for info in zf.infolist():
            name = info.filename
            if name in seen:
                raise PluginBuildError(f"Duplicate entry in plugin ZIP: {name!r}")
            seen.add(name)

            if "\\" in name:
                raise PluginBuildError(f"Backslash in plugin ZIP entry name: {name!r}")
            if name.startswith("/"):
                raise PluginBuildError(f"Absolute path in plugin ZIP: {name!r}")
            parts = name.split("/")
            if any(part == ".." for part in parts):
                raise PluginBuildError(f"Path traversal in plugin ZIP entry: {name!r}")
            if any(part in EXCLUDED_DIRS for part in parts):
                raise PluginBuildError(f"Disallowed __pycache__ entry in plugin ZIP: {name!r}")
            basename = parts[-1]
            if basename in EXCLUDED_FILENAMES or basename.endswith(EXCLUDED_SUFFIXES):
                raise PluginBuildError(f"Disallowed bytecode/junk entry in plugin ZIP: {name!r}")

            if name.endswith(".py"):
                source_bytes = zf.read(info)
                try:
                    compile(source_bytes, name, "exec")
                except SyntaxError as exc:
                    raise PluginBuildError(
                        f"Python syntax error compiling {name!r} inside plugin ZIP: {exc}"
                    ) from exc

        for required in REQUIRED_ENTRIES:
            if required not in seen:
                raise PluginBuildError(f"Plugin ZIP missing required root entry: {required!r}")


def build_plugin_zip(
    source_dir: Path = DEFAULT_SOURCE_DIR,
    out_path: Path = DEFAULT_OUT,
    version: str | None = None,
    cargo_toml: Path = DEFAULT_CARGO_TOML,
    validate: bool = False,
) -> Path:
    cargo_version = read_cargo_version(cargo_toml)
    target_version = cargo_version if version is None else validate_version(version)
    plugin_version, plugin_version_str = extract_plugin_versions(source_dir / "__init__.py")
    verify_version_parity(target_version, cargo_version, plugin_version, plugin_version_str)

    entries = collect_plugin_files(source_dir)
    if not entries:
        raise PluginBuildError(f"No files found to package in {source_dir}")

    out_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="wb",
            dir=str(out_path.parent),
            prefix=".kfx-plugin-",
            delete=False,
        ) as tmp:
            tmp_path = tmp.name
        with zipfile.ZipFile(
            tmp_path, mode="w", compression=zipfile.ZIP_DEFLATED, compresslevel=9
        ) as zf:
            for arcname, full_path in entries:
                info = zipfile.ZipInfo(arcname, date_time=FIXED_DATE_TIME)
                info.compress_type = zipfile.ZIP_DEFLATED
                info.create_system = 3
                info.external_attr = REGULAR_FILE_ATTR
                zf.writestr(info, full_path.read_bytes(), compress_type=zipfile.ZIP_DEFLATED, compresslevel=9)
        os.replace(tmp_path, out_path)
        tmp_path = None
    finally:
        if tmp_path is not None:
            try:
                os.unlink(tmp_path)
            except OSError:
                pass

    if validate:
        validate_plugin_zip(out_path)

    return out_path


def build_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(
        description="Build a deterministic, bytecode-free Calibre plugin ZIP."
    )
    parser.add_argument(
        "--version",
        default=None,
        help="Expected bare semver version (defaults to Cargo.toml [package].version).",
    )
    parser.add_argument(
        "--source-dir",
        type=Path,
        default=DEFAULT_SOURCE_DIR,
        help="Plugin source directory (default: calibre-plugin).",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=DEFAULT_OUT,
        help="Output ZIP path (default: kfx-converter-calibre-plugin.zip).",
    )
    parser.add_argument(
        "--validate",
        action="store_true",
        help="Validate the built plugin ZIP archive.",
    )
    return parser


def main(argv: list[str] | None = None) -> int:
    parser = build_parser()
    args = parser.parse_args(argv)
    try:
        out_path = build_plugin_zip(
            source_dir=args.source_dir,
            out_path=args.out,
            version=args.version,
            validate=args.validate,
        )
    except PluginBuildError as exc:
        print(f"error: {exc}", file=sys.stderr)
        return 1

    print(f"built {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
