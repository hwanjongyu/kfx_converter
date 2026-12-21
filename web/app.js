import { loadKfxWasm } from "./kfx-wasm.js";
import { SAMPLE_EPUB_FILENAME, buildSampleEpubBytes, buildStoredZip } from "./sample-epub.js";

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
  batchResult: document.getElementById("batch-result"),
  batchSummaryTitle: document.getElementById("batch-summary-title"),
  batchDownloadAllBtn: document.getElementById("batch-download-all-btn"),
  batchList: document.getElementById("batch-list"),

  kfxDropzone: document.getElementById("kfx-dropzone"),
  kfxInput: document.getElementById("kfx-input"),
  kfxFileInfo: document.getElementById("kfx-file-info"),
  inspectResult: document.getElementById("inspect-result"),
  chunkFilter: document.getElementById("chunk-filter"),
  headerCards: document.getElementById("header-cards"),
  chunkTbody: document.getElementById("chunk-tbody"),
  chunkCountNote: document.getElementById("chunk-count-note"),
};

let kfxClient = null;
let isConverting = false;
let convertRunId = 0;
let inspectRunId = 0;
let selectedEpubFiles = [];
let lastOutputBytes = null;
let lastDownloadUrl = null;
let lastDownloadName = "converted.kfx";
let batchZipUrl = null;
let batchSucceededEntries = [];
const activeBlobUrls = new Set();
let currentInspectData = null;

function toStandaloneCopy(input) {
  if (input instanceof Uint8Array) {
    return input.slice();
  }
  if (input instanceof ArrayBuffer) {
    return new Uint8Array(input.slice(0));
  }
  throw new TypeError("Expected Uint8Array or ArrayBuffer input.");
}

async function createKfxClient(wasmUrl) {
  const resolvedWasmUrl = new URL(wasmUrl, import.meta.url).href;

  if (typeof Worker === "function") {
    let worker = null;
    try {
      worker = new Worker(new URL("./kfx-worker.js", import.meta.url), { type: "module" });
      let nextId = 1;
      let workerError = null;
      const pending = new Map();

      const failWorker = (err) => {
        if (workerError) {
          return;
        }
        workerError = err instanceof Error ? err : new Error(String(err));
        const activeWorker = worker;
        worker = null;
        if (activeWorker) {
          activeWorker.onmessage = null;
          activeWorker.onerror = null;
          activeWorker.onmessageerror = null;
          activeWorker.terminate();
        }
        for (const entry of pending.values()) {
          entry.reject(workerError);
        }
        pending.clear();
      };

      worker.onmessage = (event) => {
        const msg = event.data;
        if (!msg || typeof msg !== "object") {
          return;
        }
        const entry = pending.get(msg.id);
        if (!entry) {
          return;
        }
        pending.delete(msg.id);
        if (msg.ok) {
          entry.resolve(msg.data);
        } else {
          entry.reject(new Error(msg.error || "WebAssembly worker request failed."));
        }
      };

      worker.onerror = (event) => {
        failWorker(new Error(event?.message || "WebAssembly worker failed."));
      };

      worker.onmessageerror = () => {
        failWorker(new Error("WebAssembly worker returned an unreadable message."));
      };

      const send = (type, payload, transfer = []) => {
        if (!worker || workerError) {
          return Promise.reject(
            workerError || new Error("WebAssembly worker is not available."),
          );
        }
        const id = nextId++;
        return new Promise((resolve, reject) => {
          pending.set(id, { resolve, reject });
          try {
            worker.postMessage({ id, type, payload }, transfer);
          } catch (err) {
            pending.delete(id);
            reject(err);
          }
        });
      };

      const initData = await send("init", { wasmUrl: resolvedWasmUrl });
      const version = String(initData?.version ?? "");

      return {
        getVersion() {
          return version;
        },
        async convertEpub(bytes, contentType) {
          const copy = toStandaloneCopy(bytes);
          return send("convert", { epubBytes: copy, contentType }, [copy.buffer]);
        },
        async inspectKfx(bytes) {
          const copy = toStandaloneCopy(bytes);
          return send("inspect", { kfxBytes: copy }, [copy.buffer]);
        },
      };
    } catch {
      if (worker) {
        worker.onmessage = null;
        worker.onerror = null;
        worker.onmessageerror = null;
        worker.terminate();
        worker = null;
      }
    }
  }

  const engine = await loadKfxWasm({ wasmUrl: resolvedWasmUrl });
  return {
    getVersion() {
      return engine.getVersion();
    },
    async convertEpub(bytes, contentType) {
      return engine.convertEpub(bytes, contentType);
    },
    async inspectKfx(bytes) {
      return engine.inspectKfx(bytes);
    },
  };
}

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

function deduplicateOutputFilenames(files) {
  const used = new Set();
  return files.map((file) => {
    const base = sanitizeOutputFilename(file.name);
    const stem = base.slice(0, -4); // strip ".kfx"
    let candidate = base;
    let counter = 2;
    while (used.has(candidate.toLowerCase())) {
      candidate = `${stem} (${counter}).kfx`;
      counter += 1;
    }
    used.add(candidate.toLowerCase());
    return candidate;
  });
}

function createTrackedBlobUrl(blob) {
  const url = URL.createObjectURL(blob);
  activeBlobUrls.add(url);
  return url;
}

function revokeAllDownloadUrls() {
  for (const url of activeBlobUrls) {
    URL.revokeObjectURL(url);
  }
  activeBlobUrls.clear();
  lastDownloadUrl = null;
  batchZipUrl = null;
}

function triggerBrowserDownload(url, filename) {
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
}

function idleConvertButtonLabel() {
  return selectedEpubFiles.length > 1
    ? `Convert ${selectedEpubFiles.length} Files to KFX`
    : "Convert to KFX";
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

function bindDropzone(dropzone, input, onSelect, { multiple = false } = {}) {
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
    const fileList = event.dataTransfer && event.dataTransfer.files;
    if (!fileList || fileList.length === 0) {
      return;
    }
    onSelect(multiple ? Array.from(fileList) : fileList[0]);
  });
  input.addEventListener("change", () => {
    const fileList = input.files;
    if (!fileList || fileList.length === 0) {
      return;
    }
    onSelect(multiple ? Array.from(fileList) : fileList[0]);
  });
}

function createBatchRow(inputName, inputSize) {
  const li = document.createElement("li");
  li.className = "batch-item";

  const info = document.createElement("div");
  info.className = "batch-item-info";

  const nameEl = document.createElement("div");
  nameEl.className = "batch-item-name";
  nameEl.textContent = inputName;

  const metaEl = document.createElement("div");
  metaEl.className = "batch-item-meta";
  metaEl.textContent = formatBytes(inputSize);

  info.appendChild(nameEl);
  info.appendChild(metaEl);

  const statusEl = document.createElement("span");
  statusEl.className = "batch-status queued";
  statusEl.textContent = "Queued";

  const actionsEl = document.createElement("div");
  actionsEl.className = "batch-item-actions";
  actionsEl.hidden = true;

  li.appendChild(info);
  li.appendChild(statusEl);
  li.appendChild(actionsEl);

  return { li, metaEl, statusEl, actionsEl };
}

function handleEpubSelected(filesOrFile) {
  const files = Array.isArray(filesOrFile)
    ? filesOrFile.filter(Boolean)
    : filesOrFile
      ? [filesOrFile]
      : [];
  if (files.length === 0) {
    return;
  }

  convertRunId += 1;
  isConverting = false;
  revokeAllDownloadUrls();
  lastOutputBytes = null;
  batchSucceededEntries = [];
  selectedEpubFiles = files;

  const totalBytes = files.reduce((sum, file) => sum + file.size, 0);
  if (files.length === 1) {
    els.epubFileInfo.textContent = `${files[0].name} (${formatBytes(files[0].size)})`;
  } else {
    els.epubFileInfo.textContent = `${files.length} files selected (${formatBytes(totalBytes)})`;
  }
  els.epubFileInfo.hidden = false;
  els.convertBtn.textContent = idleConvertButtonLabel();
  els.convertBtn.disabled = !kfxClient;
  els.resetConvertBtn.hidden = false;
  if (els.sampleEpubBtn) {
    els.sampleEpubBtn.disabled = !kfxClient;
  }
  els.convertResult.hidden = true;
  els.batchResult.hidden = true;
  clearElement(els.batchList);
  els.batchSummaryTitle.textContent = "Batch Conversion";
  els.batchDownloadAllBtn.hidden = true;
  els.batchDownloadAllBtn.textContent = "Download All (.zip)";

  const largeFiles = files.filter((file) => file.size > SOFT_FILE_SIZE_LIMIT_BYTES);
  if (largeFiles.length === 1 && files.length === 1) {
    els.convertWarning.textContent =
      `Large file warning: ${formatBytes(largeFiles[0].size)} exceeds the recommended 100 MiB browser limit and may use significant memory.`;
    els.convertWarning.hidden = false;
  } else if (largeFiles.length > 0) {
    els.convertWarning.textContent =
      `Large file warning: ${largeFiles.length} selected file(s) exceed the recommended 100 MiB browser limit (${formatBytes(totalBytes)} total) and may use significant memory.`;
    els.convertWarning.hidden = false;
  } else if (totalBytes > SOFT_FILE_SIZE_LIMIT_BYTES) {
    els.convertWarning.textContent =
      `Large batch warning: ${formatBytes(totalBytes)} total exceeds the recommended 100 MiB browser limit and may use significant memory.`;
    els.convertWarning.hidden = false;
  } else {
    els.convertWarning.hidden = true;
    els.convertWarning.textContent = "";
  }
}

async function runSingleConvert(inputFile, contentType, runId) {
  els.convertBtn.textContent = "Converting…";
  setBanner("info", `Converting ${inputFile.name} locally…`);

  try {
    const buffer = new Uint8Array(await inputFile.arrayBuffer());
    if (runId !== convertRunId) {
      return;
    }
    const { kfxBytes, metadata } = await kfxClient.convertEpub(buffer, contentType);
    if (runId !== convertRunId) {
      return;
    }
    trackAnonymousEvent("/event/convert-epub", "Convert EPUB to KFX");

    lastOutputBytes = kfxBytes;
    lastDownloadName = sanitizeOutputFilename(inputFile.name);
    const blob = new Blob([kfxBytes], { type: "application/octet-stream" });
    lastDownloadUrl = createTrackedBlobUrl(blob);

    renderMetadata(metadata);
    els.convertResult.hidden = false;
    setBanner("ok", `Converted locally to ${lastDownloadName} (${formatBytes(kfxBytes.length)}).`);
  } catch (err) {
    if (runId !== convertRunId) {
      return;
    }
    els.convertResult.hidden = true;
    lastOutputBytes = null;
    setBanner("error", `Conversion failed: ${err && err.message ? err.message : String(err)}`);
  }
}

async function runBatchConvert(inputFiles, contentType, runId) {
  const total = inputFiles.length;
  const outputNames = deduplicateOutputFilenames(inputFiles);
  const rows = inputFiles.map((file) => {
    const row = createBatchRow(file.name, file.size);
    els.batchList.appendChild(row.li);
    return row;
  });

  els.batchSummaryTitle.textContent = `Batch Conversion (0/${total})`;
  els.batchDownloadAllBtn.hidden = true;
  els.batchDownloadAllBtn.textContent = "Download All (.zip)";
  els.batchResult.hidden = false;

  let succeededCount = 0;
  let failedCount = 0;

  for (let i = 0; i < total; i += 1) {
    if (runId !== convertRunId) {
      return;
    }
    const inputFile = inputFiles[i];
    const outputName = outputNames[i];
    const row = rows[i];

    els.convertBtn.textContent = `Converting ${i + 1}/${total}…`;
    row.statusEl.className = "batch-status running";
    row.statusEl.textContent = "Converting…";
    setBanner("info", `Converting ${i + 1}/${total}: ${inputFile.name} locally…`);

    try {
      const buffer = new Uint8Array(await inputFile.arrayBuffer());
      if (runId !== convertRunId) {
        return;
      }
      const { kfxBytes, metadata } = await kfxClient.convertEpub(buffer, contentType);
      if (runId !== convertRunId) {
        return;
      }
      trackAnonymousEvent("/event/convert-epub", "Convert EPUB to KFX");

      const blob = new Blob([kfxBytes], { type: "application/octet-stream" });
      const downloadUrl = createTrackedBlobUrl(blob);
      batchSucceededEntries.push([outputName, kfxBytes]);
      succeededCount += 1;

      row.statusEl.className = "batch-status ok";
      row.statusEl.textContent = "Done";
      const warningsCount = Array.isArray(metadata?.warnings) ? metadata.warnings.length : 0;
      const warningSuffix =
        warningsCount > 0 ? ` · ${warningsCount} warning${warningsCount === 1 ? "" : "s"}` : "";
      row.metaEl.textContent =
        `${outputName} · ${formatBytes(kfxBytes.length)} · ${metadata?.chunk_count ?? 0} chunks${warningSuffix}`;

      const dlBtn = document.createElement("button");
      dlBtn.className = "btn btn-primary";
      dlBtn.type = "button";
      dlBtn.textContent = "Download";
      dlBtn.addEventListener("click", () => {
        triggerBrowserDownload(downloadUrl, outputName);
      });

      const inspectBtn = document.createElement("button");
      inspectBtn.className = "btn btn-secondary";
      inspectBtn.type = "button";
      inspectBtn.textContent = "Inspect";
      inspectBtn.addEventListener("click", () => {
        void inspectKfxBytes(kfxBytes, outputName, { switchTab: true });
      });

      row.actionsEl.appendChild(dlBtn);
      row.actionsEl.appendChild(inspectBtn);
      row.actionsEl.hidden = false;
    } catch (err) {
      if (runId !== convertRunId) {
        return;
      }
      failedCount += 1;
      row.statusEl.className = "batch-status error";
      row.statusEl.textContent = "Failed";
      row.metaEl.textContent = err && err.message ? err.message : String(err);
    }

    els.batchSummaryTitle.textContent = `Batch Conversion (${succeededCount + failedCount}/${total})`;
  }

  if (runId !== convertRunId) {
    return;
  }

  if (failedCount === 0) {
    els.batchSummaryTitle.textContent = `Batch Complete (${succeededCount}/${total} converted)`;
    setBanner("ok", `Converted ${succeededCount} of ${total} EPUB files locally.`);
  } else if (succeededCount > 0) {
    els.batchSummaryTitle.textContent = `Batch Complete (${succeededCount} succeeded, ${failedCount} failed)`;
    setBanner(
      "warning",
      `Converted ${succeededCount} of ${total} EPUB files locally (${failedCount} failed).`,
    );
  } else {
    els.batchSummaryTitle.textContent = `Batch Complete (0 succeeded, ${failedCount} failed)`;
    setBanner("error", `All ${total} EPUB conversions failed.`);
  }

  if (succeededCount > 0) {
    els.batchDownloadAllBtn.textContent = `Download All (${succeededCount} .kfx)`;
    els.batchDownloadAllBtn.hidden = false;
  }
}

async function handleConvert() {
  if (!kfxClient || selectedEpubFiles.length === 0 || isConverting) {
    return;
  }
  const runId = ++convertRunId;
  const inputFiles = selectedEpubFiles.slice();
  const contentType = getSelectedContentType();

  isConverting = true;
  els.convertBtn.disabled = true;
  if (els.sampleEpubBtn) {
    els.sampleEpubBtn.disabled = true;
  }
  revokeAllDownloadUrls();
  lastOutputBytes = null;
  batchSucceededEntries = [];
  els.convertResult.hidden = true;
  els.batchResult.hidden = true;
  clearElement(els.batchList);
  els.batchDownloadAllBtn.hidden = true;

  try {
    if (inputFiles.length === 1) {
      await runSingleConvert(inputFiles[0], contentType, runId);
    } else {
      await runBatchConvert(inputFiles, contentType, runId);
    }
  } finally {
    if (runId === convertRunId) {
      isConverting = false;
      els.convertBtn.textContent = idleConvertButtonLabel();
      els.convertBtn.disabled = selectedEpubFiles.length === 0 || !kfxClient;
      if (els.sampleEpubBtn) {
        els.sampleEpubBtn.disabled = !kfxClient;
      }
    }
  }
}

function handleDownloadBatchZip() {
  if (batchSucceededEntries.length === 0) {
    return;
  }
  try {
    if (batchZipUrl === null) {
      const zipBytes = buildStoredZip(batchSucceededEntries);
      const blob = new Blob([zipBytes], { type: "application/zip" });
      batchZipUrl = createTrackedBlobUrl(blob);
    }
    triggerBrowserDownload(batchZipUrl, "kfx-batch.zip");
  } catch (err) {
    setBanner(
      "error",
      `Failed to build batch ZIP: ${err && err.message ? err.message : String(err)}`,
    );
  }
}

async function inspectKfxBytes(bytes, displayName, { switchTab = false } = {}) {
  if (!kfxClient) {
    setBanner("error", "WebAssembly engine is not ready yet.");
    return;
  }
  const runId = ++inspectRunId;
  els.kfxFileInfo.textContent = `${displayName} (${formatBytes(bytes.length)})`;
  els.kfxFileInfo.hidden = false;
  setBanner(
    bytes.length > SOFT_FILE_SIZE_LIMIT_BYTES ? "warning" : "info",
    bytes.length > SOFT_FILE_SIZE_LIMIT_BYTES
      ? `Inspecting large file (${formatBytes(bytes.length)})…`
      : `Inspecting ${displayName} locally…`,
  );

  try {
    const data = await kfxClient.inspectKfx(bytes);
    if (runId !== inspectRunId) {
      return;
    }
    trackAnonymousEvent("/event/inspect-kfx", "Inspect KFX Container");
    if (switchTab) {
      els.chunkFilter.value = "";
    }
    renderInspectResult(data);
    if (switchTab) {
      activateTab("inspect");
    }
    setBanner(
      "ok",
      switchTab
        ? `Inspecting converted output ${displayName} (${data.total_chunks} chunks).`
        : `Inspected ${displayName}: ${data.total_chunks} chunks (version ${data.version}).`,
    );
  } catch (err) {
    if (runId !== inspectRunId) {
      return;
    }
    if (!switchTab) {
      els.inspectResult.hidden = true;
    }
    setBanner("error", `Inspection failed: ${err && err.message ? err.message : String(err)}`);
  }
}

async function handleInspectFile(file) {
  if (!kfxClient) {
    setBanner("error", "WebAssembly engine is not ready yet.");
    return;
  }
  const runId = ++inspectRunId;
  els.kfxFileInfo.textContent = `${file.name} (${formatBytes(file.size)})`;
  els.kfxFileInfo.hidden = false;
  setBanner(
    file.size > SOFT_FILE_SIZE_LIMIT_BYTES ? "warning" : "info",
    file.size > SOFT_FILE_SIZE_LIMIT_BYTES
      ? `Inspecting large file (${formatBytes(file.size)})…`
      : `Inspecting ${file.name} locally…`,
  );

  try {
    const bytes = new Uint8Array(await file.arrayBuffer());
    if (runId !== inspectRunId) {
      return;
    }
    const data = await kfxClient.inspectKfx(bytes);
    if (runId !== inspectRunId) {
      return;
    }
    trackAnonymousEvent("/event/inspect-kfx", "Inspect KFX Container");
    renderInspectResult(data);
    setBanner("ok", `Inspected ${file.name}: ${data.total_chunks} chunks (version ${data.version}).`);
  } catch (err) {
    if (runId !== inspectRunId) {
      return;
    }
    els.inspectResult.hidden = true;
    setBanner("error", `Inspection failed: ${err && err.message ? err.message : String(err)}`);
  }
}

async function handleInspectLastOutput() {
  if (!kfxClient || !lastOutputBytes) {
    return;
  }
  await inspectKfxBytes(lastOutputBytes, lastDownloadName, { switchTab: true });
}

function handleResetConvert() {
  convertRunId += 1;
  isConverting = false;
  revokeAllDownloadUrls();
  selectedEpubFiles = [];
  lastOutputBytes = null;
  batchSucceededEntries = [];
  els.epubInput.value = "";
  els.epubFileInfo.hidden = true;
  els.epubFileInfo.textContent = "";
  els.convertWarning.hidden = true;
  els.convertWarning.textContent = "";
  els.convertResult.hidden = true;
  els.batchResult.hidden = true;
  clearElement(els.batchList);
  els.batchSummaryTitle.textContent = "Batch Conversion";
  els.batchDownloadAllBtn.hidden = true;
  els.batchDownloadAllBtn.textContent = "Download All (.zip)";
  els.convertBtn.textContent = "Convert to KFX";
  els.convertBtn.disabled = true;
  els.resetConvertBtn.hidden = true;
  if (els.sampleEpubBtn) {
    els.sampleEpubBtn.disabled = !kfxClient;
  }
  hideBanner();
}

function handleTrySampleEpub() {
  if (!kfxClient || isConverting) {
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
  els.batchDownloadAllBtn.addEventListener("click", handleDownloadBatchZip);
  els.downloadBtn.addEventListener("click", () => {
    if (!lastDownloadUrl) {
      return;
    }
    triggerBrowserDownload(lastDownloadUrl, lastDownloadName);
  });

  bindDropzone(els.epubDropzone, els.epubInput, handleEpubSelected, { multiple: true });
  bindDropzone(els.kfxDropzone, els.kfxInput, handleInspectFile);
  window.addEventListener("beforeunload", revokeAllDownloadUrls);

  try {
    kfxClient = await createKfxClient("./kfx_converter_wasm.wasm");
    els.version.textContent = `v${kfxClient.getVersion()} WASM`;
    if (els.sampleEpubBtn) {
      els.sampleEpubBtn.disabled = isConverting;
    }
    els.convertBtn.disabled = selectedEpubFiles.length === 0 || isConverting;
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
