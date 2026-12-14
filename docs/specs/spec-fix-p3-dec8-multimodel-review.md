# Technical Specification: Dec 8 Multi-Model Review — P3 Low Remediation & P2 Residual Polish (`P3-1` through `P3-8`)

**Status:** Draft (Phase 1 Specification)  
**Date:** 2026-12-14  
**Source Audit:** [`docs/multi_model_review_report_2026-12-08.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/multi_model_review_report_2026-12-08.md)  
**Target Baseline:** `HEAD 6764f81` (`Cargo.toml` version `0.1.3`; zero new external crates; `Cargo.toml`, `Cargo.lock`, and `docs/specs/spec-fix-p3-dec8-review.md` remain untouched)  
**Scope:** Complete, non-breaking remediation of all 7 `P3 Low` findings (`P3-1` through `P3-7`) plus `P3-8` (the 3 minor non-blocking follow-ups from the P2 Phase 3 code review) across container header validation, Ion decimal decoding, Kindle mount/sync reconciliation, MTP `.kll` purging, GPUI desktop state guards & duplicate-item tracking, Word Wise input allowlisting, CI/visibility/dead-code cleanup, XHTML `<ruby>` edge flushes, and `YELLOWJACKET.md` doc parity.

---

## Overview & Dependency Impact

| ID | Affected Files | Primary Defect | Summary of Fix |
|----|----------------|----------------|----------------|
| **P3-1** | `src/container.rs` | `KfxContainer::open` ignores trailing non-NOP bytes in `ContainerInfo` and silently defaults `index_tab_len` to `0` when `info_offset < index_tab_offset` | Call `reader.skip_nop_pads_to_end()` and reject `!reader.is_empty()` in `ContainerInfo` decode; return `ContainerError::CorruptedHeader` when `explicit_index_tab_len.is_none() && (info_offset as u64) < index_tab_offset` |
| **P3-2** | `src/ion.rs` | `IonReader::decode_value_bounded` (`0x5` Decimal) caps mantissas at `i64` (9 bytes), rejecting valid >64-bit decimals emitted by `IonWriter::write_decimal` | Widen `0x5` Decimal decoding from `i64` (9 bytes) to `i128` (up to 16/17 sign-magnitude bytes, exact `i128::MIN` / `u128` magnitude handling), preserve bounded `shift <= 64` / `exp <= 1000`, and update the 9-byte boundary test to 17-byte `i128` bounds |
| **P3-3** | `src/sync/device.rs`, `src/sync/transfer.rs` | `detect_device_info_with_override` matches `system/`/`.system/` without `documents/`, which causes `sync_to_device` to fail with `DeviceNotFound`; `total_gb <= 0.05` filters <~52 MB test images | Auto-create `documents/` inside `sync_to_device` only when `system/` or `.system/` exists on `device_root` (preserving `DeviceNotFound` on bare directories); tighten `total_gb <= 0.05` to `!total_gb.is_finite() || total_gb <= 0.001` with rationale comment |
| **P3-4** | `src/storage.rs`, `src/sdr_fs.rs`, `src/sync/catalog.rs` | `deploy_sdr_inner` skips stale `.kll` purging on `is_mtp_path(sdr_dir)` (`mtp://`/`gio://`/GVFS) when `kll_bytes.is_none()` | Move `GioEntryKind` and `parse_gio_list_line` to Level-0 `src/storage.rs`; add `purge_stale_kll_gio` in `src/sdr_fs.rs` (lock-aware via `lock_mtp`) and route GVFS paths through `purge_stale_kll_non_symlink` without introducing `sdr_fs -> sync` coupling |
| **P3-5** | `src/ui/app/actions.rs`, `src/ui/state.rs` | `device_refresh_in_flight`/`eject_in_progress` lack RAII `Drop` guards; `handle_incoming_path` ignores empty drops silently; duplicate `canonical_path` items stay stuck in `InQueue`; `spawn_file_manager` passes `\\?\` paths on Windows | Add `DeviceRefreshGuard` & `EjectGuard`; surface `status_message` on empty `handle_incoming_path`; update all duplicate canonical `folder_items` across enqueue/start/progress/outcome; strip `\\?\` prefix via `crate::state::strip_windows_extended_prefix` after `symlink_metadata(&canon)` in `spawn_file_manager` |
| **P3-6** | `src/enhancements/word_wise.rs` | `WordWiseBuilder::normalize_lang` does not allowlist ASCII-alphanumeric tags; `get_kll_filename` passes unsanitized `asin` | Restrict `normalize_lang` primary tag to `1..=16` ASCII-alphanumeric bytes (defaulting invalid input to `"en"`); sanitize `asin` in `get_kll_filename` via `crate::storage::sanitize_asin` |
| **P3-7** | `.github/workflows/release.yml`, `src/packager/metadata.rs`, `src/ui/app/converter.rs`, `src/ui/app/actions.rs`, `src/storage.rs`, `src/packager/mod.rs`, `src/epub/mod.rs`, `src/sync/mod.rs` | `release.yml` omits `kfx-studio` sanity/archive verification; `$538 max_id` overshoots by `+2`; dead `p_class`/`process_epub_file`/redundant `#[allow(dead_code)]`; over-exposed internal `pub mod` submodules | Add `kfx-studio` staging/archive checks in `release.yml`; compute exact `max_id = max_sym.max(max_eid) as i64`; remove dead code & redundant `#[allow(dead_code)]` in `storage.rs`; narrow purely internal `packager`/`epub`/`sync` submodules to `pub(crate) mod` while keeping public facades and `tests/*.rs` compatibility intact |
| **P3-8** | `src/epub/xhtml/parser.rs`, `docs/YELLOWJACKET.md` | Residual P2 Phase 3 polish: 3 `<ruby>` flush gaps before span flushes (`ul`/`ol`, overflow `li`, table cell non-inline, `img`/`image`) and 2 stale phrases in `YELLOWJACKET.md` | Call `self.flush_open_ruby(...)` before span flushes at all 4 parser sites; update `YELLOWJACKET.md` L102 (`350 PIDs`) and L253 (symbolic `$ion_symbol_table` entry) |

### Dependency Direction Check
- **Level 0** ([`src/storage.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs), [`src/util.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/util.rs), [`src/symbols.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/symbols.rs)): Zero upward imports. Moving `GioEntryKind` and `parse_gio_list_line` from `sync::catalog` to `storage.rs` eliminates duplication and keeps `sdr_fs` below `sync` and `enhancements`.
- **Level 1** ([`src/sdr_fs.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs), [`src/container.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs), [`src/ion.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs)): `sdr_fs.rs` depends only on `crate::storage` and `std`; no dependency on `sync` or `enhancements`.
- **Level 2** ([`src/packager/`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/mod.rs), [`src/epub/`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs), [`src/sync/`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/mod.rs), [`src/enhancements/`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/mod.rs)): Narrowing internal submodules to `pub(crate) mod` preserves every public facade in [`src/lib.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/lib.rs), `kfx_converter::enhancements::dictionary`, `kfx_converter::ion`, `kfx_converter::symbols`, and `kfx_converter::sync::KindleDeviceInfo`.

---

## P3-1: Enforce `ContainerInfo` Trailing Non-NOP Validation & Reject Inverted Offsets

### Location & Current Behavior
- **File:** [`src/container.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L125-L274) (`KfxContainer::open`)
- **Defect 1 (L143-L146):** After `reader.decode_value()`, `KfxContainer::open` never calls `reader.skip_nop_pads_to_end()` or checks `reader.is_empty()`. By contrast, `KfxContainer::read_chunk` ([`src/container.rs:383-397`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L383-L397)) enforces both, rejecting trailing non-NOP garbage in `ENTY` headers.
- **Defect 2 (L264-L273):** When `explicit_index_tab_len` (`$414`) is `None` and `(info_offset as u64) < index_tab_offset` (e.g., `ContainerInfo` placed before `$413 bcIndexTabOffset` without `$414`, or `info_length == 0` with `info_offset < 18`), `index_tab_len` silently evaluates to `0` (`chunk_count = 0`) instead of surfacing `ContainerError::CorruptedHeader`.

### Required Design

1. **Validate trailing bytes in `ContainerInfo` ([`src/container.rs:143-147`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L143-L147)):**
   Immediately after decoding `ci_val` (using `IonReader::new(&ci_bytes)` — or `IonReader::with_max_nodes(&ci_bytes, 1024)` to match `read_chunk`), skip trailing Ion NOP pads and reject any remaining non-NOP bytes:
   ```rust
   let mut reader = crate::ion::IonReader::with_max_nodes(&ci_bytes, 1024);
   let ci_val = reader.decode_value().map_err(|e| {
       ContainerError::CorruptedHeader(format!("Malformed ContainerInfo Ion: {}", e))
   })?;
   reader.skip_nop_pads_to_end().map_err(|e| {
       ContainerError::CorruptedHeader(format!(
           "Malformed ContainerInfo Ion trailing bytes: {}",
           e
       ))
   })?;
   if !reader.is_empty() {
       return Err(ContainerError::CorruptedHeader(
           "Trailing non-NOP bytes in ContainerInfo".into(),
       ));
   }
   ```
   *Compatibility note:* `KfxContainer::write_to_with_symbols` ([`src/container.rs:557-561`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L557-L561)) writes a single Ion BVM + Struct into `ci_bytes` (`info_length = ci_bytes.len()`), and places the `b"[]"` kfxgen trailer *after* `info_offset + info_length`, so valid containers never have trailing non-NOP bytes inside `ci_bytes`. Valid Ion NOP padding (`0x00..=0x0E`) inside `ContainerInfo` continues to be accepted.

2. **Reject inverted `info_offset < index_tab_offset` when `$414` is absent ([`src/container.rs:264-273`](file:///home/drew/github/hwanjongyu/kfx_converter/src/container.rs#L264-L273)):**
   Replace the silent `else { 0 }` branch with an explicit `ContainerError::CorruptedHeader`:
   ```rust
   let index_tab_len = match explicit_index_tab_len {
       Some(len) => len,
       None => {
           let info_off_u64 = u64::from(info_offset);
           if info_off_u64 < index_tab_offset {
               return Err(ContainerError::CorruptedHeader(format!(
                   "ContainerInfo offset ({}) precedes index_tab_offset ({}) without explicit bcIndexTabLength",
                   info_offset, index_tab_offset
               )));
           }
           usize::try_from(info_off_u64 - index_tab_offset).map_err(|_| {
               ContainerError::CorruptedHeader(
                   "Implicit bcIndexTabLength exceeds usize::MAX".into(),
               )
           })?
       }
   };
   ```
   *Why `usize::try_from`:* Avoids silent truncation on 32-bit targets and explicitly validates `info_offset < 18` even when `info_length == 0` (since `index_tab_offset` defaults to `18`).

### Edge Cases & Tests
- Add unit tests in `src/container.rs` (`mod tests`):
  1. `ContainerInfo` with trailing non-NOP byte (e.g., `0x20`) -> `Err(ContainerError::CorruptedHeader(msg))` containing `"Trailing non-NOP bytes in ContainerInfo"`.
  2. `ContainerInfo` with trailing valid NOP pad (`0x00` or `0x02 0x00 0x00`) -> `Ok(...)`.
  3. `ContainerInfo` with `$413 bcIndexTabOffset` > `info_offset` and no `$414 bcIndexTabLength` (and `info_length == 0` with `info_offset < 18`) -> `Err(ContainerError::CorruptedHeader(_))`.

---

## P3-2: Widen `IonReader` Decimal Mantissa Decoding to `i128`

### Location & Current Behavior
- **File:** [`src/ion.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1001-L1084) (`IonReader::decode_value_bounded`, `0x5` Decimal arm)
- **Related Tests:**
  - [`src/ion.rs:1736-1759`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1736-L1759) (`test_ion_integer_and_decimal_overflow_no_clamping`)
  - [`src/ion.rs:1762-1816`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1762-L1816) (`test_ion_decimal_i64_min_roundtrip_and_9byte_bounds`)
  - [`src/ion.rs:1919-1973`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1919-L1973) (`test_write_decimal_high_precision_and_large_exponents_roundtrip`)
- **Defect:** `IonWriter::write_decimal` uses `parse_decimal_wide` ([`src/ion.rs:203-272`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L203-L272)), which encodes arbitrary-precision big-endian sign-magnitude coefficients (e.g., 128-bit `12345678901234567890123456789.012345` in `test_write_decimal_high_precision_and_large_exponents_roundtrip`), whereas `IonReader::decode_value_bounded` (`0x5`) rejects any mantissa exceeding 9 bytes / `i64` (`L1015-L1045`).

### Required Design

1. **Widen `0x5` Decimal mantissa decoding to `i128` (`u128` magnitude + sign) in [`src/ion.rs:1014-1082`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1014-L1082):**
   - In Ion 1.0 sign-magnitude integer encoding:
     - 16 bytes carry 1 sign bit (`0x80` of byte 0) + 127 magnitude bits, representing magnitudes up to $2^{127} - 1 = \text{i128::MAX}$.
     - 17 bytes are valid **only** when `(mantissa_bytes[0] & 0x7F) == 0`, giving 128 magnitude bits (`u128`), where:
       - Positive (`is_neg == false`): `mag <= i128::MAX as u128` (rejecting $+2^{127}$).
       - Negative (`is_neg == true`): `mag <= (i128::MAX as u128) + 1` (permitting exact `i128::MIN` = $-2^{127}$, rejecting $-(2^{127} + 1)$).
   - Implementation:
     ```rust
     let mantissa_bytes = &self.buf[cur..payload_end];
     if mantissa_bytes.len() > 17
         || (mantissa_bytes.len() == 17 && (mantissa_bytes[0] & 0x7F) != 0)
     {
         return Err(IonError::MalformedIon(
             "Mantissa length exceeds 128-bit signed integer range".into(),
         ));
     }
     let mut is_neg = false;
     let mut mag: u128 = 0;
     if !mantissa_bytes.is_empty() {
         is_neg = (mantissa_bytes[0] & 0x80) != 0;
         mag = u128::from(mantissa_bytes[0] & 0x7F);
         for &b in &mantissa_bytes[1..] {
             mag = (mag << 8) | u128::from(b);
         }
         if is_neg {
             if mag > (i128::MAX as u128) + 1 {
                 return Err(IonError::MalformedIon("Mantissa underflow".into()));
             }
         } else if mag > i128::MAX as u128 {
             return Err(IonError::MalformedIon("Mantissa overflow".into()));
         }
     }
     let sign = if is_neg && mag > 0 { "-" } else { "" };
     self.offset = payload_end;
     if exp == 0 {
         IonValue::Decimal(format!("{}{}.0", sign, mag))
     } else if exp < 0 {
         let neg_exp = exp.checked_neg().ok_or_else(|| {
             IonError::MalformedIon("Decimal exponent negation overflow".into())
         })?;
         let shift = usize::try_from(neg_exp).map_err(|_| {
             IonError::MalformedIon("Decimal shift exceeds usize::MAX".into())
         })?;
         if shift > 64 {
             return Err(IonError::MalformedIon(
                 "Decimal shift exceeds bound".into(),
             ));
         }
         let m_str = mag.to_string();
         if m_str.len() <= shift {
             let zeros = "0".repeat(shift - m_str.len());
             IonValue::Decimal(format!("{}0.{}{}", sign, zeros, m_str))
         } else {
             let split_pos = m_str.len() - shift;
             IonValue::Decimal(format!(
                 "{}{}.{}",
                 sign,
                 &m_str[..split_pos],
                 &m_str[split_pos..]
             ))
         }
     } else {
         if exp > 1000 {
             return Err(IonError::MalformedIon(
                 "Decimal positive exponent exceeds bound".into(),
             ));
         }
         IonValue::Decimal(format!("{}{}e{}", sign, mag, exp))
     }
     ```
   - **Design invariants preserved:**
     - `is_neg && mag == 0` (Ion `-0d0`) yields `sign = ""` and formats identically to the prior `mantissa == 0i64` behavior (`"0.0"` / `"0e..."`).
     - `shift > 64` and `exp > 1000` bounds remain enforced to prevent OOM string allocations (`"0".repeat(shift)`).
     - `0x2` PosInt / `0x3` NegInt (`IonValue::Int(i64)`) and `parse_decimal_exact` (`(i64, i8)`) remain `i64` so `test_ion_integer_and_decimal_overflow_no_clamping` (`L1736-L1759`) is 100% untouched.

2. **Test reconciliation ([`src/ion.rs:1762-1816`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1762-L1816) & [`L1919-L1973`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ion.rs#L1919-L1973)):**
   - **Important:** `test_ion_decimal_i64_min_roundtrip_and_9byte_bounds` (`L1781-L1816`) currently asserts that 9-byte `+2^63`, `-(2^63 + 1)`, `[0x81, 0..0]`, and 10-byte `[0x80, ..., 0x01]` return `Err(IonError::MalformedIon(_))` because `IonReader` previously capped decimals at `i64`. Under `i128` widening, those 65–73 bit payloads are valid `i128` decimals (`"9223372036854775808.0"`, `"-9223372036854775809.0"`, `"-18446744073709551616.0"`, `"-4722366482869645213697.0"`).
   - Update `test_ion_decimal_i64_min_roundtrip_and_9byte_bounds` (while keeping its symbol name or testing both `i64::MIN` and `i128::MIN` inside it + adding a dedicated `i128` test) so that:
     - `i64::MIN` (`"-9223372036854775808.0"`, `"-922337203685477580.8"`) AND `i128::MIN` (`"-170141183460469231731687303715884105728.0"`, `"-17014118346046923173168730371588410572.8"`) roundtrip cleanly.
     - The four legacy 9/10-byte vectors (`pos_2_63`, `neg_2_63_plus_1`, `nonzero_lead_9b`, `mantissa_10b`) now assert exact `Ok(IonValue::Decimal(...))` decoding.
     - Crafted 17-byte `+2^127` (`[0x00, 0x80, 0..0]`), 17-byte `-(2^127 + 1)` (`[0x80, 0x80, 0..1]`), 17-byte non-zero leading byte (`[0x81, 0..0]`), and 18-byte mantissa (`[0x80, 0x80, 0..1]`) assert `Err(IonError::MalformedIon(_))`.
   - In `test_write_decimal_high_precision_and_large_exponents_roundtrip` (`L1937-L1958`), also assert `IonReader::new(bytes_hp).decode_value().unwrap() == IonValue::Decimal(high_prec.to_string())` to verify full roundtrip of >64-bit decimals!

---

## P3-3: Reconcile Kindle `documents/` Creation vs Detection & Storage Threshold

### Location & Current Behavior
- **Files:**
  - [`src/sync/device.rs:1278-1308`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1278-L1308) (`detect_device_info_with_override`)
  - [`src/sync/transfer.rs:120-189`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L120-L189) (`sync_to_device`)
  - [`tests/sync_sanitize_tests.rs:140-162`](file:///home/drew/github/hwanjongyu/kfx_converter/tests/sync_sanitize_tests.rs#L140-L162) (`test_sync_to_device_missing_documents_dir_returns_error`)
- **Defect 1:** `detect_device_info_with_override` (`device.rs:1285`) accepts a UMS mount if `doc_path.is_dir() || cand.join("system").is_dir() || cand.join(".system").is_dir()`, returning `KindleDeviceInfo { documents_dir: cand.join("documents"), ... }`. However, when a freshly reset/formatted Kindle has `system/` or `.system/` without `documents/` yet, `sync_to_device` (`transfer.rs:123-137`) unconditionally returns `Err(SyncError::DeviceNotFound(docs_dir))`.
- **Defect 2:** `device.rs:1287` skips any volume with `total_gb <= 0.05` (~53.7 MB), unnecessarily dropping small loopback FAT32 test mounts (e.g., 16–32 MB images).

### Decision & Trade-Off Analysis
- **Choice:** Auto-create `documents/` inside `sync_to_device` **only** when `docs_dir` is `NotFound` **and** `device_root` already contains a verified non-symlink `system` or `.system` directory (Option A), rather than rejecting `system/`/`.system/` roots in `detect_device_info_with_override` (Option B).
- **Why Option A:**
  1. Preserves `test_sync_to_device_missing_documents_dir_returns_error` (`tests/sync_sanitize_tests.rs:140-162`), because a bare directory without `documents/`, `system/`, or `.system/` still returns `Err(SyncError::DeviceNotFound(docs_dir))`.
  2. Preserves `test_detect_device_info_env_var_override` (`device.rs:1601-1608`) and freshly formatted Kindle UX (a Kindle with `.system/` or `system/` shows as connected and succeeds on first sync).
  3. Never creates `documents/` on arbitrary host directories passed as `device_root`.

### Required Design

1. **Auto-create `documents/` on verified Kindle roots in [`src/sync/transfer.rs:120-147`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/transfer.rs#L120-L147):**
   - Helper closure/function `has_verified_kindle_system_dir(device_root: &Path) -> bool`:
     - If `is_gio_uri(device_root)`: checks `join_path_or_gio_uri(device_root, "system")` or `".system"` via `run_gio_info_with_timeout(&p, Duration::from_secs(10)).is_ok()`.
     - Else: checks `std::fs::symlink_metadata(device_root.join(name)).is_ok_and(|m| !m.file_type().is_symlink() && m.file_type().is_dir())` for `name` in `["system", ".system"]`.
   - In `sync_to_device`:
     - **GIO URI branch (`if is_gio_uri(&docs_dir)`):**
       If `run_gio_info_with_timeout(&docs_dir, Duration::from_secs(15))` returns `Err(e)` with `e.kind() == io::ErrorKind::NotFound`:
       - If `has_verified_kindle_system_dir(device_root)`, call `crate::storage::run_gio_mkdir_with_timeout(&docs_dir, Duration::from_secs(15)).map_err(|e| SyncError::GioFailed(e.to_string()))?`.
       - Else return `Err(SyncError::DeviceNotFound(docs_dir))`.
     - **Local / GVFS branch (`else`):**
       When `std::fs::symlink_metadata(&docs_dir)` returns `Err(e)` with `e.kind() == io::ErrorKind::NotFound`:
       - If `has_verified_kindle_system_dir(device_root)`:
         - Call `crate::storage::ensure_dir_exists_safe(&docs_dir)` (Wait: use `ensure_non_symlink_dir(&docs_dir)` when `!is_mtp_path(&docs_dir)` and `ensure_dir_exists_safe(&docs_dir)` when `is_mtp_path(&docs_dir)` so local UMS never falls back to `gio` and rejects symlinked ancestors!). Map `PermissionDenied` -> `SyncError::SecurityViolation(e.to_string())`, read-only FS -> `SyncError::SecurityViolation(...)`, other IO -> `SyncError::Io(e)`.
       - Else return `Err(SyncError::DeviceNotFound(docs_dir))`.
     - Then proceed to the existing symlink/directory check and read-only pre-flight probe.

2. **Adjust & document the capacity floor in [`src/sync/device.rs:1286-1290`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/device.rs#L1286-L1290):**
   - Note that `is_mounted_kindle_root(&cand)` at `L1280` already filters unmounted local directories (`test_unmounted_local_kindle_dir_not_detected_as_device` tests `is_mounted_kindle_root` directly).
   - Replace `if total_gb <= 0.05` with:
     ```rust
     // Filter 0-block / ejected virtual mounts (< ~1 MiB) while permitting small loopback test images.
     if !total_gb.is_finite() || total_gb <= 0.001 {
         continue;
     }
     ```
   - Add tests in `src/sync/transfer.rs` / `tests/sync_sanitize_tests.rs`:
     1. Root with `system/` (no `documents/`) -> `sync_to_device` auto-creates `documents/` and succeeds.
     2. Root with symlinked `system -> /tmp/outside` (no `documents/`) -> `sync_to_device` does NOT auto-create `documents/` and returns `Err(SyncError::DeviceNotFound(_))`.
     3. Bare root (no `documents/`, no `system/`, no `.system/`) -> `test_sync_to_device_missing_documents_dir_returns_error` remains green.

---

## P3-4: Harmonize Direct MTP / GIO `.kll` Purging in `sdr_fs.rs` Without `sdr_fs -> sync` Coupling

### Location & Current Behavior
- **Files:**
  - [`src/storage.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs)
  - [`src/sdr_fs.rs:240-274`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs#L240-L274) (`deploy_sdr_inner`)
  - [`src/sync/catalog.rs:38-63, 721-784`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L38-L63) (`GioEntryKind`, `parse_gio_list_line`, `clean_stale_sdr_files_unlocked`)
- **Defect:** `deploy_sdr_inner` (`src/sdr_fs.rs:253`) skips `.kll` purging whenever `is_mtp_path(sdr_dir)` is true (`if kll_bytes.is_none() && !is_mtp_path(sdr_dir)`). Direct callers of `SdrDeployer::deploy` on `mtp://`/`gio://` URIs or GVFS MTP mounts with `kll_bytes: None` therefore leave stale `.kll` files behind.

### Required Design

1. **Relocate `GioEntryKind` and `parse_gio_list_line` to Level-0 [`src/storage.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs):**
   - Move `pub(crate) enum GioEntryKind { Directory, Regular, Other }` and `pub(crate) fn parse_gio_list_line(line: &str) -> Option<(String, u64, GioEntryKind)>` from [`src/sync/catalog.rs:38-63`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/catalog.rs#L38-L63) into `src/storage.rs`.
   - Import `crate::storage::{GioEntryKind, parse_gio_list_line}` in `src/sync/catalog.rs` (keeping `catalog.rs` unit tests for `parse_gio_list_line` green via the import).

2. **Add `purge_stale_kll_gio` and update `deploy_sdr_inner` in [`src/sdr_fs.rs:201-274`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sdr_fs.rs#L201-L274):**
   - Add `fn purge_stale_kll_gio(sdr_dir: &Path, lock_mtp: bool) -> io::Result<()>`:
     ```rust
     fn purge_stale_kll_gio(sdr_dir: &Path, lock_mtp: bool) -> io::Result<()> {
         let sdr_str = sdr_dir.to_str().ok_or_else(|| {
             io::Error::new(
                 io::ErrorKind::InvalidInput,
                 format!("GIO URI {:?} is not valid UTF-8", sdr_dir),
             )
         })?;
         validate_gio_uri_prefix(sdr_str.trim_end_matches('/'), true)?;

         let _guard = if lock_mtp {
             Some(DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner()))
         } else {
             None
         };

         let listing = match run_gio_list_long_with_timeout(sdr_dir, Duration::from_secs(10)) {
             Ok(out) => out,
             Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
             Err(e) => return Err(e),
         };

         for line in listing.lines() {
             let Some((entry_name, _, kind)) = parse_gio_list_line(line) else {
                 continue;
             };
             if kind != GioEntryKind::Regular || !entry_name.to_ascii_lowercase().ends_with(".kll") {
                 continue;
             }
             let Ok(child_uri) = join_path_or_gio_uri(sdr_dir, &entry_name) else {
                 continue;
             };
             match run_gio_remove_with_timeout(&child_uri, Duration::from_secs(15)) {
                 Ok(()) => {}
                 Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                 Err(e) => return Err(e),
             }
         }
         Ok(())
     }
     ```
   - *Deadlock safety:* Notice `lock_mtp` mirrors `write_bytes_with_mtp(..., lock_mtp)` (`L270`) — `deploy_sdr` passes `lock_mtp = true` while `deploy_sdr_unlocked` (called by `sync_to_device` under `DEVICE_SYNC_LOCK`) passes `lock_mtp = false`, avoiding recursive mutex deadlock.
   - Update `deploy_sdr_inner` (`L253-L255`):
     ```rust
     if kll_bytes.is_none() {
         if is_gio_uri(sdr_dir) {
             purge_stale_kll_gio(sdr_dir, lock_mtp)?;
         } else if is_mtp_path(sdr_dir) {
             let _guard = if lock_mtp {
                 Some(DEVICE_SYNC_LOCK.lock().unwrap_or_else(|e| e.into_inner()))
             } else {
                 None
             };
             purge_stale_kll_non_symlink(sdr_dir)?;
         } else {
             purge_stale_kll_non_symlink(sdr_dir)?;
         }
     }
     ```
   - *Note:* `validate_gio_uri_prefix`, `is_gio_uri`, `run_gio_list_long_with_timeout`, `run_gio_remove_with_timeout`, `DEVICE_SYNC_LOCK`, `GioEntryKind`, `parse_gio_list_line` all live in `crate::storage`, so `sdr_fs.rs` stays strictly Level 1 with zero dependency on `sync`.

---

## P3-5: GPUI Desktop Guards, Empty-Drop Feedback, Duplicate Queue Cleanup, & Windows Extended Prefix

### Location & Current Behavior
- **Files:**
  - [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L247-L277) (`DeleteGuard`), [`L358-L426`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L358-L426) (`spawn_file_manager`), [`L511-L645`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L511-L645), [`L796-L891`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L796-L891) (`refresh_device_internal`, `eject_device`), [`L1630-L1641`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1630-L1641), [`L1766-L1782`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1766-L1782), [`L1807-L2002`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1807-L2002)
  - [`src/ui/state.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L148-L157) (`strip_windows_extended_prefix`), [`L675-L720`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L675-L720) (`apply_conversion_outcome_to_state`)

### Required Design

1. **Add RAII `DeviceRefreshGuard` and `EjectGuard` ([`src/ui/app/actions.rs:247-277`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L247-L277)):**
   - **`DeviceRefreshGuard`**:
     - Holds `entity: WeakEntity<KindleStudio>`, `cx: AsyncApp`, `generation: u64`, `armed: bool`.
     - `disarm(&mut self)` sets `self.armed = false`.
     - `Drop`: when `self.armed` is true, updates `entity`:
       ```rust
       if this.active_refresh_generation == Some(self.generation) {
           this.active_refresh_generation = None;
           this.device_refresh_in_flight = false;
           cx.notify();
       }
       ```
       *(Guarding on `active_refresh_generation == Some(self.generation)` prevents a cancelled/older refresh from clearing flags owned by a newer refresh or an in-progress eject.)*
     - Constructed in `refresh_device_internal` immediately before `background_executor().spawn(...)` and disarmed inside `this.update(cx, ...)` right before clearing `active_refresh_generation` / `device_refresh_in_flight`.
   - **`EjectGuard`**:
     - Holds `entity: WeakEntity<KindleStudio>`, `cx: AsyncApp`, `armed: bool`.
     - `disarm(&mut self)` sets `self.armed = false`.
     - `Drop`: when `self.armed` is true, updates `entity`:
       ```rust
       this.eject_in_progress = false;
       this.device_refresh_generation = this.device_refresh_generation.wrapping_add(1);
       cx.notify();
       ```
     - Constructed in `eject_device` immediately before `background_executor().spawn(...)` and disarmed inside `this.update(cx, ...)` right before `this.eject_in_progress = false`.

2. **Surface informational `status_message` on empty `handle_incoming_path` ([`src/ui/app/actions.rs:1807-1837`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1807-L1837)):**
   - Add a testable state helper `pub(super) fn apply_empty_incoming_path_feedback(&mut self, incoming: &Path) -> bool`:
     - Only overwrite `status_message` when no drop jobs are already queued/running (`self.drop_active_workers == 0 && self.drop_queue_is_empty() && !self.is_batch_active()`), so a mixed multi-file drop `[book.epub, cover.jpg]` does not clobber active conversion/duplicate feedback if the non-EPUB task finishes second.
     - Determine message from `std::fs::symlink_metadata(incoming)` and filename (`incoming.file_name().and_then(|n| n.to_str()).unwrap_or("item")`):
       - Symlink: `format!("Skipped symlinked path '{}'.", label)`
       - Directory: `format!("No EPUB files found in folder '{}'.", label)`
       - Non-EPUB file / missing: `format!("Skipped '{}': only .epub files or folders containing .epub files are supported.", label)`
     - Set `self.status_message = Some((msg, false));` and return `true`.
   - In `handle_incoming_path`: when `discovered.is_empty()`, call `this.update(cx, |this, cx| { if this.apply_empty_incoming_path_feedback(&incoming) { cx.notify(); } }).ok();` instead of returning silently.

3. **Update ALL duplicate canonical path entries in `folder_items` ([`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs) & [`src/ui/state.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs)):**
   - In [`src/ui/app/actions.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs), add a helper `fn matching_folder_item_indices(&self, path: &Path, canonical_hint: Option<&Path>) -> Vec<usize>`:
     - Collects every index `idx` in `self.folder_state.items` where `item.path == path || canonical_hint.is_some_and(|norm| !norm.as_os_str().is_empty() && item.canonical_path == norm)`.
     - Keep `find_folder_item_index` (or delegate to `.first().copied()`) for reading single metadata hints (`effective_folder_path`, `size_opt`).
   - Update all mutation sites in `src/ui/app/actions.rs`:
     - `try_prepare_single_convert` (`L1766-L1777`): reject if `self.active_conversion_paths.contains(&norm)` OR **any** index in `self.matching_folder_item_indices(path, Some(&norm))` is `InQueue | Processing { .. }`.
     - `enqueue_drop_jobs_state` (`L1864-L1867`): iterate over `self.matching_folder_item_indices(&path, Some(&norm))` and set `LocalEpubStatus::InQueue` on all matching entries.
     - `mark_drop_job_started_state` (`L1994-L2001`): iterate over `self.matching_folder_item_indices(path, norm_opt)` and set `LocalEpubStatus::Processing { stage: "Starting...".into(), progress: 5 }` on all matching entries.
     - Batch worker start (`L1630-L1641`): look up `norm_opt = this.active_canonical_by_raw.get(&path_buf).cloned()` and update **all** matching indices in `this.matching_folder_item_indices(&path_buf, norm_opt.as_deref())` to `LocalEpubStatus::Processing { ... }`.
     - `apply_conversion_progress` (`L565-L588`): iterate over `self.matching_folder_item_indices(target_path, norm_opt)` and update every matching item in `InQueue | Processing { .. }` (marking dirty once if any changed).
   - Update `apply_conversion_outcome_to_state` in [`src/ui/state.rs:675-720`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L675-L720) **without breaking its existing signature**:
     - Resolve `let target_canon: Option<PathBuf> = (!target_path.as_os_str().is_empty()).then(|| folder_items.iter().find(|i| i.path == target_path).map(|i| i.canonical_path.clone())).flatten().filter(|c| !c.as_os_str().is_empty());`
     - Define predicate `let matches_target = |item: &LocalEpubItem| item.path == target_path || target_canon.as_ref().is_some_and(|c| item.canonical_path == *c);`
     - In `Finished`, `Failed`, and `Cancelled`, iterate `for item in folder_items.iter_mut().filter(|i| matches_target(i))` so **all** duplicate canonical path items transition cleanly to `OnDevice` / `ConvertedLocal` / `Error` / `Unconverted` (none remain stranded in `InQueue` or `Processing`).
     - *(Note: in `apply_conversion_outcome` at `actions.rs:614-615`, `effective_folder_path` already resolves the first matching `folder_state.items` entry via `Some(&norm)`, so even if the job ran from a symlink not listed in `folder_items`, `effective_folder_path` hits the first matching `folder_items` entry, and `target_canon` then propagates the update to every duplicate `canonical_path` sibling.)*

4. **Strip Windows `\\?\` extended prefix in `spawn_file_manager` ([`src/ui/state.rs:147-157`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/state.rs#L147-L157) & [`src/ui/app/actions.rs:398-400`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L398-L400)):**
   - Change `strip_windows_extended_prefix` in `src/ui/state.rs:148` from `fn` to `pub(crate) fn` (keeping `#[cfg(any(windows, test))]`).
   - In `spawn_file_manager` (`actions.rs:398-399`), **strictly after** `let canon_meta = std::fs::symlink_metadata(&canon)...` succeeds and confirms `!is_symlink() && is_dir()`:
     ```rust
     #[cfg(windows)]
     let launch_dir = crate::state::strip_windows_extended_prefix(canon);
     #[cfg(not(windows))]
     let launch_dir = canon;
     let mut cmd = build_file_manager_command(&launch_dir)?;
     ```
     Update the `cmd.spawn()` error message at `L416` to reference `launch_dir.display()`.

---

## P3-6: Allowlist BCP-47 Primary Tags & Sanitize ASIN in `WordWiseBuilder`

### Location & Current Behavior
- **File:** [`src/enhancements/word_wise.rs:167-210`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L167-L210)
- **Defect:** `normalize_lang` only trims, lowercases, and splits on `['-', '_']`, allowing `/`, `\`, `..`, `\0`, or non-ASCII bytes to pass into `target_language` / `source_language` / `get_kll_filename`. `get_kll_filename` interpolates `asin` raw without path-character sanitization.

### Required Design

1. **Allowlist primary language tag in `WordWiseBuilder::normalize_lang` ([`src/enhancements/word_wise.rs:167-175`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L167-L175)):**
   ```rust
   fn normalize_lang(lang: &str) -> String {
       let primary = lang.trim().split(['-', '_']).next().unwrap_or("");
       if !primary.is_empty()
           && primary.len() <= 16
           && primary.bytes().all(|b| b.is_ascii_alphanumeric())
       {
           primary.to_ascii_lowercase()
       } else {
           "en".to_string()
       }
   }
   ```
   - Rejects `""`, `"   "`, `"../../etc/en-US"`, `"en/evil"`, `"en\\evil"`, `"en\0"`, `"日本語"`, and oversized tokens `> 16` bytes, defaulting cleanly to `"en"`.
   - Preserves valid BCP-47 / Kindle primary tags (`"en"`, `"en-US"`, `"en_GB"`, `"ja"`, `"fil"`, `"es-419"` -> `"en"`, `"ja"`, `"fil"`, `"es"`).

2. **Sanitize `asin` in `WordWiseBuilder::get_kll_filename` ([`src/enhancements/word_wise.rs:204-210`](file:///home/drew/github/hwanjongyu/kfx_converter/src/enhancements/word_wise.rs#L204-L210)):**
   ```rust
   pub fn get_kll_filename(asin: &str, target_language: &str) -> String {
       format!(
           "LanguageLayer.{}.{}.kll",
           Self::normalize_lang(target_language),
           crate::storage::sanitize_asin(asin)
       )
   }
   ```
   - Add unit tests in `src/enhancements/word_wise_tests.rs` verifying traversal/NUL/non-ASCII inputs in both `target_language` and `asin` produce safe `LanguageLayer.<lang>.<asin>.kll` filenames.

---

## P3-7: Release Workflow `kfx-studio` Verification, `$538 max_id` Fix, Dead-Code Cleanup & Module Visibility Narrowing

### 1. `.github/workflows/release.yml` (`L139-L195`) — `kfx-studio` Staging & Sanity Verification
- **Important:** `kfx-studio` is a GPUI desktop GUI binary that requires an active display server (X11/Wayland/AppKit) if executed headless on Linux/macOS runners, so verification MUST NOT launch `kfx-studio` directly!
- **Unix (`if: runner.os != 'Windows'`, after `kfx-conv` smoke test / in `Package release archive (Unix)`):**
  - Before archiving: verify `"target/${{ matrix.target }}/release/kfx-studio"` exists, is non-empty, and has executable permissions (`test -f ... && test -s ... && test -x ...`).
  - After creating `${STAGE_DIR}.tar.gz`: verify archive member listing via `tar -tzf "${STAGE_DIR}.tar.gz"` explicitly contains both `^${STAGE_DIR}/kfx-conv$` and `^${STAGE_DIR}/kfx-studio$`.
- **Windows (`if: runner.os == 'Windows'`, in `Smoke-test` / `Package release archive (Windows)`):**
  - Before archiving: verify `"target\${{ matrix.target }}\release\kfx-studio.exe"` exists, has `(Get-Item ...).Length -gt 0`, and begins with the PE `"MZ"` signature (`0x4D, 0x5A`).
  - After `Compress-Archive`: inspect `"$stageDir.zip"` using `[System.IO.Compression.ZipFile]::OpenRead("$PWD\$stageDir.zip")` to verify both `$stageDir/kfx-conv.exe` and `$stageDir/kfx-studio.exe` entries are present with `Length -gt 0`.

### 2. Fix `$538 max_id` Overshoot in [`src/packager/metadata.rs:657-658`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/metadata.rs#L657-L658)
- **Current code:**
  ```rust
  let max_sym = FIRST_LOCAL_SYMBOL_ID + symbols.names.len() as u32;
  let max_id = (max_sym.max(self.next_eid) + 1) as i64;
  ```
- **Bug:** Local symbols start at `FIRST_LOCAL_SYMBOL_ID` (`852`) so `symbols.names.len()` symbols occupy `852 .. 852 + len`, meaning the highest symbol ID is `851 + len` = `(FIRST_LOCAL_SYMBOL_ID + symbols.names.len() as u32).saturating_sub(1)` (matching [`src/symbols.rs:1864`](file:///home/drew/github/hwanjongyu/kfx_converter/src/symbols.rs#L1864): `AMAZON_YJ_SYMBOLS_MAX_ID as i64 + self.names.len() as i64`). Likewise, `self.alloc_eid()` post-increments `self.next_eid`, so the highest allocated entity ID is `self.next_eid.saturating_sub(1)`. Adding `+ 1` overshoots the true maximum ID by `2`.
- **Fix:**
  ```rust
  let max_sym = (FIRST_LOCAL_SYMBOL_ID + symbols.names.len() as u32).saturating_sub(1);
  let max_eid = self.next_eid.saturating_sub(1);
  let max_id = max_sym.max(max_eid) as i64;
  ```
- Add a unit test in `src/packager/tests/styles_and_metadata.rs` checking that `$538`'s `$8 max_id` equals the exact maximum allocated symbol/entity ID (no `+2` overshoot).

### 3. Dead-Code Remnants & Redundant `#[allow(dead_code)]` Cleanup
- Remove unused `p_class` remnant in [`src/ui/app/converter.rs:28-29`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/converter.rs#L28-L29):
  ```rust
  let p_class = if in_split { "p_4" } else { "p_6" };
  let _ = p_class;
  ```
- Remove unused `#[allow(dead_code)] pub fn process_epub_file` alias in [`src/ui/app/actions.rs:1839-1842`](file:///home/drew/github/hwanjongyu/kfx_converter/src/ui/app/actions.rs#L1839-L1842) (verified zero callers anywhere in `src/` or `tests/`).
- Clean up redundant `#[allow(dead_code)]` attributes in [`src/storage.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/storage.rs):
  - Inspected all 19 `#[allow(dead_code)]` annotations in `src/storage.rs` (`L22`, `L83`, `L275`, `L341`, `L358`, `L368`, `L388`, `L434`, `L452`, `L495`, `L510`, `L552`, `L562`, `L591`, `L786`, `L957`, `L981`, `L1484`, `L1609`): **every one** of these `pub(crate)` functions is unconditionally called in library code across `--lib --no-default-features`, `--features cli`, `--features gui`, Unix, and Windows (none are feature-gated or OS-gated at call sites).
  - Remove all 19 redundant `#[allow(dead_code)]` attributes in `src/storage.rs`, **preserving** `#[cfg_attr(all(not(unix), not(windows)), allow(clippy::permissions_set_readonly_false))]` on `set_readonly_non_symlink` (`L787-L790`).

### 4. Narrow Internal `pub mod` Submodules Without Breaking Public Facades or Integration Tests
- **Verified external consumers (`tests/*.rs`, `src/main.rs`, `src/ui/`):**
  - `tests/word_wise_quality_tests.rs` imports `kfx_converter::enhancements::dictionary::{...}` and `kfx_converter::ir::{...}` -> keep `enhancements`, `enhancements::dictionary`, `ir` `pub`.
  - `tests/container_boundary_tests.rs` imports `kfx_converter::ion::{...}` -> keep `ion` `pub`.
  - `tests/pipeline_tests.rs` imports `kfx_converter::symbols::LocalSymbols` -> keep `symbols` `pub`.
  - `src/ui/state.rs` & `src/ui/state_tests.rs` import `kfx_converter::sync::KindleDeviceInfo` -> keep `sync` and `sync::types` `pub`.
  - Zero external callers import `packager::{accumulator, locators, metadata, navigation, resources, storylines, types}`, `epub::{css_style, dropcap, ruby}`, or `sync::{catalog, transfer}` directly.
- **Exact visibility narrowing:**
  1. [`src/packager/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/packager/mod.rs#L6-L16): Change `accumulator`, `locators`, `metadata`, `navigation`, `resources`, `storylines`, `types` from `pub mod` to `pub(crate) mod` (retaining `pub use accumulator::*;` and `pub use types::*;` if needed for `packager::*` facade items, and keeping `core`, `error`, `styles`, `symbols` `pub mod`).
  2. [`src/epub/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/mod.rs#L17-L23): Change `css_style`, `dropcap`, `ruby` from `pub mod` to `pub(crate) mod` (keeping `archive`, `nav`, `opf`, `xhtml` `pub mod`).
  3. [`src/sync/mod.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/sync/mod.rs#L6-L10): Change `catalog` and `transfer` from `pub mod` to `pub(crate) mod` (keeping `device`, `sanitize`, `types` `pub mod`, and retaining `pub use catalog::*; pub use transfer::*;` + `KindleSync` facade).

---

## P3-8: Residual P2 Phase 3 Polish (`xhtml/parser.rs` & `YELLOWJACKET.md`)

### 1. Flush Open `<ruby>` Before Span Flushes in [`src/epub/xhtml/parser.rs`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs)
Add `self.flush_open_ruby(...)` prior to span flushes at all 4 remaining sites:
1. **`handle_start_list_tag` (`b"ul" | b"ol"`, [`src/epub/xhtml/parser.rs:2188-2207`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2188-L2207)):**
   Call `self.flush_open_ruby(false);` right after `self.flush_open_paragraph(); self.flush_open_heading();` and **before** `if self.in_li { self.flush_current_span(); ... }` so both bare `<ruby>...<ul>` and `<li><ruby>...<ul>` flush open ruby state cleanly.
2. **`handle_start_list_tag` (overflow `b"li"`, [`src/epub/xhtml/parser.rs:2233-2251`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L2233-L2251)):**
   Inside `if self.list_overflow_depth > 0`, call `self.flush_open_ruby(false);` immediately before `self.flush_current_span();` (mirroring `flush_open_list_item` when `list_overflow_depth == 0`).
3. **`handle_start_inside_cell_non_inline` ([`src/epub/xhtml/parser.rs:1900-1906`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1900-L1906)):**
   Inside `if matches!(local_bytes, ...)` and **before** `if let Some(top) = self.table_stack.last_mut()` (avoiding an overlapping `&mut self` borrow with `self.table_stack`), call `self.flush_open_ruby(true);`.
4. **`handle_void_img` for `b"img" | b"image"` ([`src/epub/xhtml/parser.rs:1123-1267`](file:///home/drew/github/hwanjongyu/kfx_converter/src/epub/xhtml/parser.rs#L1123-L1267)):**
   - Inside `if inside_cell && self.table_overflow_depth == 0`: call `self.flush_open_ruby(true);` **before** `if let Some(top) = self.table_stack.last_mut()`.
   - In the non-cell branch (`!inside_cell`), inside `if let Some(mut img_block) = self.parse_image_block(...)`: call `self.flush_open_ruby(false);` right before `if self.in_heading` (covering `in_heading`, `in_p || in_li`, and bare top-level `<ruby>...<img/>` before `self.flush_current_span()`).

Add regression tests in `src/epub/xhtml/tests.rs` covering unclosed `<ruby>` before `<ul>`, nested overflow `<li>`, `<td><p>`, and `<img/>` (inside and outside table cells).

### 2. Fix 2 Stale Phrases in [`docs/YELLOWJACKET.md`](file:///home/drew/github/hwanjongyu/kfx_converter/docs/YELLOWJACKET.md)
1. **Line 102:** Replace `<i>350 Chars / Amazon Location</i>` with `<i>350 PIDs / Amazon Location</i>`.
2. **Line 253:** Replace `(SID `890`, emitted iff links exist)` with `(symbolic `$ion_symbol_table` entry, emitted iff links exist)`.

---

## Verification Matrix (Post-Implementation)

1. `cargo fmt -- --check`
2. `cargo clippy --locked --no-default-features -- -D warnings` (verifies zero dead-code warnings in `storage.rs` without `cli`/`gui` features)
3. `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings`
4. `cargo doc --no-deps --locked --all-features` (verifies zero broken/private doc links after submodule visibility narrowing)
5. `cargo test --locked --all-features` (all unit + integration tests, including `tests/word_wise_quality_tests.rs`, `tests/container_boundary_tests.rs`, `tests/sync_sanitize_tests.rs`, `tests/pipeline_tests.rs`, and `src/ui/` tests)
6. `cargo test --locked --no-default-features --features gui --bin kfx-studio`
7. `cargo test --locked --no-default-features --features cli --bin kfx-conv`
