# `kfx-converter` Browser Demo (WebAssembly)

Zero-install, zero-backend browser demo powered by `kfx_converter_wasm.wasm`.
All EPUB-to-KFX conversions and `.kfx` container inspections execute **100% locally inside your
browser memory** — no files are uploaded and no external CDN scripts or fonts are loaded.

## Features

- **Convert EPUB → KFX** (`EBOK` or `PDOC`) with instant local download and metadata/warnings display.
- **Inspect `.kfx` Container** header summary and filterable `bcIndexTab` chunk table.
- **Strict CSP** (`default-src 'self'; script-src 'self' 'wasm-unsafe-eval'`) and `textContent`-only DOM rendering.
- **No Word Wise / device sync in browser:** Word Wise (`.kll` SQLite sidecars) and USB/MTP Kindle sync require the native `kfx-conv` CLI, `kfx-studio` GUI, or Calibre plugin.

## Build & Local Preview

Prerequisites:
- Rust with `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- Python 3.8+ (stdlib only)
- Node.js 22+ (for the E2E test)

```bash
# Build WASM and stage static site into dist/web
python3 scripts/build_wasm_demo.py --out-dir dist/web --validate

# Run Node.js v22 E2E test against the real compiled .wasm
WASM_PATH=dist/web/kfx_converter_wasm.wasm node --test tests/test_wasm_demo.mjs

# Serve locally
python3 -m http.server -d dist/web 8080
```

## Disclaimer

`kfx-converter` is an independent open-source project and is not affiliated with, endorsed by, or
sponsored by Amazon.com, Inc. “Amazon”, “Kindle”, and “KFX” are trademarks of Amazon.com, Inc. or
its affiliates. Intended strictly for personal use with DRM-free e-books (not for KDP publishing).
