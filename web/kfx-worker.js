/**
 * Zero-dependency ES module Web Worker wrapping `kfx-wasm.js`.
 * Keeps EPUB-to-KFX conversion and KFX container inspection off the UI thread.
 */

import { loadKfxWasm } from "./kfx-wasm.js";

let kfxWasm = null;

function toUint8Array(input) {
  if (input instanceof Uint8Array) {
    return input;
  }
  if (input instanceof ArrayBuffer) {
    return new Uint8Array(input);
  }
  throw new TypeError("Expected Uint8Array or ArrayBuffer input.");
}

function getTransferableCopy(bytes) {
  if (bytes.byteOffset === 0 && bytes.byteLength === bytes.buffer.byteLength) {
    return bytes;
  }
  return bytes.slice();
}

self.onmessage = async (event) => {
  const message = event.data;
  if (!message || typeof message !== "object") {
    return;
  }
  const { id, type, payload } = message;

  try {
    if (type === "init") {
      kfxWasm = null;
      const rawUrl =
        typeof payload?.wasmUrl === "string" && payload.wasmUrl.trim()
          ? payload.wasmUrl.trim()
          : "./kfx_converter_wasm.wasm";
      const wasmUrl = new URL(rawUrl, self.location.href).href;
      kfxWasm = await loadKfxWasm({ wasmUrl });
      self.postMessage({ id, ok: true, data: { version: kfxWasm.getVersion() } });
      return;
    }

    if (!kfxWasm) {
      throw new Error("WebAssembly engine is not initialized.");
    }

    if (type === "convert") {
      const epubBytes = toUint8Array(payload?.epubBytes);
      const { kfxBytes, metadata } = kfxWasm.convertEpub(epubBytes, payload?.contentType);
      const transferable = getTransferableCopy(kfxBytes);
      self.postMessage(
        { id, ok: true, data: { kfxBytes: transferable, metadata } },
        [transferable.buffer],
      );
      return;
    }

    if (type === "inspect") {
      const kfxBytes = toUint8Array(payload?.kfxBytes);
      const data = kfxWasm.inspectKfx(kfxBytes);
      self.postMessage({ id, ok: true, data });
      return;
    }

    throw new Error(`Unknown worker message type: ${String(type)}`);
  } catch (err) {
    self.postMessage({ id, ok: false, error: err?.message || String(err) });
  }
};
