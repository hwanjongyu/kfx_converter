#!/usr/bin/env python3
"""Pure Python 3 stdlib builder & validator for the kfx-converter WASM browser demo."""

from __future__ import annotations

import argparse
import shutil
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
WEB_DIR = REPO_ROOT / "web"
DEFAULT_OUT_DIR = REPO_ROOT / "dist" / "web"
DEFAULT_WASM_PATH = (
    REPO_ROOT
    / "target"
    / "wasm32-unknown-unknown"
    / "release"
    / "kfx_converter_wasm.wasm"
)
WASM_MAGIC = b"\x00asm\x01\x00\x00\x00"
REQUIRED_NON_EMPTY_FILES = (
    "index.html",
    "style.css",
    "app.js",
    "kfx-wasm.js",
    "kfx_converter_wasm.wasm",
)
OPTIONAL_WEB_FILES = ("README.md",)


def _build_wasm() -> None:
    # Note: `zip 9.8.2` unconditionally enables `getrandom/wasm_js` on wasm32 targets.
    # Passing `--cfg getrandom_backend="custom"` hits an upstream bug in `getrandom 0.4.3`
    # (`error.rs` references `Error::WEB_CRYPTO`, which is omitted under the custom backend).
    # Read-only EPUB parsing never invokes RNG at runtime, so we build with the default target flags.
    cmd = [
        "cargo",
        "build",
        "--locked",
        "--release",
        "--target",
        "wasm32-unknown-unknown",
        "-p",
        "kfx-converter-wasm",
    ]
    print(f"Running: {' '.join(cmd)}")
    result = subprocess.run(cmd, cwd=REPO_ROOT, check=False)
    if result.returncode != 0:
        raise RuntimeError(f"cargo build failed with exit code {result.returncode}")


def _stage_output(out_dir: Path, wasm_path: Path) -> None:
    if not wasm_path.is_file():
        raise FileNotFoundError(f"Compiled WASM binary not found: {wasm_path}")

    out_dir.mkdir(parents=True, exist_ok=True)
    for name in ("index.html", "style.css", "app.js", "kfx-wasm.js"):
        src = WEB_DIR / name
        if not src.is_file():
            raise FileNotFoundError(f"Missing required web asset: {src}")
        shutil.copy2(src, out_dir / name)

    for name in OPTIONAL_WEB_FILES:
        src = WEB_DIR / name
        if src.is_file():
            shutil.copy2(src, out_dir / name)

    shutil.copy2(wasm_path, out_dir / "kfx_converter_wasm.wasm")
    (out_dir / ".nojekyll").write_bytes(b"")


def _validate_output(out_dir: Path) -> None:
    for name in REQUIRED_NON_EMPTY_FILES:
        path = out_dir / name
        if not path.is_file():
            raise RuntimeError(f"Validation failed: missing required file {path}")
        size = path.stat().st_size
        if size == 0:
            raise RuntimeError(f"Validation failed: required file is empty: {path}")

    nojekyll = out_dir / ".nojekyll"
    if not nojekyll.is_file():
        raise RuntimeError(f"Validation failed: missing {nojekyll}")

    wasm_out = out_dir / "kfx_converter_wasm.wasm"
    with wasm_out.open("rb") as fh:
        header = fh.read(len(WASM_MAGIC))
    if header != WASM_MAGIC:
        raise RuntimeError(
            f"Validation failed: invalid WASM magic header in {wasm_out}: {header!r}"
        )

    wasm_size = wasm_out.stat().st_size
    print(
        f"Validation OK: {out_dir} staged ({wasm_size:,} bytes / {wasm_size / 1024:.1f} KiB wasm)"
    )


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(
        description="Build and validate the kfx-converter WASM browser demo."
    )
    parser.add_argument(
        "--out-dir",
        type=Path,
        default=DEFAULT_OUT_DIR,
        help=f"Output directory to stage static site (default: {DEFAULT_OUT_DIR})",
    )
    parser.add_argument(
        "--skip-cargo",
        action="store_true",
        help="Skip cargo build and reuse --wasm-path.",
    )
    parser.add_argument(
        "--wasm-path",
        type=Path,
        default=DEFAULT_WASM_PATH,
        help=f"Path to compiled kfx_converter_wasm.wasm (default: {DEFAULT_WASM_PATH})",
    )
    parser.add_argument(
        "--validate",
        action="store_true",
        help="Validate staged web files and WASM binary header.",
    )
    args = parser.parse_args(argv)

    try:
        if not args.skip_cargo:
            _build_wasm()
        _stage_output(args.out_dir, args.wasm_path)
        if args.validate:
            _validate_output(args.out_dir)
        else:
            wasm_size = (args.out_dir / "kfx_converter_wasm.wasm").stat().st_size
            print(
                f"Staged WASM demo in {args.out_dir} ({wasm_size:,} bytes / {wasm_size / 1024:.1f} KiB wasm)"
            )
    except Exception as exc:
        print(f"[ERROR] {exc}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
