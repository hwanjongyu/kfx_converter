import assert from "node:assert/strict";
import fs from "node:fs/promises";
import path from "node:path";
import test from "node:test";
import { fileURLToPath } from "node:url";

import { loadKfxWasm } from "../web/kfx-wasm.js";
import { buildSampleEpubBytes } from "../web/sample-epub.js";

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const REPO_ROOT = path.resolve(__dirname, "..");
const WASM_PATH = process.env.WASM_PATH || path.join(REPO_ROOT, "dist", "web", "kfx_converter_wasm.wasm");

const TEXT_ENCODER = new TextEncoder();

function crc32(bytes) {
  let crc = 0xffffffff;
  for (let i = 0; i < bytes.length; i += 1) {
    crc ^= bytes[i];
    for (let j = 0; j < 8; j += 1) {
      crc = (crc & 1) !== 0 ? (crc >>> 1) ^ 0xedb88320 : crc >>> 1;
    }
  }
  return (crc ^ 0xffffffff) >>> 0;
}

function concatBytes(parts) {
  const total = parts.reduce((acc, p) => acc + p.length, 0);
  const out = new Uint8Array(total);
  let offset = 0;
  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }
  return out;
}

function buildStoredZip(entries) {
  const localParts = [];
  const centralParts = [];
  let offset = 0;

  for (const [name, content] of entries) {
    const nameBytes = TEXT_ENCODER.encode(name);
    const dataBytes = content instanceof Uint8Array ? content : TEXT_ENCODER.encode(content);
    const crc = crc32(dataBytes);
    const size = dataBytes.length;

    const localHeader = new Uint8Array(30 + nameBytes.length);
    const lv = new DataView(localHeader.buffer);
    lv.setUint32(0, 0x04034b50, true);
    lv.setUint16(4, 20, true);
    lv.setUint16(6, 0, true);
    lv.setUint16(8, 0, true);
    lv.setUint16(10, 0, true);
    lv.setUint16(12, 0, true);
    lv.setUint32(14, crc, true);
    lv.setUint32(18, size, true);
    lv.setUint32(22, size, true);
    lv.setUint16(26, nameBytes.length, true);
    lv.setUint16(28, 0, true);
    localHeader.set(nameBytes, 30);

    localParts.push(localHeader, dataBytes);

    const centralHeader = new Uint8Array(46 + nameBytes.length);
    const cv = new DataView(centralHeader.buffer);
    cv.setUint32(0, 0x02014b50, true);
    cv.setUint16(4, 20, true);
    cv.setUint16(6, 20, true);
    cv.setUint16(8, 0, true);
    cv.setUint16(10, 0, true);
    cv.setUint16(12, 0, true);
    cv.setUint16(14, 0, true);
    cv.setUint32(16, crc, true);
    cv.setUint32(20, size, true);
    cv.setUint32(24, size, true);
    cv.setUint16(28, nameBytes.length, true);
    cv.setUint16(30, 0, true);
    cv.setUint16(32, 0, true);
    cv.setUint16(34, 0, true);
    cv.setUint16(36, 0, true);
    cv.setUint32(38, 0, true);
    cv.setUint32(42, offset, true);
    centralHeader.set(nameBytes, 46);

    centralParts.push(centralHeader);
    offset += localHeader.length + dataBytes.length;
  }

  const centralBytes = concatBytes(centralParts);
  const eocd = new Uint8Array(22);
  const ev = new DataView(eocd.buffer);
  ev.setUint32(0, 0x06054b50, true);
  ev.setUint16(4, 0, true);
  ev.setUint16(6, 0, true);
  ev.setUint16(8, entries.length, true);
  ev.setUint16(10, entries.length, true);
  ev.setUint32(12, centralBytes.length, true);
  ev.setUint32(16, offset, true);
  ev.setUint16(20, 0, true);

  return concatBytes([...localParts, centralBytes, eocd]);
}

function buildMinimalEpub() {
  return buildStoredZip([
    ["mimetype", "application/epub+zip"],
    [
      "META-INF/container.xml",
      `<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>`,
    ],
    [
      "OEBPS/content.opf",
      `<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:11111111-2222-4333-8444-555555555555</dc:identifier>
    <dc:title>Browser Demo E2E</dc:title>
    <dc:creator>Node Tester</dc:creator>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="ch1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>`,
    ],
    [
      "OEBPS/chapter1.xhtml",
      `<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>Chapter 1</title></head>
<body><h1>Chapter 1</h1><p>Pure client-side WebAssembly conversion.</p></body>
</html>`,
    ],
  ]);
}

async function readCargoVersion() {
  const toml = await fs.readFile(path.join(REPO_ROOT, "Cargo.toml"), "utf8");
  const match = toml.match(/^\[package\][\s\S]*?^version\s*=\s*"([^"]+)"/m);
  assert.ok(match, "Expected [package].version in Cargo.toml");
  return match[1];
}

test("WASM demo E2E: version parity, EBOK/PDOC conversion, inspect round-trip, and errors", async () => {
  const wasmBytes = await fs.readFile(WASM_PATH);
  const kfx = await loadKfxWasm({ wasmBytes });

  // 1. Version parity with Cargo.toml
  const expectedVersion = await readCargoVersion();
  assert.equal(kfx.getVersion(), expectedVersion);

  // 2. EBOK and PDOC conversion + inspect round-trip
  const epubBytes = buildMinimalEpub();
  for (const contentType of ["EBOK", "PDOC"]) {
    const { kfxBytes, metadata } = kfx.convertEpub(epubBytes, contentType);
    assert.ok(kfxBytes instanceof Uint8Array);
    assert.ok(kfxBytes.length > 18);
    assert.deepEqual(Array.from(kfxBytes.slice(0, 4)), [0x43, 0x4f, 0x4e, 0x54]); // "CONT"

    assert.equal(metadata.title, "Browser Demo E2E");
    assert.equal(metadata.content_type, contentType);
    assert.ok(metadata.asin.length > 0);
    assert.ok(metadata.container_id.length > 0);
    assert.ok(metadata.chunk_count > 0);
    assert.equal(metadata.byte_length, kfxBytes.length);

    const inspected = kfx.inspectKfx(kfxBytes);
    assert.equal(inspected.version, 2);
    assert.equal(inspected.total_chunks, metadata.chunk_count);
    assert.equal(inspected.chunks.length, inspected.total_chunks);
    assert.equal(inspected.byte_length, kfxBytes.length);
    for (const chunk of inspected.chunks) {
      assert.equal(typeof chunk.type_name, "string");
      assert.ok(chunk.type_name.length > 0);
    }
  }

  // 3. Error propagation
  assert.throws(() => kfx.convertEpub(new Uint8Array(0), "EBOK"));
  assert.throws(() => kfx.convertEpub(TEXT_ENCODER.encode("not an epub"), "EBOK"));
  assert.throws(() => kfx.convertEpub(epubBytes, "INVALID"));
  assert.throws(() => kfx.inspectKfx(new Uint8Array(0)));
  assert.throws(() => kfx.inspectKfx(TEXT_ENCODER.encode("not a kfx container!!")));

  const drmBytes = new Uint8Array(40);
  drmBytes.set([0xea, 0x44, 0x52, 0x4d], 0); // "\xeaDRM"
  assert.throws(() => kfx.inspectKfx(drmBytes), /drm/i);

  // 4. Built-in sample EPUB converts and round-trips through inspectKfx
  const sampleBytes = buildSampleEpubBytes();
  const sampleResult = kfx.convertEpub(sampleBytes, "EBOK");
  assert.deepEqual(Array.from(sampleResult.kfxBytes.slice(0, 4)), [0x43, 0x4f, 0x4e, 0x54]);
  assert.equal(sampleResult.metadata.title, "KFX Converter Sample Book");
  assert.ok(sampleResult.metadata.chunk_count > 0);
  const sampleInspected = kfx.inspectKfx(sampleResult.kfxBytes);
  assert.equal(sampleInspected.total_chunks, sampleResult.metadata.chunk_count);
});

test("WASM worker protocol: init, convert, inspect, and errors", async () => {
  const wasmBytes = await fs.readFile(WASM_PATH);
  const expectedVersion = await readCargoVersion();

  const hadSelf = Object.prototype.hasOwnProperty.call(globalThis, "self");
  const originalSelf = globalThis.self;
  const hadFetch = Object.prototype.hasOwnProperty.call(globalThis, "fetch");
  const originalFetch = globalThis.fetch;

  const posted = [];
  const fetchedUrls = [];
  const fakeSelf = {
    location: { href: "https://example.test/web/kfx-worker.js" },
    onmessage: null,
    postMessage(message, transferList) {
      posted.push({ message, transferList });
    },
  };

  globalThis.self = fakeSelf;
  globalThis.fetch = async (url) => {
    fetchedUrls.push(String(url));
    return new Response(wasmBytes, {
      status: 200,
      headers: { "content-type": "application/wasm" },
    });
  };

  const send = async (id, type, payload) => {
    posted.length = 0;
    await fakeSelf.onmessage({ data: { id, type, payload } });
    assert.equal(posted.length, 1);
    return posted[0];
  };

  try {
    await import("../web/kfx-worker.js");
    assert.equal(typeof fakeSelf.onmessage, "function");

    const epubBytes = buildMinimalEpub();

    // 1. Pre-init error
    const preInit = await send(1, "convert", { epubBytes, contentType: "EBOK" });
    assert.equal(preInit.message.id, 1);
    assert.equal(preInit.message.ok, false);
    assert.match(preInit.message.error, /not initialized/i);

    // 2. Init version parity
    const initRes = await send(2, "init", { wasmUrl: "./kfx_converter_wasm.wasm" });
    assert.equal(initRes.message.id, 2);
    assert.equal(initRes.message.ok, true);
    assert.equal(initRes.message.data.version, expectedVersion);
    assert.deepEqual(fetchedUrls, ["https://example.test/web/kfx_converter_wasm.wasm"]);

    // 3. Convert with transferable buffer
    const convertRes = await send(3, "convert", { epubBytes, contentType: "EBOK" });
    assert.equal(convertRes.message.id, 3);
    assert.equal(convertRes.message.ok, true);
    const { kfxBytes, metadata } = convertRes.message.data;
    assert.ok(kfxBytes instanceof Uint8Array);
    assert.deepEqual(Array.from(kfxBytes.slice(0, 4)), [0x43, 0x4f, 0x4e, 0x54]); // "CONT"
    assert.ok(Array.isArray(convertRes.transferList));
    assert.ok(convertRes.transferList.includes(kfxBytes.buffer));
    assert.ok(metadata.chunk_count > 0);

    // 4. Inspect chunk parity
    const inspectRes = await send(4, "inspect", { kfxBytes });
    assert.equal(inspectRes.message.id, 4);
    assert.equal(inspectRes.message.ok, true);
    assert.equal(inspectRes.message.data.version, 2);
    assert.equal(inspectRes.message.data.total_chunks, metadata.chunk_count);
    assert.equal(inspectRes.message.data.chunks.length, metadata.chunk_count);

    // 5. Unknown message type error
    const unknownRes = await send(5, "unknown-op", {});
    assert.equal(unknownRes.message.id, 5);
    assert.equal(unknownRes.message.ok, false);
    assert.match(unknownRes.message.error, /unknown worker message type/i);
  } finally {
    if (hadSelf) {
      globalThis.self = originalSelf;
    } else {
      delete globalThis.self;
    }
    if (hadFetch) {
      globalThis.fetch = originalFetch;
    } else {
      delete globalThis.fetch;
    }
  }
});
