#!/usr/bin/env python3
"""Pure Python 3 stdlib builder & validator for the kfx-converter WASM browser demo."""

from __future__ import annotations

import argparse
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
WEB_DIR = REPO_ROOT / "web"
DEFAULT_OUT_DIR = REPO_ROOT / "dist" / "web"
DEFAULT_WASM_PATH = (
    REPO_ROOT
    / "target"
    / "wasm32-unknown-unknown"
    / "wasm-release"
    / "kfx_converter_wasm.wasm"
)
WASM_MAGIC = b"\x00asm\x01\x00\x00\x00"
REQUIRED_NON_EMPTY_FILES = (
    "index.html",
    "style.css",
    "app.js",
    "kfx-wasm.js",
    "kfx-worker.js",
    "sample-epub.js",
    "kfx_converter_wasm.wasm",
)
OPTIONAL_WEB_FILES = ("README.md",)
GOATCOUNTER_CODE_RE = re.compile(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
GOATCOUNTER_SCRIPT_HOST = "https://gc.zgo.at"
GOATCOUNTER_CSP_REPLACEMENTS = (
    (
        "script-src 'self' 'wasm-unsafe-eval'",
        f"script-src 'self' 'wasm-unsafe-eval' {GOATCOUNTER_SCRIPT_HOST}",
        "script-src",
    ),
)
GOATCOUNTER_PRIVACY_NOTE = (
    "<p><strong>Privacy &amp; Analytics:</strong> Cookie-free, anonymous pageview "
    "and conversion counts are collected via GoatCounter. File names, book metadata, "
    "and file contents never leave your browser.</p>"
)


def _validate_goatcounter_code(code: str) -> str:
    if not code:
        return ""
    if not GOATCOUNTER_CODE_RE.fullmatch(code):
        raise ValueError(
            "Invalid GOATCOUNTER_CODE: must match "
            r"^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$"
        )
    return code


def _goatcounter_csp_pairs(code: str) -> list[tuple[str, str, str]]:
    origin = f"https://{code}.goatcounter.com"
    return [
        *GOATCOUNTER_CSP_REPLACEMENTS,
        (
            "img-src 'self' data: blob:",
            f"img-src 'self' data: blob: {origin}",
            "img-src",
        ),
        (
            "connect-src 'self'",
            f"connect-src 'self' {origin}",
            "connect-src",
        ),
    ]


def _replace_unique_anchor(html: str, anchor: str, replacement: str, label: str) -> str:
    count = html.count(anchor)
    if count != 1:
        raise RuntimeError(
            f"GoatCounter injection failed: expected exactly 1 {label} anchor "
            f"({anchor!r}), found {count}"
        )
    return html.replace(anchor, replacement, 1)


def _inject_goatcounter(html: str, code: str) -> str:
    code = _validate_goatcounter_code(code)
    if not code:
        return html

    updated = html
    for old, new, label in _goatcounter_csp_pairs(code):
        updated = _replace_unique_anchor(updated, old, new, label)

    updated = _replace_unique_anchor(
        updated,
        "</footer>",
        f"{GOATCOUNTER_PRIVACY_NOTE}\n</footer>",
        "</footer>",
    )
    script_tag = (
        f'<script data-goatcounter="https://{code}.goatcounter.com/count" '
        f'async src="{GOATCOUNTER_SCRIPT_HOST}/count.js"></script>'
    )
    updated = _replace_unique_anchor(
        updated,
        "</body>",
        f"{script_tag}\n</body>",
        "</body>",
    )
    return updated


def _build_wasm() -> None:
    # Note: `zip 9.8.2` unconditionally enables `getrandom/wasm_js` on wasm32 targets.
    # Passing `--cfg getrandom_backend="custom"` hits an upstream bug in `getrandom 0.4.3`
    # (`error.rs` references `Error::WEB_CRYPTO`, which is omitted under the custom backend).
    # Read-only EPUB parsing never invokes RNG at runtime, so we build with the default target flags.
    cmd = [
        "cargo",
        "build",
        "--locked",
        "--profile",
        "wasm-release",
        "--target",
        "wasm32-unknown-unknown",
        "-p",
        "kfx-converter-wasm",
    ]
    print(f"Running: {' '.join(cmd)}")
    result = subprocess.run(cmd, cwd=REPO_ROOT, check=False)
    if result.returncode != 0:
        raise RuntimeError(f"cargo build failed with exit code {result.returncode}")


def _try_wasm_opt(wasm_out: Path) -> None:
    wasm_opt = shutil.which("wasm-opt")
    if wasm_opt is None:
        print("Note: wasm-opt not found on PATH; keeping wasm-release binary untouched.")
        return

    fd, tmp_name = tempfile.mkstemp(
        dir=wasm_out.parent, prefix=".kfx_opt_", suffix=".wasm"
    )
    os.close(fd)
    tmp_path = Path(tmp_name)
    try:
        orig_size = wasm_out.stat().st_size
        cmd = [
            wasm_opt,
            "-Oz",
            "--enable-bulk-memory",
            "--enable-nontrapping-float-to-int",
            "--enable-sign-ext",
            "--enable-mutable-globals",
            "--enable-reference-types",
            "--enable-multivalue",
            str(wasm_out),
            "-o",
            str(tmp_path),
        ]
        print(f"Running: {' '.join(cmd)}")
        result = subprocess.run(cmd, check=False, capture_output=True, text=True)
        if result.returncode != 0:
            detail = (result.stderr or result.stdout).strip()
            suffix = f" ({detail})" if detail else ""
            print(
                f"Note: wasm-opt failed with exit code {result.returncode}{suffix}; "
                "keeping wasm-release binary untouched."
            )
            return

        with tmp_path.open("rb") as fh:
            header = fh.read(len(WASM_MAGIC))
        if header != WASM_MAGIC:
            print(
                f"Note: wasm-opt output has invalid WASM magic header ({header!r}); "
                "keeping wasm-release binary untouched."
            )
            return

        opt_size = tmp_path.stat().st_size
        if opt_size >= orig_size:
            print(
                f"Note: wasm-opt output ({opt_size:,} bytes) is not smaller than "
                f"wasm-release ({orig_size:,} bytes); keeping wasm-release binary untouched."
            )
            return

        os.chmod(tmp_path, (wasm_out.stat().st_mode & 0o777) or 0o644)
        os.replace(tmp_path, wasm_out)
        saved = orig_size - opt_size
        pct = (saved / orig_size) * 100.0 if orig_size else 0.0
        print(
            f"wasm-opt OK: {orig_size:,} -> {opt_size:,} bytes "
            f"(saved {saved:,} bytes / {pct:.1f}%)"
        )
    except OSError as exc:
        print(
            f"Note: wasm-opt execution failed ({exc}); "
            "keeping wasm-release binary untouched."
        )
    finally:
        tmp_path.unlink(missing_ok=True)


def _stage_output(out_dir: Path, wasm_path: Path, goatcounter_code: str = "") -> None:
    code = _validate_goatcounter_code(goatcounter_code)
    if not wasm_path.is_file():
        raise FileNotFoundError(f"Compiled WASM binary not found: {wasm_path}")

    out_dir.mkdir(parents=True, exist_ok=True)
    for name in (
        "index.html",
        "style.css",
        "app.js",
        "kfx-wasm.js",
        "kfx-worker.js",
        "sample-epub.js",
    ):
        src = WEB_DIR / name
        if not src.is_file():
            raise FileNotFoundError(f"Missing required web asset: {src}")
        if name == "index.html" and code:
            html = src.read_text(encoding="utf-8")
            (out_dir / name).write_text(
                _inject_goatcounter(html, code), encoding="utf-8"
            )
        else:
            shutil.copy2(src, out_dir / name)

    for name in OPTIONAL_WEB_FILES:
        src = WEB_DIR / name
        if src.is_file():
            shutil.copy2(src, out_dir / name)

    shutil.copy2(wasm_path, out_dir / "kfx_converter_wasm.wasm")
    (out_dir / ".nojekyll").write_bytes(b"")


def _validate_output(out_dir: Path, goatcounter_code: str = "") -> None:
    code = _validate_goatcounter_code(goatcounter_code)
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

    index_html = (out_dir / "index.html").read_text(encoding="utf-8")
    if code:
        expected_tokens = [
            f"https://{code}.goatcounter.com/count",
            f"{GOATCOUNTER_SCRIPT_HOST}/count.js",
            *(new for _, new, _ in _goatcounter_csp_pairs(code)),
        ]
        for token in expected_tokens:
            if token not in index_html:
                raise RuntimeError(
                    f"Validation failed: staged index.html missing expected GoatCounter token {token!r}"
                )
    else:
        for forbidden in ("goatcounter.com", "gc.zgo.at"):
            if forbidden in index_html:
                raise RuntimeError(
                    f"Validation failed: unexpected analytics reference {forbidden!r} in staged index.html"
                )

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
        "--no-wasm-opt",
        action="store_true",
        help="Skip optional wasm-opt -Oz post-processing even if wasm-opt is installed.",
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
    parser.add_argument(
        "--goatcounter-code",
        default=os.environ.get("GOATCOUNTER_CODE", "").strip(),
        help="Optional GoatCounter site code to inject into staged index.html.",
    )
    args = parser.parse_args(argv)

    try:
        goatcounter_code = _validate_goatcounter_code(args.goatcounter_code)
        if not args.skip_cargo:
            _build_wasm()
        _stage_output(args.out_dir, args.wasm_path, goatcounter_code=goatcounter_code)
        if not args.no_wasm_opt:
            _try_wasm_opt(args.out_dir / "kfx_converter_wasm.wasm")
        if args.validate:
            _validate_output(args.out_dir, goatcounter_code=goatcounter_code)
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
