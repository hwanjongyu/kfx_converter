//! WebAssembly C-ABI bridge for the `kfx-converter` browser demo.
//!
//! Provides 100% client-side EPUB -> KFX conversion (`EBOK` / `PDOC`) and KFX container
//! inspection with zero filesystem, SQLite, or network dependencies.

use std::fmt::Write as _;
use std::io::Cursor;

use kfx_converter::{ContentType, EpubReader, KfxContainer, KfxPackager, symbol_name};

/// Maximum single input buffer size accepted across the WASM ABI boundary (128 MiB).
pub const MAX_WASM_INPUT_BYTES: usize = 128 * 1024 * 1024;

/// Output of an in-memory EPUB -> KFX conversion.
#[derive(Debug, Clone)]
pub struct WasmConvertOutput {
    pub kfx_bytes: Vec<u8>,
    pub metadata_json: String,
}

/// Escapes a Rust string slice into a JSON string literal body (without surrounding quotes).
pub fn escape_json_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(&mut out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    out.push_str(&escape_json_str(s));
    out.push('"');
}

fn push_json_string_array(out: &mut String, items: &[String]) {
    out.push('[');
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        push_json_string(out, item);
    }
    out.push(']');
}

fn validate_input_bytes(bytes: &[u8], label: &str) -> Result<(), String> {
    if bytes.is_empty() {
        return Err(format!("{label} input is empty"));
    }
    if bytes.len() > MAX_WASM_INPUT_BYTES {
        return Err(format!(
            "{label} input ({} bytes) exceeds maximum limit of {} bytes",
            bytes.len(),
            MAX_WASM_INPUT_BYTES
        ));
    }
    Ok(())
}

/// Converts an in-memory EPUB archive into KFX container bytes and metadata JSON.
pub fn convert_epub_bytes(
    epub_bytes: &[u8],
    content_type: ContentType,
) -> Result<WasmConvertOutput, String> {
    validate_input_bytes(epub_bytes, "EPUB")?;

    let outcome = EpubReader::read_from_bytes_with_warnings(epub_bytes)
        .map_err(|e| format!("EPUB read error: {e}"))?;
    let mut book = outcome.book;
    let mut warnings = outcome.warnings;
    book.normalize();

    let title = book.metadata.title.clone();
    let creators = book.metadata.creators.clone();
    let language = book.metadata.language.clone();
    let sections_count = book.sections.len();
    let resources_count = book.resources.len();

    let mut packager = KfxPackager::new_with_content_type(&book, content_type);
    let mut cursor = Cursor::new(Vec::new());
    packager
        .package(&mut cursor)
        .map_err(|e| format!("KFX packaging error: {e}"))?;
    warnings.extend(packager.take_warnings());

    let kfx_bytes = cursor.into_inner();
    let container = KfxContainer::from_bytes(&kfx_bytes)
        .map_err(|e| format!("Generated KFX validation failed: {e}"))?;

    let mut json = String::with_capacity(256);
    json.push('{');
    json.push_str("\"title\":");
    push_json_string(&mut json, &title);
    json.push_str(",\"creators\":");
    push_json_string_array(&mut json, &creators);
    json.push_str(",\"language\":");
    push_json_string(&mut json, &language);
    json.push_str(",\"content_type\":");
    push_json_string(&mut json, content_type.as_str());
    json.push_str(",\"asin\":");
    push_json_string(&mut json, packager.asin());
    json.push_str(",\"content_id\":");
    push_json_string(&mut json, packager.content_id());
    json.push_str(",\"container_id\":");
    push_json_string(&mut json, packager.container_id());
    let _ = write!(
        &mut json,
        ",\"sections_count\":{},\"resources_count\":{},\"chunk_count\":{},\"byte_length\":{}",
        sections_count,
        resources_count,
        container.chunks.len(),
        kfx_bytes.len()
    );
    json.push_str(",\"warnings\":");
    push_json_string_array(&mut json, &warnings);
    json.push('}');

    Ok(WasmConvertOutput {
        kfx_bytes,
        metadata_json: json,
    })
}

/// Inspects an in-memory KFX container and serializes its header and chunk table to JSON.
pub fn inspect_kfx_bytes(kfx_bytes: &[u8]) -> Result<String, String> {
    validate_input_bytes(kfx_bytes, "KFX")?;

    let container =
        KfxContainer::from_bytes(kfx_bytes).map_err(|e| format!("KFX inspection error: {e}"))?;

    let mut json = String::with_capacity(256 + container.chunks.len() * 80);
    let _ = write!(
        &mut json,
        "{{\"version\":{},\"header_length\":{},\"info_offset\":{},\"info_length\":{},\"total_chunks\":{},\"byte_length\":{},\"chunks\":[",
        container.header.version,
        container.header.header_length,
        container.header.info_offset,
        container.header.info_length,
        container.chunks.len(),
        kfx_bytes.len()
    );

    for (idx, chunk) in container.chunks.iter().enumerate() {
        if idx > 0 {
            json.push(',');
        }
        let type_name = symbol_name(u64::from(chunk.chunk_type)).unwrap_or("unknown");
        let _ = write!(
            &mut json,
            "{{\"entity_id\":{},\"chunk_type\":{},\"type_name\":",
            chunk.entity_id, chunk.chunk_type
        );
        push_json_string(&mut json, type_name);
        let _ = write!(
            &mut json,
            ",\"offset\":{},\"length\":{}}}",
            chunk.offset, chunk.length
        );
    }

    json.push_str("]}");
    Ok(json)
}

#[cfg(target_arch = "wasm32")]
mod abi {
    use super::{MAX_WASM_INPUT_BYTES, convert_epub_bytes, inspect_kfx_bytes};
    use kfx_converter::ContentType;
    use std::alloc::{Layout, alloc, dealloc};
    use std::cell::RefCell;

    #[derive(Default)]
    struct WasmState {
        result_buf: Vec<u8>,
        meta_buf: Vec<u8>,
        error_buf: Vec<u8>,
    }

    impl WasmState {
        fn clear(&mut self) {
            self.result_buf.clear();
            self.meta_buf.clear();
            self.error_buf.clear();
        }
    }

    thread_local! {
        static STATE: RefCell<WasmState> = RefCell::new(WasmState::default());
    }

    fn set_error(msg: &str) {
        STATE.with(|state| {
            let mut st = state.borrow_mut();
            st.error_buf.clear();
            st.error_buf.extend_from_slice(msg.as_bytes());
        });
    }

    fn clear_all() {
        STATE.with(|state| {
            state.borrow_mut().clear();
        });
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_alloc(len: usize) -> *mut u8 {
        if len == 0 || len > MAX_WASM_INPUT_BYTES {
            return std::ptr::null_mut();
        }
        let Ok(layout) = Layout::from_size_align(len, 1) else {
            return std::ptr::null_mut();
        };
        // SAFETY: `layout` has non-zero size and alignment 1.
        unsafe { alloc(layout) }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_dealloc(ptr: *mut u8, len: usize) {
        if ptr.is_null() || len == 0 || len > MAX_WASM_INPUT_BYTES {
            return;
        }
        let Ok(layout) = Layout::from_size_align(len, 1) else {
            return;
        };
        // SAFETY: Caller must pass a pointer and length previously returned by `wasm_alloc`.
        unsafe { dealloc(ptr, layout) };
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_convert_epub(
        epub_ptr: *const u8,
        epub_len: usize,
        content_type_code: u32,
    ) -> u32 {
        clear_all();

        let content_type = match content_type_code {
            0 => ContentType::Ebok,
            1 => ContentType::Pdoc,
            other => {
                set_error(&format!(
                    "Invalid content_type_code {other}: expected 0 (EBOK) or 1 (PDOC)"
                ));
                return 1;
            }
        };

        if epub_ptr.is_null() || epub_len == 0 || epub_len > MAX_WASM_INPUT_BYTES {
            set_error("Invalid EPUB buffer pointer or length");
            return 1;
        }

        // SAFETY: Caller allocated `epub_ptr..epub_ptr + epub_len` via `wasm_alloc` and initialized it.
        let epub_bytes = unsafe { std::slice::from_raw_parts(epub_ptr, epub_len) };
        match convert_epub_bytes(epub_bytes, content_type) {
            Ok(out) => {
                STATE.with(|state| {
                    let mut st = state.borrow_mut();
                    st.result_buf = out.kfx_bytes;
                    st.meta_buf = out.metadata_json.into_bytes();
                });
                0
            }
            Err(err) => {
                set_error(&err);
                1
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_inspect_kfx(kfx_ptr: *const u8, kfx_len: usize) -> u32 {
        clear_all();

        if kfx_ptr.is_null() || kfx_len == 0 || kfx_len > MAX_WASM_INPUT_BYTES {
            set_error("Invalid KFX buffer pointer or length");
            return 1;
        }

        // SAFETY: Caller allocated `kfx_ptr..kfx_ptr + kfx_len` via `wasm_alloc` and initialized it.
        let kfx_bytes = unsafe { std::slice::from_raw_parts(kfx_ptr, kfx_len) };
        match inspect_kfx_bytes(kfx_bytes) {
            Ok(json) => {
                STATE.with(|state| {
                    state.borrow_mut().meta_buf = json.into_bytes();
                });
                0
            }
            Err(err) => {
                set_error(&err);
                1
            }
        }
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_result_ptr() -> *const u8 {
        STATE.with(|state| state.borrow().result_buf.as_ptr())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_result_len() -> usize {
        STATE.with(|state| state.borrow().result_buf.len())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_meta_ptr() -> *const u8 {
        STATE.with(|state| state.borrow().meta_buf.as_ptr())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_meta_len() -> usize {
        STATE.with(|state| state.borrow().meta_buf.len())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_error_ptr() -> *const u8 {
        STATE.with(|state| state.borrow().error_buf.as_ptr())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_error_len() -> usize {
        STATE.with(|state| state.borrow().error_buf.len())
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_version_ptr() -> *const u8 {
        env!("CARGO_PKG_VERSION").as_ptr()
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn wasm_version_len() -> usize {
        env!("CARGO_PKG_VERSION").len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn crc32(data: &[u8]) -> u32 {
        let mut crc: u32 = 0xFFFF_FFFF;
        for &b in data {
            crc ^= u32::from(b);
            for _ in 0..8 {
                if crc & 1 != 0 {
                    crc = (crc >> 1) ^ 0xEDB8_8320;
                } else {
                    crc >>= 1;
                }
            }
        }
        !crc
    }

    fn build_stored_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();

        for &(name, data) in files {
            let name_bytes = name.as_bytes();
            let offset = out.len() as u32;
            let crc = crc32(data);
            let len = data.len() as u32;

            // Local file header
            out.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            out.extend_from_slice(&20u16.to_le_bytes()); // version needed
            out.extend_from_slice(&0u16.to_le_bytes()); // flags
            out.extend_from_slice(&0u16.to_le_bytes()); // method = store
            out.extend_from_slice(&0u16.to_le_bytes()); // mod time
            out.extend_from_slice(&0u16.to_le_bytes()); // mod date
            out.extend_from_slice(&crc.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&0u16.to_le_bytes()); // extra len
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(data);

            // Central directory header
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes()); // version made by
            central.extend_from_slice(&20u16.to_le_bytes()); // version needed
            central.extend_from_slice(&0u16.to_le_bytes()); // flags
            central.extend_from_slice(&0u16.to_le_bytes()); // method = store
            central.extend_from_slice(&0u16.to_le_bytes()); // mod time
            central.extend_from_slice(&0u16.to_le_bytes()); // mod date
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&len.to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes()); // extra len
            central.extend_from_slice(&0u16.to_le_bytes()); // comment len
            central.extend_from_slice(&0u16.to_le_bytes()); // disk start
            central.extend_from_slice(&0u16.to_le_bytes()); // internal attrs
            central.extend_from_slice(&0u32.to_le_bytes()); // external attrs
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }

        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);

        // End of central directory record
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // disk num
        out.extend_from_slice(&0u16.to_le_bytes()); // cd disk
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes()); // comment len
        out
    }

    fn minimal_epub_bytes() -> Vec<u8> {
        build_stored_zip(&[
            ("mimetype", b"application/epub+zip"),
            (
                "META-INF/container.xml",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#,
            ),
            (
                "OEBPS/content.opf",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="uid">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="uid">urn:uuid:00000000-0000-4000-8000-000000000001</dc:identifier>
    <dc:title>WASM "Demo" &amp; Book</dc:title>
    <dc:creator>Test Author</dc:creator>
    <dc:language>en</dc:language>
    <meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>
  </metadata>
  <manifest>
    <item id="ch1" href="chapter1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#,
            ),
            (
                "OEBPS/chapter1.xhtml",
                br#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>Chapter 1</title></head>
<body><h1>Chapter 1</h1><p>Hello from WebAssembly!</p></body>
</html>"#,
            ),
        ])
    }

    #[test]
    fn test_escape_json_str_control_chars_and_quotes() {
        let input = "a\"b\\c\u{0008}d\u{000c}e\nf\rg\th\u{0000}i\u{001f}j";
        assert_eq!(
            escape_json_str(input),
            "a\\\"b\\\\c\\bd\\fe\\nf\\rg\\th\\u0000i\\u001fj"
        );
    }

    #[test]
    fn test_convert_and_inspect_roundtrip_ebok_and_pdoc() {
        let epub = minimal_epub_bytes();

        for ct in [ContentType::Ebok, ContentType::Pdoc] {
            let out = convert_epub_bytes(&epub, ct).expect("convert must succeed");
            assert!(out.kfx_bytes.starts_with(b"CONT"));
            assert!(
                out.metadata_json
                    .contains(&format!("\"content_type\":\"{}\"", ct.as_str()))
            );
            assert!(
                out.metadata_json
                    .contains("\"title\":\"WASM \\\"Demo\\\" & Book\"")
            );
            assert!(
                out.metadata_json
                    .contains(&format!("\"byte_length\":{}", out.kfx_bytes.len()))
            );

            let inspected = inspect_kfx_bytes(&out.kfx_bytes).expect("inspect must succeed");
            assert!(inspected.contains("\"version\":2"));
            assert!(inspected.contains("\"chunks\":["));
            let chunk_count = KfxContainer::from_bytes(&out.kfx_bytes)
                .unwrap()
                .chunks
                .len();
            assert!(inspected.contains(&format!("\"total_chunks\":{chunk_count}")));
            assert!(
                out.metadata_json
                    .contains(&format!("\"chunk_count\":{chunk_count}"))
            );
        }
    }

    #[test]
    fn test_error_cases() {
        assert!(convert_epub_bytes(&[], ContentType::Ebok).is_err());
        assert!(convert_epub_bytes(b"not an epub", ContentType::Ebok).is_err());
        assert!(inspect_kfx_bytes(&[]).is_err());
        assert!(inspect_kfx_bytes(b"not a kfx container!!").is_err());

        let mut drm = b"\xeaDRM".to_vec();
        drm.extend_from_slice(&[0u8; 32]);
        let err = inspect_kfx_bytes(&drm).unwrap_err();
        assert!(err.to_lowercase().contains("drm"), "unexpected err: {err}");
    }
}
