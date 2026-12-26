"""Offline unit tests for scripts/run_epub3_corpus.py (Python 3 stdlib only)."""

from __future__ import annotations

import hashlib
import importlib.util
import io
import json
import os
import stat
import subprocess
import sys
import tarfile
import tempfile
import unittest
import urllib.request
import zipfile
from pathlib import Path
from unittest import mock

REPO_ROOT = Path(__file__).resolve().parent.parent
SCRIPT_PATH = REPO_ROOT / "scripts" / "run_epub3_corpus.py"
MANIFEST_PATH = REPO_ROOT / "tests" / "fixtures" / "epub3_corpus_manifest.json"


def _load_harness_module():
    spec = importlib.util.spec_from_file_location("run_epub3_corpus", SCRIPT_PATH)
    if spec is None or spec.loader is None:
        raise RuntimeError(f"Unable to load harness script from {SCRIPT_PATH}")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


harness = _load_harness_module()


def _valid_manifest() -> dict:
    return {
        "schema_version": 1,
        "corpora": [
            {
                "id": "sample-corpus",
                "name": "Sample Corpus",
                "type": "tarball",
                "opt_in": False,
                "url": "https://example.com/corpus.tar.gz",
                "commit": "a" * 40,
                "sha256": "b" * 64,
                "source_subdir": "tests",
                "license": "MIT",
                "tier_overrides": {"case-1": 2},
            }
        ],
    }


def _make_tar_with_member(path: Path, info: tarfile.TarInfo, data: bytes = b"") -> None:
    with tarfile.open(path, mode="w:gz") as tf:
        if info.isfile():
            info.size = len(data)
            tf.addfile(info, io.BytesIO(data))
        else:
            tf.addfile(info)


def _create_unpacked_epub(root: Path, *, include_mimetype: bool = True) -> Path:
    root.mkdir(parents=True, exist_ok=True)
    if include_mimetype:
        (root / "mimetype").write_bytes(b"application/epub+zip")
    (root / "META-INF").mkdir(exist_ok=True)
    (root / "META-INF" / "container.xml").write_text(
        '<container version="1.0"><rootfiles><rootfile full-path="OEBPS/content.opf"/></rootfiles></container>',
        encoding="utf-8",
    )
    (root / "OEBPS").mkdir(exist_ok=True)
    (root / "OEBPS" / "z_last.xhtml").write_text("<html/>", encoding="utf-8")
    (root / "OEBPS" / "a_first.xhtml").write_text("<html/>", encoding="utf-8")
    (root / "OEBPS" / "content.opf").write_text("<package/>", encoding="utf-8")
    return root


class ManifestValidationTests(unittest.TestCase):
    def test_real_repo_manifest_is_valid(self) -> None:
        manifest = harness.load_manifest(MANIFEST_PATH)
        self.assertEqual(manifest["schema_version"], 1)
        ids = [c["id"] for c in manifest["corpora"]]
        self.assertIn("w3c-epub-tests", ids)
        self.assertIn("idpf-epub3-samples", ids)
        self.assertIn("standard-ebooks", ids)
        se = next(c for c in manifest["corpora"] if c["id"] == "standard-ebooks")
        self.assertTrue(se["opt_in"])
        self.assertEqual(len(se["items"]), 5)

    def test_rejects_bad_schema_and_duplicate_ids(self) -> None:
        bad_schema = _valid_manifest()
        bad_schema["schema_version"] = 99
        with self.assertRaises(harness.CorpusError):
            harness.validate_manifest(bad_schema)

        dup = _valid_manifest()
        dup["corpora"].append(dict(dup["corpora"][0]))
        with self.assertRaises(harness.CorpusError):
            harness.validate_manifest(dup)

    def test_rejects_non_https_and_bad_pins(self) -> None:
        for bad_url in (
            "http://example.com/a.tar.gz",
            "file:///etc/passwd",
            "https://user:pass@example.com/a.tar.gz",
        ):
            m = _valid_manifest()
            m["corpora"][0]["url"] = bad_url
            with self.subTest(bad_url=bad_url), self.assertRaises(harness.CorpusError):
                harness.validate_manifest(m)

        m_commit = _valid_manifest()
        m_commit["corpora"][0]["commit"] = "deadbeef"
        with self.assertRaises(harness.CorpusError):
            harness.validate_manifest(m_commit)

        m_sha = _valid_manifest()
        m_sha["corpora"][0]["sha256"] = "not-a-sha"
        with self.assertRaises(harness.CorpusError):
            harness.validate_manifest(m_sha)

    def test_rejects_non_opt_in_epub_list_without_sha256(self) -> None:
        m = {
            "schema_version": 1,
            "corpora": [
                {
                    "id": "books",
                    "name": "Books",
                    "type": "epub_list",
                    "opt_in": False,
                    "license": "CC0",
                    "items": [
                        {
                            "id": "book-1",
                            "url": "https://example.com/book-1.epub",
                            "sha256": None,
                        }
                    ],
                }
            ],
        }
        with self.assertRaises(harness.CorpusError):
            harness.validate_manifest(m)


class NetworkAndChecksumTests(unittest.TestCase):
    def test_redirect_handler_rejects_downgrade_to_http(self) -> None:
        handler = harness._HttpsOnlyRedirectHandler()
        req = urllib.request.Request("https://example.com/start")
        with self.assertRaises(harness.CorpusError):
            handler.redirect_request(req, None, 302, "Found", {}, "http://example.com/evil")

    def test_redirect_handler_rejects_relative_or_file_scheme(self) -> None:
        handler = harness._HttpsOnlyRedirectHandler()
        req = urllib.request.Request("https://example.com/start")
        with self.assertRaises(harness.CorpusError):
            handler.redirect_request(req, None, 302, "Found", {}, "file:///etc/passwd")

    def test_download_sha256_mismatch_aborts_and_removes_part(self) -> None:
        payload = b"hello corpus bytes"
        wrong_sha = hashlib.sha256(b"different").hexdigest()

        class _FakeResp:
            def __init__(self) -> None:
                self._buf = io.BytesIO(payload)

            def geturl(self) -> str:
                return "https://example.com/archive.tar.gz"

            def read(self, n: int = -1) -> bytes:
                return self._buf.read(n)

            def __enter__(self) -> _FakeResp:
                return self

            def __exit__(self, *args: object) -> bool:
                return False

        fake_opener = mock.Mock()
        fake_opener.open.return_value = _FakeResp()

        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "archive.tar.gz"
            with self.assertRaises(harness.CorpusError) as ctx:
                harness.download_https_verified(
                    "https://example.com/archive.tar.gz",
                    dest,
                    wrong_sha,
                    opener=fake_opener,
                )
            self.assertIn("SHA-256 mismatch", str(ctx.exception))
            self.assertFalse(dest.exists())
            self.assertFalse(dest.with_suffix(dest.suffix + ".part").exists())

    def test_cached_file_sha256_mismatch_aborts(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "archive.tar.gz"
            dest.write_bytes(b"corrupted")
            expected = hashlib.sha256(b"original").hexdigest()
            with self.assertRaises(harness.CorpusError) as ctx:
                harness.download_https_verified(
                    "https://example.com/archive.tar.gz",
                    dest,
                    expected,
                )
            self.assertIn("SHA-256 mismatch", str(ctx.exception))

    def test_download_enforces_max_bytes(self) -> None:
        payload = b"x" * 1024
        sha = hashlib.sha256(payload).hexdigest()

        class _FakeResp:
            def __init__(self) -> None:
                self._buf = io.BytesIO(payload)

            def geturl(self) -> str:
                return "https://example.com/archive.tar.gz"

            def read(self, n: int = -1) -> bytes:
                return self._buf.read(n)

            def __enter__(self) -> _FakeResp:
                return self

            def __exit__(self, *args: object) -> bool:
                return False

        fake_opener = mock.Mock()
        fake_opener.open.return_value = _FakeResp()

        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "too_big.tar.gz"
            with self.assertRaises(harness.CorpusError) as ctx:
                harness.download_https_verified(
                    "https://example.com/archive.tar.gz",
                    dest,
                    sha,
                    max_bytes=100,
                    opener=fake_opener,
                )
            self.assertIn("max byte limit", str(ctx.exception))
            self.assertFalse(dest.exists())
            self.assertFalse(dest.with_suffix(dest.suffix + ".part").exists())


class SafeExtractionTests(unittest.TestCase):
    def test_tar_rejects_path_traversal_absolute_drive_and_links(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            dest = tmp_path / "out"

            bad_names = [
                "../evil.txt",
                "a/../../evil.txt",
                "/etc/passwd",
                "C:/Windows/win.ini",
                "sub\\evil.txt",
            ]
            for name in bad_names:
                with self.subTest(name=name):
                    arc = tmp_path / "bad.tar.gz"
                    info = tarfile.TarInfo(name)
                    _make_tar_with_member(arc, info, b"boom")
                    with self.assertRaises(harness.CorpusError):
                        harness.safe_extract_tar(arc, dest)

            for link_type, label in ((tarfile.SYMTYPE, "symlink"), (tarfile.LNKTYPE, "hardlink")):
                with self.subTest(link=label):
                    arc = tmp_path / f"{label}.tar.gz"
                    info = tarfile.TarInfo("pkg/link")
                    info.type = link_type
                    info.linkname = "/etc/passwd"
                    _make_tar_with_member(arc, info)
                    with self.assertRaises(harness.CorpusError):
                        harness.safe_extract_tar(arc, dest)

    def test_tar_enforces_entry_and_byte_limits(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            arc = tmp_path / "many.tar.gz"
            with tarfile.open(arc, "w:gz") as tf:
                for i in range(3):
                    info = tarfile.TarInfo(f"dir/f{i}.txt")
                    payload = b"1234567890"
                    info.size = len(payload)
                    tf.addfile(info, io.BytesIO(payload))
            with self.assertRaises(harness.CorpusError):
                harness.safe_extract_tar(arc, tmp_path / "e", max_entries=2)
            with self.assertRaises(harness.CorpusError):
                harness.safe_extract_tar(arc, tmp_path / "b", max_unpacked_bytes=20)

    def test_zip_rejects_traversal_and_symlink(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            dest = tmp_path / "out"

            for bad_name in ("../escape.txt", "/abs/path.txt", "C:/drive.txt"):
                with self.subTest(bad_name=bad_name):
                    zp = tmp_path / "bad.zip"
                    with zipfile.ZipFile(zp, "w") as zf:
                        zf.writestr(bad_name, b"nope")
                    with self.assertRaises(harness.CorpusError):
                        harness.safe_extract_zip(zp, dest)

            zp_sym = tmp_path / "sym.zip"
            with zipfile.ZipFile(zp_sym, "w") as zf:
                info = zipfile.ZipInfo("evil_link")
                info.external_attr = (stat.S_IFLNK | 0o777) << 16
                zf.writestr(info, b"/etc/passwd")
            with self.assertRaises(harness.CorpusError):
                harness.safe_extract_zip(zp_sym, dest)

            zp_fifo = tmp_path / "fifo.zip"
            with zipfile.ZipFile(zp_fifo, "w") as zf:
                info = zipfile.ZipInfo("evil_fifo")
                info.external_attr = (stat.S_IFIFO | 0o644) << 16
                zf.writestr(info, b"")
            with self.assertRaises(harness.CorpusError):
                harness.safe_extract_zip(zp_fifo, dest)

    def test_tar_rejects_fifo_device_and_nul_byte_paths(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            dest = tmp_path / "out"

            for special_type, label in (
                (tarfile.FIFOTYPE, "fifo"),
                (tarfile.CHRTYPE, "chrdev"),
                (tarfile.BLKTYPE, "blkdev"),
            ):
                with self.subTest(special=label):
                    arc = tmp_path / f"{label}.tar.gz"
                    info = tarfile.TarInfo(f"pkg/{label}")
                    info.type = special_type
                    _make_tar_with_member(arc, info)
                    with self.assertRaises(harness.CorpusError):
                        harness.safe_extract_tar(arc, dest)

            with self.assertRaises(harness.CorpusError):
                harness.validate_member_path("dir/bad\x00name.txt", dest)


class EpubPackingTests(unittest.TestCase):
    def test_pack_epub_mimetype_first_stored_and_rest_sorted_deflated(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            src_dir = _create_unpacked_epub(tmp_path / "book")
            out1 = tmp_path / "out1.epub"
            out2 = tmp_path / "out2.epub"

            harness.pack_epub_dir(src_dir, out1)
            harness.pack_epub_dir(src_dir, out2)

            self.assertEqual(out1.read_bytes(), out2.read_bytes(), "Packing must be deterministic")

            with zipfile.ZipFile(out1, "r") as zf:
                infos = zf.infolist()
                self.assertEqual(infos[0].filename, "mimetype")
                self.assertEqual(infos[0].compress_type, zipfile.ZIP_STORED)
                self.assertEqual(zf.read("mimetype"), b"application/epub+zip")
                rest_names = [i.filename for i in infos[1:]]
                self.assertEqual(rest_names, sorted(rest_names))
                for info in infos[1:]:
                    self.assertEqual(info.compress_type, zipfile.ZIP_DEFLATED)

    def test_discover_epub_dirs_stops_at_epub_root(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            a = _create_unpacked_epub(tmp_path / "tests" / "pkg-a")
            b = _create_unpacked_epub(tmp_path / "tests" / "nav-b", include_mimetype=False)
            (tmp_path / "tests" / "helper.sh").write_text("#!/bin/sh\n", encoding="utf-8")
            found = harness.discover_epub_dirs(tmp_path / "tests")
            self.assertEqual(found, sorted([a, b]))


class ClassificationAndDiffTests(unittest.TestCase):
    def test_classify_all_five_statuses(self) -> None:
        st, _, wc, _ = harness.classify_result(
            expected_tier=1,
            convert_exit=0,
            convert_stdout="ok",
            convert_stderr="",
            timed_out=False,
            output_bytes=512,
            inspect_exit=0,
            inspect_stdout="Valid KFX Container",
            inspect_stderr="",
        )
        self.assertEqual((st, wc), ("PASS", 0))

        st, codes, wc, _ = harness.classify_result(
            expected_tier=1,
            convert_exit=0,
            convert_stdout="",
            convert_stderr="[WARN] CSS_PROPERTY_IGNORED: writing-mode",
            timed_out=False,
            output_bytes=512,
            inspect_exit=0,
            inspect_stdout="Valid KFX Container",
            inspect_stderr="",
        )
        self.assertEqual(st, "PASS_WITH_WARNINGS")
        self.assertIn("CSS_PROPERTY_IGNORED", codes)
        self.assertEqual(wc, 1)

        st, codes, _, _ = harness.classify_result(
            expected_tier=3,
            convert_exit=0,
            convert_stdout="",
            convert_stderr="[WARN] FXL_NOT_SUPPORTED: pre-paginated",
            timed_out=False,
            output_bytes=512,
            inspect_exit=0,
            inspect_stdout="Valid KFX Container",
            inspect_stderr="",
        )
        self.assertEqual(st, "EXPECTED_UNSUPPORTED")
        self.assertIn("FXL_NOT_SUPPORTED", codes)

        st, _, _, excerpt = harness.classify_result(
            expected_tier=3,
            convert_exit=1,
            convert_stdout="",
            convert_stderr="[ERROR] SCRIPTING_UNSUPPORTED: interactive script rejected",
            timed_out=False,
            output_bytes=0,
            inspect_exit=None,
            inspect_stdout="",
            inspect_stderr="",
        )
        self.assertEqual(st, "EXPECTED_UNSUPPORTED")
        self.assertTrue(excerpt)

        st, _, _, _ = harness.classify_result(
            expected_tier=1,
            convert_exit=1,
            convert_stdout="",
            convert_stderr="[ERROR] malformed OPF",
            timed_out=False,
            output_bytes=0,
            inspect_exit=None,
            inspect_stdout="",
            inspect_stderr="",
        )
        self.assertEqual(st, "FAIL")

        st, _, _, _ = harness.classify_result(
            expected_tier=1,
            convert_exit=0,
            convert_stdout="",
            convert_stderr="",
            timed_out=False,
            output_bytes=0,
            inspect_exit=None,
            inspect_stdout="",
            inspect_stderr="",
        )
        self.assertEqual(st, "FAIL")

        st, _, _, _ = harness.classify_result(
            expected_tier=1,
            convert_exit=0,
            convert_stdout="",
            convert_stderr="",
            timed_out=False,
            output_bytes=1024,
            inspect_exit=1,
            inspect_stdout="",
            inspect_stderr="[ERROR] bad header",
        )
        self.assertEqual(st, "FAIL")

        for panic_kwargs in (
            dict(convert_exit=101, convert_stderr="thread 'main' panicked at src/foo.rs:10", timed_out=False),
            dict(convert_exit=-6, convert_stderr="", timed_out=False),
            dict(convert_exit=None, convert_stderr="", timed_out=True),
        ):
            st, _, _, _ = harness.classify_result(
                expected_tier=1,
                convert_stdout="",
                output_bytes=0,
                inspect_exit=None,
                inspect_stdout="",
                inspect_stderr="",
                **panic_kwargs,
            )
            self.assertEqual(st, "PANIC")

    def test_diff_detects_regressions_and_improvements(self) -> None:
        baseline = {
            "cases": {
                "w/a": {"status": "PASS", "warning_codes": []},
                "w/b": {"status": "PASS_WITH_WARNINGS", "warning_codes": ["W_OLD"]},
                "w/c": {"status": "EXPECTED_UNSUPPORTED", "warning_codes": ["FXL_NOT_SUPPORTED"]},
                "w/d": {"status": "FAIL", "warning_codes": []},
            }
        }
        report = {
            "results": [
                {"id": "w/a", "status": "FAIL", "warning_codes": []},
                {"id": "w/b", "status": "PASS_WITH_WARNINGS", "warning_codes": ["W_OLD", "W_NEW"]},
                {"id": "w/c", "status": "PANIC", "warning_codes": []},
                {"id": "w/d", "status": "PASS", "warning_codes": []},
                {"id": "w/e", "status": "FAIL", "warning_codes": []},
            ]
        }
        delta = harness.diff_reports(report, baseline)
        self.assertFalse(delta["ok"])
        kinds = {r["id"]: r["kind"] for r in delta["regressions"]}
        self.assertEqual(
            kinds,
            {
                "w/a": "NEW_FAIL",
                "w/b": "NEW_WARNING_CODE",
                "w/c": "NEW_PANIC",
                "w/e": "NEW_FAIL",
            },
        )
        self.assertEqual(delta["improvements"], [{"id": "w/d", "from": "FAIL", "to": "PASS"}])

    def test_end_to_end_run_with_mock_kfx_conv_uses_word_wise_false_and_json(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            cache_dir = tmp_path / "cache"
            packed_dir = cache_dir / "packed" / "w3c-epub-tests"
            src_epub = _create_unpacked_epub(tmp_path / "raw_pkg")
            harness.pack_epub_dir(src_epub, packed_dir / "pkg-ok.epub")
            harness.pack_epub_dir(src_epub, packed_dir / "pkg-fail.epub")
            harness.pack_epub_dir(src_epub, packed_dir / "fxl-skip.epub")

            args_log = tmp_path / "invocations.jsonl"
            mock_bin = tmp_path / "mock_kfx_conv.py"
            mock_bin.write_text(
                f"""#!/usr/bin/env python3
import json, pathlib, sys
args = sys.argv[1:]
with open({str(args_log)!r}, "a", encoding="utf-8") as fh:
    fh.write(json.dumps(args) + "\\n")
if "--version" in args:
    print("kfx-conv 0.1.5-mock")
    raise SystemExit(0)
if "--inspect" in args:
    print("Valid KFX Container")
    raise SystemExit(0)
epub = args[0]
out = pathlib.Path(args[args.index("-o") + 1])
if "pkg-fail" in epub:
    print(json.dumps({{
        "status": "error",
        "input_bytes": 100,
        "output_bytes": 0,
        "duration_ms": 1,
        "warnings": [],
        "warning_count": 0,
        "preflight_ok": False,
        "error": "synthetic failure",
    }}))
    raise SystemExit(1)
if "fxl-skip" in epub:
    out.write_bytes(b"KFXDATA")
    print(json.dumps({{
        "status": "ok",
        "input_bytes": 100,
        "output_bytes": 7,
        "duration_ms": 1,
        "warnings": ["FXL_NOT_SUPPORTED: pre-paginated"],
        "warning_count": 1,
        "preflight_ok": True,
        "error": None,
    }}))
    raise SystemExit(0)
out.write_bytes(b"KFXDATA")
print(json.dumps({{
    "status": "ok",
    "input_bytes": 100,
    "output_bytes": 7,
    "duration_ms": 1,
    "warnings": [],
    "warning_count": 0,
    "preflight_ok": True,
    "error": None,
}}))
raise SystemExit(0)
""",
                encoding="utf-8",
            )
            os.chmod(mock_bin, 0o755)

            manifest_path = tmp_path / "manifest.json"
            manifest = {
                "schema_version": 1,
                "corpora": [
                    {
                        "id": "w3c-epub-tests",
                        "name": "W3C Mock",
                        "type": "tarball",
                        "opt_in": False,
                        "url": "https://example.com/w3c.tar.gz",
                        "commit": "a" * 40,
                        "sha256": "b" * 64,
                        "source_subdir": "tests",
                        "license": "W3C",
                    }
                ],
            }
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")

            report_path = tmp_path / "report.json"
            scorecard_path = tmp_path / "scorecard.md"
            baseline_path = tmp_path / "baseline.json"

            report, code = harness.cmd_run(
                manifest_path=manifest_path,
                cache_dir=cache_dir,
                kfx_conv=mock_bin,
                report_path=report_path,
                scorecard_path=scorecard_path,
                save_baseline_path=baseline_path,
            )
            self.assertEqual(code, 0)
            self.assertTrue(report_path.is_file())
            self.assertTrue(scorecard_path.is_file())
            self.assertTrue(baseline_path.is_file())

            invocations = [json.loads(ln) for ln in args_log.read_text(encoding="utf-8").splitlines()]
            convert_invocations = [inv for inv in invocations if "-o" in inv]
            self.assertEqual(len(convert_invocations), 3)
            for inv in convert_invocations:
                self.assertIn("--word-wise=false", inv)
                self.assertIn("--json", inv)

            by_id = {r["id"]: r["status"] for r in report["results"]}
            self.assertEqual(by_id["w3c-epub-tests/pkg-ok"], "PASS")
            self.assertEqual(by_id["w3c-epub-tests/pkg-fail"], "FAIL")
            self.assertEqual(by_id["w3c-epub-tests/fxl-skip"], "EXPECTED_UNSUPPORTED")

            diff_proc = subprocess.run(
                [
                    sys.executable,
                    str(SCRIPT_PATH),
                    "diff",
                    "--report",
                    str(report_path),
                    "--baseline",
                    str(baseline_path),
                ],
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(diff_proc.returncode, 0, msg=diff_proc.stdout + diff_proc.stderr)

    def test_cmd_fetch_clears_packed_when_verified_sha256_changes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            cache_dir = tmp_path / "cache"
            cid = "sample-corpus"

            # Build an in-memory tarball containing one unpacked EPUB directory
            src_root = tmp_path / "src_repo" / "tests" / "new-case"
            _create_unpacked_epub(src_root)
            tar_buf = io.BytesIO()
            with tarfile.open(fileobj=tar_buf, mode="w:gz") as tf:
                tf.add(tmp_path / "src_repo", arcname="sample-repo")
            tar_bytes = tar_buf.getvalue()
            tar_sha = hashlib.sha256(tar_bytes).hexdigest()

            # Pre-populate cache with an older .verified_sha256 and a stale packed .epub
            corpus_raw = cache_dir / "raw" / cid
            corpus_packed = cache_dir / "packed" / cid
            corpus_raw.mkdir(parents=True, exist_ok=True)
            corpus_packed.mkdir(parents=True, exist_ok=True)
            (corpus_raw / ".verified_sha256").write_text("0" * 64 + "\n", encoding="utf-8")
            stale_epub = corpus_packed / "stale-old-case.epub"
            stale_epub.write_bytes(b"STALE")

            downloads_dir = cache_dir / "downloads"
            downloads_dir.mkdir(parents=True, exist_ok=True)
            (downloads_dir / f"{cid}.tar.gz").write_bytes(tar_bytes)

            manifest_path = tmp_path / "manifest.json"
            manifest = {
                "schema_version": 1,
                "corpora": [
                    {
                        "id": cid,
                        "name": "Sample Corpus",
                        "type": "tarball",
                        "opt_in": False,
                        "url": "https://example.com/sample.tar.gz",
                        "commit": "a" * 40,
                        "sha256": tar_sha,
                        "source_subdir": "tests",
                        "license": "MIT",
                    }
                ],
            }
            manifest_path.write_text(json.dumps(manifest), encoding="utf-8")

            summary = harness.cmd_fetch(manifest_path=manifest_path, cache_dir=cache_dir)
            self.assertEqual(summary["corpora"][cid]["count"], 1)
            self.assertFalse(stale_epub.exists(), "Stale packed EPUB must be cleared on SHA change")
            self.assertTrue((corpus_packed / "new-case.epub").is_file())
            self.assertEqual(
                (corpus_raw / ".verified_sha256").read_text(encoding="utf-8").strip(),
                tar_sha,
            )


if __name__ == "__main__":
    unittest.main()
