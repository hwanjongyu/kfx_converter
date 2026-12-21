"""Unit and optional live-Calibre E2E tests for calibre-plugin and build_calibre_plugin.py.

Pure Python 3 stdlib unittest suite. All temporary files and Calibre config
directories live inside tempfile.TemporaryDirectory(). Zero sleeps.
"""

from __future__ import annotations

import ast
import hashlib
import importlib.util
import io
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import types
import unittest
import urllib.request
import zipfile
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parent.parent
PLUGIN_DIR = REPO_ROOT / "calibre-plugin"
BUILD_SCRIPT = REPO_ROOT / "scripts" / "build_calibre_plugin.py"


def _load_module(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load {name} from {path}")
    mod = importlib.util.module_from_spec(spec)
    sys.modules[name] = mod
    spec.loader.exec_module(mod)
    return mod


def _load_plugin_package():
    pkg_name = "calibre_plugin_test_pkg"
    spec = importlib.util.spec_from_file_location(
        pkg_name,
        PLUGIN_DIR / "__init__.py",
        submodule_search_locations=[str(PLUGIN_DIR)],
    )
    if spec is None or spec.loader is None:
        raise RuntimeError("Unable to load calibre-plugin package")
    pkg = importlib.util.module_from_spec(spec)
    sys.modules[pkg_name] = pkg
    spec.loader.exec_module(pkg)
    return pkg


plugin_pkg = _load_plugin_package()
bm = plugin_pkg.binary_manager
build_mod = _load_module("build_calibre_plugin_mod", BUILD_SCRIPT)


def _make_tar_gz(members: list[tuple[str, bytes | str, str]]) -> bytes:
    """Build an in-memory tar.gz. Each tuple: (name, payload, kind['file'|'sym'|'lnk'])."""
    buf = io.BytesIO()
    with tarfile.open(fileobj=buf, mode="w:gz") as tf:
        for name, payload, kind in members:
            info = tarfile.TarInfo(name=name)
            if kind == "file":
                data = payload if isinstance(payload, bytes) else payload.encode("utf-8")
                info.size = len(data)
                info.mode = 0o755
                tf.addfile(info, io.BytesIO(data))
            elif kind == "sym":
                info.type = tarfile.SYMTYPE
                info.linkname = payload if isinstance(payload, str) else payload.decode("utf-8")
                tf.addfile(info)
            elif kind == "lnk":
                info.type = tarfile.LNKTYPE
                info.linkname = payload if isinstance(payload, str) else payload.decode("utf-8")
                tf.addfile(info)
            else:
                raise ValueError(f"Unsupported kind: {kind}")
    return buf.getvalue()


def _make_zip(members: list[tuple[str, bytes, bool]]) -> bytes:
    """Build an in-memory zip. Each tuple: (name, data, is_symlink)."""
    buf = io.BytesIO()
    with zipfile.ZipFile(buf, mode="w", compression=zipfile.ZIP_DEFLATED) as zf:
        for name, data, is_symlink in members:
            info = zipfile.ZipInfo(name)
            if is_symlink:
                info.create_system = 3
                info.external_attr = 0o120777 << 16
            else:
                info.create_system = 3
                info.external_attr = 0o100755 << 16
            zf.writestr(info, data)
    return buf.getvalue()


def _make_minimal_epub(path: Path) -> None:
    """Write a minimal valid EPUB 3 file suitable for ebook-convert."""
    mimetype = b"application/epub+zip"
    container_xml = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">\n'
        '  <rootfiles>\n'
        '    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>\n'
        '  </rootfiles>\n'
        '</container>\n'
    )
    content_opf = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">\n'
        '  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">\n'
        '    <dc:identifier id="uid">urn:uuid:12345678-1234-4123-8123-1234567890ab</dc:identifier>\n'
        '    <dc:title>Plugin Smoke Test</dc:title>\n'
        '    <dc:language>en</dc:language>\n'
        '    <dc:creator>Test Author</dc:creator>\n'
        '    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>\n'
        '  </metadata>\n'
        '  <manifest>\n'
        '    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>\n'
        '    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>\n'
        '  </manifest>\n'
        '  <spine>\n'
        '    <itemref idref="ch1"/>\n'
        '  </spine>\n'
        '</package>\n'
    )
    nav_xhtml = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<!DOCTYPE html>\n'
        '<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">\n'
        '<head><title>TOC</title></head>\n'
        '<body><nav epub:type="toc"><ol><li><a href="ch1.xhtml">Chapter 1</a></li></ol></nav></body>\n'
        '</html>\n'
    )
    ch1_xhtml = (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<!DOCTYPE html>\n'
        '<html xmlns="http://www.w3.org/1999/xhtml">\n'
        '<head><title>Chapter 1</title></head>\n'
        '<body><h1>Chapter 1</h1><p>This is a concise test paragraph for Calibre KFX conversion.</p></body>\n'
        '</html>\n'
    )
    with zipfile.ZipFile(path, "w") as zf:
        zf.writestr("mimetype", mimetype, compress_type=zipfile.ZIP_STORED)
        zf.writestr("META-INF/container.xml", container_xml, compress_type=zipfile.ZIP_DEFLATED)
        zf.writestr("OEBPS/content.opf", content_opf, compress_type=zipfile.ZIP_DEFLATED)
        zf.writestr("OEBPS/nav.xhtml", nav_xhtml, compress_type=zipfile.ZIP_DEFLATED)
        zf.writestr("OEBPS/ch1.xhtml", ch1_xhtml, compress_type=zipfile.ZIP_DEFLATED)


class _RecordingLog:
    def __init__(self) -> None:
        self.infos: list[str] = []
        self.warnings: list[str] = []
        self.errors: list[str] = []

    def info(self, msg: str) -> None:
        self.infos.append(msg)

    def warning(self, msg: str) -> None:
        self.warnings.append(msg)

    def error(self, msg: str) -> None:
        self.errors.append(msg)


class TestBinaryManager(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _make_fake_exec(self, path: Path, body: str = "#!/bin/sh\necho ok\n") -> Path:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(body, encoding="utf-8")
        if os.name != "nt":
            path.chmod(0o755)
        return path

    def test_zero_calibre_or_qt_imports(self) -> None:
        source = (PLUGIN_DIR / "binary_manager.py").read_text(encoding="utf-8")
        tree = ast.parse(source)
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                for alias in node.names:
                    self.assertFalse(alias.name.startswith(("calibre", "qt", "PyQt")))
            elif isinstance(node, ast.ImportFrom) and node.module:
                self.assertFalse(node.module.startswith(("calibre", "qt", "PyQt")))

    def test_platform_mapping(self) -> None:
        self.assertEqual(
            bm.detect_target("Linux", "x86_64"),
            ("x86_64-unknown-linux-gnu", "tar.gz", "kfx-conv"),
        )
        self.assertEqual(
            bm.detect_target("Darwin", "arm64"),
            ("aarch64-apple-darwin", "tar.gz", "kfx-conv"),
        )
        self.assertEqual(
            bm.detect_target("Windows", "AMD64"),
            ("x86_64-pc-windows-msvc", "zip", "kfx-conv.exe"),
        )
        with self.assertRaises(bm.BinaryResolutionError):
            bm.detect_target("FreeBSD", "riscv64")

    def test_resolution_precedence_and_strict_failures(self) -> None:
        explicit_bin = self._make_fake_exec(self.tmp_dir / "explicit" / "kfx-conv")
        env_bin = self._make_fake_exec(self.tmp_dir / "env" / "kfx-conv")
        path_bin = self._make_fake_exec(self.tmp_dir / "path" / "kfx-conv")
        cache_root = self.tmp_dir / "cache"
        cached_bin = self._make_fake_exec(
            cache_root / "v0.1.4" / "x86_64-unknown-linux-gnu" / "kfx-conv"
        )

        # Invalid explicit path must fail immediately without falling back
        with mock.patch.dict(os.environ, {"KFX_CONV_PATH": str(env_bin)}, clear=False):
            with self.assertRaises(bm.BinaryResolutionError):
                bm.resolve_kfx_conv(
                    "0.1.4",
                    explicit_path=str(self.tmp_dir / "does-not-exist"),
                    auto_download=False,
                    cache_root=str(cache_root),
                )

        # Valid explicit overrides ENV, PATH, cache
        with mock.patch.dict(os.environ, {"KFX_CONV_PATH": str(env_bin)}, clear=False):
            resolved = bm.resolve_kfx_conv(
                "0.1.4",
                explicit_path=str(explicit_bin),
                auto_download=False,
                cache_root=str(cache_root),
            )
            self.assertEqual(resolved, str(explicit_bin.resolve()))

        # Invalid KFX_CONV_PATH must fail immediately without falling back
        with mock.patch.dict(os.environ, {"KFX_CONV_PATH": str(self.tmp_dir / "bad-env")}, clear=False):
            with mock.patch.object(bm, "_candidate_system_paths", return_value=[str(path_bin)]):
                with self.assertRaises(bm.BinaryResolutionError):
                    bm.resolve_kfx_conv(
                        "0.1.4",
                        auto_download=False,
                        cache_root=str(cache_root),
                    )

        # Valid KFX_CONV_PATH beats PATH and cache
        with mock.patch.dict(os.environ, {"KFX_CONV_PATH": str(env_bin)}, clear=False):
            with mock.patch.object(bm, "_candidate_system_paths", return_value=[str(path_bin)]):
                self.assertEqual(
                    bm.resolve_kfx_conv("0.1.4", auto_download=False, cache_root=str(cache_root)),
                    str(env_bin.resolve()),
                )

        # PATH beats cache
        with mock.patch.dict(os.environ, {"KFX_CONV_PATH": ""}, clear=False):
            with mock.patch.object(bm, "_candidate_system_paths", return_value=[str(path_bin)]):
                self.assertEqual(
                    bm.resolve_kfx_conv("0.1.4", auto_download=False, cache_root=str(cache_root)),
                    str(path_bin.resolve()),
                )

        # Cache beats download
        with mock.patch.dict(os.environ, {"KFX_CONV_PATH": ""}, clear=False):
            with mock.patch.object(bm, "_candidate_system_paths", return_value=[]):
                with mock.patch.object(bm, "_download_and_install") as dl_mock:
                    self.assertEqual(
                        bm.resolve_kfx_conv("0.1.4", auto_download=True, cache_root=str(cache_root)),
                        str(cached_bin.resolve()),
                    )
                    dl_mock.assert_not_called()

        # Non-executable explicit file fails on POSIX
        if os.name != "nt":
            non_exec = self.tmp_dir / "not_exec"
            non_exec.write_text("data", encoding="utf-8")
            non_exec.chmod(0o644)
            with self.assertRaises(bm.BinaryResolutionError):
                bm.resolve_kfx_conv("0.1.4", explicit_path=str(non_exec), auto_download=False)

    def test_mocked_download_tar_gz_and_cache_reuse(self) -> None:
        payload = b"#!/bin/sh\necho fake-kfx-conv\n"
        archive = _make_tar_gz(
            [
                ("kfx-converter-x86_64-unknown-linux-gnu/kfx-conv", payload, "file"),
                ("kfx-converter-x86_64-unknown-linux-gnu/README.md", b"readme", "file"),
            ]
        )
        digest = hashlib.sha256(archive).hexdigest()
        checksums = f"{digest}  kfx-converter-x86_64-unknown-linux-gnu.tar.gz\n".encode("utf-8")

        calls: list[str] = []

        def fake_dl(url: str, _max_bytes: int) -> bytes:
            calls.append(url)
            if url.endswith("checksums.txt"):
                return checksums
            if url.endswith("kfx-converter-x86_64-unknown-linux-gnu.tar.gz"):
                return archive
            raise AssertionError(f"Unexpected URL: {url}")

        cache_root = self.tmp_dir / "cache"
        with mock.patch.dict(os.environ, {"KFX_CONV_PATH": ""}, clear=False):
            with mock.patch.object(bm, "detect_target", return_value=("x86_64-unknown-linux-gnu", "tar.gz", "kfx-conv")):
                with mock.patch.object(bm, "_candidate_system_paths", return_value=[]):
                    with mock.patch.object(bm, "_download_bytes", side_effect=fake_dl):
                        first = bm.resolve_kfx_conv("0.1.4", auto_download=True, cache_root=str(cache_root))
                        second = bm.resolve_kfx_conv("0.1.4", auto_download=True, cache_root=str(cache_root))

        self.assertEqual(first, second)
        self.assertEqual(len(calls), 2)
        self.assertEqual(Path(first).read_bytes(), payload)
        if os.name != "nt":
            self.assertEqual(stat.S_IMODE(os.stat(first).st_mode), 0o755)

    def test_mocked_download_zip_extraction(self) -> None:
        payload = b"MZfake-windows-binary"
        archive = _make_zip(
            [
                ("kfx-converter-x86_64-pc-windows-msvc\\kfx-conv.exe", payload, False),
                ("kfx-converter-x86_64-pc-windows-msvc\\README.md", b"hi", False),
            ]
        )
        digest = hashlib.sha256(archive).hexdigest().upper()
        checksums = f"{digest} *kfx-converter-x86_64-pc-windows-msvc.zip\r\n".encode("utf-8")

        def fake_dl(url: str, _max_bytes: int) -> bytes:
            return checksums if url.endswith("checksums.txt") else archive

        dest = self.tmp_dir / "win" / "kfx-conv.exe"
        installed = bm._download_and_install(
            version="0.1.4",
            repo=bm.DEFAULT_REPO,
            target="x86_64-pc-windows-msvc",
            ext="zip",
            binary_name="kfx-conv.exe",
            dest_path=dest,
            fetcher=fake_dl,
        )
        self.assertEqual(Path(installed).read_bytes(), payload)

    def test_sha256_mismatch_aborts_before_extraction(self) -> None:
        archive = b"not-even-a-valid-tar-archive"
        checksums = f"{'0' * 64}  kfx-converter-x86_64-unknown-linux-gnu.tar.gz\n".encode("utf-8")
        dest = self.tmp_dir / "cache" / "kfx-conv"

        def fake_dl(url: str, _max_bytes: int) -> bytes:
            return checksums if url.endswith("checksums.txt") else archive

        with mock.patch.object(bm, "_extract_tar_gz_member") as extract_mock:
            with self.assertRaises(bm.BinaryResolutionError) as ctx:
                bm._download_and_install(
                    version="0.1.4",
                    repo=bm.DEFAULT_REPO,
                    target="x86_64-unknown-linux-gnu",
                    ext="tar.gz",
                    binary_name="kfx-conv",
                    dest_path=dest,
                    fetcher=fake_dl,
                )
            extract_mock.assert_not_called()
        self.assertIn("SHA-256", str(ctx.exception))
        self.assertFalse(dest.exists())

    def test_url_and_redirect_security(self) -> None:
        # Plain HTTP rejected
        with self.assertRaises(bm.BinaryResolutionError):
            bm._validate_download_url("http://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/checksums.txt")
        # Unknown host rejected
        with self.assertRaises(bm.BinaryResolutionError):
            bm._validate_download_url("https://evil.example.com/checksums.txt")
        # Embedded credentials rejected
        with self.assertRaises(bm.BinaryResolutionError):
            bm._validate_download_url("https://user:pass@github.com/a/b")
        # Non-443 port rejected
        with self.assertRaises(bm.BinaryResolutionError):
            bm._validate_download_url("https://github.com:8443/a/b")

        handler = bm._StrictHttpsRedirectHandler(max_redirects=2)
        req = urllib.request.Request("https://github.com/hwanjongyu/kfx_converter/releases/download/v0.1.4/a.tar.gz")

        # HTTPS -> HTTP downgrade rejected
        with self.assertRaises(bm.BinaryResolutionError):
            handler.redirect_request(req, None, 302, "Found", {}, "http://objects.githubusercontent.com/a")

        # HTTPS -> disallowed host rejected
        with self.assertRaises(bm.BinaryResolutionError):
            handler.redirect_request(req, None, 302, "Found", {}, "https://attacker.example/a")

        # Valid HTTPS redirect to allowlisted host succeeds up to limit, then fails
        r1 = handler.redirect_request(req, None, 302, "Found", {}, "https://objects.githubusercontent.com/1")
        self.assertIsNotNone(r1)
        r2 = handler.redirect_request(r1, None, 302, "Found", {}, "https://release-assets.githubusercontent.com/2")
        self.assertIsNotNone(r2)
        with self.assertRaises(bm.BinaryResolutionError):
            handler.redirect_request(r2, None, 302, "Found", {}, "https://objects.githubusercontent.com/3")

    def test_archive_extraction_security_rejections(self) -> None:
        # Zip-slip member rejected
        slip_zip = _make_zip(
            [
                ("../../evil", b"boom", False),
                ("kfx-converter-x86_64-pc-windows-msvc/kfx-conv.exe", b"ok", False),
            ]
        )
        with self.assertRaises(bm.BinaryResolutionError):
            bm._extract_zip_member(slip_zip, "kfx-converter-x86_64-pc-windows-msvc/kfx-conv.exe", 1024)

        # Zip symlink rejected
        sym_zip = _make_zip(
            [
                ("kfx-converter-x86_64-pc-windows-msvc/kfx-conv.exe", b"/bin/sh", True),
            ]
        )
        with self.assertRaises(bm.BinaryResolutionError):
            bm._extract_zip_member(sym_zip, "kfx-converter-x86_64-pc-windows-msvc/kfx-conv.exe", 1024)

        # Tar symlink rejected
        sym_tar = _make_tar_gz(
            [
                ("kfx-converter-x86_64-unknown-linux-gnu/kfx-conv", "/etc/passwd", "sym"),
            ]
        )
        with self.assertRaises(bm.BinaryResolutionError):
            bm._extract_tar_gz_member(sym_tar, "kfx-converter-x86_64-unknown-linux-gnu/kfx-conv", 1024)

        # Tar hardlink rejected
        lnk_tar = _make_tar_gz(
            [
                ("kfx-converter-x86_64-unknown-linux-gnu/kfx-conv", "other", "lnk"),
                ("kfx-converter-x86_64-unknown-linux-gnu/other", b"x", "file"),
            ]
        )
        with self.assertRaises(bm.BinaryResolutionError):
            bm._extract_tar_gz_member(lnk_tar, "kfx-converter-x86_64-unknown-linux-gnu/kfx-conv", 1024)

        # Decompressed binary exceeding max_bytes rejected
        big_tar = _make_tar_gz(
            [
                ("kfx-converter-x86_64-unknown-linux-gnu/kfx-conv", b"A" * 2048, "file"),
            ]
        )
        with self.assertRaises(bm.BinaryResolutionError):
            bm._extract_tar_gz_member(big_tar, "kfx-converter-x86_64-unknown-linux-gnu/kfx-conv", 1024)

        # Stream exceeding max_bytes rejected
        with self.assertRaises(bm.BinaryResolutionError):
            bm._read_bounded_stream(io.BytesIO(b"X" * 100), 50, "test-stream")

    def test_build_kfx_conv_command(self) -> None:
        cmd = bm.build_kfx_conv_command(
            "/usr/bin/kfx-conv", "in.epub", "out.kfx", content_type="pdoc", word_wise=True
        )
        self.assertEqual(
            cmd,
            ["/usr/bin/kfx-conv", "in.epub", "-o", "out.kfx", "-c", "PDOC", "--word-wise=true"],
        )
        cmd_dict = bm.build_kfx_conv_command(
            "/usr/bin/kfx-conv",
            "in.epub",
            "out.kfx",
            content_type="EBOK",
            word_wise=True,
            word_wise_dict="  /tmp/wordwise_dict.wwk1  ",
        )
        self.assertEqual(
            cmd_dict,
            [
                "/usr/bin/kfx-conv",
                "in.epub",
                "-o",
                "out.kfx",
                "-c",
                "EBOK",
                "--word-wise=true",
                "--word-wise-dict",
                "/tmp/wordwise_dict.wwk1",
            ],
        )
        cmd_blank_dict = bm.build_kfx_conv_command(
            "/usr/bin/kfx-conv",
            "in.epub",
            "out.kfx",
            content_type="EBOK",
            word_wise=True,
            word_wise_dict="   ",
        )
        self.assertNotIn("--word-wise-dict", cmd_blank_dict)
        cmd_off = bm.build_kfx_conv_command(
            "/usr/bin/kfx-conv", "in.epub", "out.kfx", content_type="EBOK", word_wise=False
        )
        self.assertEqual(
            cmd_off,
            ["/usr/bin/kfx-conv", "in.epub", "-o", "out.kfx", "-c", "EBOK", "--word-wise=false"],
        )
        with self.assertRaises(ValueError):
            bm.build_kfx_conv_command("kfx-conv", "in.epub", "out.kfx", content_type="MOBI")
        with self.assertRaises(ValueError):
            bm.build_kfx_conv_command("kfx-conv", "in.epub", "out.kfx", word_wise="true")  # type: ignore[arg-type]


class TestBuildCalibrePlugin(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_deterministic_build_and_bytecode_exclusion(self) -> None:
        src_copy = self.tmp_dir / "src_copy"
        shutil.copytree(PLUGIN_DIR, src_copy)
        pycache = src_copy / "__pycache__"
        pycache.mkdir(exist_ok=True)
        (pycache / "junk.pyc").write_bytes(b"bytecode")
        (src_copy / ".DS_Store").write_bytes(b"junk")

        out1 = self.tmp_dir / "dir1" / "plugin.zip"
        out2 = self.tmp_dir / "dir2" / "plugin.zip"
        build_mod.build_plugin_zip(source_dir=PLUGIN_DIR, out_path=out1, validate=True)
        build_mod.build_plugin_zip(source_dir=src_copy, out_path=out2, validate=True)

        self.assertEqual(out1.read_bytes(), out2.read_bytes())

        with zipfile.ZipFile(out1, "r") as zf:
            names = zf.namelist()
            for req in build_mod.REQUIRED_ENTRIES:
                self.assertIn(req, names)
            self.assertFalse(any("__pycache__" in n or n.endswith(".pyc") or n.endswith(".DS_Store") for n in names))

    def test_version_parity_rejects_mismatches(self) -> None:
        out = self.tmp_dir / "bad.zip"
        with self.assertRaises(build_mod.PluginBuildError):
            build_mod.build_plugin_zip(source_dir=PLUGIN_DIR, out_path=out, version="9.9.9")

        src_copy = self.tmp_dir / "src_bad_ver"
        shutil.copytree(PLUGIN_DIR, src_copy)
        init_py = src_copy / "__init__.py"
        patched, count = re.subn(
            r'PLUGIN_VERSION_STR\s*=\s*"[^"]+"',
            'PLUGIN_VERSION_STR = "99.9.9"',
            init_py.read_text(encoding="utf-8"),
        )
        self.assertEqual(count, 1)
        init_py.write_text(patched, encoding="utf-8")
        with self.assertRaises(build_mod.PluginBuildError):
            build_mod.build_plugin_zip(source_dir=src_copy, out_path=out, validate=True)


class TestPluginConvert(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.tmp_dir = Path(self._tmp.name)

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def _make_fake_kfx_conv(self, args_log: Path, write_sdr: bool = False, exit_code: int = 0) -> Path:
        script = self.tmp_dir / "fake_kfx_conv.py"
        script.write_text(
            f"""#!{sys.executable}
import json, os, sys
from pathlib import Path
args = sys.argv[1:]
Path({str(args_log)!r}).write_text(json.dumps(args), encoding="utf-8")
if {exit_code} != 0:
    sys.stderr.write("[ERROR] synthetic conversion failure\\n")
    sys.exit({exit_code})
out_idx = args.index("-o") + 1
out_path = Path(args[out_idx])
out_path.write_bytes(b"CONT\\x02\\x00synthetic-kfx-payload")
if {write_sdr}:
    sdr = out_path.with_suffix(".sdr")
    sdr.mkdir(parents=True, exist_ok=True)
    (sdr / "LanguageLayer.en.TEST.kll").write_bytes(b"kll-data")
    sym = sdr / "evil_link"
    try:
        os.symlink("/etc/passwd", sym)
    except OSError:
        pass
print("Converted successfully")
""",
            encoding="utf-8",
        )
        if os.name != "nt":
            script.chmod(0o755)
        return script

    def _make_mock_epub_plugin(self, seen_opts: dict):
        class _FakeOpt:
            def __init__(self, name: str):
                self.name = name

        class _FakeRec:
            def __init__(self, name: str, val):
                self.option = _FakeOpt(name)
                self.recommended_value = val

        class _FakeEpubOutput:
            options = {
                _FakeRec("epub_version", "3"),
                _FakeRec("dont_split_on_page_breaks", False),
            }

            def convert(self, _oeb, dest_epub, _input_plugin, epub_opts, _log):
                seen_opts["epub_version"] = getattr(epub_opts, "epub_version", None)
                seen_opts["dont_split_on_page_breaks"] = getattr(epub_opts, "dont_split_on_page_breaks", None)
                seen_opts["same_obj"] = epub_opts
                Path(dest_epub).write_bytes(b"PK-fake-epub")

        return _FakeEpubOutput()

    def test_convert_filesystem_path_opts_cloning_and_safe_sdr_merge(self) -> None:
        args_log = self.tmp_dir / "args.json"
        fake_bin = self._make_fake_kfx_conv(args_log, write_sdr=True, exit_code=0)
        seen_opts: dict = {}
        fake_epub = self._make_mock_epub_plugin(seen_opts)

        dest_kfx = self.tmp_dir / "book.kfx"
        dest_sdr = dest_kfx.with_suffix(".sdr")
        dest_sdr.mkdir(parents=True)
        existing = dest_sdr / "reading_position.mbp"
        existing.write_bytes(b"keep-me")

        caller_opts = types.SimpleNamespace(
            kfx_content_type="PDOC",
            kfx_word_wise=True,
            kfx_word_wise_dict="/tmp/custom.wwk1",
            kfx_conv_path=str(fake_bin),
            kfx_auto_download=False,
        )
        log = _RecordingLog()
        plugin = plugin_pkg.KfxConverterOutput()

        real_run = subprocess.run
        recorded_kwargs: list[dict] = []

        def _spy_run(*args, **kwargs):
            recorded_kwargs.append(dict(kwargs))
            return real_run(*args, **kwargs)

        with (
            mock.patch.object(plugin_pkg, "plugin_for_output_format", return_value=fake_epub),
            mock.patch.object(plugin_pkg.subprocess, "run", side_effect=_spy_run),
        ):
            plugin.convert(object(), str(dest_kfx), object(), caller_opts, log)

        # Caller opts must NOT have been mutated with EPUBOutput defaults
        self.assertFalse(hasattr(caller_opts, "epub_version"))
        self.assertEqual(seen_opts["epub_version"], "3")
        self.assertIs(seen_opts["dont_split_on_page_breaks"], False)

        # UTF-8 safe decoding enabled on subprocess.run
        self.assertEqual(recorded_kwargs[0].get("encoding"), "utf-8")
        self.assertEqual(recorded_kwargs[0].get("errors"), "replace")

        # CLI args passed to fake kfx-conv
        recorded = json.loads(args_log.read_text(encoding="utf-8"))
        self.assertIn("-c", recorded)
        self.assertEqual(recorded[recorded.index("-c") + 1], "PDOC")
        self.assertIn("--word-wise=true", recorded)
        self.assertIn("--word-wise-dict", recorded)
        self.assertEqual(
            recorded[recorded.index("--word-wise-dict") + 1],
            "/tmp/custom.wwk1",
        )

        # KFX written and .sdr merged non-destructively without symlink
        self.assertTrue(dest_kfx.read_bytes().startswith(b"CONT"))
        self.assertEqual(existing.read_bytes(), b"keep-me")
        self.assertEqual((dest_sdr / "LanguageLayer.en.TEST.kll").read_bytes(), b"kll-data")
        self.assertFalse((dest_sdr / "evil_link").exists())

    def test_convert_stream_output_warns_for_word_wise(self) -> None:
        args_log = self.tmp_dir / "args_stream.json"
        fake_bin = self._make_fake_kfx_conv(args_log, write_sdr=True, exit_code=0)
        fake_epub = self._make_mock_epub_plugin({})

        stream = io.BytesIO()
        caller_opts = types.SimpleNamespace(
            kfx_content_type="EBOK",
            kfx_word_wise=True,
            kfx_conv_path=str(fake_bin),
            kfx_auto_download=False,
        )
        log = _RecordingLog()
        plugin = plugin_pkg.KfxConverterOutput()

        with mock.patch.object(plugin_pkg, "plugin_for_output_format", return_value=fake_epub):
            plugin.convert(object(), stream, object(), caller_opts, log)

        self.assertTrue(stream.getvalue().startswith(b"CONT"))
        self.assertTrue(any(".sdr" in w for w in log.warnings))

    def test_convert_nonzero_exit_raises_conversion_error(self) -> None:
        args_log = self.tmp_dir / "args_fail.json"
        fake_bin = self._make_fake_kfx_conv(args_log, write_sdr=False, exit_code=1)
        fake_epub = self._make_mock_epub_plugin({})

        caller_opts = types.SimpleNamespace(
            kfx_content_type="EBOK",
            kfx_word_wise=False,
            kfx_conv_path=str(fake_bin),
            kfx_auto_download=False,
        )
        plugin = plugin_pkg.KfxConverterOutput()
        with mock.patch.object(plugin_pkg, "plugin_for_output_format", return_value=fake_epub):
            with self.assertRaises(plugin_pkg.ConversionError) as ctx:
                plugin.convert(object(), str(self.tmp_dir / "out.kfx"), object(), caller_opts, _RecordingLog())
        self.assertIn("exit code 1", str(ctx.exception))


class TestLiveCalibreIntegration(unittest.TestCase):
    def _find_kfx_conv(self) -> Path | None:
        for candidate in (
            REPO_ROOT / "target" / "release" / "kfx-conv",
            REPO_ROOT / "target" / "release" / "kfx-conv.exe",
            REPO_ROOT / "target" / "debug" / "kfx-conv",
            REPO_ROOT / "target" / "debug" / "kfx-conv.exe",
        ):
            if candidate.is_file() and (os.name == "nt" or os.access(candidate, os.X_OK)):
                return candidate
        return None

    def test_live_calibre_ebook_convert_e2e(self) -> None:
        calibre_customize = shutil.which("calibre-customize")
        ebook_convert = shutil.which("ebook-convert")
        kfx_conv = self._find_kfx_conv()
        if not calibre_customize or not ebook_convert:
            self.skipTest("Calibre CLI tools (calibre-customize / ebook-convert) not installed")
        if kfx_conv is None:
            self.skipTest("No built kfx-conv binary found in target/{release,debug}")

        with tempfile.TemporaryDirectory() as tmp:
            tmp_dir = Path(tmp)
            calibre_cfg = tmp_dir / "calibre-config"
            calibre_cfg.mkdir()
            env = {**os.environ, "CALIBRE_CONFIG_DIRECTORY": str(calibre_cfg)}

            plugin_zip = tmp_dir / "kfx-converter-calibre-plugin.zip"
            build_mod.build_plugin_zip(source_dir=PLUGIN_DIR, out_path=plugin_zip, validate=True)

            install = subprocess.run(
                [calibre_customize, "-a", str(plugin_zip)],
                env=env,
                check=False,
                capture_output=True,
                text=True,
                timeout=60,
            )
            self.assertEqual(install.returncode, 0, msg=install.stderr or install.stdout)

            epub_path = tmp_dir / "sample.epub"
            kfx_path = tmp_dir / "sample.kfx"
            _make_minimal_epub(epub_path)

            conv = subprocess.run(
                [
                    ebook_convert,
                    str(epub_path),
                    str(kfx_path),
                    "--kfx-conv-path",
                    str(kfx_conv),
                    "--kfx-content-type",
                    "EBOK",
                ],
                env=env,
                check=False,
                capture_output=True,
                text=True,
                timeout=120,
            )
            self.assertEqual(conv.returncode, 0, msg=conv.stderr or conv.stdout)
            self.assertTrue(kfx_path.is_file())
            data = kfx_path.read_bytes()
            self.assertGreater(len(data), 0)
            self.assertTrue(data.startswith(b"CONT"), msg=f"Unexpected KFX header: {data[:16]!r}")


if __name__ == "__main__":
    unittest.main()
