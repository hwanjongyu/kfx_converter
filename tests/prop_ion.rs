//! Property-based and exhaustive invariant tests for the Ion 1.0 binary codec (`src/ion.rs`).
//!
//! Covers invariants `ION-1`..`ION-9` and probes `ION-GAP-1`.

use kfx_converter::ion::{
    IonError, IonReader, IonValue, IonWriter, decode_varint_slice, decode_varuint,
    encode_varint_buf, encode_varuint_buf,
};
use proptest::prelude::*;

fn encode_value(val: &IonValue) -> Vec<u8> {
    let mut w = IonWriter::new();
    w.write_bvm();
    w.write_value(val);
    w.into_bytes()
}

fn ion_values_eq(a: &IonValue, b: &IonValue) -> bool {
    match (a, b) {
        (IonValue::Null, IonValue::Null) => true,
        (IonValue::Bool(x), IonValue::Bool(y)) => x == y,
        (IonValue::Int(x), IonValue::Int(y)) => x == y,
        (IonValue::Float(x), IonValue::Float(y)) => x.to_bits() == y.to_bits(),
        (IonValue::Decimal(x), IonValue::Decimal(y)) => x == y,
        (IonValue::String(x), IonValue::String(y)) => x == y,
        (IonValue::Symbol(x), IonValue::Symbol(y)) => x == y,
        (IonValue::Blob(x), IonValue::Blob(y)) => x == y,
        (IonValue::List(xs), IonValue::List(ys)) => {
            xs.len() == ys.len() && xs.iter().zip(ys).all(|(x, y)| ion_values_eq(x, y))
        }
        (IonValue::Struct(xs), IonValue::Struct(ys)) => {
            xs.len() == ys.len()
                && xs
                    .iter()
                    .zip(ys)
                    .all(|((kx, vx), (ky, vy))| kx == ky && ion_values_eq(vx, vy))
        }
        (IonValue::Annotated(ax, vx), IonValue::Annotated(ay, vy)) => {
            ax == ay && ion_values_eq(vx, vy)
        }
        _ => false,
    }
}

fn arb_canonical_decimal() -> impl Strategy<Value = String> {
    prop_oneof![
        Just("0.0".to_string()),
        (any::<bool>(), 1u128..=i128::MAX as u128).prop_map(|(neg, mag)| {
            // Strip trailing zeros so exp == 0 representation is canonical in IonReader.
            let mut m = mag;
            while m.is_multiple_of(10) {
                m /= 10;
            }
            if neg {
                format!("-{m}.0")
            } else {
                format!("{m}.0")
            }
        }),
        Just(format!("{}.0", i128::MIN)),
        Just(format!("{}.0", i128::MAX)),
    ]
}

fn arb_leaf_ion_value() -> impl Strategy<Value = IonValue> {
    prop_oneof![
        Just(IonValue::Null),
        any::<bool>().prop_map(IonValue::Bool),
        any::<i64>().prop_map(IonValue::Int),
        any::<f64>()
            .prop_filter("non-NaN float", |f| !f.is_nan())
            .prop_map(IonValue::Float),
        arb_canonical_decimal().prop_map(IonValue::Decimal),
        ".{0,48}".prop_map(IonValue::String),
        (0u32..=100_000).prop_map(IonValue::Symbol),
        prop::collection::vec(any::<u8>(), 0..=48).prop_map(IonValue::Blob),
    ]
}

fn arb_ion_value_max_depth(max_depth: u32) -> BoxedStrategy<IonValue> {
    if max_depth == 0 {
        return arb_leaf_ion_value().boxed();
    }
    let child_non_annotated = arb_ion_value_max_depth(max_depth - 1)
        .prop_filter("Ion 1.0 forbids nested annotation wrappers", |v| {
            !matches!(v, IonValue::Annotated(_, _))
        });
    let child_any = arb_ion_value_max_depth(max_depth - 1);
    prop_oneof![
        3 => arb_leaf_ion_value(),
        2 => prop::collection::vec(child_any.clone(), 0..=4).prop_map(IonValue::List),
        2 => prop::collection::vec((0u32..=2000, child_any), 0..=4).prop_map(IonValue::Struct),
        1 => (prop::collection::vec(1u32..=2000, 1..=3), child_non_annotated)
            .prop_map(|(anns, inner)| IonValue::Annotated(anns, Box::new(inner))),
    ]
    .boxed()
}

fn wrap_nested_lists(depth: usize) -> Vec<u8> {
    let mut payload = vec![0x0F]; // inner null
    for _ in 0..depth {
        let mut outer = Vec::with_capacity(payload.len() + 4);
        if payload.len() < 14 {
            outer.push(0xB0 | (payload.len() as u8));
        } else {
            outer.push(0xBE);
            let (len_bytes, len_n) = encode_varuint_buf(payload.len() as u64);
            outer.extend_from_slice(&len_bytes[..len_n]);
        }
        outer.extend_from_slice(&payload);
        payload = outer;
    }
    payload
}

fn canonical_decimal_from_mag_shift(neg: bool, mag: u128, shift: u32) -> String {
    let mut m = mag;
    let mut exp: i32 = -(shift as i32);
    while m.is_multiple_of(10) {
        m /= 10;
        exp += 1;
    }
    let sign = if neg { "-" } else { "" };
    if exp == 0 {
        format!("{sign}{m}.0")
    } else if exp > 0 {
        format!("{sign}{m}e{exp}")
    } else {
        let s = (-exp) as usize;
        let m_str = m.to_string();
        if m_str.len() <= s {
            format!("{sign}0.{}{m_str}", "0".repeat(s - m_str.len()))
        } else {
            let split = m_str.len() - s;
            format!("{sign}{}.{}", &m_str[..split], &m_str[split..])
        }
    }
}

proptest! {
    // INV: ION-1, commit 58fd439
    #[test]
    fn prop_varuint_roundtrip(val in any::<u64>()) {
        let (buf, len) = encode_varuint_buf(val);
        prop_assert!((1..=10).contains(&len));
        let mut offset = 0;
        let decoded = decode_varuint(&buf[..len], &mut offset);
        prop_assert_eq!(decoded, Ok(val));
        prop_assert_eq!(offset, len);
    }

    // INV: ION-2, commit b1b2cd2
    #[test]
    fn prop_varint_roundtrip(val in any::<i64>()) {
        let (buf, len) = encode_varint_buf(val);
        prop_assert!((1..=10).contains(&len));
        let mut offset = 0;
        let decoded = decode_varint_slice(&buf[..len], &mut offset);
        prop_assert_eq!(decoded, Ok(val));
        prop_assert_eq!(offset, len);
    }

    // INV: ION-3, commit 3691f9e
    #[test]
    fn prop_varint_varuint_never_panic_and_reject_unterminated(
        bytes in prop::collection::vec(any::<u8>(), 0..=64)
    ) {
        let mut o1 = 0;
        if decode_varuint(&bytes, &mut o1).is_ok() {
            prop_assert!(o1 <= bytes.len());
        }
        let mut o2 = 0;
        if decode_varint_slice(&bytes, &mut o2).is_ok() {
            prop_assert!(o2 <= bytes.len());
        }

        // Clearing the high terminator bit on every byte must always fail with Err.
        let unterminated: Vec<u8> = bytes.iter().map(|&b| b & 0x7F).collect();
        let mut o3 = 0;
        prop_assert!(decode_varuint(&unterminated, &mut o3).is_err());
        let mut o4 = 0;
        prop_assert!(decode_varint_slice(&unterminated, &mut o4).is_err());
    }

    // INV: ION-4, commit 58fd439
    #[test]
    fn prop_ion_value_tree_roundtrip(
        val in arb_ion_value_max_depth(4)
    ) {
        let encoded = encode_value(&val);
        let mut reader = IonReader::new(&encoded);
        let decoded = reader.decode_value().expect("valid encoded IonValue must decode");
        prop_assert!(ion_values_eq(&val, &decoded), "mismatch:\n  orig={:?}\n  dec ={:?}", val, decoded);
        prop_assert!(reader.is_empty());
    }

    // INV: ION-7, commit 164f441
    #[test]
    fn prop_decimal_i128_negative_shift_roundtrip(
        neg in any::<bool>(),
        mag in 1u128..=i128::MAX as u128,
        shift in 1u32..=64,
    ) {
        let expected = canonical_decimal_from_mag_shift(neg, mag, shift);
        let encoded = encode_value(&IonValue::Decimal(expected.clone()));
        let mut reader = IonReader::new(&encoded);
        let decoded = reader.decode_value();
        prop_assert_eq!(decoded, Ok(IonValue::Decimal(expected)));
    }

    // INV: ION-7, commit 164f441
    #[test]
    fn prop_decimal_positive_exp_roundtrip(
        neg in any::<bool>(),
        mag in 1u128..=i128::MAX as u128,
        exp in 1u32..=1000,
    ) {
        let mut m = mag;
        while m.is_multiple_of(10) {
            m /= 10;
        }
        let sign = if neg { "-" } else { "" };
        let input = format!("{sign}{m}e{exp}");
        let encoded = encode_value(&IonValue::Decimal(input.clone()));
        let mut reader = IonReader::new(&encoded);
        let decoded = reader.decode_value();
        prop_assert_eq!(decoded, Ok(IonValue::Decimal(input)));
    }

    // INV: ION-8, commit 3691f9e
    #[test]
    fn prop_write_annotated_empty_equals_write_value(val in arb_leaf_ion_value()) {
        let mut w1 = IonWriter::new();
        w1.write_value(&val);
        let mut w2 = IonWriter::new();
        w2.write_annotated_value(&[], &val);
        prop_assert_eq!(w1.into_bytes(), w2.into_bytes());
    }

    // INV: ION-9, commit f8c57ca
    #[test]
    fn prop_ion_reader_arbitrary_bytes_never_panic(
        bytes in prop::collection::vec(any::<u8>(), 0..=256)
    ) {
        let mut reader = IonReader::with_max_nodes(&bytes, 128);
        let res = reader.decode_all();
        if res.is_ok() {
            prop_assert!(reader.offset() <= bytes.len());
        }
    }

    // INV: ION-6, commit 3691f9e
    #[test]
    fn prop_ion_node_budget_enforced(
        max_nodes in 1usize..=32,
        extra in 1usize..=16,
    ) {
        // List node itself counts as 1 node + `count` element nodes.
        let count = max_nodes + extra;
        let list = IonValue::List(vec![IonValue::Null; count]);
        let encoded = encode_value(&list);
        let mut reader = IonReader::with_max_nodes(&encoded, max_nodes);
        let res = reader.decode_value();
        prop_assert!(res.is_err(), "expected budget rejection for max_nodes={max_nodes}, count={count}");
    }

    // INV: ION-GAP-1, commit 3691f9e
    #[test]
    fn probe_ion_gap_1_unparseable_decimal_coerces_to_zero(
        garbage in "[a-zA-Z!@#$%^&*()_]{1,16}"
    ) {
        let mut w_try = IonWriter::new();
        let err = w_try.try_write_decimal(&garbage);
        prop_assert!(
            matches!(err, Err(IonError::MalformedIon(_))),
            "expected MalformedIon for {garbage:?}, got {err:?}"
        );
        prop_assert!(w_try.into_bytes().is_empty());

        // Backwards compatibility: infallible write_decimal falls back to decimal zero [0x51, 0x80].
        let mut w = IonWriter::new();
        w.write_decimal(&garbage);
        let bytes = w.into_bytes();
        prop_assert_eq!(bytes.as_slice(), &[0x51, 0x80]);
        let mut reader = IonReader::new(&bytes);
        prop_assert_eq!(reader.decode_value(), Ok(IonValue::Decimal("0.0".to_string())));
    }
}

// INV: ION-1, ION-2, ION-7, commits b1b2cd2, 164f441
#[test]
fn test_ion_extreme_boundaries() {
    for v in [0u64, 1, 127, 128, 16383, 16384, u64::MAX / 2, u64::MAX] {
        let (buf, len) = encode_varuint_buf(v);
        let mut o = 0;
        assert_eq!(decode_varuint(&buf[..len], &mut o), Ok(v));
        assert_eq!(o, len);
    }

    for v in [i64::MIN, i64::MIN + 1, -64, -63, -1, 0, 1, 63, 64, i64::MAX] {
        let (buf, len) = encode_varint_buf(v);
        let mut o = 0;
        assert_eq!(decode_varint_slice(&buf[..len], &mut o), Ok(v));
        assert_eq!(o, len);
    }

    for (input, expected) in [
        (&i128::MIN.to_string()[..], format!("{}.0", i128::MIN)),
        (&i128::MAX.to_string()[..], format!("{}.0", i128::MAX)),
        ("-0d0", "0.0".to_string()), // Parsed as valid Ion 1.0 decimal; IonReader strips sign on zero
        ("123d-2", "1.23".to_string()),
        ("123D-2", "1.23".to_string()),
        ("-5d1", "-5e1".to_string()),
        ("-0.0", "0.0".to_string()),
        ("0", "0.0".to_string()),
    ] {
        let mut w = IonWriter::new();
        w.write_bvm();
        assert_eq!(w.try_write_decimal(input), Ok(()), "failed for {input:?}");
        let mut r = IonReader::new(w.to_bytes());
        assert_eq!(r.decode_value(), Ok(IonValue::Decimal(expected)));
    }
}

// INV: ION-5, commit 3691f9e
#[test]
fn test_ion_recursion_depth_cap() {
    let ok_nested = wrap_nested_lists(IonReader::MAX_RECURSION_DEPTH);
    assert!(IonReader::new(&ok_nested).decode_value().is_ok());

    let too_deep = wrap_nested_lists(IonReader::MAX_RECURSION_DEPTH + 1);
    assert!(IonReader::new(&too_deep).decode_value().is_err());
}

// INV: ION-8, commit 3691f9e
#[test]
fn test_ion_exhaustive_single_byte_descriptors_and_structural_rejections() {
    for td in 0u8..=255 {
        let bytes = [td];
        let mut r = IonReader::new(&bytes);
        let res = r.decode_value();
        let type_code = td >> 4;
        let len_nibble = td & 0x0F;
        let must_reject = type_code == 0xF
            || (type_code == 0xE && len_nibble == 0x0F)
            || (type_code == 0x1 && !matches!(len_nibble, 0x0 | 0x1 | 0xF))
            || (type_code == 0x4 && len_nibble == 0x0E)
            || td == 0x30;
        if must_reject {
            assert!(
                matches!(res, Err(IonError::InvalidTypeDescriptor(_, _))),
                "descriptor 0x{td:02x} must return InvalidTypeDescriptor, got {res:?}"
            );
        } else if res.is_ok() {
            assert!(r.offset() <= bytes.len());
        }
    }

    // Explicit rejections: 0x30, 0x4E, NOP pad inside annotation wrapper, nested 0xEE.
    assert!(IonReader::new(&[0x30]).decode_value().is_err());
    assert!(IonReader::new(&[0x4E, 0x80]).decode_value().is_err());

    // NOP pad (0x00) inside annotation wrapper: 0xE3, ann_len=1, ann=1 (0x81), nop=0x00, ...
    assert!(
        IonReader::new(&[0xE4, 0x81, 0x81, 0x00, 0x0F])
            .decode_value()
            .is_err()
    );
    // 0x0F is null.null (NOT a NOP pad per Ion 1.0); verify decoding treats it as Null.
    assert_eq!(
        IonReader::new(&[0xE3, 0x81, 0x81, 0x0F]).decode_value(),
        Ok(IonValue::Annotated(vec![1], Box::new(IonValue::Null)))
    );
    // Nested annotation wrapper inside annotation wrapper.
    let nested_ann = [0xE6, 0x81, 0x81, 0xE3, 0x81, 0x82, 0x0F];
    assert!(IonReader::new(&nested_ann).decode_value().is_err());
}

// INV: ION-9, commit f8c57ca
#[test]
fn test_ion_container_parent_bound_confinement() {
    // List declares payload length 2, child string declares length 5 -> must fail.
    let escaped = [0xB2, 0x85, b'a', b'b', b'c', b'd', b'e'];
    assert!(IonReader::new(&escaped).decode_value().is_err());

    // Struct declares payload length 2, field SID 1 (0x81), string declares length 3 -> must fail.
    let escaped_struct = [0xD2, 0x81, 0x83, b'a', b'b', b'c'];
    assert!(IonReader::new(&escaped_struct).decode_value().is_err());

    // Annotated wrapper declares payload length 3, ann_len=1, ann=1, inner string len 3 -> must fail.
    let escaped_ann = [0xE3, 0x81, 0x81, 0x83, b'a', b'b', b'c'];
    assert!(IonReader::new(&escaped_ann).decode_value().is_err());
}

// INV: ION-4, commit 3691f9e (deep tree stress, kept small for < 5s budget)
#[test]
fn test_ion_deep_tree_roundtrip_depth_16() {
    let mut val = IonValue::Decimal("-12345678901234567890123456789.0".to_string());
    for i in 0..16u32 {
        val = if i % 2 == 0 {
            IonValue::List(vec![val, IonValue::Int(-(i as i64))])
        } else {
            IonValue::Struct(vec![(i + 1, val)])
        };
    }
    let enc = encode_value(&val);
    let mut r = IonReader::new(&enc);
    let dec = r.decode_value().expect("depth 16 tree must round-trip");
    assert!(ion_values_eq(&val, &dec));
    assert!(r.is_empty());
}

// INV: ION-7, commit 164f441 (regression for trailing zeros spilling into positive exponent)
#[test]
fn test_decimal_negative_shift_trailing_zeros_canonical() {
    let cases = [
        (
            false,
            1_267_458_959_020_694_766_566_012_573_145_726_700u128,
            1u32,
            "12674589590206947665660125731457267e1",
        ),
        (false, 100u128, 1u32, "1e1"),
        (false, 100u128, 2u32, "1.0"),
        (true, 100u128, 1u32, "-1e1"),
        (true, 100u128, 3u32, "-0.1"),
    ];
    for (neg, mag, shift, expected) in cases {
        let canonical = canonical_decimal_from_mag_shift(neg, mag, shift);
        assert_eq!(canonical, expected);

        let enc = encode_value(&IonValue::Decimal(canonical.clone()));
        let mut r = IonReader::new(&enc);
        assert_eq!(
            r.decode_value(),
            Ok(IonValue::Decimal(expected.to_string()))
        );
    }

    // Also verify un-normalized textual input with trailing zero after decimal shift matches canonical output.
    let raw_enc = encode_value(&IonValue::Decimal(
        "126745895902069476656601257314572670.0".to_string(),
    ));
    assert_eq!(
        IonReader::new(&raw_enc).decode_value(),
        Ok(IonValue::Decimal(
            "12674589590206947665660125731457267e1".to_string()
        ))
    );
}
