"""Unit tests for scripts/generate_package_manifests.py.

Pure Python 3 stdlib unittest suite. Optional ruby -c and PyYAML checks skip
cleanly if those tools are not available in the host environment.
"""

from __future__ import annotations

import importlib.util
import json
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
SCRIPT_PATH = REPO_ROOT / "scripts" / "generate_package_manifests.py"
RELEASE_WORKFLOW_PATH = REPO_ROOT / ".github" / "workflows" / "release.yml"


def _load_generator_module():
    spec = importlib.util.spec_from_file_location("generate_package_manifests", SCRIPT_PATH)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load generator script from {SCRIPT_PATH}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


gen = _load_generator_module()

SYNTH_HASHES = {
    "aarch64-apple-darwin": "a1" * 32,
    "x86_64-unknown-linux-gnu": "b2" * 32,
    "x86_64-pc-windows-msvc": "C3" * 32,  # mixed/uppercase input to test normalization
    "x86_64-apple-darwin": "d4" * 32,
    "aarch64-unknown-linux-gnu": "e5" * 32,
}


def _format_checksums(targets: dict[str, str], hashes: dict[str, str], sep: str = "  ", eol: str = "\n") -> str:
    lines = []
    for target, ext in targets.items():
        filename = f"kfx-converter-{target}.{ext}"
        lines.append(f"{hashes[target]}{sep}{filename}")
    return eol.join(lines) + eol


def _run_cli(*args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        [sys.executable, str(SCRIPT_PATH), *args],
        check=False,
        capture_output=True,
        text=True,
    )


def _extract_release_matrix_targets(workflow_text: str) -> dict[str, str]:
    """Extract {target: archive_ext} from build.strategy.matrix.include in release.yml."""
    try:
        import yaml  # type: ignore[import-not-found]
    except ImportError:
        yaml = None

    if yaml is not None:
        data = yaml.safe_load(workflow_text)
        include = data["jobs"]["build"]["strategy"]["matrix"]["include"]
        return {entry["target"]: entry["archive_ext"] for entry in include}

    # Pure-stdlib fallback scanner scoped to build.strategy.matrix.include.
    lines = workflow_text.splitlines()
    in_build = False
    in_include = False
    include_indent = -1
    entries: dict[str, str] = {}
    current_target: str | None = None
    current_ext: str | None = None

    def flush() -> None:
        nonlocal current_target, current_ext
        if current_target and current_ext:
            entries[current_target] = current_ext
        current_target = None
        current_ext = None

    for line in lines:
        if re.match(r"^  build:\s*$", line):
            in_build = True
            continue
        if in_build and re.match(r"^  [A-Za-z0-9_-]+:\s*$", line):
            flush()
            break
        if not in_build:
            continue
        if re.match(r"^\s+include:\s*$", line):
            in_include = True
            include_indent = len(line) - len(line.lstrip())
            continue
        if in_include:
            if not line.strip():
                continue
            indent = len(line) - len(line.lstrip())
            if indent <= include_indent:
                flush()
                in_include = False
                continue
            if re.match(r"^\s*-\s+", line):
                flush()
            m_target = re.search(r"\btarget:\s*(\S+)", line)
            if m_target:
                current_target = m_target.group(1).strip("'\"")
            m_ext = re.search(r"\barchive_ext:\s*(\S+)", line)
            if m_ext:
                current_ext = m_ext.group(1).strip("'\"")
    flush()
    return entries


class TestPackageManifestGenerator(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _write_checksums(self, content: str, name: str = "checksums.txt") -> Path:
        path = self.tmp_dir / name
        with path.open("w", encoding="utf-8", newline="") as fh:
            fh.write(content)
        return path

    def test_three_target_generation_and_hash_parity(self) -> None:
        version = "0.1.4"
        repo = "hwanjongyu/kfx_converter"
        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        out_dir = self.tmp_dir / "out"

        proc = _run_cli(
            "--version", version,
            "--repo", repo,
            "--checksums", str(checksums_path),
            "--out-dir", str(out_dir),
            "--validate",
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr)

        # Homebrew assertions (lowercase sha256)
        formula_path = out_dir / "homebrew" / "Formula" / "kfx-converter.rb"
        formula = formula_path.read_text(encoding="utf-8")
        self.assertIn("class KfxConverter < Formula", formula)
        self.assertIn(f'version "{version}"', formula)
        self.assertIn(f'homepage "https://github.com/{repo}"', formula)
        self.assertIn('license "MIT"', formula)
        self.assertIn(
            f'url "https://github.com/{repo}/releases/download/v{version}/kfx-converter-aarch64-apple-darwin.tar.gz"',
            formula,
        )
        self.assertIn(f'sha256 "{SYNTH_HASHES["aarch64-apple-darwin"].lower()}"', formula)
        self.assertIn(
            f'url "https://github.com/{repo}/releases/download/v{version}/kfx-converter-x86_64-unknown-linux-gnu.tar.gz"',
            formula,
        )
        self.assertIn(f'sha256 "{SYNTH_HASHES["x86_64-unknown-linux-gnu"].lower()}"', formula)
        self.assertIn('bin.install "kfx-conv"', formula)
        self.assertNotIn('doc.install "LICENSE"', formula)
        self.assertIn('assert_match version.to_s, shell_output("#{bin}/kfx-conv --version")', formula)
        # Optional targets must be omitted
        self.assertNotIn("x86_64-apple-darwin", formula)
        self.assertNotIn("aarch64-unknown-linux-gnu", formula)

        # Scoop assertions (lowercase hash)
        scoop_path = out_dir / "scoop" / "bucket" / "kfx-converter.json"
        scoop = json.loads(scoop_path.read_text(encoding="utf-8"))
        win_url = f"https://github.com/{repo}/releases/download/v{version}/kfx-converter-x86_64-pc-windows-msvc.zip"
        self.assertEqual(scoop["version"], version)
        self.assertEqual(scoop["license"], "MIT")
        self.assertEqual(scoop["homepage"], f"https://github.com/{repo}")
        self.assertEqual(scoop["architecture"]["64bit"]["url"], win_url)
        self.assertEqual(scoop["architecture"]["64bit"]["hash"], SYNTH_HASHES["x86_64-pc-windows-msvc"].lower())
        self.assertEqual(scoop["architecture"]["64bit"]["extract_dir"], "kfx-converter-x86_64-pc-windows-msvc")
        self.assertEqual(scoop["bin"], ["kfx-conv.exe", "kfx-studio.exe"])
        self.assertEqual(scoop["shortcuts"], [["kfx-studio.exe", "KFX Studio"]])
        self.assertEqual(scoop["checkver"], "github")
        self.assertEqual(
            scoop["autoupdate"]["architecture"]["64bit"]["url"],
            f"https://github.com/{repo}/releases/download/v$version/kfx-converter-x86_64-pc-windows-msvc.zip",
        )
        self.assertEqual(scoop["autoupdate"]["hash"]["url"], "$baseurl/checksums.txt")
        self.assertEqual(
            scoop["autoupdate"]["hash"]["find"],
            r"([0-9a-fA-F]{64})\s+kfx-converter-x86_64-pc-windows-msvc\.zip",
        )

        # WinGet assertions (uppercase InstallerSha256)
        winget_dir = out_dir / "winget" / "manifests" / "h" / "hwanjongyu" / "KfxConverter" / version
        installer_yaml = (winget_dir / "hwanjongyu.KfxConverter.installer.yaml").read_text(encoding="utf-8")
        self.assertIn(f"InstallerUrl: {win_url}", installer_yaml)
        self.assertIn(f"InstallerSha256: {SYNTH_HASHES['x86_64-pc-windows-msvc'].upper()}", installer_yaml)

        # Parity across Scoop and WinGet Windows hash
        self.assertEqual(
            scoop["architecture"]["64bit"]["hash"].upper(),
            SYNTH_HASHES["x86_64-pc-windows-msvc"].upper(),
        )

    def test_optional_targets_emitted_when_present(self) -> None:
        all_targets = {**gen.REQUIRED_TARGETS, **gen.OPTIONAL_TARGETS}
        checksums_path = self._write_checksums(_format_checksums(all_targets, SYNTH_HASHES))
        out_dir = self.tmp_dir / "out_all"

        proc = _run_cli(
            "--version", "0.2.0",
            "--checksums", str(checksums_path),
            "--out-dir", str(out_dir),
            "--validate",
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr)

        formula = (out_dir / "homebrew" / "Formula" / "kfx-converter.rb").read_text(encoding="utf-8")
        macos_block = formula.split("on_macos do", 1)[1].split("on_linux do", 1)[0]
        linux_block = formula.split("on_linux do", 1)[1].split("def install", 1)[0]

        self.assertIn("on_arm do", macos_block)
        self.assertIn("on_intel do", macos_block)
        self.assertIn(f'sha256 "{SYNTH_HASHES["x86_64-apple-darwin"].lower()}"', macos_block)
        self.assertIn("kfx-converter-x86_64-apple-darwin.tar.gz", macos_block)

        self.assertIn("on_intel do", linux_block)
        self.assertIn("on_arm do", linux_block)
        self.assertIn(f'sha256 "{SYNTH_HASHES["aarch64-unknown-linux-gnu"].lower()}"', linux_block)
        self.assertIn("kfx-converter-aarch64-unknown-linux-gnu.tar.gz", linux_block)

    def test_winget_schema_headers_and_nested_installers(self) -> None:
        version = "1.2.3-beta.1"
        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        out_dir = self.tmp_dir / "out_winget"

        proc = _run_cli(
            "--version", version,
            "--checksums", str(checksums_path),
            "--out-dir", str(out_dir),
            "--validate",
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr)

        winget_dir = out_dir / "winget" / "manifests" / "h" / "hwanjongyu" / "KfxConverter" / version
        self.assertTrue(winget_dir.is_dir())

        v_text = (winget_dir / "hwanjongyu.KfxConverter.yaml").read_text(encoding="utf-8")
        l_text = (winget_dir / "hwanjongyu.KfxConverter.locale.en-US.yaml").read_text(encoding="utf-8")
        i_text = (winget_dir / "hwanjongyu.KfxConverter.installer.yaml").read_text(encoding="utf-8")

        self.assertTrue(
            v_text.startswith("# yaml-language-server: $schema=https://aka.ms/winget-manifest.version.1.6.0.schema.json\n")
        )
        self.assertIn("ManifestType: version", v_text)
        self.assertIn("ManifestVersion: 1.6.0", v_text)
        self.assertIn(f"PackageVersion: {version}", v_text)
        self.assertIn("DefaultLocale: en-US", v_text)

        self.assertTrue(
            l_text.startswith("# yaml-language-server: $schema=https://aka.ms/winget-manifest.defaultLocale.1.6.0.schema.json\n")
        )
        self.assertIn("ManifestType: defaultLocale", l_text)
        self.assertIn("ManifestVersion: 1.6.0", l_text)
        self.assertIn("Publisher: hwanjongyu", l_text)
        self.assertIn("PackageName: KFX Converter", l_text)
        self.assertIn("License: MIT", l_text)
        for tag in ("epub", "kfx", "kindle", "ebook", "converter", "word-wise"):
            self.assertIn(f"  - {tag}", l_text)

        self.assertTrue(
            i_text.startswith("# yaml-language-server: $schema=https://aka.ms/winget-manifest.installer.1.6.0.schema.json\n")
        )
        self.assertIn("ManifestType: installer", i_text)
        self.assertIn("ManifestVersion: 1.6.0", i_text)
        self.assertIn("InstallerType: zip", i_text)
        self.assertIn("NestedInstallerType: portable", i_text)
        self.assertIn("RelativeFilePath: 'kfx-converter-x86_64-pc-windows-msvc\\kfx-conv.exe'", i_text)
        self.assertIn("PortableCommandAlias: kfx-conv", i_text)
        self.assertIn("RelativeFilePath: 'kfx-converter-x86_64-pc-windows-msvc\\kfx-studio.exe'", i_text)
        self.assertIn("PortableCommandAlias: kfx-studio", i_text)
        sha_match = re.search(r"InstallerSha256:\s*(\S+)", i_text)
        self.assertIsNotNone(sha_match)
        self.assertRegex(sha_match.group(1), r"^[0-9A-F]{64}$")

    def test_custom_repo_winget_derivation(self) -> None:
        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        out_dir = self.tmp_dir / "out_custom"
        version = "0.1.4"

        proc = _run_cli(
            "--version", version,
            "--repo", "acme-org/my_tool",
            "--checksums", str(checksums_path),
            "--out-dir", str(out_dir),
            "--validate",
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr)

        winget_dir = out_dir / "winget" / "manifests" / "a" / "acme-org" / "MyTool" / version
        self.assertTrue((winget_dir / "acme-org.MyTool.yaml").is_file())
        self.assertTrue((winget_dir / "acme-org.MyTool.locale.en-US.yaml").is_file())
        self.assertTrue((winget_dir / "acme-org.MyTool.installer.yaml").is_file())

        locale_text = (winget_dir / "acme-org.MyTool.locale.en-US.yaml").read_text(encoding="utf-8")
        self.assertIn("Publisher: acme-org", locale_text)
        self.assertIn("PackageUrl: https://github.com/acme-org/my_tool", locale_text)

    def test_binary_indicator_crlf_and_extra_files(self) -> None:
        unix_text = _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES, sep="  ", eol="\n")
        win_bin_text = (
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES, sep=" *", eol="\r\n")
            + "f6" * 32
            + " *kfx-converter-package-manifests.tar.gz\r\n"
            + "\r\n"
        )
        p_unix = self._write_checksums(unix_text, "unix.txt")
        p_win = self._write_checksums(win_bin_text, "win.txt")
        out_unix = self.tmp_dir / "out_unix"
        out_win = self.tmp_dir / "out_win"

        self.assertEqual(
            _run_cli("--version", "0.1.4", "--checksums", str(p_unix), "--out-dir", str(out_unix)).returncode,
            0,
        )
        self.assertEqual(
            _run_cli("--version", "0.1.4", "--checksums", str(p_win), "--out-dir", str(out_win), "--validate").returncode,
            0,
        )

        for rel in (
            "homebrew/Formula/kfx-converter.rb",
            "scoop/bucket/kfx-converter.json",
            "winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.yaml",
            "winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.locale.en-US.yaml",
            "winget/manifests/h/hwanjongyu/KfxConverter/0.1.4/hwanjongyu.KfxConverter.installer.yaml",
        ):
            self.assertEqual(
                (out_unix / rel).read_bytes(),
                (out_win / rel).read_bytes(),
                msg=f"Mismatch for {rel}",
            )

    def test_missing_required_target_fails(self) -> None:
        subset = {
            k: v for k, v in gen.REQUIRED_TARGETS.items() if k != "x86_64-pc-windows-msvc"
        }
        checksums_path = self._write_checksums(_format_checksums(subset, SYNTH_HASHES))
        proc = _run_cli(
            "--version", "0.1.4",
            "--checksums", str(checksums_path),
            "--out-dir", str(self.tmp_dir / "out"),
        )
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("x86_64-pc-windows-msvc", proc.stderr)

    def test_invalid_versions_fail(self) -> None:
        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        for bad_version in ("v0.1.4", "0.1", "", "0.1.4;rm -rf /", "0.1.4$(id)", "0.1.4\n"):
            with self.subTest(version=bad_version):
                proc = _run_cli(
                    "--version", bad_version,
                    "--checksums", str(checksums_path),
                    "--out-dir", str(self.tmp_dir / "out"),
                )
                self.assertNotEqual(proc.returncode, 0)

    def test_corrupted_sha256_fails(self) -> None:
        bad_lines = [
            "a1" * 31 + "  kfx-converter-aarch64-apple-darwin.tar.gz\n",
            "z" * 64 + "  kfx-converter-aarch64-apple-darwin.tar.gz\n",
            "a1" * 33 + "  kfx-converter-aarch64-apple-darwin.tar.gz\n",
            "not-a-checksum-line\n",
        ]
        for idx, bad_line in enumerate(bad_lines):
            with self.subTest(case=idx):
                p = self._write_checksums(bad_line, f"bad_{idx}.txt")
                proc = _run_cli(
                    "--version", "0.1.4",
                    "--checksums", str(p),
                    "--out-dir", str(self.tmp_dir / f"out_{idx}"),
                )
                self.assertNotEqual(proc.returncode, 0)

    def test_duplicate_filename_fails(self) -> None:
        content = _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        content += f"{'a1' * 32}  kfx-converter-aarch64-apple-darwin.tar.gz\n"
        p = self._write_checksums(content)
        proc = _run_cli(
            "--version", "0.1.4",
            "--checksums", str(p),
            "--out-dir", str(self.tmp_dir / "out"),
        )
        self.assertNotEqual(proc.returncode, 0)
        self.assertIn("duplicate", proc.stderr.lower())

    def test_unsafe_filenames_fail(self) -> None:
        base = _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        for bad_name in ("../evil.tar.gz", "dir/file.tar.gz", r"dir\file.zip", "-flag.tar.gz"):
            with self.subTest(filename=bad_name):
                p = self._write_checksums(base + f"{'f0' * 32}  {bad_name}\n", "unsafe.txt")
                proc = _run_cli(
                    "--version", "0.1.4",
                    "--checksums", str(p),
                    "--out-dir", str(self.tmp_dir / "out"),
                )
                self.assertNotEqual(proc.returncode, 0)

    def test_invalid_repo_fails(self) -> None:
        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        for bad_repo in ("noslash", "a/b/c", "../repo", "owner/..", "owner/a..b", ".hidden/repo"):
            with self.subTest(repo=bad_repo):
                proc = _run_cli(
                    "--version", "0.1.4",
                    "--repo", bad_repo,
                    "--checksums", str(checksums_path),
                    "--out-dir", str(self.tmp_dir / "out"),
                )
                self.assertNotEqual(proc.returncode, 0)

    def test_release_workflow_matrix_matches_required_targets(self) -> None:
        self.assertTrue(RELEASE_WORKFLOW_PATH.is_file())
        workflow_text = RELEASE_WORKFLOW_PATH.read_text(encoding="utf-8")
        ci_targets = _extract_release_matrix_targets(workflow_text)
        self.assertEqual(ci_targets, gen.REQUIRED_TARGETS)

    def test_validator_rejects_lowercase_winget_sha_and_bad_ruby(self) -> None:
        version = "0.1.4"
        repo = "hwanjongyu/kfx_converter"
        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        out_dir = self.tmp_dir / "out_mut"
        gen.generate_manifests(version, repo, checksums_path, out_dir, validate=True)

        # Mutate WinGet InstallerSha256 to lowercase
        installer_path = (
            out_dir
            / "winget"
            / "manifests"
            / "h"
            / "hwanjongyu"
            / "KfxConverter"
            / version
            / "hwanjongyu.KfxConverter.installer.yaml"
        )
        orig_installer = installer_path.read_text(encoding="utf-8")
        installer_path.write_text(
            orig_installer.replace(
                SYNTH_HASHES["x86_64-pc-windows-msvc"].upper(),
                SYNTH_HASHES["x86_64-pc-windows-msvc"].lower(),
            ),
            encoding="utf-8",
        )
        with self.assertRaises(gen.ManifestError):
            gen.validate_outputs(out_dir, version, repo)

        # Restore WinGet manifest, corrupt Ruby syntax
        installer_path.write_text(orig_installer, encoding="utf-8")
        formula_path = out_dir / "homebrew" / "Formula" / "kfx-converter.rb"
        formula_path.write_text(
            formula_path.read_text(encoding="utf-8").replace('  end\nend\n', "  end\n"),
            encoding="utf-8",
        )
        with self.assertRaises(gen.ManifestError):
            gen.validate_outputs(out_dir, version, repo)

    @unittest.skipUnless(shutil.which("ruby"), "ruby not installed")
    def test_generated_formula_passes_ruby_c(self) -> None:
        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        out_dir = self.tmp_dir / "out_ruby"
        gen.generate_manifests("0.1.4", "hwanjongyu/kfx_converter", checksums_path, out_dir, validate=False)
        formula_path = out_dir / "homebrew" / "Formula" / "kfx-converter.rb"
        proc = subprocess.run(
            ["ruby", "-c", str(formula_path)],
            check=False,
            capture_output=True,
            text=True,
        )
        self.assertEqual(proc.returncode, 0, msg=proc.stderr or proc.stdout)

    def test_generated_winget_yaml_parses_with_pyyaml_if_available(self) -> None:
        try:
            import yaml  # type: ignore[import-not-found]
        except ImportError:
            self.skipTest("PyYAML not installed")

        checksums_path = self._write_checksums(
            _format_checksums(gen.REQUIRED_TARGETS, SYNTH_HASHES)
        )
        out_dir = self.tmp_dir / "out_yaml"
        gen.generate_manifests("0.1.4", "hwanjongyu/kfx_converter", checksums_path, out_dir, validate=False)
        winget_dir = out_dir / "winget" / "manifests" / "h" / "hwanjongyu" / "KfxConverter" / "0.1.4"
        for yaml_file in winget_dir.glob("*.yaml"):
            parsed = yaml.safe_load(yaml_file.read_text(encoding="utf-8"))
            self.assertIsInstance(parsed, dict)


if __name__ == "__main__":
    unittest.main()
