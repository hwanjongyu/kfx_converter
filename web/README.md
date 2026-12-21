# `kfx-converter` Browser Demo (WebAssembly)

Zero-install, zero-backend browser demo powered by `kfx_converter_wasm.wasm`.
All EPUB-to-KFX conversions and `.kfx` container inspections execute **100% locally inside your
browser memory** — no files are uploaded and no external CDN fonts or tracking scripts are loaded
by default (optional build-time GoatCounter analytics can be enabled via `GOATCOUNTER_CODE`).

## Features

- **Convert EPUB → KFX** (`EBOK` or `PDOC`) with instant local download and metadata/warnings display.
- **Inspect `.kfx` Container** header summary and filterable `bcIndexTab` chunk table.
- **Off-thread execution:** Conversions and container inspections run in a dedicated Web Worker (`kfx-worker.js`) so the UI stays responsive, with automatic fallback to main-thread execution if Workers are unavailable or fail to initialize.
- **Strict CSP** (`default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'`) and `textContent`-only DOM rendering.
- **No Word Wise / device sync in browser:** Word Wise (`.kll` SQLite sidecars) and USB/MTP Kindle sync require the native `kfx-conv` CLI, `kfx-studio` GUI, or Calibre plugin.

## Build & Local Preview

Prerequisites:
- Rust with `wasm32-unknown-unknown` target (`rustup target add wasm32-unknown-unknown`)
- Python 3.8+ (stdlib only)
- Node.js 22+ (for the E2E test)
- Optional: `wasm-opt` (from Binaryen) for an additional `-Oz` size-optimization pass

```bash
# Build WASM (`[profile.wasm-release]`: opt-level = "z", lto = "fat", codegen-units = 1, strip = "symbols")
# with optional `wasm-opt -Oz` pass, and stage static site into dist/web
python3 scripts/build_wasm_demo.py --out-dir dist/web --validate

# Skip optional wasm-opt pass
python3 scripts/build_wasm_demo.py --out-dir dist/web --validate --no-wasm-opt

# Run Node.js v22 E2E test against the real compiled .wasm
WASM_PATH=dist/web/kfx_converter_wasm.wasm node --test tests/test_wasm_demo.mjs

# Serve locally
python3 -m http.server -d dist/web 8080
```

## Optional Analytics (GoatCounter)

Analytics are **disabled by default**. When `GOATCOUNTER_CODE` is unset or empty, `index.html` is
copied verbatim with zero external network origins allowed by the Content Security Policy.

To enable cookie-free, anonymous analytics on GitHub Pages, set the repository variable:

```bash
gh variable set GOATCOUNTER_CODE --body "<your-code>" --repo hwanjongyu/kfx_converter
```

To test analytics injection locally (only the staged `dist/web/index.html` is modified;
`web/index.html` is never mutated):

```bash
python3 scripts/build_wasm_demo.py --out-dir dist/web --validate --goatcounter-code "<your-code>"
```

When enabled, the build script updates the staged CSP minimally (`https://gc.zgo.at` for
`script-src` and `https://<code>.goatcounter.com` for `img-src` / `connect-src`), injects the async
GoatCounter script, and appends a privacy notice in the footer.

- **What is counted:** anonymous pageviews and two fixed events (`/event/convert-epub` on
  successful conversion and `/event/inspect-kfx` on successful inspection).
- **What is never sent:** cookies, file names, book titles, metadata, ASINs, file contents, byte
  counts, or error text.
- **Showing live counts on the page:** In your GoatCounter dashboard, enable
  **Settings → "Allow adding visitor counts on your website"**. When enabled, the header badge
  fetches public counts from `/counter/TOTAL.json` and `/counter/%2Fevent%2Fconvert-epub.json`
  (fail-silent if disabled, offline, or blocked).

## Disclaimer

`kfx-converter` is an independent open-source project and is not affiliated with, endorsed by, or
sponsored by Amazon.com, Inc. “Amazon”, “Kindle”, and “KFX” are trademarks of Amazon.com, Inc. or
its affiliates. Intended strictly for personal use with DRM-free e-books (not for KDP publishing).
