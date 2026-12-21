"""Calibre OutputFormatPlugin for direct EPUB/e-book -> native Amazon KFX conversion."""

from __future__ import annotations

import copy
import os
import shutil
import subprocess
import tempfile
from pathlib import Path
from typing import Any, Optional

PLUGIN_VERSION = (0, 1, 5)
PLUGIN_VERSION_STR = "0.1.5"
_SUBPROCESS_TIMEOUT_SECONDS = 600
_COPY_CHUNK_SIZE = 64 * 1024

try:
    from calibre_plugins.kfx_converter_output import binary_manager, config  # type: ignore[import-not-found]
except ImportError:
    from . import binary_manager, config  # type: ignore[no-redef]

try:
    from calibre.customize.conversion import (  # type: ignore[import-not-found]
        OptionRecommendation,
        OutputFormatPlugin,
    )
    from calibre.customize.ui import plugin_for_output_format  # type: ignore[import-not-found]
    from calibre.ebooks import ConversionError  # type: ignore[import-not-found]
    from calibre.utils.config import config_dir  # type: ignore[import-not-found]
except ImportError:

    class ConversionError(Exception):  # type: ignore[no-redef]
        """Fallback ConversionError for non-Calibre test runners."""

    class _StubOption:
        def __init__(self, name: str, choices: Any = None, help_text: str = "") -> None:
            self.name = name
            self.choices = choices
            self.help = help_text

    class OptionRecommendation:  # type: ignore[no-redef]
        """Minimal OptionRecommendation stand-in outside Calibre."""

        LOW = 1
        MED = 2
        HIGH = 3

        def __init__(
            self,
            recommended_value: Any = None,
            level: int = LOW,
            *,
            option: Any = None,
            name: str = "",
            help: str = "",
            long_switch: Any = None,
            short_switch: Any = None,
            choices: Any = None,
        ) -> None:
            self.recommended_value = recommended_value
            self.level = level
            self.option = option or _StubOption(name=name, choices=choices, help_text=help)
            self.long_switch = long_switch
            self.short_switch = short_switch

    class OutputFormatPlugin:  # type: ignore[no-redef]
        """Minimal OutputFormatPlugin stand-in outside Calibre."""

        options = set()
        recommendations = set()

    def plugin_for_output_format(_fmt: str) -> Any:  # type: ignore[no-redef]
        return None

    config_dir = os.path.join(os.path.expanduser("~"), ".config", "calibre")


def _forward_lines(log: Any, text: str, level: str) -> None:
    if not text or log is None:
        return
    method = getattr(log, level, None)
    for line in text.splitlines():
        if not line.strip():
            continue
        if callable(method):
            method(line)
        elif hasattr(log, "info") and callable(log.info):
            log.info(line)


def _atomic_copy_file(src: str, dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    tmp_path: Optional[str] = None
    try:
        with tempfile.NamedTemporaryFile(
            mode="wb",
            dir=str(dest.parent),
            prefix=".kfx-tmp-",
            delete=False,
        ) as out_fh:
            tmp_path = out_fh.name
            with open(src, "rb") as in_fh:
                shutil.copyfileobj(in_fh, out_fh, length=_COPY_CHUNK_SIZE)
            out_fh.flush()
            try:
                os.fsync(out_fh.fileno())
            except OSError:
                pass
        os.replace(tmp_path, str(dest))
        tmp_path = None
    finally:
        if tmp_path is not None:
            try:
                os.unlink(tmp_path)
            except OSError:
                pass


def _merge_sdr_directory(temp_sdr: str, dest_sdr: Path, log: Any) -> None:
    """Safely merge regular files from temp_sdr into dest_sdr without deleting existing files."""
    if not os.path.isdir(temp_sdr) or os.path.islink(temp_sdr):
        return
    if dest_sdr.is_symlink():
        _forward_lines(
            log,
            "Skipping .sdr sidecar copy because destination is a symlink: {}".format(
                dest_sdr
            ),
            "warning",
        )
        return

    dest_sdr.mkdir(parents=True, exist_ok=True)
    for root, dirs, files in os.walk(temp_sdr, followlinks=False):
        rel_root = os.path.relpath(root, temp_sdr)
        # Never descend into symlinked subdirectories.
        dirs[:] = [
            d for d in dirs if not os.path.islink(os.path.join(root, d))
        ]
        target_dir = dest_sdr if rel_root == "." else dest_sdr / rel_root
        if target_dir.is_symlink():
            _forward_lines(
                log,
                "Skipping symlinked .sdr subdirectory: {}".format(target_dir),
                "warning",
            )
            dirs[:] = []
            continue
        target_dir.mkdir(parents=True, exist_ok=True)

        for filename in files:
            src_file = os.path.join(root, filename)
            if os.path.islink(src_file) or not os.path.isfile(src_file):
                _forward_lines(
                    log,
                    "Skipping non-regular/symlink entry in .sdr output: {}".format(
                        src_file
                    ),
                    "warning",
                )
                continue
            dst_file = target_dir / filename
            if dst_file.is_symlink():
                _forward_lines(
                    log,
                    "Skipping symlink destination in .sdr directory: {}".format(
                        dst_file
                    ),
                    "warning",
                )
                continue
            _atomic_copy_file(src_file, dst_file)


def _clone_opts_with_epub_defaults(opts: Any, epub_plugin: Any) -> Any:
    """Shallow-copy opts and fill any missing EPUBOutput option defaults."""
    epub_opts = copy.copy(opts)
    for rec in getattr(epub_plugin, "options", ()):
        opt = getattr(rec, "option", None)
        name = getattr(opt, "name", None)
        if name and not hasattr(epub_opts, name):
            setattr(epub_opts, name, rec.recommended_value)
    return epub_opts


def _resolve_option(opts: Any, attr_name: str, pref_key: str) -> Any:
    value = getattr(opts, attr_name, None)
    if value is None:
        return config.prefs[pref_key]
    return value


class KfxConverterOutput(OutputFormatPlugin):
    name = "KFX Converter Output"
    description = (
        "Convert e-books directly to native Amazon KFX using kfx-converter "
        "(no Kindle Previewer required)."
    )
    author = "hwanjongyu"
    version = PLUGIN_VERSION
    minimum_calibre_version = (5, 0, 0)
    file_type = "kfx"
    commit_name = "kfx_converter_output"
    supported_platforms = ["windows", "osx", "linux"]

    options = {
        OptionRecommendation(
            name="kfx_content_type",
            recommended_value=config.prefs["content_type"],
            level=OptionRecommendation.LOW,
            choices=("EBOK", "PDOC"),
            help="Kindle content type: EBOK (book/lockscreen) or PDOC (personal document).",
        ),
        OptionRecommendation(
            name="kfx_word_wise",
            recommended_value=config.prefs["word_wise"],
            level=OptionRecommendation.LOW,
            help="Generate Word Wise LanguageLayer (.kll) sidecar inside <output>.sdr/ for English books.",
        ),
        OptionRecommendation(
            name="kfx_word_wise_dict",
            recommended_value=config.prefs["word_wise_dict"],
            level=OptionRecommendation.LOW,
            help="Optional explicit path to a Word Wise WWK1 cache (.wwk1) or Kindle .klld database.",
        ),
        OptionRecommendation(
            name="kfx_conv_path",
            recommended_value=config.prefs["kfx_conv_path"],
            level=OptionRecommendation.LOW,
            help="Explicit path to kfx-conv executable (overrides PATH, cache, and auto-download).",
        ),
        OptionRecommendation(
            name="kfx_auto_download",
            recommended_value=config.prefs["auto_download"],
            level=OptionRecommendation.LOW,
            help="Download a SHA-256 verified kfx-conv release binary automatically if none is found locally.",
        ),
    }

    def is_customizable(self) -> bool:
        return True

    def config_widget(self) -> Any:
        return config.ConfigWidget()

    def save_settings(self, config_widget: Any) -> None:
        config_widget.save_settings()

    def convert(self, oeb_book: Any, output_path: Any, input_plugin: Any, opts: Any, log: Any) -> None:
        content_type = str(
            _resolve_option(opts, "kfx_content_type", "content_type")
        ).strip().upper()
        word_wise = bool(_resolve_option(opts, "kfx_word_wise", "word_wise"))
        word_wise_dict = str(
            _resolve_option(opts, "kfx_word_wise_dict", "word_wise_dict") or ""
        ).strip()
        explicit_path = str(_resolve_option(opts, "kfx_conv_path", "kfx_conv_path") or "")
        auto_download = bool(_resolve_option(opts, "kfx_auto_download", "auto_download"))

        if content_type not in ("EBOK", "PDOC"):
            raise ConversionError(
                "Invalid kfx_content_type {!r}: expected 'EBOK' or 'PDOC'.".format(
                    content_type
                )
            )

        with tempfile.TemporaryDirectory(prefix="kfx-converter-") as tmpdir:
            temp_epub = os.path.join(tmpdir, "input.epub")
            temp_kfx = os.path.join(tmpdir, "output.kfx")

            epub_plugin = plugin_for_output_format("epub")
            if epub_plugin is None:
                raise ConversionError("Calibre EPUB output plugin is unavailable.")

            epub_opts = _clone_opts_with_epub_defaults(opts, epub_plugin)
            _forward_lines(log, "Serializing book to temporary EPUB...", "info")
            epub_plugin.convert(oeb_book, temp_epub, input_plugin, epub_opts, log)

            cache_root = os.path.join(config_dir, "plugins", "kfx_converter_output_cache")
            try:
                binary_path = binary_manager.resolve_kfx_conv(
                    version=PLUGIN_VERSION_STR,
                    explicit_path=explicit_path,
                    auto_download=auto_download,
                    cache_root=cache_root,
                    log=log,
                )
            except binary_manager.BinaryResolutionError as exc:
                raise ConversionError(str(exc)) from exc

            try:
                cmd = binary_manager.build_kfx_conv_command(
                    binary_path=binary_path,
                    input_epub=temp_epub,
                    output_kfx=temp_kfx,
                    content_type=content_type,
                    word_wise=word_wise,
                    word_wise_dict=word_wise_dict or None,
                )
            except ValueError as exc:
                raise ConversionError(str(exc)) from exc

            _forward_lines(
                log,
                "Running kfx-conv (content-type={}, word-wise={})...".format(
                    content_type, "true" if word_wise else "false"
                ),
                "info",
            )
            try:
                proc = subprocess.run(
                    cmd,
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    check=False,
                    timeout=_SUBPROCESS_TIMEOUT_SECONDS,
                )
            except subprocess.TimeoutExpired as exc:
                raise ConversionError(
                    "kfx-conv timed out after {} seconds.".format(
                        _SUBPROCESS_TIMEOUT_SECONDS
                    )
                ) from exc
            except OSError as exc:
                raise ConversionError(
                    "Failed to execute kfx-conv ({}): {}".format(binary_path, exc)
                ) from exc

            _forward_lines(log, proc.stdout, "info")
            if proc.returncode != 0:
                _forward_lines(log, proc.stderr, "error")
                detail = (proc.stderr or proc.stdout or "").strip()
                raise ConversionError(
                    "kfx-conv failed with exit code {}: {}".format(
                        proc.returncode, detail or "no error output"
                    )
                )
            _forward_lines(log, proc.stderr, "warning")

            if not os.path.isfile(temp_kfx) or os.path.getsize(temp_kfx) == 0:
                raise ConversionError(
                    "kfx-conv exited 0 but did not produce a non-empty KFX file."
                )

            if hasattr(output_path, "write") and callable(output_path.write):
                with open(temp_kfx, "rb") as in_fh:
                    while True:
                        chunk = in_fh.read(_COPY_CHUNK_SIZE)
                        if not chunk:
                            break
                        output_path.write(chunk)
                if word_wise:
                    _forward_lines(
                        log,
                        "Word Wise sidecar (.sdr) files require a filesystem output path "
                        "and cannot be written to a stream output.",
                        "warning",
                    )
            else:
                dest_kfx = Path(os.fspath(output_path))
                _atomic_copy_file(temp_kfx, dest_kfx)
                if word_wise:
                    temp_sdr = os.path.join(tmpdir, "output.sdr")
                    dest_sdr = dest_kfx.with_suffix(".sdr")
                    _merge_sdr_directory(temp_sdr, dest_sdr, log)
