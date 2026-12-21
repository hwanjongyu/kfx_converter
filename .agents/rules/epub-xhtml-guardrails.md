# EPUB XHTML & Navigation Body Guardrails

When modifying `src/epub/xhtml/parser.rs`, `src/epub/xhtml/helpers.rs`, or `src/epub/nav.rs`, uphold these mandatory invariants to prevent EPUB 3 navigation metadata from leaking into rendered book bodies (e.g., `Guide`, `Cover`, and print page-list numbers `1..121` appearing between `CONTENTS` and `INTRODUCTION`):

1. **Keep `nav.rs` and `xhtml/parser.rs` Responsibilities Separate:**
   - `src/epub/nav.rs` parses `nav.xhtml` / `toc.ncx` for KFX navigation metadata (`TOC` + `page-list`).
   - `src/epub/xhtml/parser.rs` renders book body blocks for spine documents (including EPUB 3 books that list `nav.xhtml` inside `<spine>`).
2. **Skip Non-Body `<nav>` Subtrees via `is_non_body_nav`:**
   - In `XhtmlParser::handle_start`, push any matching `<nav>` onto `self.ignore_stack` and return immediately:
     - `epub:type` (or any `*:type` namespace prefix) or `role` containing `landmarks`, `page-list`, `pagelist`, or `doc-pagelist` — **even when the `hidden` attribute is absent** or hidden via external CSS.
     - `<nav>` elements carrying HTML5 `hidden` (excluding `"false"` / `"until-found"`) or inline `style="display: none"` when they are **not** marked `toc` / `doc-toc`.
   - Always preserve `<nav epub:type="toc">` so legitimate in-book `CONTENTS` pages remain rendered.
3. **Never Blanket-Skip Generic Hidden Elements:**
   - Do **not** push arbitrary `<div>`, `<section>`, `<aside>`, or `<span>` elements onto `ignore_stack` solely for `hidden` or `display: none`.
   - Doing so silently drops:
     - Pop-up footnotes wrapped in `<div hidden><aside epub:type="footnote" id="fn1">...</aside></div>`.
     - Hidden print page-break target anchors (`<span id="p_1" epub:type="pagebreak" style="display: none"></span>`) referenced by `page-list`.
4. **Mandatory Regression Workflow:**
   - Any new non-body navigation leak or hidden-element edge case must be added permanently to `src/epub/xhtml/tests.rs`.
   - Always verify with:
     - `cargo fmt -- --check`
     - `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
     - `cargo test --locked --lib --no-default-features`
     - `cargo test --locked --workspace --all-features`
     - Rebuild and re-test the WASM demo (`scripts/build_wasm_demo.py --validate` + `node --test tests/test_wasm_demo.mjs`), because the browser demo shares the exact same parser.
