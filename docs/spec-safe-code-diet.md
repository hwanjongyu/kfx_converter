# Stage 3 Safe Codebase Diet Specification

- **Document:** `docs/spec-safe-code-diet.md`
- **Status:** Proposed (Phase 1 Spec — Awaiting Approval)
- **Repository:** `kfx_converter` (`v0.1.5`, Rust edition `2024`, workspace members `.` and `wasm`)
- **Base Commit (`HEAD`):** `16c2924` (`test(epub,props): complete M4 EPUB 3 corpus gate, SVG frame tracking, and proptest suite`)
- **Scope Rule:** Pure behavior-preserving consolidation and dead-internal-field removal. **Zero** feature changes, **zero** test deletions, **zero** `pub` API removals, **zero** `unsafe` additions, **zero** `wasm32`/CI regressions, and **zero** `criterion` hot-path regressions.

---

## 1. Context, Baseline & Honest Target

Following the M0–M4 EPUB 3 corpus conformance milestones (`16c2924`) and Stage 2 hot-path optimizations, `src/` has grown to **80,904 physical lines**. A large share of the production surface is pure tabular duplication (`src/symbols.rs` defines the 852-entry symbol table twice), repetitive Ion/validator/UI boilerplate, and copy-pasted parser/sync micro-blocks. This specification defines a bounded, wave-by-wave **Safe Codebase Diet** targeting repetitive production code without hurting readability, safety invariants, or benchmark performance.

### 1.1 Baseline LOC Accounting

Two measurements exist for `src/` and both are recorded here for complete transparency:

| Accounting Method | Total `src/` LOC | Production LOC | Inline Test LOC (`#[cfg(test)]`) | Dedicated Test File LOC |
| :--- | ---: | ---: | ---: | ---: |
| **Stage 3 Discovery Estimate** *(initial baseline)* | **80,904** | **35,782** | **18,769** | **26,353** |
| **Verified Rust-Tokenized Audit** *(exact lexer)* | **80,904** | **42,277** | **12,274** | **26,353** |
| *└─ Tail-split variant (`mod tests`/`mod prop_tests` only)* | *80,904* | *42,451* | *12,100* | *26,353* |

> **Discrepancy Note (Why `35,782` vs `42,277`):** Both totals agree identically on **80,904** total `src/` LOC and **26,353** dedicated test file LOC (`tests/` subdirs, `tests.rs`, `*_tests.rs`, `*_test.rs`). The `6,495`-line difference in inline test accounting occurs because several production files contain single-item `#[cfg(test)]` attributes well above EOF (e.g., `src/validator/mod.rs:10`, `src/epub/xhtml/mod.rs:6`, `src/epub/xhtml/parser.rs:218`, `src/css.rs:1596`, `src/packager/storylines.rs:1896`, `src/ui/app/actions.rs:281`). A line-based heuristic over-attributes subsequent production lines to inline tests, whereas the Rust-tokenized script below tracks braces across comments, strings, raw strings, and character literals.

### 1.2 Reproducible Baseline LOC Accounting Script

Run this exact command from the repository root before Wave 1 and after each wave (and at the final gate) to measure **true physical production LOC** vs **inline test LOC** vs **dedicated test file LOC**:

```bash
python3 - <<'EOF'
import re
from pathlib import Path

root = Path("src")

def is_dedicated_test(p: Path) -> bool:
    return (
        "tests" in p.parts
        or p.name == "tests.rs"
        or p.name.endswith("_tests.rs")
        or p.name.endswith("_test.rs")
        or p.name.startswith("test_")
    )

def count_file(p: Path) -> tuple[int, int, int]:
    text = p.read_text(encoding="utf-8")
    lines = text.splitlines()
    n = len(lines)
    if is_dedicated_test(p):
        return 0, 0, n

    mask = [False] * n
    line_starts = [0]
    for l in lines:
        line_starts.append(line_starts[-1] + len(l) + 1)

    i = 0
    while i < n:
        s = lines[i].strip()
        if s == "#[cfg(test)]" or s.startswith("#[cfg(all(test,"):
            start = i
            j = i + 1
            while j < n and (
                lines[j].strip() == ""
                or lines[j].lstrip().startswith("#[")
                or lines[j].lstrip().startswith("//")
            ):
                j += 1
            if j >= n:
                break
            nxt = lines[j].strip()
            if re.match(r"^(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*;", nxt):
                mask[i] = True
                mask[j] = True
                i = j + 1
                continue

            # Brace/semicolon scan skipping comments, strings, raw strings, and char literals
            k = line_starts[j]
            L = len(text)
            depth = 0
            saw_brace = False
            while k < L:
                ch = text[k]
                nt = text[k + 1] if k + 1 < L else ""
                if ch == "/" and nt == "/":
                    k = text.find("\n", k)
                    k = L if k == -1 else k + 1
                    continue
                if ch == "/" and nt == "*":
                    k += 2
                    cd = 1
                    while k < L and cd > 0:
                        if text[k : k + 2] == "/*":
                            cd += 1; k += 2
                        elif text[k : k + 2] == "*/":
                            cd -= 1; k += 2
                        else:
                            k += 1
                    continue
                if ch == "r" and (nt == '"' or nt == "#"):
                    hashes = 0
                    m = k + 1
                    while m < L and text[m] == "#":
                        hashes += 1; m += 1
                    if m < L and text[m] == '"':
                        end_tok = '"' + ("#" * hashes)
                        ei = text.find(end_tok, m + 1)
                        k = L if ei == -1 else ei + len(end_tok)
                        continue
                if ch == '"':
                    k += 1
                    while k < L:
                        if text[k] == "\\":
                            k += 2; continue
                        if text[k] == '"':
                            k += 1; break
                        k += 1
                    continue
                if ch == "'" and (
                    k + 2 < L
                    and (
                        text[k + 2] == "'"
                        or (text[k + 1] == "\\" and k + 3 < L and text[k + 3] == "'")
                    )
                ):
                    k += 4 if text[k + 1] == "\\" else 3
                    continue
                if ch == "{":
                    depth += 1
                    saw_brace = True
                elif ch == "}":
                    depth -= 1
                    if saw_brace and depth == 0:
                        end_ln = text.count("\n", 0, k)
                        for x in range(start, end_ln + 1):
                            mask[x] = True
                        i = end_ln + 1
                        break
                elif ch == ";" and not saw_brace and depth == 0:
                    end_ln = text.count("\n", 0, k)
                    for x in range(start, end_ln + 1):
                        mask[x] = True
                    i = end_ln + 1
                    break
                k += 1
            else:
                for x in range(start, n):
                    mask[x] = True
                i = n
            continue
        i += 1

    inline = sum(mask)
    return n - inline, inline, 0

tp = ti = td = 0
for p in sorted(root.rglob("*.rs")):
    pr, il, dd = count_file(p)
    tp += pr; ti += il; td += dd

print(f"total={tp + ti + td} prod={tp} inline_test={ti} dedicated_test={td}")
EOF
```

### 1.3 Honest Reduction Target & Hard Non-Regression Constraints

| Metric | Discovery Baseline (`35,782`) | Verified Tokenized Baseline (`42,277`) |
| :--- | ---: | ---: |
| **Safe Wave 1–3 Estimate** | **~3,690 prod LOC (10.3%)** | **~3,690 prod LOC (8.7%)** |
| **Upper Safe Band (Waves 1–3)** | **~4,200+ prod LOC (11.7%+)** | **~4,200+ prod LOC (9.9%–10.0%+)** |
| **≥ 10% Threshold** | **≥ 3,578 prod LOC saved** | **≥ 4,228 prod LOC saved** |

- **Primary Goal:** Achieve **≥ 10% safe production LOC reduction** against the Stage 3 discovery baseline (**≥ 3,578 prod LOC saved**; realistic band **~3,690–4,200+ prod LOC** across Waves 1–3), measured identically by the script above before and after execution. If Waves 1–3 land below `4,228` lines against the tokenized `42,277` baseline, **do not force golf or risky refactors** to chase `4,228` — report the exact delta under both denominators honestly and optionally propose a separate Wave 4 spec.
- **Hard Non-Negotiables:**
  - **0 test deletions** (`inline_test + dedicated_test` LOC does not decrease; test counts remain `≥ 723` under `--all-features`, `≥ 513` lib `--no-default-features`, `≥ 663` CLI, `≥ 60` GUI, `≥ 53` Python).
  - **0 `pub` API removals** (all public types, methods, constants, re-exports, and `KfxSymbol` variants/discriminants preserved).
  - **0 `unsafe` additions**.
  - **0 `wasm32` / CI breakage** (including `rustfmt`, `clippy -D warnings`, `rustdoc -D warnings`, `cargo check -p kfx-converter-wasm --target wasm32-unknown-unknown`).
  - **0 `criterion` benchmark regressions** on `pipeline_bench` (`--baseline before`).
  - **0 EPUB 3 corpus regressions** (`regressions=0` on all 254 cases across `idpf-epub3-samples` and `w3c-epub-tests`).

---

## 2. Architecture Decisions (ADRs)

### ADR-001: Readability Over Golf — Strict Macro Boundary
- **Decision:** Always keep standard `cargo fmt` formatting. Do **not** collapse readable multi-line expressions, match arms, or struct literals onto single lines to game LOC counts. Declarative `macro_rules!` is **strictly reserved** for pure tabular duplication:
  1. `src/symbols.rs` — single table driving `KFX_SYMBOL_TABLE`, `KfxSymbol`, and `ALL_KFX_SYMBOLS` (`0..=851`).
  2. `src/css.rs` — `CssCascade`'s 16 pure forwarding methods over `resolve_layered` / `resolve_decls_layered_with_ancestors` (`L1037..=L1209`).
  Everywhere else, consolidation **must** use idiomatic typed helper functions, closures, or `&[...]` data slices.
- **Rationale (Why):** Over-use of macros destroys rust-analyzer jump-to-definition, degrades compiler diagnostics, hides control flow during security audits, and fails the maintainability goal of a diet. Typed helpers preserve clarity and let `rustc` monomorphize/inline zero-cost abstractions cleanly.
- **Trade-off:** ~100–200 fewer lines shaved compared to aggressive macro/one-liner golf, in exchange for readable diffs and lower future maintenance cost.

### ADR-002: Zero Behavior & Zero Hot-Path Regression
- **Decision:** Protect every Stage 2 optimized hot path, parser semantic invariant, security boundary, and KFX symbol ID contract unconditionally:
  - **Protected hot paths:**
    - `src/css.rs`: `ElementStyleCache`, `collect_matching_rules`, `to_ascii_lowercase_cow`, `parse_declarations_limited`, `intern_css_property`, `strip_comments`.
    - `src/packager/storylines.rs`: `InlineStyleFlags`.
    - `src/enhancements/word_wise.rs` & `src/enhancements/dictionary.rs`: `lookup_with_context` (64-byte stack buffer), `exceeds_tier_window_quotas`.
    - `src/ion.rs`: `try_write_decimal`.
  - **Protected EPUB / parser semantics:** `is_non_body_nav` in `src/epub/xhtml/helpers.rs` (commit `0f5617c`, guarded by `.agents/rules/epub-xhtml-guardrails.md`), keeping `<div hidden>` footnote wrappers and hidden `pagebreak` target anchors intact.
  - **Protected security / resource bounds:** All symlink/TOCTOU checks, DoS/tier/window quotas, ZIP decompression/entry limits, Ion depth/size limits, and untrusted `u64 -> usize` checked conversions (e.g., `symbol_name(id: u64)` in `src/symbols.rs:888`).
  - **Protected SID stability:** `FIRST_LOCAL_SYMBOL_ID == 852`, shared YJ symbols `0..=851`, and the exact interning order of all 44 built-in style symbols **`852..=895`** in `src/packager/styles.rs:152..=197`.
- **Rationale (Why):** A safe diet must never trade correctness, security, or Stage 2 throughput for line count. Keeping helpers `#[inline]` where called on hot paths (especially `src/epub/xhtml/parser.rs`) avoids introducing allocation or indirection.
- **Trade-off:** Some duplicated fast-path branches remain intentionally un-unified (e.g., `src/ion.rs`'s `parse_decimal_exact`, `src/ir.rs`'s `extract_anchors_from_block`, and `src/css.rs`'s specialized `resolve_layered` string writer vs `resolve_decls_layered_with_ancestors` vector writer).

### ADR-003: Wave-by-Wave Incremental Execution & Isolation
- **Decision:** Execute strictly one wave (or sub-wave) at a time in ranked ROI/safety order (Wave 1 → Wave 2 → Wave 3). After **each** wave, run:
  ```bash
  cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
  cargo test --locked --all-features
  ```
  before starting the next wave. Run the full matrix, `criterion`, and corpus diff at the final gate (Section 5).
- **Rationale (Why):** Isolating `1A`/`1B`, `2A`/`2B`, and `3A`–`3D` guarantees that any subtle behavior change (e.g., style SID ordering, validator error code mismatch, symlink guard regression, or GPUI closure lifetime) is immediately attributed to a small, revertable diff rather than buried in a 4,000-line rewrite.
- **Trade-off:** Slightly higher compile/test wall time during Phase 2 (~15s per wave) in exchange for deterministic debugging and clean auditability.

---

## 3. Ranked Diet Waves

Total expected conservative savings across Waves 1–3: **~3,690 prod LOC** (up to **~4,200+** where clean data-driven sweeps land above conservative estimates).

| Wave | Sub-Wave | Target Files (Current Total LOC) | Est. Prod LOC Saved | Risk | Primary Mechanism |
| :--- | :--- | :--- | ---: | :---: | :--- |
| **Wave 1** | `1A` | `src/symbols.rs` (2,029) | **~850** | Low | Single `macro_rules!` for table + enum + array |
| **Wave 1** | `1B` | `src/packager/styles.rs` (718) | **~240** | Low | `make_dropcap`, `make_heading`, data-driven specs |
| **Wave 2** | `2A` | `src/validator/mod.rs` (2,344), `src/validator/walk.rs` (1,080) | **~700** | Low–Med | Typed error/field/ref/UTF-16 helpers, prune `SYM_*` |
| **Wave 2** | `2B` | `src/packager/{core,metadata,storylines,navigation,locators,resources,styles}.rs` (5,602 combined) | **~660** | Low–Med | `push_ion_entity`, kv/feature/nav/list/anchor helpers, drop `block_eid` |
| **Wave 3** | `3A` | `src/ui/` (6,339 across `actions`, `folder_browser`, `kindle_explorer`, `converter`, `components`, `header`, `mod`, `state`) | **~420** | Low–Med | `ArmedUiGuard<F>`, poll helper, data-driven UI loops |
| **Wave 3** | `3B` | `src/storage.rs` (2,630), `src/sdr_fs.rs` (477), `src/sync/{device,catalog,transfer}.rs` (5,117) | **~265** | **Medium** *(symlink/TOCTOU)* | GIO runner, symlink/error helpers, prefix table, `.kll` lookup |
| **Wave 3** | `3C` | `src/epub/xhtml/parser.rs` (3,504) | **~205** | Low–Med *(hot path)* | `#[inline]` zero-alloc state-flush helpers |
| **Wave 3** | `3D` | `src/css.rs` (2,832), `src/epub/nav.rs` (1,596), `src/epub/archive.rs` (1,056), `src/ion.rs` (2,139), `src/ir.rs` (1,627), `src/util.rs` (586), `src/enhancements/klld_extractor.rs` (576) | **~350** | Low | `CssCascade` macro (16 forwarders), `lock_unpoisoned`, nav/archive/ion/ir cleanup |
| **Total** | | | **~3,690** | | **Wave 1: ~1,090 · Wave 2: ~1,360 · Wave 3: ~1,240** |

---

### Wave 1 — Tabular Single Source of Truth (~1,090 prod LOC)

#### 1A: `src/symbols.rs` (~850 prod LOC saved)
- **Current state:** `pub static KFX_SYMBOL_TABLE: [&str; 852]` (`L1..=L854`) and `macro_rules! define_kfx_symbols` (`L911..`) duplicate all 852 symbol entries independently (`0..=851`). `KFX_SYMBOL_TABLE_SIZE`, `KFX_MAX_SYMBOL_ID`, `ALL_KFX_SYMBOLS`, and `pub enum KfxSymbol` (`L918`) must stay identical in name, visibility, and discriminant.
- **Change:**
  - Collapse both into a **single** `macro_rules!` invocation accepting `(Variant = id => "name", ...)` entries (`0..=851`) that simultaneously emits:
    1. `pub static KFX_SYMBOL_TABLE: [&str; 852]`
    2. `#[repr(u32)] #[allow(non_camel_case_types)] pub enum KfxSymbol`
    3. `const ALL_KFX_SYMBOLS: [KfxSymbol; KFX_SYMBOL_TABLE.len()]`
  - Preserve `pub const KFX_SYMBOL_TABLE_SIZE`, `KFX_MAX_SYMBOL_ID`, all `pub const SYM_*` (`L860..=L883`), `symbol_name(id: u64)` (checked `usize::try_from` guard for 32-bit/wasm32 safety), `symbol_id(&str)`, `SINGLETON_ID`, `AMAZON_YJ_SYMBOLS_MAX_ID`, `FIRST_LOCAL_SYMBOL_ID` (`852`), and `LocalSymbols`.
  - Keep existing `src/symbols.rs` unit tests asserting table/enum 1:1 correspondence passing untouched.
  - Note: Do **not** alter `scripts/gen_kfx_enum.py` during this diet unless strictly required; flag doc-comment reference on `L914` accurately.

#### 1B: `src/packager/styles.rs` (~240 prod LOC saved)
- **Current state:** `build_styles` (`L124..`) manually constructs 44 Ion style structs using repetitive `IonValue::Struct(vec![...])` blocks after interning `style_h1` through `style_lowercase` (`L152..=L197`).
- **Change:**
  - Introduce local typed helpers inside `build_styles`:
    - `make_dropcap(lines, chars, bold)` covering `style_dropcap`, `style_dropcap_2`, `style_dropcap_l2`, `style_dropcap_l2_bold`, `style_dropcap_l2_c2`, `style_dropcap_l2_c2_bold`, `style_dropcap_l3_bold`, `style_dropcap_l3_c2_bold`.
    - `make_heading(size, margin_top, margin_bottom, centered)` covering `style_h1`..`style_h3` and `style_h1_center`..`style_h3_center`.
    - Data-driven `const` / slice specs for font-size steps (`xs`, `sm`, `lg`, `xl`, `xxl`), alignment variants (`center`, `right`, `justify`), blockquote variants, and simple single-property inline styles (`bold`, `italic`, `underline`, `strikethrough`, `superscript`, `subscript`, `uppercase`, `lowercase`, `small_caps`).
- **Hard invariant:** **Preserve exact `symbols.intern(...)` call order** (`style_h1` = `852` through `style_lowercase` = `895`). Add zero new interned symbols and reorder none. `StyleSymMap` public fields remain unchanged.

---

### Wave 2 — Validator & Packager Boilerplate Consolidation (~1,360 prod LOC)

#### 2A: `src/validator/mod.rs` & `src/validator/walk.rs` (~700 prod LOC saved)
- **Current state:** `src/validator/mod.rs` defines 48 `pub(super) const SYM_*` aliases (`L25..`) on top of re-exported `crate::symbols::SYM_*` constants, and repeats verbose `ValidationError` push blocks, struct-root unwrapping, required-field extraction, UTF-16 offset range checks, symbol-list validation, and fragment-reference validation across `mod.rs` and `walk.rs`.
- **Change:**
  - Extract concise internal helpers (private / `pub(super)`):
    - `illegal_field(...)` and `missing_fragment(...)` error builders preserving exact error codes, severities, and diagnostic wording expected by tests.
    - `unwrap_struct_root(...)` to deduplicate Ion root struct checks.
    - Typed required-field extractors (e.g., int, symbol, string, list, struct) returning uniform errors.
    - `check_utf16_offset(...)` for `content_segment_utf16_lens` and `eid_text_utf16_lens` bounds validation in `walk.rs`.
    - `validate_symbol_list_field(...)` and consolidate `validate_symbol_fragment_ref(...)` call sites in `walk.rs`.
  - Remove the 48 local `SYM_*` aliases in `src/validator/mod.rs` where direct `KfxSymbol::Variant as u32` or a shared module import is cleaner and avoids shadowing/noise.
- **Hard invariant:** Preserve every validator check, error condition, `FIRST_LOCAL_SYMBOL_ID` (`852`) validation, and `SINGLETON_ID` (`348`) exemption. Zero weakened checks.

#### 2B: `src/packager/` (~660 prod LOC saved)
- **Target files:** `core.rs`, `metadata.rs`, `storylines.rs`, `navigation.rs`, `locators.rs`, `resources.rs`, `styles.rs`.
- **Current state:** 26 `KfxEntity` construction/push sites are duplicated across 6 packager submodules (`locators.rs`: 6, `metadata.rs`: 4, `navigation.rs`: 4, `resources.rs`: 2, `storylines.rs`: 9, `styles.rs`: 1), alongside repeated feature/key-value/reading-order/list/anchor/nav boilerplate.
- **Change:**
  - Add `KfxPackager::push_ion_entity` on `core.rs` (replacing the ~24 repeated Ion serialization + `KfxEntity` push blocks across `metadata`, `storylines`, `navigation`, `locators`, `resources`, and `styles`).
  - Add compact constructors: `make_feature`, `kv_str`, `kv_bool` (in `metadata.rs`), `make_reading_order` (in `metadata.rs` / `core.rs`).
  - Extract shared `extract_list_block` / `extract_list_segments` (in `storylines.rs`) to remove duplicate ordered/unordered list processing.
  - Extract an anchor-registration helper (in `storylines.rs` / `locators.rs`).
  - Extract `make_nav_unit` / `emit_nav_container` (in `navigation.rs`).
  - Remove dead `PendingStoryElement::block_eid` field if confirmed unused in production after `storylines.rs` inspection — **keep all `#[cfg(test)]` wrapper functions** (e.g., `build_storylines_and_sections_pass1` at `storylines.rs:1896` and `build_storylines_and_sections` at `storylines.rs:2440`).
- **Hard invariant:** Preserve `InlineStyleFlags` hot path in `src/packager/storylines.rs`, exact Ion entity serialization order, and all `tests/prop_packager_and_symbols.rs` invariants.

---

### Wave 3 — UI, Storage/Sync, XHTML Parser & Core Cleanup (~1,240 prod LOC)

#### 3A: `src/ui/` (~420 prod LOC saved)
- **Target files:** `src/ui/app/{actions,folder_browser,kindle_explorer,converter,components,header,mod}.rs`, `src/ui/state.rs`.
- **Change:**
  - Replace duplicated RAII UI guard structs in `src/ui/app/actions.rs` (around `L281..=L380`, keeping `#[cfg(test)]` `new_for_test` constructors working) with a single generic `ArmedUiGuard<F: FnOnce(&mut KindleStudio)>` (or matching `GuardTarget` wrapper).
  - Unify duplicated conversion-progress shared state and polling helpers (`SharedConversionProgress` / poll helper).
  - Replace repetitive GPUI tab, filter, mode, and toolbar button builder chains with data-driven loops over `&[...]` descriptors (`header.rs`, `folder_browser.rs`, `converter.rs`, `kindle_explorer.rs`).
  - Extract shared progress bar and status badge widgets in `src/ui/app/components.rs`.
  - Prune strictly dead private UI wrapper functions.
- **Hard invariant:** **Keep `BatchProgressViewModel.pct`** (`src/ui/app/folder_browser.rs:67`) — it is asserted at lines `1479`, `1509`, and `1575` in unit tests! Preserve all `#[cfg(any(windows, test))]` helpers in `src/ui/state.rs:147` and verify with `--no-default-features --features gui --bin kfx-studio`.

#### 3B: `src/storage.rs`, `src/sdr_fs.rs`, `src/sync/{device,catalog,transfer}.rs` (~265 prod LOC saved)
- **Change:**
  - Extract a shared GIO CLI runner helper (replacing repeated `Command::new("gio")` invocation/error plumbing across `sync/`).
  - Extract `refuse_symlink` / `io_denied` helpers for consistent error construction and reporting.
  - Replace chained `if name.starts_with(...)` device model matching with a data-driven `resolve_model_name` prefix table.
  - Extract `is_stale_or_orphaned_sdr_file` in `src/sync/catalog.rs`.
  - Share `.kll` lookup logic across `src/sync/` / `src/sdr_fs.rs` (and `klld_extractor.rs` if compatible without cross-layer coupling).
  - Consolidate read-only / `EROFS` error classification into a single helper.
  - Remove stale `#[allow(dead_code)]` on `is_kindle_name` (`src/sync/device.rs:723`, actively called at lines `749`, `1051`, `1147`, `1230`).
- **Security Warning (`Medium` Risk — `src/storage.rs`):**
  > [!WARNING]
  > Any deduplication of ancestor-walk / path-validation loops in `src/storage.rs` is classified as **Medium security risk**. You **must** preserve 100% of symlink refusal, `symlink_metadata`, canonicalization, and TOCTOU-resistance invariants (including `#[cfg(unix)]` `O_NOFOLLOW` / directory-fd semantics if present). Do **not** merge two ancestor walks if their symlink-following policy, error kind, or boundary root check differs in any edge case. Verify `tests/sync_sanitize_tests.rs`, `tests/prop_sync_sanitize.rs`, and `src/storage.rs` `prop_tests`.

#### 3C: `src/epub/xhtml/parser.rs` (~205 prod LOC saved)
- **Change (all helpers MUST be `#[inline]` and zero-allocation):**
  - `close_active_table_subframe`
  - `flush_active_span`
  - `is_table_cell_block_tag` / `flush_cell_block_boundary`
  - `start_semantic_p_block`
  - `flush_li_paragraph`
  - `parse_align_attr`
- **Hard invariant:** Preserve `is_non_body_nav` wiring (`0f5617c`, `.agents/rules/epub-xhtml-guardrails.md`), Stage 2 parsing throughput (`criterion` `pipeline_bench`), and SVG frame tracking (`16c2924`). Do **not** allocate temporary `String`/`Vec` values or introduce dynamic dispatch (`dyn`) in any extracted helper.

#### 3D: Targeted Core & Utility Cleanup (~350 prod LOC saved)

| Target File | Est. Saved | Change |
| :--- | ---: | :--- |
| `src/css.rs` | **~115** | Replace `CssCascade`'s 16 pure forwarding methods (`L1037..=L1209`) with a single local `macro_rules!` (per `ADR-001`) plus minor non-hot-path cleanup. **Protect** `ElementStyleCache`, `collect_matching_rules`, `to_ascii_lowercase_cow`, `parse_declarations_limited`, `intern_css_property`, `strip_comments`. |
| `src/epub/nav.rs` | **~85** | Deduplicate repeated NCX/EPUB3 nav-entry attribute parsing and nesting builders. Preserve `is_non_body_nav` (`L720`) and nav fallback order. |
| `src/epub/archive.rs` | **~35** | Deduplicate bounded ZIP entry read/limit validation wrappers. Preserve all ZIP bomb / decompression limits and `#[cfg(test)]` `spoof_zip_compressed_size` (`L611`). |
| `src/ion.rs` | **~30** | Minor non-hot-path encoder/decoder helper dedup. **Explicitly preserve `parse_decimal_exact` (`L133`) and `try_write_decimal`.** |
| `src/ir.rs` | **~30** | Deduplicate repeated IR struct/block helper patterns. **Explicitly preserve `extract_anchors_from_block` (`L1486`).** |
| Cross-crate (`src/util.rs`, `sdr_fs.rs`, `storage.rs`, `sync/*`) | **~35** | Shared `lock_unpoisoned(&mutex)` helper replacing repeated `.lock().unwrap_or_else(|e| e.into_inner())` call sites (`sdr_fs.rs`: 3, `storage.rs`: 1, `sync/catalog.rs`: 2, `sync/device.rs`: 1, `sync/transfer.rs`: 3). |
| `src/enhancements/klld_extractor.rs` | **~20** | Minor boilerplate consolidation reusing case-insensitive child lookup / SQLite/error helpers without changing extraction semantics. |

---

## 4. Explicitly Deferred / Do-Not-Delete Items

These items **must not** be deleted, merged, or weakened during Waves 1–3:

1. **All `pub` APIs & workspace exports:** Every `pub` struct, enum, variant, field, trait, function, constant, and re-export in `src/lib.rs`, `kfx-conv`, `kfx-studio`, and `wasm/src/lib.rs`.
2. **All `#[cfg(...)]` platform-gated helpers:**
   - `src/sync/device.rs`: `#[cfg(any(unix, test))]`, `#[cfg(any(target_os = "linux", test))]`, `#[cfg(any(target_os = "macos", test))]`, `#[cfg(any(target_os = "linux", all(unix, test)))]`.
   - `src/ui/state.rs`: `#[cfg(any(windows, test))]` (`L147`).
   - `Cargo.toml` target-specific deps (`rusqlite`, `tempfile`, `libc`, `winres`).
3. **All `#[cfg(test)]` wrappers & test fixtures:**
   - `src/packager/storylines.rs`: `build_storylines_and_sections_pass1` (`L1896`), `build_storylines_and_sections` (`L2440`).
   - `src/epub/archive.rs`: `spoof_zip_compressed_size` (`L611`).
   - `src/epub/mod.rs`: `read_from_counted_archive_with_limit` (`L258`), `read_from_archive_with_limit` (`L275`).
   - `src/epub/css_style.rs`: `sanitize_link_state_css` (`L480`).
   - `src/media.rs`: `is_progressive_jpeg` (`L160`).
   - `src/css.rs`: `parse_declarations` (`L1596`).
   - `src/ui/state.rs`: `scan_local_epub_directory` (`L946`).
   - `src/ui/app/actions.rs` & `src/ui/app/mod.rs`: `new_for_test` constructors.
4. **All security, symlink, TOCTOU, ZIP, Ion & DoS guards:**
   - Symlink refusal and ancestor walks in `src/storage.rs`, `src/sdr_fs.rs`, `src/sync/`.
   - `symbol_name(id: u64)` checked `usize::try_from` in `src/symbols.rs:888`.
   - `exceeds_tier_window_quotas` in `src/enhancements/word_wise.rs`.
   - `MAX_SAFE_IMAGE_PIXELS` / raster magic checks in `src/media.rs` & `src/enhancements/cover.rs`.
   - ZIP bomb / entry-size / Ion nesting limits.
5. **Protected helpers & test-asserted fields:**
   - `parse_decimal_exact` (`src/ion.rs:133`).
   - `extract_anchors_from_block` (`src/ir.rs:1486`).
   - `BatchProgressViewModel.pct` (`src/ui/app/folder_browser.rs:67`, asserted at `L1479`, `L1509`, `L1575`).
   - `is_non_body_nav` (`src/epub/xhtml/helpers.rs:554`, commit `0f5617c`).
6. **Deferred outside this spec:**
   - Any refactoring of `src/enhancements/word_wise.rs` or `src/enhancements/dictionary.rs` hot paths (`lookup_with_context` 64-byte stack buffer, `exceeds_tier_window_quotas`).
   - Re-architecting `src/epub/xhtml/parser.rs` from push-parser into a separate AST/DOM pass (would risk memory, speed, and corpus regressions).
   - Splitting/moving test files (relocating tests is zero net diet and risks losing blame history).

---

## 5. Exact Verification Gates & Acceptance Criteria

### 5.1 Pre-Diet Baseline Capture (Before Wave 1)

Capture benchmark and LOC baselines before editing any `.rs` file:

```bash
# 1. Record Criterion baseline for pipeline_bench
cargo bench --locked --bench pipeline_bench -- --save-baseline before

# 2. Record Before LOC numbers using the script in Section 1.2
# Expected starting point: total=80904 prod=42277 inline_test=12274 dedicated_test=26353
# (Discovery baseline reference: 35,782 est. prod / 18,769 inline / 26,353 dedicated)
```

### 5.2 Per-Wave Gate (After Each of Waves 1, 2, and 3)

```bash
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --all-features
```

### 5.3 Final Verification Matrix (Required for Phase 3 PASS)

Reference baseline values are taken directly from `docs/qa/qa-m4-epub3-final-gate.md` (`16c2924`) and `.github/workflows/ci.yml` / `.github/workflows/epub3-corpus.yml`:

| # | Gate Command | Acceptance Criterion | Baseline Reference |
| :--- | :--- | :--- | :--- |
| 1 | `cargo fmt -- --check` | Exit `0`, zero formatting diffs | Pass |
| 2 | `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` | Exit `0`, zero workspace warnings | Pass |
| 3 | `cargo test --locked --all-features` | Exit `0`, **≥ 723 passed, 0 failed, 0 ignored** | 723 passed (`64` proptest) |
| 4 | `cargo test --locked --lib --no-default-features` | Exit `0`, **≥ 513 passed, 0 failed, 0 ignored** | 513 passed |
| 5 | `cargo test --locked --no-default-features --features cli` | Exit `0`, **≥ 663 passed, 0 failed, 0 ignored** | 663 passed |
| 6 | `cargo test --locked --no-default-features --features gui --bin kfx-studio` | Exit `0`, **≥ 60 passed, 0 failed, 0 ignored** | 60 passed |
| 7 | `RUSTDOCFLAGS="-D warnings" cargo doc --locked --no-deps --all-features` | Exit `0`, zero rustdoc warnings | Pass |
| 8 | `cargo check --locked -p kfx-converter-wasm --target wasm32-unknown-unknown` | Exit `0` | Pass |
| 9 | `PYTHONDONTWRITEBYTECODE=1 python3 -m unittest discover -s tests -p "test_*.py" -v` | Exit `0`, **≥ 53 tests `OK`** | 53 tests `OK` |
| 10 | `python3 scripts/run_epub3_corpus.py run --kfx-conv target/release/kfx-conv --report logs/corpus-report.json --scorecard logs/corpus-scorecard.md --no-fail-on-baseline` followed by `python3 scripts/run_epub3_corpus.py diff --report logs/corpus-report.json --baseline tests/fixtures/epub3_corpus_baseline.json` | Exit `0`, **`regressions=0`** across **254** EPUB 3 cases | `102 PASS`, `40 PASS_WITH_WARNINGS`, `112 EXPECTED_UNSUPPORTED`, `0 FAIL`, `0 PANIC` |
| 11 | `cargo bench --locked --bench pipeline_bench -- --baseline before` | Exit `0`, **0 statistically significant regressions** (report p-value / % change table in `docs/qa/qa-safe-code-diet.md`) | Saved pre-Wave 1 |
| 12 | Reproducible LOC script (Section 1.2) — Before vs After diff table | **≥ 10% prod LOC reduction** vs discovery baseline (**≥ 3,578 prod LOC saved**; report `%` vs both `35,782` and `42,277`), **0 test LOC loss** (`inline_test + dedicated_test` ≥ baseline) | `80,904` total (`26,353` dedicated + `12,274` inline + `42,277` prod) |

### 5.4 Git & CI Hygiene Constraints

- Do **not** alter `.github/workflows/*.yml`, `Cargo.toml`, or `Cargo.lock` during Waves 1–3. (All existing GitHub Actions remain pinned to full commit SHAs with `persist-credentials: false` and least-privilege `contents: read`.)
- Keep `unsafe` count unchanged (`grep -rn "unsafe" src/` delta = `0`).
- Record full command outputs, Before/After LOC table, `criterion` comparison, and corpus diff summary in `docs/qa/qa-safe-code-diet.md` for Phase 3 `code-reviewer` audit.
- Do **not** commit or push without explicit user confirmation.
