/**
 * Zero-dependency ES module wrapper around `kfx_converter_wasm.wasm`.
 * Compatible with modern browsers and Node.js v22+.
 */

const TEXT_DECODER = new TextDecoder("utf-8", { fatal: false });

function createImports() {
  const unexpectedCall = (name) => () => {
    throw new Error(`Unexpected wasm-bindgen placeholder call: ${name}`);
  };
  // `zip 9.8.2` enables `getrandom/wasm_js` on wasm32, which pulls dead `wasm-bindgen`
  // placeholder imports even though read-only EPUB parsing never invokes RNG or JS bindings.
  // Provide fail-closed stubs so no `wasm-bindgen` glue script is required.
  return {
    __wbindgen_placeholder__: {
      __wbindgen_describe: unexpectedCall("__wbindgen_describe"),
    },
    __wbindgen_externref_xform__: {
      __wbindgen_externref_table_grow: unexpectedCall("__wbindgen_externref_table_grow"),
      __wbindgen_externref_table_set_null: unexpectedCall("__wbindgen_externref_table_set_null"),
    },
  };
}

function copyBytesFromWasm(memory, ptr, len) {
  const start = ptr >>> 0;
  const size = len >>> 0;
  if (size === 0) {
    return new Uint8Array(0);
  }
  const view = new Uint8Array(memory.buffer);
  if (start > view.length || size > view.length - start) {
    throw new Error("WASM returned an out-of-bounds buffer slice.");
  }
  // Always copy out before returning so subsequent WASM calls or memory growth cannot alias/corrupt it.
  return view.slice(start, start + size);
}

function decodeUtf8FromWasm(memory, ptr, len) {
  return TEXT_DECODER.decode(copyBytesFromWasm(memory, ptr, len));
}

function normalizeContentType(contentType) {
  const norm = String(contentType ?? "EBOK").trim().toUpperCase();
  if (norm === "EBOK") {
    return 0;
  }
  if (norm === "PDOC") {
    return 1;
  }
  throw new Error(`Invalid content type ${JSON.stringify(contentType)}: expected "EBOK" or "PDOC".`);
}

function toUint8Array(input) {
  if (input instanceof Uint8Array) {
    return input;
  }
  if (input instanceof ArrayBuffer) {
    return new Uint8Array(input);
  }
  throw new TypeError("Expected Uint8Array or ArrayBuffer input.");
}

async function instantiateModule(wasmUrl, wasmBytes, imports) {
  if (wasmBytes !== null && wasmBytes !== undefined) {
    const bytes = toUint8Array(wasmBytes);
    const { instance } = await WebAssembly.instantiate(bytes, imports);
    return instance;
  }

  const response = await fetch(wasmUrl);
  if (!response.ok) {
    throw new Error(`Failed to fetch WebAssembly module (${response.status} ${response.statusText}).`);
  }

  if (typeof WebAssembly.instantiateStreaming === "function") {
    try {
      const { instance } = await WebAssembly.instantiateStreaming(response.clone(), imports);
      return instance;
    } catch {
      // Fallback for servers that do not send `application/wasm`.
    }
  }

  const bytes = await response.arrayBuffer();
  const { instance } = await WebAssembly.instantiate(bytes, imports);
  return instance;
}

/**
 * Loads and initializes the `kfx-converter-wasm` module.
 *
 * @param {{ wasmUrl?: string, wasmBytes?: Uint8Array | ArrayBuffer | null }} [options]
 */
export async function loadKfxWasm({ wasmUrl = "./kfx_converter_wasm.wasm", wasmBytes = null } = {}) {
  const imports = createImports();
  const instance = await instantiateModule(wasmUrl, wasmBytes, imports);
  const exports = instance.exports;

  function withInputBuffer(bytes, fn) {
    const data = toUint8Array(bytes);
    if (data.length === 0) {
      throw new Error("Input buffer is empty.");
    }
    const ptr = exports.wasm_alloc(data.length) >>> 0;
    if (ptr === 0) {
      throw new Error(`Failed to allocate ${data.length} bytes inside WebAssembly memory.`);
    }
    try {
      const heap = new Uint8Array(exports.memory.buffer);
      heap.set(data, ptr);
      return fn(ptr, data.length);
    } finally {
      exports.wasm_dealloc(ptr, data.length);
    }
  }

  function readError(fallback) {
    const msg = decodeUtf8FromWasm(
      exports.memory,
      exports.wasm_error_ptr(),
      exports.wasm_error_len(),
    );
    return msg || fallback;
  }

  return {
    getVersion() {
      return decodeUtf8FromWasm(
        exports.memory,
        exports.wasm_version_ptr(),
        exports.wasm_version_len(),
      );
    },

    convertEpub(epubInput, contentType = "EBOK") {
      const code = normalizeContentType(contentType);
      return withInputBuffer(epubInput, (ptr, len) => {
        const status = exports.wasm_convert_epub(ptr, len, code) >>> 0;
        if (status !== 0) {
          throw new Error(readError("EPUB conversion failed."));
        }
        const kfxBytes = copyBytesFromWasm(
          exports.memory,
          exports.wasm_result_ptr(),
          exports.wasm_result_len(),
        );
        const metaJson = decodeUtf8FromWasm(
          exports.memory,
          exports.wasm_meta_ptr(),
          exports.wasm_meta_len(),
        );
        const metadata = JSON.parse(metaJson);
        return { kfxBytes, metadata };
      });
    },

    inspectKfx(kfxInput) {
      return withInputBuffer(kfxInput, (ptr, len) => {
        const status = exports.wasm_inspect_kfx(ptr, len) >>> 0;
        if (status !== 0) {
          throw new Error(readError("KFX container inspection failed."));
        }
        const metaJson = decodeUtf8FromWasm(
          exports.memory,
          exports.wasm_meta_ptr(),
          exports.wasm_meta_len(),
        );
        return JSON.parse(metaJson);
      });
    },
  };
}
