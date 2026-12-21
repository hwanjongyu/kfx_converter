"""Configuration storage and lazy Qt preferences widget for KFX Converter Output.

Compatible with Calibre 5-9 (PyQt5/PyQt6 via qt.core) and Python 3.8-3.14+.
Safe to import outside Calibre in headless CLI or unittest environments.
"""

from __future__ import annotations

from typing import Any, Dict


class _FallbackJSONConfig(dict):
    """Minimal dict-backed stand-in for calibre.utils.config.JSONConfig."""

    def __init__(self, _rel_path: str) -> None:
        super().__init__()
        self.defaults: Dict[str, Any] = {}

    def __getitem__(self, key: str) -> Any:
        if key in self:
            return super().__getitem__(key)
        return self.defaults[key]

    def get(self, key: str, default: Any = None) -> Any:
        if key in self:
            return super().__getitem__(key)
        return self.defaults.get(key, default)


try:
    from calibre.utils.config import JSONConfig  # type: ignore[import-not-found]
except ImportError:
    JSONConfig = _FallbackJSONConfig  # type: ignore[misc,assignment]


prefs = JSONConfig("plugins/kfx_converter_output")
prefs.defaults["kfx_conv_path"] = ""
prefs.defaults["content_type"] = "EBOK"
prefs.defaults["word_wise"] = False
prefs.defaults["word_wise_dict"] = ""
prefs.defaults["auto_download"] = True


def ConfigWidget() -> Any:
    """Lazily construct and return the Qt preferences widget."""
    from qt.core import (  # type: ignore[import-not-found]
        QCheckBox,
        QComboBox,
        QFileDialog,
        QFormLayout,
        QHBoxLayout,
        QLabel,
        QLineEdit,
        QPushButton,
        QWidget,
    )

    class _KfxConverterConfigWidget(QWidget):
        def __init__(self) -> None:
            super().__init__()
            layout = QFormLayout(self)

            info = QLabel(
                "Configure how the plugin locates and invokes kfx-conv. "
                "Leave the binary path blank for automatic discovery or verified download."
            )
            info.setWordWrap(True)
            layout.addRow(info)

            path_row = QHBoxLayout()
            self.path_edit = QLineEdit(self)
            self.path_edit.setPlaceholderText("Auto-detect (PATH / package manager / cache)")
            self.path_edit.setText(str(prefs["kfx_conv_path"] or ""))
            browse_btn = QPushButton("Browse...", self)
            browse_btn.clicked.connect(self._browse_binary)
            path_row.addWidget(self.path_edit)
            path_row.addWidget(browse_btn)
            layout.addRow("kfx-conv binary path:", path_row)

            self.content_type_combo = QComboBox(self)
            self.content_type_combo.addItems(["EBOK", "PDOC"])
            current_type = str(prefs["content_type"] or "EBOK").strip().upper()
            idx = self.content_type_combo.findText(current_type)
            self.content_type_combo.setCurrentIndex(idx if idx >= 0 else 0)
            layout.addRow("Default content type:", self.content_type_combo)

            self.word_wise_checkbox = QCheckBox(
                "Generate Word Wise sidecar (.sdr/.kll) for English books", self
            )
            self.word_wise_checkbox.setChecked(bool(prefs["word_wise"]))
            layout.addRow("Word Wise:", self.word_wise_checkbox)

            dict_row = QHBoxLayout()
            self.word_wise_dict_edit = QLineEdit(self)
            self.word_wise_dict_edit.setPlaceholderText(
                "Optional: local .wwk1 cache or Kindle kll.en.en.klld"
            )
            self.word_wise_dict_edit.setText(str(prefs["word_wise_dict"] or ""))
            dict_browse_btn = QPushButton("Browse...", self)
            dict_browse_btn.clicked.connect(self._browse_word_wise_dict)
            dict_row.addWidget(self.word_wise_dict_edit)
            dict_row.addWidget(dict_browse_btn)
            layout.addRow("Word Wise dictionary:", dict_row)

            self.auto_download_checkbox = QCheckBox(
                "Download verified kfx-conv binary from GitHub Releases if missing",
                self,
            )
            self.auto_download_checkbox.setChecked(bool(prefs["auto_download"]))
            layout.addRow("Auto-download:", self.auto_download_checkbox)

        def _browse_binary(self) -> None:
            selected, _ = QFileDialog.getOpenFileName(
                self,
                "Select kfx-conv executable",
                self.path_edit.text().strip(),
            )
            if selected:
                self.path_edit.setText(selected)

        def _browse_word_wise_dict(self) -> None:
            selected, _ = QFileDialog.getOpenFileName(
                self,
                "Select Word Wise dictionary (.klld or .wwk1)",
                self.word_wise_dict_edit.text().strip(),
                "Word Wise Dictionaries (*.klld *.wwk1);;All Files (*)",
            )
            if selected:
                self.word_wise_dict_edit.setText(selected)

        def save_settings(self) -> None:
            prefs["kfx_conv_path"] = self.path_edit.text().strip()
            prefs["content_type"] = (
                self.content_type_combo.currentText().strip().upper() or "EBOK"
            )
            prefs["word_wise"] = bool(self.word_wise_checkbox.isChecked())
            prefs["word_wise_dict"] = self.word_wise_dict_edit.text().strip()
            prefs["auto_download"] = bool(self.auto_download_checkbox.isChecked())

    return _KfxConverterConfigWidget()
