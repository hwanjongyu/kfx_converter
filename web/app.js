import { loadKfxWasm } from "./kfx-wasm.js";
import { SAMPLE_EPUB_FILENAME, buildSampleEpubBytes } from "./sample-epub.js";

const SOFT_FILE_SIZE_LIMIT_BYTES = 100 * 1024 * 1024; // 100 MiB

const els = {
  version: document.getElementById("wasm-version"),
  usageCounter: document.getElementById("usage-counter"),
  themeToggle: document.getElementById("theme-toggle"),
  iconSun: document.getElementById("icon-sun"),
  iconMoon: document.getElementById("icon-moon"),
  status: document.getElementById("status-banner"),
  tabConvert: document.getElementById("tab-convert"),
  tabInspect: document.getElementById("tab-inspect"),
  panelConvert: document.getElementById("panel-convert"),
  panelInspect: document.getElementById("panel-inspect"),

  epubDropzone: document.getElementById("epub-dropzone"),
  epubInput: document.getElementById("epub-input"),
  epubFileInfo: document.getElementById("epub-file-info"),
  sampleEpubBtn: document.getElementById("sample-epub-btn"),
  convertBtn: document.getElementById("convert-btn"),
  resetConvertBtn: document.getElementById("reset-convert-btn"),
  convertWarning: document.getElementById("convert-warning"),
  convertResult: document.getElementById("convert-result"),
  downloadBtn: document.getElementById("download-btn"),
  inspectOutputBtn: document.getElementById("inspect-output-btn"),
  metadataList: document.getElementById("metadata-list"),
  warningsBox: document.getElementById("warnings-box"),
  warningsList: document.getElementById("warnings-list"),

  kfxDropzone: document.getElementById("kfx-dropzone"),
  kfxInput: document.getElementById("kfx-input"),
  kfxFileInfo: document.getElementById("kfx-file-info"),
  inspectResult: document.getElementById("inspect-result"),
  chunkFilter: document.getElementById("chunk-filter"),
  headerCards: document.getElementById("header-cards"),
  chunkTbody: document.getElementById("chunk-tbody"),
  chunkCountNote: document.getElementById("chunk-count-note"),
};

let kfxWasm = null;
let selectedEpubFile = null;
let lastOutputBytes = null;
let lastDownloadUrl = null;
let lastDownloadName = "converted.kfx";
let currentInspectData = null;

function setBanner(kind, message) {
  els.status.className = `banner banner-${kind}`;
  els.status.textContent = message;
  els.status.hidden = false;
}

function hideBanner() {
  els.status.hidden = true;
}

function getSelectedContentType() {
  const checked = document.querySelector('input[name="content-type"]:checked');
  return checked && checked.value === "PDOC" ? "PDOC" : "EBOK";
}

function resolveEffectiveTheme() {
  try {
    const saved = localStorage.getItem("kfx-theme");
    if (saved === "dark" || saved === "light") {
      return saved;
    }
  } catch {
    // Ignore storage access errors in private browsing.
  }
  return window.matchMedia && window.matchMedia("(prefers-color-scheme: dark)").matches
    ? "dark"
    : "light";
}

function applyTheme(theme) {
  const isDark = theme === "dark";
  document.documentElement.dataset.theme = theme;
  if (els.iconSun && els.iconMoon) {
    els.iconSun.hidden = !isDark;
    els.iconMoon.hidden = isDark;
  }
  if (els.themeToggle) {
    els.themeToggle.setAttribute(
      "aria-label",
      isDark ? "Switch to light mode" : "Switch to dark mode",
    );
  }
}

function initThemeToggle() {
  applyTheme(resolveEffectiveTheme());
  if (!els.themeToggle) {
    return;
  }
  els.themeToggle.addEventListener("click", () => {
    const next = document.documentElement.dataset.theme === "dark" ? "light" : "dark";
    applyTheme(next);
    try {
      localStorage.setItem("kfx-theme", next);
    } catch {
      // Ignore storage access errors.
    }
  });
}

function trackAnonymousEvent(path, title) {
  try {
    if (typeof globalThis.goatcounter?.count === "function") {
      globalThis.goatcounter.count({ path, title, event: true });
    }
  } catch {
    // Analytics must never interrupt local browser processing.
  }
}

const GOATCOUNTER_SCRIPT_RE =
  /^https:\/\/[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.goatcounter\.com\/count$/;

function getGoatCounterBaseUrl() {
  try {
    const script = document.querySelector("script[data-goatcounter]");
    const endpoint = script?.getAttribute("data-goatcounter")?.trim() || "";
    if (!GOATCOUNTER_SCRIPT_RE.test(endpoint)) {
      return null;
    }
    return endpoint.slice(0, -"/count".length);
  } catch {
    return null;
  }
}

async function fetchGoatCounterCount(baseUrl, path) {
  const url = `${baseUrl}/counter/${encodeURIComponent(path)}.json`;
  const response = await fetch(url, {
    mode: "cors",
    credentials: "omit",
    cache: "no-store",
  });
  if (response.status === 404) {
    return "0";
  }
  if (!response.ok) {
    return null;
  }
  const data = await response.json();
  return typeof data?.count === "string" ? data.count : null;
}

async function refreshUsageCounter() {
  if (!els.usageCounter) {
    return;
  }
  const baseUrl = getGoatCounterBaseUrl();
  if (!baseUrl) {
    return;
  }
  try {
    const [visitors, conversions] = await Promise.all([
      fetchGoatCounterCount(baseUrl, "TOTAL").catch(() => null),
      fetchGoatCounterCount(baseUrl, "/event/convert-epub").catch(() => null),
    ]);
    const parts = [];
    if (visitors !== null) {
      parts.push(`Visitors: ${visitors}`);
    }
    if (conversions !== null) {
      parts.push(`Converted: ${conversions}`);
    }
    if (parts.length > 0) {
      els.usageCounter.textContent = parts.join(" · ");
      els.usageCounter.hidden = false;
    }
  } catch {
    // Fail-silent: public counter badge must never affect local conversion.
  }
}

function formatBytes(bytes) {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(2)} MiB`;
  }
  if (bytes >= 1024) {
    return `${(bytes / 1024).toFixed(1)} KiB`;
  }
  return `${bytes} B`;
}

function sanitizeOutputFilename(rawName) {
  const base = String(rawName || "converted")
    .split(/[\\/]/)
    .pop() || "converted";
  const withoutExt = base.replace(/\.epub$/i, "");
  const cleaned = withoutExt.replace(/[^A-Za-z0-9._ -]+/g, "_").trim() || "converted";
  return cleaned.toLowerCase().endsWith(".kfx") ? cleaned : `${cleaned}.kfx`;
}

function revokeDownloadUrl() {
  if (lastDownloadUrl !== null) {
    URL.revokeObjectURL(lastDownloadUrl);
    lastDownloadUrl = null;
  }
}

function activateTab(tabName) {
  const isConvert = tabName === "convert";
  els.tabConvert.setAttribute("aria-selected", String(isConvert));
  els.tabConvert.tabIndex = isConvert ? 0 : -1;
  els.tabInspect.setAttribute("aria-selected", String(!isConvert));
  els.tabInspect.tabIndex = isConvert ? -1 : 0;
  els.panelConvert.hidden = !isConvert;
  els.panelInspect.hidden = isConvert;
}

function clearElement(node) {
  while (node.firstChild) {
    node.removeChild(node.firstChild);
  }
}

function renderMetadata(metadata) {
  clearElement(els.metadataList);
  const rows = [
    ["Title", metadata.title || "(untitled)"],
    ["Authors", (metadata.creators || []).join(", ") || "(none)"],
    ["Language", metadata.language || "(unspecified)"],
    ["Content Type", metadata.content_type || "EBOK"],
    ["ASIN / Content ID", metadata.asin || metadata.content_id || ""],
    ["Container ID", metadata.container_id || ""],
    ["Sections", String(metadata.sections_count ?? 0)],
    ["Resources", String(metadata.resources_count ?? 0)],
    ["Chunks", String(metadata.chunk_count ?? 0)],
    ["Output Size", formatBytes(metadata.byte_length ?? 0)],
  ];

  for (const [label, value] of rows) {
    const wrapper = document.createElement("div");
    wrapper.className = "meta-item";
    const dt = document.createElement("dt");
    dt.textContent = label;
    const dd = document.createElement("dd");
    dd.textContent = value;
    wrapper.appendChild(dt);
    wrapper.appendChild(dd);
    els.metadataList.appendChild(wrapper);
  }

  clearElement(els.warningsList);
  const warnings = Array.isArray(metadata.warnings) ? metadata.warnings : [];
  if (warnings.length > 0) {
    for (const warning of warnings) {
      const li = document.createElement("li");
      li.textContent = String(warning);
      els.warningsList.appendChild(li);
    }
    els.warningsBox.hidden = false;
  } else {
    els.warningsBox.hidden = true;
  }
}

function renderInspectResult(data) {
  currentInspectData = data;
  clearElement(els.headerCards);

  const cards = [
    ["Version", String(data.version)],
    ["Header Size", `${data.header_length} B`],
    ["Info Offset", `${data.info_offset} B`],
    ["Info Length", `${data.info_length} B`],
    ["Total Chunks", String(data.total_chunks)],
    ["File Size", formatBytes(data.byte_length)],
  ];

  for (const [label, value] of cards) {
    const card = document.createElement("div");
    card.className = "summary-card";
    const l = document.createElement("div");
    l.className = "summary-card-label";
    l.textContent = label;
    const v = document.createElement("div");
    v.className = "summary-card-value";
    v.textContent = value;
    card.appendChild(l);
    card.appendChild(v);
    els.headerCards.appendChild(card);
  }

  renderChunkTable();
  els.inspectResult.hidden = false;
}

function renderChunkTable() {
  clearElement(els.chunkTbody);
  if (!currentInspectData || !Array.isArray(currentInspectData.chunks)) {
    els.chunkCountNote.textContent = "";
    return;
  }
  const query = els.chunkFilter.value.trim().toLowerCase();
  const filtered = currentInspectData.chunks.filter((chunk) => {
    if (!query) {
      return true;
    }
    const typeName = String(chunk.type_name || "").toLowerCase();
    const entityId = String(chunk.entity_id ?? "");
    const symbolId = String(chunk.chunk_type ?? "");
    return typeName.includes(query) || entityId.includes(query) || symbolId.includes(query);
  });

  filtered.forEach((chunk, index) => {
    const tr = document.createElement("tr");
    const cells = [
      String(index),
      String(chunk.entity_id),
      String(chunk.type_name || "unknown"),
      `$${chunk.chunk_type}`,
      `${chunk.offset} B`,
      `${chunk.length} B`,
    ];
    for (const text of cells) {
      const td = document.createElement("td");
      td.textContent = text;
      tr.appendChild(td);
    }
    els.chunkTbody.appendChild(tr);
  });

  els.chunkCountNote.textContent = `Showing ${filtered.length} of ${currentInspectData.chunks.length} chunks.`;
}

function bindDropzone(dropzone, input, onFile) {
  dropzone.addEventListener("click", () => input.click());
  dropzone.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      input.click();
    }
  });
  dropzone.addEventListener("dragover", (event) => {
    event.preventDefault();
    dropzone.classList.add("drag-active");
  });
  dropzone.addEventListener("dragleave", () => {
    dropzone.classList.remove("drag-active");
  });
  dropzone.addEventListener("drop", (event) => {
    event.preventDefault();
    dropzone.classList.remove("drag-active");
    const file = event.dataTransfer && event.dataTransfer.files && event.dataTransfer.files[0];
    if (file) {
      onFile(file);
    }
  });
  input.addEventListener("change", () => {
    const file = input.files && input.files[0];
    if (file) {
      onFile(file);
    }
  });
}

function handleEpubSelected(file) {
  selectedEpubFile = file;
  els.epubFileInfo.textContent = `${file.name} (${formatBytes(file.size)})`;
  els.epubFileInfo.hidden = false;
  els.convertBtn.disabled = !kfxWasm;
  els.resetConvertBtn.hidden = false;
  els.convertResult.hidden = true;

  if (file.size > SOFT_FILE_SIZE_LIMIT_BYTES) {
    els.convertWarning.textContent =
      `Large file warning: ${formatBytes(file.size)} exceeds the recommended 100 MiB browser limit and may use significant memory.`;
    els.convertWarning.hidden = false;
  } else {
    els.convertWarning.hidden = true;
    els.convertWarning.textContent = "";
  }
}

async function handleConvert() {
  if (!kfxWasm || !selectedEpubFile) {
    return;
  }
  els.convertBtn.disabled = true;
  revokeDownloadUrl();
  setBanner("info", `Converting ${selectedEpubFile.name} locally…`);

  try {
    const buffer = new Uint8Array(await selectedEpubFile.arrayBuffer());
    const contentType = getSelectedContentType();
    const { kfxBytes, metadata } = kfxWasm.convertEpub(buffer, contentType);
    trackAnonymousEvent("/event/convert-epub", "Convert EPUB to KFX");

    lastOutputBytes = kfxBytes;
    lastDownloadName = sanitizeOutputFilename(selectedEpubFile.name);
    const blob = new Blob([kfxBytes], { type: "application/octet-stream" });
    lastDownloadUrl = URL.createObjectURL(blob);

    renderMetadata(metadata);
    els.convertResult.hidden = false;
    setBanner("ok", `Converted locally to ${lastDownloadName} (${formatBytes(kfxBytes.length)}).`);
  } catch (err) {
    els.convertResult.hidden = true;
    lastOutputBytes = null;
    setBanner("error", `Conversion failed: ${err && err.message ? err.message : String(err)}`);
  } finally {
    els.convertBtn.disabled = !selectedEpubFile || !kfxWasm;
  }
}

async function handleInspectFile(file) {
  if (!kfxWasm) {
    setBanner("error", "WebAssembly engine is not ready yet.");
    return;
  }
  els.kfxFileInfo.textContent = `${file.name} (${formatBytes(file.size)})`;
  els.kfxFileInfo.hidden = false;
  setBanner("info", `Inspecting ${file.name} locally…`);

  try {
    if (file.size > SOFT_FILE_SIZE_LIMIT_BYTES) {
      setBanner("warning", `Inspecting large file (${formatBytes(file.size)})…`);
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    const data = kfxWasm.inspectKfx(bytes);
    trackAnonymousEvent("/event/inspect-kfx", "Inspect KFX Container");
    renderInspectResult(data);
    setBanner("ok", `Inspected ${file.name}: ${data.total_chunks} chunks (version ${data.version}).`);
  } catch (err) {
    els.inspectResult.hidden = true;
    setBanner("error", `Inspection failed: ${err && err.message ? err.message : String(err)}`);
  }
}

function handleInspectLastOutput() {
  if (!kfxWasm || !lastOutputBytes) {
    return;
  }
  try {
    const data = kfxWasm.inspectKfx(lastOutputBytes);
    trackAnonymousEvent("/event/inspect-kfx", "Inspect KFX Container");
    els.kfxFileInfo.textContent = `${lastDownloadName} (${formatBytes(lastOutputBytes.length)})`;
    els.kfxFileInfo.hidden = false;
    els.chunkFilter.value = "";
    renderInspectResult(data);
    activateTab("inspect");
    setBanner("ok", `Inspecting converted output ${lastDownloadName} (${data.total_chunks} chunks).`);
  } catch (err) {
    setBanner("error", `Inspection failed: ${err && err.message ? err.message : String(err)}`);
  }
}

function handleResetConvert() {
  revokeDownloadUrl();
  selectedEpubFile = null;
  lastOutputBytes = null;
  els.epubInput.value = "";
  els.epubFileInfo.hidden = true;
  els.epubFileInfo.textContent = "";
  els.convertWarning.hidden = true;
  els.convertWarning.textContent = "";
  els.convertResult.hidden = true;
  els.convertBtn.disabled = true;
  els.resetConvertBtn.hidden = true;
  hideBanner();
}

function handleTrySampleEpub() {
  if (!kfxWasm) {
    return;
  }
  const bytes = buildSampleEpubBytes();
  const sampleFile =
    typeof File === "function"
      ? new File([bytes], SAMPLE_EPUB_FILENAME, { type: "application/epub+zip" })
      : {
          name: SAMPLE_EPUB_FILENAME,
          size: bytes.byteLength,
          arrayBuffer: async () =>
            bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength),
        };
  handleEpubSelected(sampleFile);
  void handleConvert();
}

async function init() {
  initThemeToggle();
  els.tabConvert.addEventListener("click", () => activateTab("convert"));
  els.tabInspect.addEventListener("click", () => activateTab("inspect"));
  els.chunkFilter.addEventListener("input", renderChunkTable);
  if (els.sampleEpubBtn) {
    els.sampleEpubBtn.addEventListener("click", handleTrySampleEpub);
  }
  els.convertBtn.addEventListener("click", handleConvert);
  els.resetConvertBtn.addEventListener("click", handleResetConvert);
  els.inspectOutputBtn.addEventListener("click", handleInspectLastOutput);
  els.downloadBtn.addEventListener("click", () => {
    if (!lastDownloadUrl) {
      return;
    }
    const link = document.createElement("a");
    link.href = lastDownloadUrl;
    link.download = lastDownloadName;
    document.body.appendChild(link);
    link.click();
    document.body.removeChild(link);
  });

  bindDropzone(els.epubDropzone, els.epubInput, handleEpubSelected);
  bindDropzone(els.kfxDropzone, els.kfxInput, handleInspectFile);
  window.addEventListener("beforeunload", revokeDownloadUrl);

  try {
    kfxWasm = await loadKfxWasm({ wasmUrl: "./kfx_converter_wasm.wasm" });
    els.version.textContent = `v${kfxWasm.getVersion()} WASM`;
    if (els.sampleEpubBtn) {
      els.sampleEpubBtn.disabled = false;
    }
    hideBanner();
  } catch (err) {
    setBanner(
      "error",
      `Failed to load WebAssembly module: ${err && err.message ? err.message : String(err)}`,
    );
  }

  void refreshUsageCounter();
}

init();
