"""Unit tests for scripts/build_wasm_demo.py GoatCounter analytics injection."""

from __future__ import annotations

import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parent.parent
SCRIPT_PATH = REPO_ROOT / "scripts" / "build_wasm_demo.py"
WEB_INDEX_PATH = REPO_ROOT / "web" / "index.html"
MINIMAL_WASM = b"\x00asm\x01\x00\x00\x00"


def _load_builder_module():
    spec = importlib.util.spec_from_file_location("build_wasm_demo", SCRIPT_PATH)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load builder script from {SCRIPT_PATH}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


builder = _load_builder_module()


def _write_fake_wasm(directory: Path) -> Path:
    wasm_path = directory / "kfx_converter_wasm.wasm"
    wasm_path.write_bytes(MINIMAL_WASM)
    return wasm_path


def _run_cli(
    *args: str,
    env_overrides: dict[str, str | None] | None = None,
) -> subprocess.CompletedProcess[str]:
    env = os.environ.copy()
    env.pop("GOATCOUNTER_CODE", None)
    if env_overrides:
        for key, value in env_overrides.items():
            if value is None:
                env.pop(key, None)
            else:
                env[key] = value
    return subprocess.run(
        [sys.executable, str(SCRIPT_PATH), *args],
        check=False,
        capture_output=True,
        text=True,
        env=env,
    )


class BuildWasmDemoGoatCounterTests(unittest.TestCase):
    def test_empty_goatcounter_code_copies_index_verbatim(self) -> None:
        source_bytes = WEB_INDEX_PATH.read_bytes()
        for env_val in (None, ""):
            with self.subTest(env_val=env_val), tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                wasm_path = _write_fake_wasm(tmp_path)
                out_dir = tmp_path / "out"

                result = _run_cli(
                    "--skip-cargo",
                    "--wasm-path",
                    str(wasm_path),
                    "--out-dir",
                    str(out_dir),
                    "--validate",
                    env_overrides={"GOATCOUNTER_CODE": env_val},
                )

                self.assertEqual(result.returncode, 0, msg=result.stderr)
                staged_bytes = (out_dir / "index.html").read_bytes()
                self.assertEqual(staged_bytes, source_bytes)
                staged_text = staged_bytes.decode("utf-8")
                self.assertNotIn("goatcounter.com", staged_text)
                self.assertNotIn("gc.zgo.at", staged_text)

    def test_valid_goatcounter_code_via_cli_and_env(self) -> None:
        code = "kfx-converter"
        source_bytes_before = WEB_INDEX_PATH.read_bytes()
        expected_script = (
            f'<script data-goatcounter="https://{code}.goatcounter.com/count" '
            'async src="https://gc.zgo.at/count.js"></script>'
        )
        expected_note = (
            "<p><strong>Privacy &amp; Analytics:</strong> Cookie-free, anonymous pageview "
            "and conversion counts are collected via GoatCounter. File names, book metadata, "
            "and file contents never leave your browser.</p>"
        )
        expected_csp_directives = (
            "script-src 'self' 'wasm-unsafe-eval' https://gc.zgo.at",
            f"img-src 'self' data: blob: https://{code}.goatcounter.com",
            f"connect-src 'self' https://{code}.goatcounter.com",
        )

        cases = (
            ("cli", ("--goatcounter-code", code), None),
            ("env", (), {"GOATCOUNTER_CODE": code}),
        )
        for mode, extra_args, env_overrides in cases:
            with self.subTest(mode=mode), tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                wasm_path = _write_fake_wasm(tmp_path)
                out_dir = tmp_path / "out"

                result = _run_cli(
                    "--skip-cargo",
                    "--wasm-path",
                    str(wasm_path),
                    "--out-dir",
                    str(out_dir),
                    "--validate",
                    *extra_args,
                    env_overrides=env_overrides,
                )

                self.assertEqual(result.returncode, 0, msg=result.stderr)
                staged_html = (out_dir / "index.html").read_text(encoding="utf-8")
                for directive in expected_csp_directives:
                    self.assertIn(directive, staged_html)
                self.assertIn(expected_script, staged_html)
                self.assertIn(expected_note, staged_html)
                self.assertLess(staged_html.index(expected_note), staged_html.index("</footer>"))
                self.assertLess(staged_html.index(expected_script), staged_html.index("</body>"))
                self.assertEqual(WEB_INDEX_PATH.read_bytes(), source_bytes_before)

    def test_invalid_goatcounter_codes_rejected(self) -> None:
        invalid_codes = (
            'foo" onclick="alert(1)',
            "../evil",
            "UPPER",
            "-bad",
            "bad-",
            "a.b",
            "a b",
            "a" + "x" * 64,
        )
        for bad_code in invalid_codes:
            for mode in ("cli", "env"):
                with self.subTest(bad_code=bad_code, mode=mode), tempfile.TemporaryDirectory() as tmp:
                    tmp_path = Path(tmp)
                    wasm_path = _write_fake_wasm(tmp_path)
                    out_dir = tmp_path / "out"

                    extra_args = (f"--goatcounter-code={bad_code}",) if mode == "cli" else ()
                    env_overrides = {"GOATCOUNTER_CODE": bad_code} if mode == "env" else None
                    result = _run_cli(
                        "--skip-cargo",
                        "--wasm-path",
                        str(wasm_path),
                        "--out-dir",
                        str(out_dir),
                        "--validate",
                        *extra_args,
                        env_overrides=env_overrides,
                    )

                    self.assertEqual(result.returncode, 1, msg=f"code={bad_code!r} mode={mode}")
                    self.assertIn("[ERROR]", result.stderr)
                    self.assertFalse((out_dir / "index.html").exists())

    def test_missing_or_duplicate_anchor_fails_fast(self) -> None:
        base_html = WEB_INDEX_PATH.read_text(encoding="utf-8")
        cases = (
            ("missing script-src", base_html.replace("script-src 'self' 'wasm-unsafe-eval'", "")),
            ("missing img-src", base_html.replace("img-src 'self' data: blob:", "")),
            ("missing connect-src", base_html.replace("connect-src 'self'", "")),
            ("missing footer", base_html.replace("</footer>", "")),
            ("missing body", base_html.replace("</body>", "")),
            ("duplicate footer", base_html.replace("</footer>", "</footer></footer>")),
        )
        for label, html in cases:
            with self.subTest(case=label), tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                synth_web = tmp_path / "web"
                synth_web.mkdir()
                for asset in ("style.css", "app.js", "kfx-wasm.js"):
                    (synth_web / asset).write_text("/* stub */\n", encoding="utf-8")
                (synth_web / "index.html").write_text(html, encoding="utf-8")
                wasm_path = _write_fake_wasm(tmp_path)
                out_dir = tmp_path / "out"

                with mock.patch.object(builder, "WEB_DIR", synth_web):
                    with self.assertRaises(RuntimeError):
                        builder._stage_output(
                            out_dir, wasm_path, goatcounter_code="kfx-converter"
                        )


if __name__ == "__main__":
    unittest.main()
