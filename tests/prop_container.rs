//! Property-based tests for `KfxContainer` (`src/container.rs`).
//!
//! Covers invariants `KFX-3`..`KFX-5`.

use byteorder::{LittleEndian, WriteBytesExt};
use kfx_converter::container::{
    ContainerError, KfxContainer, KfxEntity, MAX_CONTAINER_INFO_BYTES, MAX_ENTY_HEADER_LEN,
};
use kfx_converter::ion::{IonValue, IonWriter, wrap_enty_header};
use kfx_converter::symbols::{FIRST_LOCAL_SYMBOL_ID, SINGLETON_ID};
use proptest::prelude::*;
use std::io::Cursor;

fn build_raw_container_header(
    magic: &[u8; 4],
    version: u16,
    header_len: u32,
    info_offset: u32,
    info_length: u32,
) -> Vec<u8> {
    let mut buf = Vec::with_capacity(64);
    buf.extend_from_slice(magic);
    buf.write_u16::<LittleEndian>(version).unwrap();
    buf.write_u32::<LittleEndian>(header_len).unwrap();
    buf.write_u32::<LittleEndian>(info_offset).unwrap();
    buf.write_u32::<LittleEndian>(info_length).unwrap();
    buf
}

fn arb_valid_entity_id() -> impl Strategy<Value = u32> {
    prop_oneof![Just(SINGLETON_ID), FIRST_LOCAL_SYMBOL_ID..=50_000u32]
}

fn arb_payload_with_markers() -> impl Strategy<Value = Vec<u8>> {
    prop_oneof![
        prop::collection::vec(any::<u8>(), 0..=256),
        prop::collection::vec(any::<u8>(), 0..=64).prop_map(|mut v| {
            v.extend_from_slice(b"CONT");
            v.extend_from_slice(b"ENTY");
            v.extend_from_slice(b"bcIndexTabLength");
            v
        }),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    // INV: KFX-3, commits 3691f9e, f8c57ca
    #[test]
    fn prop_container_arbitrary_bytes_never_panic(
        bytes in prop::collection::vec(any::<u8>(), 0..=256)
    ) {
        if let Ok(mut c) = KfxContainer::from_bytes(&bytes) {
            for chunk in c.chunks.clone() {
                let _ = c.read_chunk(&chunk);
            }
        }
    }

    // INV: KFX-3, commit 3691f9e
    #[test]
    fn prop_container_header_bounds_rejected(
        info_len in (MAX_CONTAINER_INFO_BYTES + 1)..=(MAX_CONTAINER_INFO_BYTES + 1024),
    ) {
        let mut buf = build_raw_container_header(b"CONT", 2, 18, 18, info_len);
        buf.resize(18 + info_len as usize, 0);
        let res = KfxContainer::from_bytes(&buf);
        prop_assert!(res.is_err());
    }

    // INV: KFX-3, commit 164f441
    #[test]
    fn prop_container_info_offset_before_index_tab_rejected(
        index_tab_off in 24u32..=256,
        delta in 1u32..=6,
    ) {
        // $413 bcIndexTabOffset > info_offset (18), with $414 bcIndexTabLength absent.
        let mut ci_w = IonWriter::new();
        ci_w.write_bvm();
        ci_w.write_value(&IonValue::Struct(vec![
            (410, IonValue::Int(0)),
            (411, IonValue::Int(0)),
            (413, IonValue::Int(i64::from(index_tab_off))),
        ]));
        let ci = ci_w.into_bytes();
        let info_offset = index_tab_off.saturating_sub(delta).max(18);
        if u64::from(info_offset) < u64::from(index_tab_off) {
            let header_len = info_offset + ci.len() as u32;
            let mut buf = build_raw_container_header(b"CONT", 2, header_len, info_offset, ci.len() as u32);
            buf.resize(info_offset as usize, 0);
            buf.extend_from_slice(&ci);
            let res = KfxContainer::from_bytes(&buf);
            prop_assert!(res.is_err());
        }
    }

    // INV: KFX-3, commit 3691f9e
    #[test]
    fn prop_enty_header_len_over_limit_rejected(
        header_len in (MAX_ENTY_HEADER_LEN as u32 + 1)..=(MAX_ENTY_HEADER_LEN as u32 + 128),
    ) {
        let mut chunk_data = Vec::with_capacity(header_len as usize);
        chunk_data.extend_from_slice(b"ENTY");
        chunk_data.write_u16::<LittleEndian>(1).unwrap();
        chunk_data.write_u32::<LittleEndian>(header_len).unwrap();
        chunk_data.resize(header_len as usize, 0);

        let ent = KfxEntity {
            entity_id: FIRST_LOCAL_SYMBOL_ID,
            chunk_type: 260,
            data: chunk_data,
        };
        let mut cursor = Cursor::new(Vec::new());
        KfxContainer::write_to(&[ent], "CR!TEST0000000000000000000000", &mut cursor).unwrap();
        let raw = cursor.into_inner();
        let container = KfxContainer::from_bytes(&raw).unwrap();
        let chunk = container.chunks[0].clone();
        // `write_to` adds another ENTY envelope, so mutate the inner chunk's ENTY header directly.
        let mut raw_mut = raw;
        let offset = chunk.offset as usize;
        raw_mut[offset..offset + 4].copy_from_slice(b"ENTY");
        raw_mut[offset + 4..offset + 6].copy_from_slice(&1u16.to_le_bytes());
        raw_mut[offset + 6..offset + 10].copy_from_slice(&header_len.to_le_bytes());
        let mut c2 = KfxContainer::from_bytes(&raw_mut).unwrap();
        let ch2 = c2.chunks[0].clone();
        prop_assert!(c2.read_chunk(&ch2).is_err());
    }

    // INV: KFX-4, commit 746e6bd
    #[test]
    fn prop_container_rejects_reserved_non_singleton_entity_ids(
        bad_id in (0u32..FIRST_LOCAL_SYMBOL_ID).prop_filter("exclude singleton", |&id| id != SINGLETON_ID),
    ) {
        let ent = KfxEntity {
            entity_id: bad_id,
            chunk_type: 260,
            data: b"payload".to_vec(),
        };
        let mut cursor = Cursor::new(Vec::new());
        let res = KfxContainer::write_to(&[ent], "CR!TEST0000000000000000000000", &mut cursor);
        prop_assert!(res.is_err());
    }

    // INV: KFX-5, commit f8c57ca
    #[test]
    fn prop_container_roundtrip_and_marker_immunity(
        entries in prop::collection::vec(
            (arb_valid_entity_id(), 1u32..=900u32, arb_payload_with_markers()),
            0..=8
        ),
        cid in "[A-Z0-9!]{4,32}",
    ) {
        let entities: Vec<KfxEntity> = entries
            .into_iter()
            .map(|(entity_id, chunk_type, data)| KfxEntity {
                entity_id,
                chunk_type,
                data,
            })
            .collect();

        let mut cursor = Cursor::new(Vec::new());
        let written = KfxContainer::write_to(&entities, &cid, &mut cursor)
            .expect("valid entities must serialize");
        let bytes = cursor.into_inner();
        prop_assert_eq!(bytes.len() as u64, written);

        let mut parsed = KfxContainer::from_bytes(&bytes).expect("written container must parse");
        prop_assert_eq!(parsed.chunks.len(), entities.len());

        for (ent, chunk) in entities.iter().zip(parsed.chunks.clone()) {
            prop_assert_eq!(chunk.entity_id, ent.entity_id);
            prop_assert_eq!(chunk.chunk_type, ent.chunk_type);
            let payload = parsed.read_chunk(&chunk).expect("chunk must read back");
            prop_assert_eq!(payload.as_slice(), ent.data.as_slice());
        }
    }
}

// INV: KFX-3, commit 3691f9e
#[test]
fn test_container_rejects_drm_and_chunk_count_overflow() {
    for drm_magic in [b"\xeaDRM", b"\xa8DRM"] {
        let mut buf = drm_magic.to_vec();
        buf.resize(64, 0);
        assert!(matches!(
            KfxContainer::from_bytes(&buf),
            Err(ContainerError::DrmProtected)
        ));
    }

    // Explicit chunk count > 50_000 via $414 bcIndexTabLength = 50_001 * 24.
    let too_many_len: i64 = 50_001 * 24;
    let mut ci_w = IonWriter::new();
    ci_w.write_bvm();
    ci_w.write_value(&IonValue::Struct(vec![
        (410, IonValue::Int(0)),
        (411, IonValue::Int(0)),
        (413, IonValue::Int(18)),
        (414, IonValue::Int(too_many_len)),
    ]));
    let ci = ci_w.into_bytes();
    let info_offset = 18u32;
    let header_len = info_offset + ci.len() as u32;
    let mut buf = build_raw_container_header(b"CONT", 2, header_len, info_offset, ci.len() as u32);
    buf.extend_from_slice(&ci);
    assert!(KfxContainer::from_bytes(&buf).is_err());

    // ENTY wrapper round-trip sanity check with wrap_enty_header
    let wrapped = wrap_enty_header(b"abc", 1);
    assert_eq!(&wrapped[..4], b"ENTY");
}
