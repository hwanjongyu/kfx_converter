//! Amazon Ion Binary Serializer and ENTY Packager
//!
//! Provides zero-dependency binary Amazon Ion serialization (BVM + Type Descriptors)
//! and Amazon ENTY envelope wrapping for KFX entity payloads.

use byteorder::{LittleEndian, WriteBytesExt};

/// 4-byte Ion Binary Version Marker (Ion 1.0)
pub const ION_BVM: [u8; 4] = [0xe0, 0x01, 0x00, 0xea];

/// Magic 4-byte header for KFX entities
pub const MAGIC_ENTY: &[u8; 4] = b"ENTY";

/// Pre-serialized Ion Header for ENTY: BVM + Struct {$410: 0, $411: 0}
/// 410 = bcComprType (0 = none), 411 = bcDRMScheme (0 = none)
pub const ENTY_HEADER_ION: [u8; 11] = [
    0xe0, 0x01, 0x00, 0xea, 0xd6, 0x03, 0x9a, 0x20, 0x03, 0x9b, 0x20,
];

/// Fixed total header length for ENTY wrapper (10 bytes header + 11 bytes Ion = 21 bytes)
pub const ENTY_HEADER_LEN: u32 = 10 + ENTY_HEADER_ION.len() as u32;

/// Default maximum number of Ion values/fields decoded by a single `IonReader` instance.
pub const DEFAULT_MAX_NODES: usize = 2_000_000;

/// Encodes an unsigned integer into Ion 7-bit variable-length unsigned integer (VarUInt)
/// using a zero-allocation fixed stack array `([u8; 10], usize)`.
#[inline]
pub fn encode_varuint_buf(mut val: u64) -> ([u8; 10], usize) {
    if val == 0 {
        return ([0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0], 1);
    }

    let mut tmp = [0u8; 10];
    let mut count = 0;
    while val > 0 {
        tmp[count] = (val & 0x7F) as u8;
        val >>= 7;
        count += 1;
    }

    let mut out = [0u8; 10];
    for i in 0..count {
        out[i] = tmp[count - 1 - i];
    }
    out[count - 1] |= 0x80; // Terminal byte has high bit set
    (out, count)
}

/// Encodes an unsigned integer into Ion 7-bit variable-length unsigned integer (VarUInt).
pub fn encode_varuint(val: u64) -> Vec<u8> {
    let (buf, len) = encode_varuint_buf(val);
    buf[..len].to_vec()
}

/// Encodes a signed integer into Ion variable-length signed integer (VarInt)
/// using a zero-allocation fixed stack array `([u8; 10], usize)`.
#[inline]
pub fn encode_varint_buf(val: i64) -> ([u8; 10], usize) {
    let is_neg = val < 0;
    let mut mag = val.unsigned_abs();
    if mag < 64 {
        let b = 0x80 | (if is_neg { 0x40 } else { 0x00 }) | ((mag as u8) & 0x3F);
        return ([b, 0, 0, 0, 0, 0, 0, 0, 0, 0], 1);
    }

    let mut tmp = [0u8; 10];
    let mut count = 0usize;
    while mag >= 64 {
        tmp[count] = (mag & 0x7F) as u8;
        mag >>= 7;
        count += 1;
    }
    let high_byte = (if is_neg { 0x40 } else { 0x00 }) | ((mag as u8) & 0x3F);
    tmp[count] = high_byte;
    count += 1;

    let mut out = [0u8; 10];
    for i in 0..count {
        out[i] = tmp[count - 1 - i];
    }
    out[count - 1] |= 0x80;
    (out, count)
}

/// Encodes a signed integer into Ion variable-length signed integer (VarInt).
pub fn encode_varint(val: i64) -> Vec<u8> {
    let (buf, len) = encode_varint_buf(val);
    buf[..len].to_vec()
}

/// Wraps an entity payload inside a valid 21-byte ENTY header.
/// Format:
///   0..3: b"ENTY" (4 bytes)
///   4..5: version (uint16_le, standard 1)
///   6..9: header_length (uint32_le, exactly 21)
///   10..20: header_ion (11 bytes: Ion BVM + {$410: 0, $411: 0})
///   21..: payload
pub fn wrap_enty_header(payload: &[u8], version: u16) -> Vec<u8> {
    let mut out = Vec::with_capacity(ENTY_HEADER_LEN as usize + payload.len());
    out.extend_from_slice(MAGIC_ENTY);
    out.write_u16::<LittleEndian>(version).expect("write u16");
    out.write_u32::<LittleEndian>(ENTY_HEADER_LEN)
        .expect("write u32");
    out.extend_from_slice(&ENTY_HEADER_ION);
    out.extend_from_slice(payload);
    out
}

/// In-memory representation of an Ion value.
#[derive(Debug, Clone, PartialEq)]
pub enum IonValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    Decimal(String),
    String(String),
    Symbol(u32),
    Blob(Vec<u8>),
    List(Vec<IonValue>),
    Struct(Vec<(u32, IonValue)>),
    Annotated(Vec<u32>, Box<IonValue>),
}

/// Binary Amazon Ion serializer.
#[derive(Debug, Default, Clone)]
pub struct IonWriter {
    buf: Vec<u8>,
}

/// Parses a decimal string exactly into (coefficient, exponent) without floating-point precision loss.
pub fn parse_decimal_exact(s: &str) -> Option<(i64, i8)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (is_neg, s) = if let Some(stripped) = s.strip_prefix('-') {
        (true, stripped)
    } else if let Some(stripped) = s.strip_prefix('+') {
        (false, stripped)
    } else {
        (false, s)
    };

    let (base_str, exp_str) = match s.split_once(['e', 'E']) {
        Some((b, e)) => (b, Some(e)),
        None => (s, None),
    };
    let exp_offset: i32 = if let Some(es) = exp_str {
        es.parse::<i32>().ok()?
    } else {
        0
    };

    let (int_part, frac_part) = match base_str.split_once('.') {
        Some((i, f)) => (i, f),
        None => (base_str, ""),
    };

    if !int_part.is_empty() && !int_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if !frac_part.is_empty() && !frac_part.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if int_part.is_empty() && frac_part.is_empty() {
        return None;
    }

    let combined = format!("{}{}", int_part, frac_part);
    let trimmed = combined.trim_start_matches('0');
    if trimmed.is_empty() {
        return Some((0, 0));
    }

    let mag: u64 = trimmed.parse().ok()?;
    let mut coef: i64 = if is_neg {
        if mag == (i64::MAX as u64) + 1 {
            i64::MIN
        } else {
            i64::try_from(mag).ok()?.checked_neg()?
        }
    } else {
        i64::try_from(mag).ok()?
    };

    let frac_len_i32 = i32::try_from(frac_part.len()).ok()?.checked_neg()?;
    let mut exp: i32 = frac_len_i32.checked_add(exp_offset)?;

    // Normalize trailing zeros: e.g. 1.0 -> coef 10, exp -1 -> coef 1, exp 0
    while coef != 0 && coef % 10 == 0 {
        coef /= 10;
        exp = exp.checked_add(1)?;
    }

    let exp_i8 = i8::try_from(exp).ok()?;
    Some((coef, exp_i8))
}

/// Parses a decimal string into `(is_neg, big_endian_magnitude, exp)` supporting arbitrary
/// precision and full `i32` exponents without floating-point rounding or `i8` clamping.
fn parse_decimal_wide(s: &str) -> Option<(bool, Vec<u8>, i32)> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }
    let (is_neg, s) = if let Some(stripped) = s.strip_prefix('-') {
        (true, stripped)
    } else if let Some(stripped) = s.strip_prefix('+') {
        (false, stripped)
    } else {
        (false, s)
    };

    let (base_str, exp_str) = match s.split_once(['e', 'E', 'd', 'D']) {
        Some((b, e)) => (b, Some(e)),
        None => (s, None),
    };
    let exp_offset: i32 = if let Some(es) = exp_str {
        es.parse::<i32>().ok()?
    } else {
        0
    };

    let (int_part, frac_part) = match base_str.split_once('.') {
        Some((i, f)) => (i, f),
        None => (base_str, ""),
    };

    if !int_part.bytes().all(|b| b.is_ascii_digit())
        || !frac_part.bytes().all(|b| b.is_ascii_digit())
        || (int_part.is_empty() && frac_part.is_empty())
    {
        return None;
    }

    let frac_len_i32 = i32::try_from(frac_part.len()).ok()?.checked_neg()?;
    let mut exp: i32 = frac_len_i32.checked_add(exp_offset)?;

    let mut digits = String::with_capacity(int_part.len() + frac_part.len());
    digits.push_str(int_part);
    digits.push_str(frac_part);

    let trimmed = digits.trim_start_matches('0');
    if trimmed.is_empty() {
        return Some((is_neg, Vec::new(), 0));
    }

    let trailing_zeros = trimmed.bytes().rev().take_while(|&b| b == b'0').count();
    let trimmed_no_trailing = &trimmed[..trimmed.len() - trailing_zeros];
    let trailing_i32 = i32::try_from(trailing_zeros).ok()?;
    exp = exp.checked_add(trailing_i32)?;

    // Convert base-10 digits to big-endian base-256 magnitude using little-endian limbs + reverse.
    let mut le_bytes: Vec<u8> = Vec::with_capacity((trimmed_no_trailing.len() / 2).max(1) + 1);
    for b in trimmed_no_trailing.bytes() {
        let mut carry = u32::from(b - b'0');
        for limb in le_bytes.iter_mut() {
            let prod = u32::from(*limb) * 10 + carry;
            *limb = (prod & 0xFF) as u8;
            carry = prod >> 8;
        }
        while carry > 0 {
            le_bytes.push((carry & 0xFF) as u8);
            carry >>= 8;
        }
    }
    le_bytes.reverse();

    Some((is_neg, le_bytes, exp))
}

#[inline]
fn varuint_len(val: u64) -> usize {
    if val == 0 {
        1
    } else {
        let bits = 64 - val.leading_zeros() as usize;
        bits.div_ceil(7)
    }
}

#[inline]
fn typed_encoded_len(payload_len: usize) -> usize {
    if payload_len < 14 {
        1 + payload_len
    } else {
        1 + varuint_len(payload_len as u64) + payload_len
    }
}

fn decimal_payload_len(s: &str) -> usize {
    let Some((_, mag_bytes, exp)) = parse_decimal_wide(s) else {
        return 1;
    };
    if mag_bytes.is_empty() {
        return 1;
    }
    let (_, exp_len) = encode_varint_buf(exp as i64);
    let needs_sign_byte = (mag_bytes[0] & 0x80) != 0;
    exp_len + mag_bytes.len() + usize::from(needs_sign_byte)
}

fn collect_container_sizes(val: &IonValue, sizes: &mut Vec<usize>) -> usize {
    match val {
        IonValue::Null | IonValue::Bool(_) => 1,
        IonValue::Int(n) => {
            if *n == 0 {
                1
            } else {
                let mag = if *n >= 0 { *n as u64 } else { n.unsigned_abs() };
                let (_, len) = IonWriter::int_to_big_endian_buf(mag);
                typed_encoded_len(len)
            }
        }
        IonValue::Float(f) => {
            if *f == 0.0 && !f.is_sign_negative() {
                1
            } else {
                9
            }
        }
        IonValue::Decimal(s) => typed_encoded_len(decimal_payload_len(s)),
        IonValue::String(s) => typed_encoded_len(s.len()),
        IonValue::Symbol(sid) => {
            if *sid == 0 {
                1
            } else {
                let (_, len) = IonWriter::int_to_big_endian_buf(*sid as u64);
                typed_encoded_len(len)
            }
        }
        IonValue::Blob(b) => typed_encoded_len(b.len()),
        IonValue::List(items) => {
            let slot = sizes.len();
            sizes.push(0);
            let mut payload_len = 0usize;
            for item in items {
                payload_len += collect_container_sizes(item, sizes);
            }
            sizes[slot] = payload_len;
            typed_encoded_len(payload_len)
        }
        IonValue::Struct(fields) => {
            let slot = sizes.len();
            sizes.push(0);
            let mut payload_len = 0usize;
            for (sid, v) in fields {
                payload_len += varuint_len(*sid as u64) + collect_container_sizes(v, sizes);
            }
            sizes[slot] = payload_len;
            typed_encoded_len(payload_len)
        }
        IonValue::Annotated(ann, inner) => {
            if ann.is_empty() {
                collect_container_sizes(inner, sizes)
            } else {
                let slot = sizes.len();
                sizes.push(0);
                let ann_bytes_len: usize = ann.iter().map(|&a| varuint_len(a as u64)).sum();
                let ann_len_count = varuint_len(ann_bytes_len as u64);
                let payload_len =
                    ann_len_count + ann_bytes_len + collect_container_sizes(inner, sizes);
                sizes[slot] = payload_len;
                typed_encoded_len(payload_len)
            }
        }
    }
}

impl IonWriter {
    /// Creates a new empty `IonWriter`.
    pub fn new() -> Self {
        Self { buf: Vec::new() }
    }

    /// Creates an `IonWriter` with pre-allocated buffer capacity.
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            buf: Vec::with_capacity(capacity),
        }
    }

    /// Returns the accumulated raw bytes.
    pub fn to_bytes(&self) -> &[u8] {
        &self.buf
    }

    /// Consumes the writer and returns the internal byte vector.
    pub fn into_bytes(self) -> Vec<u8> {
        self.buf
    }

    /// Writes the 4-byte Ion Binary Version Marker (1.0).
    pub fn write_bvm(&mut self) {
        self.buf.extend_from_slice(&ION_BVM);
    }

    /// Serializes an `IonValue` into binary Ion in a single forward pass with exact
    /// container headers (zero intermediate `copy_within` shifts).
    pub fn write_value(&mut self, val: &IonValue) {
        match val {
            IonValue::Null => self.buf.push(0x0F),
            IonValue::Bool(b) => self.buf.push(if *b { 0x11 } else { 0x10 }),
            IonValue::Int(n) => {
                if *n >= 0 {
                    self.write_posint(*n as u64);
                } else {
                    self.write_negint(n.unsigned_abs());
                }
            }
            IonValue::Float(f) => self.write_float(*f),
            IonValue::Decimal(s) => self.write_decimal(s),
            IonValue::String(s) => self.write_string(s),
            IonValue::Symbol(sid) => self.write_symbol(*sid),
            IonValue::Blob(b) => self.write_blob(b),
            IonValue::Annotated(ann, inner) if ann.is_empty() => self.write_value(inner),
            IonValue::List(_) | IonValue::Struct(_) | IonValue::Annotated(_, _) => {
                let mut sizes = Vec::new();
                let total_len = collect_container_sizes(val, &mut sizes);
                self.buf.reserve(total_len);
                let mut size_idx = 0usize;
                self.write_value_with_sizes(val, &sizes, &mut size_idx);
                debug_assert_eq!(size_idx, sizes.len());
            }
        }
    }

    fn write_value_with_sizes(&mut self, val: &IonValue, sizes: &[usize], size_idx: &mut usize) {
        match val {
            IonValue::Null => self.buf.push(0x0F),
            IonValue::Bool(b) => self.buf.push(if *b { 0x11 } else { 0x10 }),
            IonValue::Int(n) => {
                if *n >= 0 {
                    self.write_posint(*n as u64);
                } else {
                    self.write_negint(n.unsigned_abs());
                }
            }
            IonValue::Float(f) => self.write_float(*f),
            IonValue::Decimal(s) => self.write_decimal(s),
            IonValue::String(s) => self.write_string(s),
            IonValue::Symbol(sid) => self.write_symbol(*sid),
            IonValue::Blob(b) => self.write_blob(b),
            IonValue::List(items) => {
                let payload_len = sizes[*size_idx];
                *size_idx += 1;
                self.write_container_header(0xB0, payload_len);
                for item in items {
                    self.write_value_with_sizes(item, sizes, size_idx);
                }
            }
            IonValue::Struct(fields) => {
                let payload_len = sizes[*size_idx];
                *size_idx += 1;
                self.write_container_header(0xD0, payload_len);
                for (sid, v) in fields {
                    let (sid_bytes, sid_len) = encode_varuint_buf(*sid as u64);
                    self.buf.extend_from_slice(&sid_bytes[..sid_len]);
                    self.write_value_with_sizes(v, sizes, size_idx);
                }
            }
            IonValue::Annotated(ann, inner) => {
                if ann.is_empty() {
                    self.write_value_with_sizes(inner, sizes, size_idx);
                } else {
                    let payload_len = sizes[*size_idx];
                    *size_idx += 1;
                    self.write_annotated_with_sizes(ann, inner, payload_len, sizes, size_idx);
                }
            }
        }
    }

    #[inline]
    fn write_container_header(&mut self, type_nibble: u8, payload_len: usize) {
        if payload_len < 14 {
            self.buf.push(type_nibble | (payload_len as u8));
        } else {
            self.buf.push(type_nibble | 0x0E);
            let (len_bytes, len_count) = encode_varuint_buf(payload_len as u64);
            self.buf.extend_from_slice(&len_bytes[..len_count]);
        }
    }

    fn write_annotated_with_sizes(
        &mut self,
        annotations: &[u32],
        inner: &IonValue,
        payload_len: usize,
        sizes: &[usize],
        size_idx: &mut usize,
    ) {
        let mut ann_stack = [0u8; 32];
        let mut ann_stack_len = 0usize;
        let mut ann_heap: Option<Vec<u8>> = None;

        for &ann in annotations {
            let (sid_bytes, sid_len) = encode_varuint_buf(ann as u64);
            if let Some(ref mut heap) = ann_heap {
                heap.extend_from_slice(&sid_bytes[..sid_len]);
            } else if ann_stack_len + sid_len <= ann_stack.len() {
                ann_stack[ann_stack_len..ann_stack_len + sid_len]
                    .copy_from_slice(&sid_bytes[..sid_len]);
                ann_stack_len += sid_len;
            } else {
                let mut heap = Vec::with_capacity(ann_stack_len + sid_len + 16);
                heap.extend_from_slice(&ann_stack[..ann_stack_len]);
                heap.extend_from_slice(&sid_bytes[..sid_len]);
                ann_heap = Some(heap);
            }
        }

        let ann_slice: &[u8] = match ann_heap {
            Some(ref heap) => heap.as_slice(),
            None => &ann_stack[..ann_stack_len],
        };
        let (ann_len_bytes, ann_len_count) = encode_varuint_buf(ann_slice.len() as u64);

        self.write_container_header(0xE0, payload_len);
        self.buf.extend_from_slice(&ann_len_bytes[..ann_len_count]);
        self.buf.extend_from_slice(ann_slice);
        self.write_value_with_sizes(inner, sizes, size_idx);
    }

    /// Serializes an Ion Decimal (type 5) with VarInt exponent and sign-magnitude coefficient.
    ///
    /// Returns `Err(IonError::MalformedIon(_))` if `s` cannot be parsed as a valid Ion decimal.
    pub fn try_write_decimal(&mut self, s: &str) -> Result<(), IonError> {
        let (is_neg_coef, mag_bytes, exp) = parse_decimal_wide(s)
            .ok_or_else(|| IonError::MalformedIon(format!("invalid decimal literal: '{s}'")))?;

        if mag_bytes.is_empty() {
            // Zero: single byte with exponent 0 (0x80 in VarInt).
            // IonReader strips the sign when magnitude == 0, so negative zero matches [0x80].
            self.write_typed_bytes(0x50, &[0x80]);
            return Ok(());
        }

        // 1. Exponent as VarInt (signed)
        let (exp_bytes, exp_len) = encode_varint_buf(exp as i64);
        // 2. Coefficient as signed Int (big-endian sign-magnitude encoding)
        let needs_sign_byte = (mag_bytes[0] & 0x80) != 0;
        let mut payload =
            Vec::with_capacity(exp_len + mag_bytes.len() + usize::from(needs_sign_byte));
        payload.extend_from_slice(&exp_bytes[..exp_len]);
        if needs_sign_byte {
            payload.push(if is_neg_coef { 0x80 } else { 0x00 });
            payload.extend_from_slice(&mag_bytes);
        } else {
            payload.push(if is_neg_coef {
                mag_bytes[0] | 0x80
            } else {
                mag_bytes[0]
            });
            payload.extend_from_slice(&mag_bytes[1..]);
        }

        self.write_typed_bytes(0x50, &payload);
        Ok(())
    }

    /// Serializes an Ion Decimal (type 5) with VarInt exponent and sign-magnitude coefficient.
    ///
    /// Delegates to [`Self::try_write_decimal`]; on unparseable inputs, falls back to emitting
    /// Ion decimal zero (`[0x80]`) for backwards compatibility.
    pub fn write_decimal(&mut self, s: &str) {
        if self.try_write_decimal(s).is_err() {
            self.write_typed_bytes(0x50, &[0x80]);
        }
    }

    /// Serializes an annotated value (Type descriptor 0xEE: length + ann_length + annotations + value).
    /// If `annotations` is empty, delegates directly to `write_value` per Ion 1.0 rules.
    pub fn write_annotated_value(&mut self, annotations: &[u32], val: &IonValue) {
        if annotations.is_empty() {
            self.write_value(val);
            return;
        }
        let mut sizes = Vec::new();
        let inner_len = collect_container_sizes(val, &mut sizes);
        let ann_bytes_len: usize = annotations.iter().map(|&a| varuint_len(a as u64)).sum();
        let ann_len_count = varuint_len(ann_bytes_len as u64);
        let payload_len = ann_len_count + ann_bytes_len + inner_len;
        let total_len = typed_encoded_len(payload_len);
        self.buf.reserve(total_len);
        let mut size_idx = 0usize;
        self.write_annotated_with_sizes(annotations, val, payload_len, &sizes, &mut size_idx);
        debug_assert_eq!(size_idx, sizes.len());
    }

    fn write_float(&mut self, val: f64) {
        if val == 0.0 && !val.is_sign_negative() {
            self.buf.push(0x40);
            return;
        }
        self.buf.push(0x48);
        self.buf.extend_from_slice(&val.to_be_bytes());
    }

    fn write_posint(&mut self, val: u64) {
        if val == 0 {
            self.buf.push(0x20);
            return;
        }
        let (bytes, len) = Self::int_to_big_endian_buf(val);
        self.write_typed_bytes(0x20, &bytes[..len]);
    }

    fn write_negint(&mut self, magnitude: u64) {
        let (bytes, len) = Self::int_to_big_endian_buf(magnitude);
        self.write_typed_bytes(0x30, &bytes[..len]);
    }

    fn write_string(&mut self, text: &str) {
        self.write_typed_bytes(0x80, text.as_bytes());
    }

    fn write_blob(&mut self, data: &[u8]) {
        self.write_typed_bytes(0xA0, data);
    }

    fn write_symbol(&mut self, sid: u32) {
        if sid == 0 {
            self.buf.push(0x70);
            return;
        }
        let (bytes, len) = Self::int_to_big_endian_buf(sid as u64);
        self.write_typed_bytes(0x70, &bytes[..len]);
    }

    fn write_typed_bytes(&mut self, type_nibble: u8, payload: &[u8]) {
        let length = payload.len();
        if length < 14 {
            self.buf.push(type_nibble | (length as u8));
            self.buf.extend_from_slice(payload);
        } else {
            self.buf.push(type_nibble | 0x0E);
            let (len_bytes, len_count) = encode_varuint_buf(length as u64);
            self.buf.extend_from_slice(&len_bytes[..len_count]);
            self.buf.extend_from_slice(payload);
        }
    }

    /// Encodes a u64 into a zero-allocation fixed stack buffer `([u8; 8], usize)` in big-endian order.
    #[inline]
    pub fn int_to_big_endian_buf(val: u64) -> ([u8; 8], usize) {
        let be_bytes = val.to_be_bytes();
        let leading_zeros = be_bytes.iter().take_while(|&&b| b == 0).count();
        if leading_zeros == 8 {
            ([0; 8], 1)
        } else {
            let mut out = [0u8; 8];
            let len = 8 - leading_zeros;
            out[..len].copy_from_slice(&be_bytes[leading_zeros..]);
            (out, len)
        }
    }

    pub fn int_to_big_endian(val: u64) -> Vec<u8> {
        let (buf, len) = Self::int_to_big_endian_buf(val);
        buf[..len].to_vec()
    }
}

/// Errors that can occur during binary Ion deserialization.
#[derive(Debug, thiserror::Error, PartialEq)]
pub enum IonError {
    #[error("Unexpected end of Ion buffer at offset {0}")]
    UnexpectedEof(usize),
    #[error("Invalid Ion binary marker")]
    InvalidBvm,
    #[error("Unsupported or invalid Ion type descriptor 0x{0:02x} at offset {1}")]
    InvalidTypeDescriptor(u8, usize),
    #[error("Malformed VarUInt at offset {0}")]
    MalformedVarUInt(usize),
    #[error("Malformed UTF-8 string at offset {0}")]
    MalformedUtf8(usize),
    #[error("Malformed Ion payload: {0}")]
    MalformedIon(String),
}

/// Decodes an unsigned integer from Ion 7-bit variable-length unsigned integer (VarUInt).
pub fn decode_varuint(buf: &[u8], offset: &mut usize) -> Result<u64, IonError> {
    decode_varuint_bounded(buf, offset, buf.len())
}

fn decode_varuint_bounded(buf: &[u8], offset: &mut usize, limit: usize) -> Result<u64, IonError> {
    let end = limit.min(buf.len());
    let mut val: u64 = 0;
    let mut count = 0usize;
    while *offset < end {
        let b = buf[*offset];
        *offset += 1;
        count += 1;
        if count > 10 {
            return Err(IonError::MalformedIon(format!(
                "VarUInt sequence exceeded 10 bytes or overflowed at offset {}",
                *offset
            )));
        }
        val = val.checked_mul(128).ok_or_else(|| {
            IonError::MalformedIon(format!(
                "VarUInt sequence exceeded 10 bytes or overflowed at offset {}",
                *offset
            ))
        })?;
        val |= u64::from(b & 0x7F);
        if (b & 0x80) != 0 {
            return Ok(val);
        }
    }
    Err(IonError::UnexpectedEof(*offset))
}

/// Decodes a signed integer from Ion variable-length signed integer (VarInt).
pub fn decode_varint_slice(buf: &[u8], offset: &mut usize) -> Result<i64, IonError> {
    if *offset >= buf.len() {
        return Err(IonError::UnexpectedEof(*offset));
    }
    let first = buf[*offset];
    *offset += 1;
    let is_neg = (first & 0x40) != 0;
    let mut mag: u64 = u64::from(first & 0x3F);
    if (first & 0x80) != 0 {
        let val =
            i64::try_from(mag).map_err(|_| IonError::MalformedIon("VarInt overflow".into()))?;
        return if is_neg {
            val.checked_neg()
                .ok_or_else(|| IonError::MalformedIon("VarInt underflow".into()))
        } else {
            Ok(val)
        };
    }
    let mut count = 1usize;
    while *offset < buf.len() {
        count += 1;
        if count > 10 {
            return Err(IonError::MalformedIon(
                "VarInt exceeds 10 bytes or overflows".into(),
            ));
        }
        let b = buf[*offset];
        *offset += 1;
        mag = mag
            .checked_mul(128)
            .ok_or_else(|| IonError::MalformedIon("VarInt shift overflow".into()))?;
        mag |= u64::from(b & 0x7F);
        if (b & 0x80) != 0 {
            if is_neg {
                if mag == (i64::MAX as u64) + 1 {
                    return Ok(i64::MIN);
                }
                let pos = i64::try_from(mag)
                    .map_err(|_| IonError::MalformedIon("VarInt underflow".into()))?;
                return pos
                    .checked_neg()
                    .ok_or_else(|| IonError::MalformedIon("VarInt underflow".into()));
            } else {
                return i64::try_from(mag)
                    .map_err(|_| IonError::MalformedIon("VarInt overflow".into()));
            }
        }
    }
    Err(IonError::UnexpectedEof(*offset))
}

#[inline]
fn is_nop_pad(td: u8) -> bool {
    (td >> 4) == 0 && td != 0x0F
}

/// Binary Amazon Ion deserializer.
pub struct IonReader<'a> {
    buf: &'a [u8],
    offset: usize,
    depth: usize,
    nodes_decoded: usize,
    max_nodes: usize,
}

impl<'a> IonReader<'a> {
    pub const MAX_RECURSION_DEPTH: usize = 128;

    /// Creates a new `IonReader` with `DEFAULT_MAX_NODES`. Automatically skips the Ion BVM header if present.
    pub fn new(buf: &'a [u8]) -> Self {
        Self::with_max_nodes(buf, DEFAULT_MAX_NODES)
    }

    /// Creates a new `IonReader` enforcing a strict decoded-node budget `max_nodes`.
    /// Automatically skips the Ion BVM header if present.
    pub fn with_max_nodes(buf: &'a [u8], max_nodes: usize) -> Self {
        let mut offset = 0;
        if buf.starts_with(&ION_BVM) {
            offset = 4;
        }
        Self {
            buf,
            offset,
            depth: 0,
            nodes_decoded: 0,
            max_nodes,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.offset >= self.buf.len()
    }

    pub fn offset(&self) -> usize {
        self.offset
    }

    /// Skips any valid Ion NOP padding starting at the current offset up to the end of the buffer.
    pub fn skip_nop_pads_to_end(&mut self) -> Result<(), IonError> {
        self.skip_nop_pads(self.buf.len())
    }

    fn skip_single_nop_pad(&mut self, limit: usize) -> Result<bool, IonError> {
        if self.offset >= limit {
            return Ok(false);
        }
        let td = self.buf[self.offset];
        if !is_nop_pad(td) {
            return Ok(false);
        }
        self.offset += 1;
        let pad_len = if td == 0x00 {
            0usize
        } else if td <= 0x0D {
            usize::from(td)
        } else {
            let len_u64 = decode_varuint_bounded(self.buf, &mut self.offset, limit)?;
            usize::try_from(len_u64).map_err(|_| {
                IonError::MalformedIon(format!("NOP pad length {} exceeds usize::MAX", len_u64))
            })?
        };
        let pad_end = self
            .offset
            .checked_add(pad_len)
            .filter(|&end| end <= limit)
            .ok_or(IonError::UnexpectedEof(limit))?;
        self.offset = pad_end;
        Ok(true)
    }

    fn skip_nop_pads(&mut self, limit: usize) -> Result<(), IonError> {
        while self.skip_single_nop_pad(limit)? {}
        Ok(())
    }

    /// Decodes all top-level values until end of buffer.
    pub fn decode_all(&mut self) -> Result<Vec<IonValue>, IonError> {
        let mut values = Vec::new();
        let limit = self.buf.len();
        loop {
            self.skip_nop_pads(limit)?;
            if self.offset >= limit {
                break;
            }
            values.push(self.decode_value()?);
        }
        Ok(values)
    }

    /// Decodes a single Ion value at current offset.
    pub fn decode_value(&mut self) -> Result<IonValue, IonError> {
        self.decode_value_bounded(self.buf.len())
    }

    /// Decodes a single Ion value strictly bounded within `limit` bytes.
    fn decode_value_bounded(&mut self, limit: usize) -> Result<IonValue, IonError> {
        self.nodes_decoded = self.nodes_decoded.saturating_add(1);
        if self.nodes_decoded > self.max_nodes {
            return Err(IonError::MalformedIon(format!(
                "Ion node budget exceeded ({} > {})",
                self.nodes_decoded, self.max_nodes
            )));
        }
        if self.depth > Self::MAX_RECURSION_DEPTH {
            return Err(IonError::MalformedIon(
                "Recursion depth limit exceeded".into(),
            ));
        }
        self.skip_nop_pads(limit)?;
        if self.offset >= limit {
            return Err(IonError::UnexpectedEof(self.offset));
        }

        let start_offset = self.offset;
        let td = self.buf[self.offset];
        self.offset += 1;

        let type_code = td >> 4;
        let len_nibble = td & 0x0F;

        if type_code == 0xF || (type_code == 0xE && len_nibble == 0x0F) {
            return Err(IonError::InvalidTypeDescriptor(td, start_offset));
        }
        if type_code == 0x1 && !matches!(len_nibble, 0x0 | 0x1 | 0xF) {
            return Err(IonError::InvalidTypeDescriptor(td, start_offset));
        }
        if type_code == 0x4 && len_nibble == 0x0E {
            return Err(IonError::InvalidTypeDescriptor(td, start_offset));
        }

        let content_len = if type_code == 0x0 || type_code == 0x1 {
            0
        } else if len_nibble == 0x0E || (type_code == 0xD && len_nibble == 0x01) {
            let len_u64 = decode_varuint_bounded(self.buf, &mut self.offset, limit)?;
            usize::try_from(len_u64).map_err(|_| {
                IonError::MalformedIon(format!("Ion value length {} exceeds usize::MAX", len_u64))
            })?
        } else if len_nibble == 0x0F {
            0
        } else {
            usize::from(len_nibble)
        };

        if len_nibble == 0x0F && type_code != 0x01 {
            return Ok(IonValue::Null);
        }

        let payload_end = self
            .offset
            .checked_add(content_len)
            .filter(|&end| end <= limit)
            .ok_or(IonError::UnexpectedEof(limit))?;

        let payload_start = self.offset;

        let val = match type_code {
            0x0 => IonValue::Null,
            0x1 => {
                if len_nibble == 0x0F {
                    IonValue::Null
                } else {
                    IonValue::Bool(len_nibble == 1)
                }
            }
            0x2 => {
                if content_len > 8 {
                    return Err(IonError::MalformedIon(format!(
                        "Integer payload exceeds 64 bits (length {})",
                        content_len
                    )));
                }
                let mut int_val: u64 = 0;
                for i in 0..content_len {
                    int_val = (int_val << 8) | u64::from(self.buf[payload_start + i]);
                }
                self.offset = payload_end;
                let signed = i64::try_from(int_val).map_err(|_| {
                    IonError::MalformedIon(format!(
                        "Positive integer {} overflows i64::MAX",
                        int_val
                    ))
                })?;
                IonValue::Int(signed)
            }
            0x3 => {
                if content_len == 0 {
                    return Err(IonError::InvalidTypeDescriptor(td, start_offset));
                }
                if content_len > 8 {
                    return Err(IonError::MalformedIon(format!(
                        "Negative integer payload exceeds 64 bits (length {})",
                        content_len
                    )));
                }
                let mut int_val: u64 = 0;
                for i in 0..content_len {
                    int_val = (int_val << 8) | u64::from(self.buf[payload_start + i]);
                }
                self.offset = payload_end;
                let signed = if int_val == (i64::MAX as u64) + 1 {
                    i64::MIN
                } else {
                    let pos = i64::try_from(int_val).map_err(|_| {
                        IonError::MalformedIon(format!(
                            "Negative integer -{} overflows i64::MIN",
                            int_val
                        ))
                    })?;
                    pos.checked_neg().ok_or_else(|| {
                        IonError::MalformedIon("Negative integer negation overflow".into())
                    })?
                };
                IonValue::Int(signed)
            }
            0x4 => {
                let f_val = if content_len == 0 {
                    0.0
                } else if content_len == 4 {
                    let mut b = [0u8; 4];
                    b.copy_from_slice(&self.buf[payload_start..payload_end]);
                    f64::from(f32::from_be_bytes(b))
                } else if content_len == 8 {
                    let mut b = [0u8; 8];
                    b.copy_from_slice(&self.buf[payload_start..payload_end]);
                    f64::from_be_bytes(b)
                } else {
                    return Err(IonError::MalformedIon(format!(
                        "Invalid Ion float length: {}",
                        content_len
                    )));
                };
                self.offset = payload_end;
                IonValue::Float(f_val)
            }
            0x5 => {
                if content_len == 0 {
                    self.offset = payload_end;
                    IonValue::Decimal("0".to_string())
                } else {
                    let mut cur = payload_start;
                    let exp = decode_varint_slice(self.buf, &mut cur)?;
                    if cur > payload_end {
                        return Err(IonError::MalformedIon(format!(
                            "Decimal exponent VarInt extends beyond payload boundary: cur {} > end {}",
                            cur, payload_end
                        )));
                    }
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
                }
            }
            0x7 => {
                if content_len > 4 {
                    return Err(IonError::MalformedIon(format!(
                        "Symbol ID payload exceeds 4 bytes (length {})",
                        content_len
                    )));
                }
                let mut sid: u32 = 0;
                for i in 0..content_len {
                    sid = (sid << 8) | u32::from(self.buf[payload_start + i]);
                }
                self.offset = payload_end;
                IonValue::Symbol(sid)
            }
            0x8 => {
                let s = std::str::from_utf8(&self.buf[payload_start..payload_end])
                    .map_err(|_| IonError::MalformedUtf8(payload_start))?
                    .to_string();
                self.offset = payload_end;
                IonValue::String(s)
            }
            0x9 | 0xA => {
                let b = self.buf[payload_start..payload_end].to_vec();
                self.offset = payload_end;
                IonValue::Blob(b)
            }
            0xB | 0xC => {
                self.offset = payload_start;
                self.depth += 1;
                let mut items = Vec::new();
                loop {
                    self.skip_nop_pads(payload_end)?;
                    if self.offset >= payload_end {
                        break;
                    }
                    items.push(self.decode_value_bounded(payload_end)?);
                }
                self.depth -= 1;
                if self.offset != payload_end {
                    return Err(IonError::MalformedIon(format!(
                        "Ion container child values length mismatch: offset {} != end {}",
                        self.offset, payload_end
                    )));
                }
                IonValue::List(items)
            }
            0xD => {
                self.offset = payload_start;
                self.depth += 1;
                let mut fields = Vec::new();
                while self.offset < payload_end {
                    let field_id_u64 =
                        decode_varuint_bounded(self.buf, &mut self.offset, payload_end)?;
                    let field_id = u32::try_from(field_id_u64).map_err(|_| {
                        IonError::MalformedIon(format!(
                            "Struct field SID {} exceeds u32::MAX",
                            field_id_u64
                        ))
                    })?;
                    if self.offset < payload_end && is_nop_pad(self.buf[self.offset]) {
                        self.nodes_decoded = self.nodes_decoded.saturating_add(1);
                        if self.nodes_decoded > self.max_nodes {
                            return Err(IonError::MalformedIon(format!(
                                "Ion node budget exceeded ({} > {})",
                                self.nodes_decoded, self.max_nodes
                            )));
                        }
                        self.skip_single_nop_pad(payload_end)?;
                        continue;
                    }
                    let field_val = self.decode_value_bounded(payload_end)?;
                    fields.push((field_id, field_val));
                }
                self.depth -= 1;
                if self.offset != payload_end {
                    return Err(IonError::MalformedIon(format!(
                        "Ion struct child values length mismatch: offset {} != end {}",
                        self.offset, payload_end
                    )));
                }
                IonValue::Struct(fields)
            }
            0xE => {
                self.offset = payload_start;
                let annot_len_u64 =
                    decode_varuint_bounded(self.buf, &mut self.offset, payload_end)?;
                let annot_length = usize::try_from(annot_len_u64).map_err(|_| {
                    IonError::MalformedIon(format!(
                        "Annotation length {} exceeds usize::MAX",
                        annot_len_u64
                    ))
                })?;
                if annot_length == 0 {
                    return Err(IonError::MalformedIon(
                        "Annotation length must be greater than zero".into(),
                    ));
                }
                let annot_end = self
                    .offset
                    .checked_add(annot_length)
                    .filter(|&end| end <= payload_end)
                    .ok_or(IonError::UnexpectedEof(payload_end))?;
                let mut annotations = Vec::new();
                while self.offset < annot_end {
                    let annot_id_u64 =
                        decode_varuint_bounded(self.buf, &mut self.offset, annot_end)?;
                    let annot_id = u32::try_from(annot_id_u64).map_err(|_| {
                        IonError::MalformedIon(format!(
                            "Annotation SID {} exceeds u32::MAX",
                            annot_id_u64
                        ))
                    })?;
                    annotations.push(annot_id);
                }
                if self.offset != annot_end || annotations.is_empty() {
                    return Err(IonError::MalformedIon(
                        "Malformed Ion annotation symbol sequence".into(),
                    ));
                }
                if self.offset < payload_end && is_nop_pad(self.buf[self.offset]) {
                    return Err(IonError::MalformedIon(
                        "NOP pad is not permitted inside Ion annotation wrapper".into(),
                    ));
                }
                self.depth += 1;
                let wrapped_val = self.decode_value_bounded(payload_end)?;
                self.depth -= 1;
                if matches!(wrapped_val, IonValue::Annotated(_, _)) {
                    return Err(IonError::MalformedIon(
                        "Nested Ion annotation wrappers are not permitted".into(),
                    ));
                }
                if self.offset != payload_end {
                    return Err(IonError::MalformedIon(format!(
                        "Ion annotated child value length mismatch: offset {} != end {}",
                        self.offset, payload_end
                    )));
                }
                IonValue::Annotated(annotations, Box::new(wrapped_val))
            }
            _ => {
                return Err(IonError::InvalidTypeDescriptor(td, start_offset));
            }
        };

        Ok(val)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_varuint_zero() {
        assert_eq!(encode_varuint(0), vec![0x80]);
    }

    #[test]
    fn test_varuint_small_integers() {
        assert_eq!(encode_varuint(1), vec![0x81]);
        assert_eq!(encode_varuint(127), vec![0xff]);
    }

    #[test]
    fn test_varuint_multi_byte_boundaries() {
        // 128 = 0x01, 0x00 with terminal bit set on 2nd byte -> [0x01, 0x80]
        assert_eq!(encode_varuint(128), vec![0x01, 0x80]);
        // 16383 (0x3FFF) -> [0x7f, 0xff]
        assert_eq!(encode_varuint(16383), vec![0x7f, 0xff]);
        // 16384 (0x4000) -> 3 bytes: 1, 0, 0 -> [0x01, 0x00, 0x80]
        assert_eq!(encode_varuint(16384), vec![0x01, 0x00, 0x80]);
    }

    #[test]
    fn test_wrap_enty_header_structure() {
        let payload = b"test_payload_12345";
        let wrapped = wrap_enty_header(payload, 1);

        assert_eq!(wrapped.len(), 21 + payload.len());
        assert_eq!(&wrapped[0..4], MAGIC_ENTY);
        // Version 1 (uint16_le)
        assert_eq!(&wrapped[4..6], &[0x01, 0x00]);
        // Header length 21 (uint32_le)
        assert_eq!(&wrapped[6..10], &[0x15, 0x00, 0x00, 0x00]);
        // Header Ion
        assert_eq!(&wrapped[10..21], &ENTY_HEADER_ION);
        // Payload
        assert_eq!(&wrapped[21..], payload);
    }

    #[test]
    fn test_writer_bvm() {
        let mut writer = IonWriter::new();
        writer.write_bvm();
        assert_eq!(writer.to_bytes(), &ION_BVM);
    }

    #[test]
    fn test_writer_primitives_parity() {
        let mut writer = IonWriter::new();
        writer.write_bvm();

        let test_struct = IonValue::Struct(vec![
            (10, IonValue::String("English".to_string())),
            (16, IonValue::Int(42)),
            (17, IonValue::Int(-15)),
            (20, IonValue::Bool(true)),
            (21, IonValue::Bool(false)),
            (22, IonValue::Null),
            (25, IonValue::Blob(b"binary_blob".to_vec())),
            (
                30,
                IonValue::List(vec![
                    IonValue::Int(1),
                    IonValue::Int(2),
                    IonValue::String("item".to_string()),
                    IonValue::Bool(true),
                ]),
            ),
            (40, IonValue::Symbol(123)),
        ]);

        writer.write_value(&test_struct);
        let raw = writer.to_bytes();

        let expected_bytes: &[u8] = &[
            224, 1, 0, 234, 222, 177, 138, 135, 69, 110, 103, 108, 105, 115, 104, 144, 33, 42, 145,
            49, 15, 148, 17, 149, 16, 150, 15, 153, 171, 98, 105, 110, 97, 114, 121, 95, 98, 108,
            111, 98, 158, 186, 33, 1, 33, 2, 132, 105, 116, 101, 109, 17, 168, 113, 123,
        ];
        assert_eq!(raw, expected_bytes);
    }

    #[test]
    fn test_ion_decimal_and_annotated_encoding() {
        let mut w1 = IonWriter::new();
        w1.write_value(&IonValue::Decimal("1.0".to_string()));
        assert_eq!(w1.to_bytes(), &[82, 128, 1]);

        let mut w2 = IonWriter::new();
        w2.write_value(&IonValue::Decimal("1.2".to_string()));
        assert_eq!(w2.to_bytes(), &[82, 193, 12]);

        let mut w4 = IonWriter::new();
        w4.write_value(&IonValue::Decimal("1.35".to_string()));
        let mut reader = IonReader::new(w4.to_bytes());
        let val = reader.decode_value().unwrap();
        assert_eq!(val, IonValue::Decimal("1.35".to_string()));

        let mut w5 = IonWriter::new();
        w5.write_value(&IonValue::Decimal("-0.05".to_string()));
        let mut reader2 = IonReader::new(w5.to_bytes());
        let val2 = reader2.decode_value().unwrap();
        assert_eq!(val2, IonValue::Decimal("-0.05".to_string()));

        let mut w3 = IonWriter::new();
        let ann = IonValue::Annotated(
            vec![593],
            Box::new(IonValue::List(vec![IonValue::Int(1), IonValue::Int(2)])),
        );
        w3.write_value(&ann);
        assert_eq!(w3.to_bytes(), &[232, 130, 4, 209, 180, 33, 1, 33, 2]);
    }

    #[test]
    fn test_ion_reader_roundtrip() {
        let mut writer = IonWriter::new();
        writer.write_bvm();

        let original_struct = IonValue::Struct(vec![
            (10, IonValue::String("English".to_string())),
            (16, IonValue::Int(42)),
            (17, IonValue::Int(-15)),
            (20, IonValue::Bool(true)),
            (21, IonValue::Bool(false)),
            (22, IonValue::Null),
            (25, IonValue::Blob(b"binary_blob".to_vec())),
            (
                30,
                IonValue::List(vec![
                    IonValue::Int(1),
                    IonValue::Int(2),
                    IonValue::String("item".to_string()),
                    IonValue::Bool(true),
                ]),
            ),
            (40, IonValue::Symbol(123)),
        ]);

        writer.write_value(&original_struct);
        let raw = writer.to_bytes();

        let mut reader = IonReader::new(raw);
        let decoded = reader.decode_value().expect("Decode failed");
        assert_eq!(decoded, original_struct);

        // Test annotated value roundtrip
        let mut w2 = IonWriter::new();
        let ann = IonValue::Annotated(
            vec![593],
            Box::new(IonValue::List(vec![IonValue::Int(1), IonValue::Int(2)])),
        );
        w2.write_value(&ann);
        let raw2 = w2.to_bytes();

        let mut r2 = IonReader::new(raw2);
        let decoded2 = r2.decode_value().expect("Decode annotated failed");
        assert_eq!(decoded2, ann);

        let underline_val = IonValue::Struct(vec![
            (173, IonValue::Symbol(863)),
            (23, IonValue::Bool(true)),
        ]);
        let mut w = IonWriter::new();
        w.write_bvm();
        w.write_value(&underline_val);
        let raw = w.into_bytes();
        println!("underline_val raw bytes: {:?}", raw);
        let mut r = IonReader::new(&raw);
        let dec = r.decode_value().expect("Decode underline failed");
        assert_eq!(dec, underline_val);
    }

    #[test]
    fn test_decode_varuint_length_bound() {
        // 12 bytes with no high bit set (all 0x01)
        let endless_varuint = [0x01u8; 12];
        let mut offset = 0;
        let err = decode_varuint(&endless_varuint, &mut offset).unwrap_err();
        match err {
            IonError::MalformedIon(msg) => {
                assert!(msg.contains("VarUInt sequence exceeded 10 bytes"));
            }
            _ => panic!("Expected MalformedIon, got {:?}", err),
        }
    }

    #[test]
    fn test_ion_reader_integer_overflow_and_negation() {
        // Type 0x2 (positive int) with length 9 (> 8 bytes)
        let invalid_pos_int = [0x2E, 0x89, 0, 0, 0, 0, 0, 0, 0, 0, 0]; // len 9 via 0x0E VarUInt
        let mut r1 = IonReader::new(&invalid_pos_int);
        assert!(matches!(r1.decode_value(), Err(IonError::MalformedIon(_))));

        // Type 0x3 (negative int) with length 9 (> 8 bytes)
        let invalid_neg_int = [0x3E, 0x89, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let mut r2 = IonReader::new(&invalid_neg_int);
        assert!(matches!(r2.decode_value(), Err(IonError::MalformedIon(_))));

        // Type 0x3 with magnitude 2^63 (0x80 0x00 0x00 0x00 0x00 0x00 0x00 0x00), which represents -2^63 = i64::MIN
        // Must not panic with debug integer negation overflow!
        let min_neg_int = [0x38, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        let mut r3 = IonReader::new(&min_neg_int);
        let val = r3
            .decode_value()
            .expect("Should decode i64::MIN without negation panic");
        assert_eq!(val, IonValue::Int(i64::MIN));
    }

    #[test]
    fn test_ion_recursion_depth_limit() {
        // Construct properly nested Ion lists exceeding MAX_RECURSION_DEPTH (128)
        let mut data = vec![0x20]; // innermost int 0 (1 byte)
        for _ in 0..135 {
            let mut wrapper = Vec::new();
            let len = data.len();
            if len < 14 {
                wrapper.push(0xB0 | (len as u8));
            } else {
                wrapper.push(0xBE);
                let (buf, blen) = encode_varuint_buf(len as u64);
                wrapper.extend_from_slice(&buf[..blen]);
            }
            wrapper.extend_from_slice(&data);
            data = wrapper;
        }

        let mut reader = IonReader::new(&data);
        let err = reader.decode_value().unwrap_err();
        match err {
            IonError::MalformedIon(msg) => {
                assert!(msg.contains("Recursion depth limit exceeded"));
            }
            _ => panic!("Expected MalformedIon for deep recursion, got {:?}", err),
        }
    }

    #[test]
    fn test_ion_decimal_negative_exponent_clamp() {
        // Type 0x5 Decimal: exponent = -100 (VarInt: 0x40 | 100 = 0x64 -> 0x80 | 0x64 = 0xE4? No, VarInt: sign bit is 0x40, stop bit is 0x80)
        // VarInt for -100:
        // is_neg: 1. 100 = 0x64.
        // In 1 byte: first & 0x40 is sign. (first & 0x3F) = 63. 100 > 63, so 2 bytes.
        // byte 0: 0x40 (sign) | (100 >> 7 = 0) = 0x40.
        // byte 1: 0x80 (stop) | (100 & 0x7F = 100) = 0xE4.
        // Total bytes for -100: [0x40, 0xE4].
        // Decimal descriptor: 0x53 (len 3: 2 exp bytes + 1 mantissa byte [0x81])
        let decimal_data = [0x53, 0x40, 0xE4, 0x81];
        let mut reader = IonReader::new(&decimal_data);
        let err = reader.decode_value().unwrap_err();
        match err {
            IonError::MalformedIon(msg) => {
                assert!(msg.contains("Decimal shift exceeds bound"));
            }
            _ => panic!("Expected MalformedIon for decimal shift, got {:?}", err),
        }
    }

    #[test]
    fn test_ion_negation_i64_min() {
        // VarInt decoding with 10 byte limit
        let endless_varint = [0x01u8; 12];
        let mut offset = 0;
        let err = decode_varint_slice(&endless_varint, &mut offset).unwrap_err();
        assert!(matches!(err, IonError::MalformedIon(_)));
    }

    #[test]
    fn test_ion_rejects_truncated_decimal_without_panic() {
        // Decimal descriptor 0x51: declared content_len = 1 byte.
        // VarInt exponent is multi-byte [0x01, 0x81] (2 bytes).
        // decode_varint_slice advances cur to 3, but payload_end is 2.
        // Must return Err instead of slicing out of bounds panic!
        let malformed = [0x51, 0x01, 0x81];
        let mut reader = IonReader::new(&malformed);
        let err = reader.decode_value().unwrap_err();
        assert!(matches!(err, IonError::MalformedIon(_)));
    }

    #[test]
    fn test_ion_varuint_varint_no_shift_overflow_panic() {
        // 10 bytes with all bits set (0x7F): would overflow u64 on 10th shift
        let overflow_bytes = [0x7Fu8; 10];
        let mut offset = 0;
        let err_u = decode_varuint(&overflow_bytes, &mut offset).unwrap_err();
        assert!(matches!(err_u, IonError::MalformedIon(_)));

        let mut offset_s = 0;
        let err_s = decode_varint_slice(&overflow_bytes, &mut offset_s).unwrap_err();
        assert!(matches!(err_s, IonError::MalformedIon(_)));
    }

    #[test]
    fn test_ion_annotation_length_overflow_rejected() {
        // Type 0xEE (Annotated with VarUInt length).
        // declared payload_len = 5 (via VarUInt 0x85).
        // annot_length = 10 (via VarUInt 0x8A > 5).
        let malformed_annot = [0xEE, 0x85, 0x8A, 0x01, 0x02, 0x03, 0x04];
        let mut reader = IonReader::new(&malformed_annot);
        let err = reader.decode_value().unwrap_err();
        assert!(matches!(err, IonError::UnexpectedEof(_)));
    }

    #[test]
    fn test_ion_decimal_checked_scaling() {
        let mut writer = IonWriter::new();
        // Huge exponent or float representation must not panic
        writer.write_decimal("1e100");
        writer.write_decimal("-1e100");
        writer.write_decimal("NaN");
        writer.write_decimal("Infinity");
        writer.write_decimal("0.0000000000001");
        let bytes = writer.into_bytes();
        assert!(!bytes.is_empty());
    }

    #[test]
    fn test_ion_write_struct_direct_roundtrip() {
        let mut writer = IonWriter::new();
        let fields = vec![
            (10, IonValue::String("hello".to_string())),
            (20, IonValue::Int(42)),
            (30, IonValue::Bool(true)),
            (
                40,
                IonValue::List(vec![
                    IonValue::Int(1),
                    IonValue::Int(2),
                    IonValue::String("sub".to_string()),
                ]),
            ),
            (
                50,
                IonValue::Struct(vec![
                    (1, IonValue::Symbol(150)),
                    (2, IonValue::String("nested".to_string())),
                ]),
            ),
        ];

        writer.write_value(&IonValue::Struct(fields));
        let bytes = writer.to_bytes();

        let mut reader = IonReader::new(bytes);
        let decoded = reader.decode_value().unwrap();

        match decoded {
            IonValue::Struct(decoded_fields) => {
                assert_eq!(decoded_fields.len(), 5);
                assert_eq!(decoded_fields[0].0, 10);
                assert_eq!(decoded_fields[0].1, IonValue::String("hello".to_string()));
                assert_eq!(decoded_fields[1].0, 20);
                assert_eq!(decoded_fields[1].1, IonValue::Int(42));
                assert_eq!(decoded_fields[2].0, 30);
                assert_eq!(decoded_fields[2].1, IonValue::Bool(true));
            }
            _ => panic!("Expected IonValue::Struct"),
        }
    }

    #[test]
    fn test_ion_container_bounds_rejection() {
        // Construct a list of declared length 5, but whose first child claims length 10
        let malformed: [u8; 7] = [
            0xB5, // List declaring 5 bytes of content
            0x8A, // String declaring 10 bytes of content (exceeds parent list bounds!)
            b'a', b'b', b'c', b'd', b'e',
        ];

        let mut reader = IonReader::new(&malformed);
        let result = reader.decode_value();
        assert!(
            result.is_err(),
            "Child element exceeding parent container bounds must return Err"
        );
    }

    #[test]
    fn test_ion_invalid_float_length_rejected() {
        // Ion Type 4 (Float) declaring length 3 (invalid, must be 0, 4, or 8)
        let malformed = [0x43, 0x01, 0x02, 0x03];
        let mut reader = IonReader::new(&malformed);
        let result = reader.decode_value();
        assert!(result.is_err());
        assert!(
            matches!(result.unwrap_err(), IonError::MalformedIon(msg) if msg.contains("Invalid Ion float length"))
        );
    }

    #[test]
    fn test_ion_nop_padding_vs_null_and_container_pads() {
        // 0x00 (1-byte pad) + 0x02 AA BB (3-byte pad) + 0x0E 81 CC (VarUInt 1-byte pad) + 0x0F (Null)
        let stream = [0x00, 0x02, 0xAA, 0xBB, 0x0E, 0x81, 0xCC, 0x0F];
        let mut r = IonReader::new(&stream);
        assert_eq!(r.decode_value().unwrap(), IonValue::Null);
        assert!(r.is_empty());

        // Stream consisting solely of NOPs must return UnexpectedEof when a value is required
        let nop_only = [0x00, 0x01, 0xFF, 0x0E, 0x82, 0x11, 0x22];
        let mut r_nop = IonReader::new(&nop_only);
        assert!(matches!(
            r_nop.decode_value(),
            Err(IonError::UnexpectedEof(_))
        ));

        // Truncated NOP pad inside container bounds must return UnexpectedEof
        let truncated_nop_in_list = [0xB2, 0x03, 0xAA]; // List len 2, NOP claims 3 bytes
        let mut r_trunc = IonReader::new(&truncated_nop_in_list);
        assert!(matches!(
            r_trunc.decode_value(),
            Err(IonError::UnexpectedEof(_))
        ));

        // List with leading and trailing NOP pads around Int(7) and Null (0x0F)
        let list_with_nops = [0xB7, 0x00, 0x21, 0x07, 0x0F, 0x02, 0xDE, 0xAD];
        let mut r_list = IonReader::new(&list_with_nops);
        assert_eq!(
            r_list.decode_value().unwrap(),
            IonValue::List(vec![IonValue::Int(7), IonValue::Null])
        );

        // Struct with NOP field ($0: 0x00) followed by SID 175 ([0x01, 0xAF]) and trailing NOP field
        let struct_with_nops = [
            0xD9, // Struct length 9
            0x80, 0x00, // $0: 1-byte NOP
            0x01, 0xAF, 0x21, 0x2A, // $175: 42
            0x80, 0x01, 0x99, // $0: 2-byte NOP
        ];
        let mut r_struct = IonReader::new(&struct_with_nops);
        assert_eq!(
            r_struct.decode_value().unwrap(),
            IonValue::Struct(vec![(175, IonValue::Int(42))])
        );
    }

    #[test]
    fn test_ion_sorted_struct_d1_and_bounded_fields() {
        // Sorted struct 0xD1 with VarUInt length 6 (0x86): {$10: 1, $175: true}
        let sorted_struct = [0xD1, 0x86, 0x8A, 0x21, 0x01, 0x01, 0xAF, 0x11];
        let mut r = IonReader::new(&sorted_struct);
        assert_eq!(
            r.decode_value().unwrap(),
            IonValue::Struct(vec![(10, IonValue::Int(1)), (175, IonValue::Bool(true))])
        );

        // Struct field VarUInt extending past struct payload_end must be rejected
        let truncated_field_sid = [0xD2, 0x01, 0x02, 0xAF, 0x20];
        let mut r_bad = IonReader::new(&truncated_field_sid);
        assert!(r_bad.decode_value().is_err());
    }

    #[test]
    fn test_ion_symbol_length_cap_and_annotation_strictness() {
        // Symbol length 5 (> 4 bytes) must return Err (both inline 0x75 and VarUInt 0x7E)
        let sym_too_long = [0x75, 0x00, 0x00, 0x00, 0x00, 0x01];
        let mut r_sym = IonReader::new(&sym_too_long);
        assert!(matches!(
            r_sym.decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        let sym_varuint_too_long = [0x7E, 0x85, 0x00, 0x00, 0x00, 0x00, 0x01];
        assert!(matches!(
            IonReader::new(&sym_varuint_too_long).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        let sym_varuint_valid = [0x7E, 0x82, 0x01, 0xAB];
        assert_eq!(
            IonReader::new(&sym_varuint_valid).decode_value().unwrap(),
            IonValue::Symbol(0x01AB)
        );

        // Annotation length == 0 must be rejected
        let empty_annot = [0xE2, 0x80, 0x20];
        assert!(matches!(
            IonReader::new(&empty_annot).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        // Annotation SID spanning past annot_end must be rejected
        let spanning_sid = [0xE4, 0x81, 0x01, 0x8A, 0x20];
        assert!(IonReader::new(&spanning_sid).decode_value().is_err());

        // Nested 0xE annotation wrapper must be rejected
        let nested_annot = [0xE6, 0x81, 0x8A, 0xE3, 0x81, 0x8B, 0x20];
        assert!(matches!(
            IonReader::new(&nested_annot).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        // Trailing bytes inside annotation wrapper after wrapped value must be rejected
        let trailing_in_annot = [0xE4, 0x81, 0x8A, 0x20, 0x20];
        assert!(matches!(
            IonReader::new(&trailing_in_annot).decode_value(),
            Err(IonError::MalformedIon(_))
        ));
    }

    #[test]
    fn test_ion_integer_and_decimal_overflow_no_clamping() {
        // PosInt 0x28 with 2^63 (exceeds i64::MAX) must error instead of clamping
        let pos_overflow = [0x28, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00];
        assert!(matches!(
            IonReader::new(&pos_overflow).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        // NegInt 0x38 with 2^63 + 1 (exceeds |i64::MIN|) must error instead of clamping
        let neg_overflow = [0x38, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01];
        assert!(matches!(
            IonReader::new(&neg_overflow).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        // parse_decimal_exact checked arithmetic boundaries
        assert_eq!(
            parse_decimal_exact("-9223372036854775808"),
            Some((i64::MIN, 0))
        );
        assert_eq!(parse_decimal_exact("9223372036854775808"), None);
        assert_eq!(parse_decimal_exact("0.1e-2147483648"), None);
        assert_eq!(parse_decimal_exact("1.0e128"), None);
    }

    #[test]
    fn test_ion_decimal_i64_min_roundtrip_and_9byte_bounds() {
        // Exact i64::MIN with exponent 0 round-trips through IonWriter -> IonReader
        let mut w_min = IonWriter::new();
        w_min.write_decimal("-9223372036854775808");
        let mut r_min = IonReader::new(w_min.to_bytes());
        assert_eq!(
            r_min.decode_value().unwrap(),
            IonValue::Decimal("-9223372036854775808.0".to_string())
        );

        // Exact i64::MIN with negative exponent (-1) round-trips cleanly
        let mut w_min_frac = IonWriter::new();
        w_min_frac.write_decimal("-922337203685477580.8");
        let mut r_min_frac = IonReader::new(w_min_frac.to_bytes());
        assert_eq!(
            r_min_frac.decode_value().unwrap(),
            IonValue::Decimal("-922337203685477580.8".to_string())
        );

        // Exact i128::MIN with exponent 0 and -1 round-trip cleanly
        let mut w_128_min = IonWriter::new();
        w_128_min.write_decimal("-170141183460469231731687303715884105728");
        assert_eq!(
            IonReader::new(w_128_min.to_bytes()).decode_value().unwrap(),
            IonValue::Decimal("-170141183460469231731687303715884105728.0".to_string())
        );

        let mut w_128_min_frac = IonWriter::new();
        w_128_min_frac.write_decimal("-17014118346046923173168730371588410572.8");
        assert_eq!(
            IonReader::new(w_128_min_frac.to_bytes())
                .decode_value()
                .unwrap(),
            IonValue::Decimal("-17014118346046923173168730371588410572.8".to_string())
        );

        // Legacy 9/10-byte >64-bit vectors now decode cleanly within i128 range
        let pos_2_63 = [
            0x5A, 0x80, 0x00, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        assert_eq!(
            IonReader::new(&pos_2_63).decode_value().unwrap(),
            IonValue::Decimal("9223372036854775808.0".to_string())
        );

        let neg_2_63_plus_1 = [
            0x5A, 0x80, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
        ];
        assert_eq!(
            IonReader::new(&neg_2_63_plus_1).decode_value().unwrap(),
            IonValue::Decimal("-9223372036854775809.0".to_string())
        );

        let nonzero_lead_9b = [
            0x5A, 0x80, 0x81, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        assert_eq!(
            IonReader::new(&nonzero_lead_9b).decode_value().unwrap(),
            IonValue::Decimal("-18446744073709551616.0".to_string())
        );

        let mantissa_10b = [
            0x5B, 0x80, 0x80, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01,
        ];
        assert_eq!(
            IonReader::new(&mantissa_10b).decode_value().unwrap(),
            IonValue::Decimal("-1.0".to_string())
        );

        // Crafted 17-byte positive +2^127 (exp=0 -> 0x80, mantissa=[0x00, 0x80, 0..0]) must be rejected
        let mut pos_2_127 = vec![0x5E, 0x92, 0x80, 0x00, 0x80];
        pos_2_127.extend(std::iter::repeat_n(0x00, 15));
        assert!(matches!(
            IonReader::new(&pos_2_127).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        // Crafted 17-byte -(2^127 + 1) (exp=0 -> 0x80, mantissa=[0x80, 0x80, 0..1]) must be rejected
        let mut neg_2_127_plus_1 = vec![0x5E, 0x92, 0x80, 0x80, 0x80];
        neg_2_127_plus_1.extend(std::iter::repeat_n(0x00, 14));
        neg_2_127_plus_1.push(0x01);
        assert!(matches!(
            IonReader::new(&neg_2_127_plus_1).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        // Crafted 17-byte mantissa with non-zero magnitude bits in leading byte ([0x81, 0..0]) must be rejected
        let mut nonzero_lead_17b = vec![0x5E, 0x92, 0x80, 0x81];
        nonzero_lead_17b.extend(std::iter::repeat_n(0x00, 16));
        assert!(matches!(
            IonReader::new(&nonzero_lead_17b).decode_value(),
            Err(IonError::MalformedIon(_))
        ));

        // Crafted 18-byte mantissa (len 19 payload: 1 byte exp + 18 bytes mantissa) must be rejected
        let mut mantissa_18b = vec![0x5E, 0x93, 0x80, 0x80];
        mantissa_18b.extend(std::iter::repeat_n(0x00, 16));
        mantissa_18b.push(0x01);
        assert!(matches!(
            IonReader::new(&mantissa_18b).decode_value(),
            Err(IonError::MalformedIon(_))
        ));
    }

    #[test]
    fn test_ion_in_place_containers_boundary_lengths_and_annotations_roundtrip() {
        // Test empty, 13-byte (inline length), 14-byte (VarUInt length), nested, and >32-byte annotations
        let list_0 = IonValue::List(vec![]);
        let list_13 = IonValue::List(vec![IonValue::Int(0); 13]); // 13 * 1 byte (0x20) = 13 -> inline 0xBD
        let list_14 = IonValue::List(vec![IonValue::Int(0); 14]); // 14 * 1 byte (0x20) = 14 -> 0xBE 0x8E
        let many_annotations: Vec<u32> = (1000..1020).collect(); // 20 * 2 bytes = 40 bytes > 32-byte stack buf

        let complex = IonValue::Annotated(
            many_annotations.clone(),
            Box::new(IonValue::Struct(vec![
                (10, list_0.clone()),
                (11, list_13.clone()),
                (12, list_14.clone()),
                (
                    13,
                    IonValue::Annotated(
                        vec![393],
                        Box::new(IonValue::Struct(vec![
                            (155, IonValue::Int(42)),
                            (307, IonValue::Decimal("1.25".to_string())),
                            (308, IonValue::Decimal("-9223372036854775808".to_string())),
                        ])),
                    ),
                ),
            ])),
        );

        let mut w = IonWriter::new();
        w.write_bvm();
        w.write_value(&list_13);
        let list_13_bytes = &w.to_bytes()[4..];
        assert_eq!(list_13_bytes[0], 0xBD);
        assert_eq!(list_13_bytes.len(), 14);

        let mut w14 = IonWriter::new();
        w14.write_value(&list_14);
        assert_eq!(w14.to_bytes()[0], 0xBE);
        assert_eq!(w14.to_bytes()[1], 0x8E);
        assert_eq!(w14.to_bytes().len(), 16);

        let mut wc = IonWriter::new();
        wc.write_bvm();
        wc.write_value(&complex);
        let decoded = IonReader::new(wc.to_bytes()).decode_all().unwrap();
        assert_eq!(decoded.len(), 1);
        let IonValue::Annotated(dec_anns, dec_inner) = &decoded[0] else {
            panic!("Expected annotated struct");
        };
        assert_eq!(dec_anns, &many_annotations);
        let IonValue::Struct(fields) = dec_inner.as_ref() else {
            panic!("Expected struct");
        };
        assert_eq!(fields[0], (10, list_0));
        assert_eq!(fields[1], (11, list_13));
        assert_eq!(fields[2], (12, list_14));

        // Verify encode_varint_buf matches i64 boundaries without overflow
        for v in [0i64, 1, -1, 63, -63, 64, -64, i64::MAX, i64::MIN] {
            let encoded = encode_varint(v);
            let mut off = 0usize;
            let decoded_v = decode_varint_slice(&encoded, &mut off).unwrap();
            assert_eq!(decoded_v, v);
            assert_eq!(off, encoded.len());
        }
    }

    #[test]
    fn test_ion_reader_enforces_max_nodes_budget() {
        // List of 101 Ion nulls (0x0F): 1 list node + 101 child nodes = 102 > 100
        let mut payload = vec![0xBE];
        let (len_bytes, len_n) = encode_varuint_buf(101);
        payload.extend_from_slice(&len_bytes[..len_n]);
        payload.extend(std::iter::repeat_n(0x0F, 101));

        let mut reader = IonReader::with_max_nodes(&payload, 100);
        let err = reader
            .decode_value()
            .expect_err("List exceeding max_nodes budget must fail");
        assert!(
            matches!(err, IonError::MalformedIon(ref msg) if msg.contains("node budget")),
            "Unexpected error: {:?}",
            err
        );

        // Also ensure repeated {$0: nop} fields inside a struct cannot bypass node budget
        let mut struct_payload = vec![0xDE];
        let (slen_bytes, slen_n) = encode_varuint_buf(202);
        struct_payload.extend_from_slice(&slen_bytes[..slen_n]);
        for _ in 0..101 {
            struct_payload.push(0x80); // field SID $0
            struct_payload.push(0x00); // 1-byte NOP pad
        }
        let mut s_reader = IonReader::with_max_nodes(&struct_payload, 100);
        assert!(matches!(
            s_reader.decode_value(),
            Err(IonError::MalformedIon(ref msg)) if msg.contains("node budget")
        ));
    }

    #[test]
    fn test_write_decimal_high_precision_and_large_exponents_roundtrip() {
        // 1. Wide-exponent values within IonReader's display range round-trip losslessly
        for (input, expected) in [
            ("1e200", "1e200"),
            ("-1e200", "-1e200"),
            ("-0.00000000000000000001", "-0.00000000000000000001"),
        ] {
            let mut w = IonWriter::new();
            w.write_decimal(input);
            let mut r = IonReader::new(w.to_bytes());
            assert_eq!(
                r.decode_value().unwrap(),
                IonValue::Decimal(expected.to_string()),
                "Round-trip failed for {}",
                input
            );
        }

        // 2. Arbitrary-precision (>64-bit) decimal encodes exact Ion 1.0 wire bytes without f64 loss
        let high_prec = "12345678901234567890123456789.012345";
        let mut w_hp = IonWriter::new();
        w_hp.write_decimal(high_prec);
        let bytes_hp = w_hp.to_bytes();
        // Type 0x5E + VarUInt length + VarInt(-6 = 0xC6) + exact big-endian integer 12345678901234567890123456789012345
        assert_eq!(bytes_hp[0] >> 4, 0x5);
        assert_eq!(bytes_hp[0] & 0x0F, 0x0E);
        let mut off = 1;
        let content_len = decode_varuint(bytes_hp, &mut off).unwrap() as usize;
        assert_eq!(off + content_len, bytes_hp.len());
        let exp = decode_varint_slice(bytes_hp, &mut off).unwrap();
        assert_eq!(exp, -6);
        let coef_bytes = &bytes_hp[off..];
        assert!(coef_bytes.len() > 8);
        assert_eq!(coef_bytes[0] & 0x80, 0, "positive sign bit must be 0");
        // Verify exact big-endian value against u128: 12345678901234567890123456789012345
        let mut decoded_u128: u128 = 0;
        for &b in coef_bytes {
            decoded_u128 = (decoded_u128 << 8) | u128::from(b);
        }
        assert_eq!(decoded_u128, 12345678901234567890123456789012345u128);
        assert_eq!(
            IonReader::new(bytes_hp).decode_value().unwrap(),
            IonValue::Decimal(high_prec.to_string())
        );

        // 3. Large negative exponent ("5e-200") encodes exact VarInt(-200) and coef=5 without underflowing to 0
        let mut w_small = IonWriter::new();
        w_small.write_decimal("5e-200");
        let b_small = w_small.to_bytes();
        assert_eq!(b_small[0], 0x53); // 3 payload bytes: 2-byte VarInt(-200) + 1-byte coef(5)
        let mut off_s = 1;
        assert_eq!(decode_varint_slice(b_small, &mut off_s).unwrap(), -200);
        assert_eq!(&b_small[off_s..], &[5]);

        // 4. Unparseable inputs safely emit Ion decimal zero without panicking
        let mut w_bad = IonWriter::new();
        w_bad.write_decimal("NaN");
        assert_eq!(w_bad.to_bytes(), &[0x51, 0x80]);
    }

    #[test]
    fn test_ion_spec_edge_cases_empty_ann_neg_zero_float_varuint_nop() {
        // 1. Empty annotations slice delegates directly to inner value
        let mut w = IonWriter::new();
        w.write_annotated_value(&[], &IonValue::Int(7));
        let mut r = IonReader::new(w.to_bytes());
        assert_eq!(r.decode_value().unwrap(), IonValue::Int(7));
        assert!(r.is_empty());

        // 2. 0x30 (negative integer length 0) rejected with InvalidTypeDescriptor(0x30, 0)
        let neg_zero_int = [0x30];
        assert_eq!(
            IonReader::new(&neg_zero_int).decode_value(),
            Err(IonError::InvalidTypeDescriptor(0x30, 0))
        );

        // 3. 0x4E (Float with VarUInt length) rejected with InvalidTypeDescriptor(0x4E, 0)
        let float_varuint = [0x4E, 0x84, 0x00, 0x00, 0x00, 0x00];
        assert_eq!(
            IonReader::new(&float_varuint).decode_value(),
            Err(IonError::InvalidTypeDescriptor(0x4E, 0))
        );

        // 4. NOP pad inside 0xE annotation wrapper between annot_end and wrapped_val is rejected
        let nop_in_annot = [0xE4, 0x81, 0x8A, 0x00, 0x20];
        let err = IonReader::new(&nop_in_annot)
            .decode_value()
            .expect_err("NOP pad inside 0xE annotation wrapper must be rejected");
        assert!(
            matches!(err, IonError::MalformedIon(ref msg) if msg.contains("NOP pad is not permitted")),
            "Unexpected error: {:?}",
            err
        );
    }

    #[test]
    fn test_ion_writer_single_pass_byte_exact_and_no_shift() {
        // Verify single-pass pre-sized serialization produces exact Ion 1.0 binary bytes
        // for containers < 14 bytes, == 14 bytes, >> 14 bytes, nested structs/lists/annotations,
        // and round-trips through IonReader without length mismatches.
        let mut long_list = Vec::new();
        for i in 0..50 {
            long_list.push(IonValue::Struct(vec![
                (155, IonValue::Int(900 + i)),
                (
                    142,
                    IonValue::List(vec![IonValue::Struct(vec![
                        (143, IonValue::Int(0)),
                        (144, IonValue::Int(5)),
                        (157, IonValue::Symbol(852)),
                    ])]),
                ),
                (145, IonValue::String(format!("Paragraph payload #{i}"))),
            ]));
        }

        let val = IonValue::Annotated(
            vec![259, 900],
            Box::new(IonValue::Struct(vec![
                (176, IonValue::Symbol(853)),
                (146, IonValue::List(long_list)),
                (19, IonValue::Float(-0.0)),
                (20, IonValue::Float(0.0)),
                (21, IonValue::Decimal("1.2500e-2".to_string())),
                (22, IonValue::Blob(vec![0xAA; 20])),
                (23, IonValue::Null),
                (24, IonValue::Bool(true)),
                (25, IonValue::Int(i64::MIN)),
            ])),
        );

        let mut writer = IonWriter::new();
        writer.write_bvm();
        writer.write_value(&val);
        let bytes = writer.into_bytes();

        let mut reader = IonReader::new(&bytes);
        let decoded = reader.decode_all().expect("Must decode cleanly");
        assert_eq!(decoded.len(), 1);
        assert!(reader.is_empty());

        // Also check exact length prediction matches written bytes
        let mut sizes = Vec::new();
        let predicted = collect_container_sizes(&val, &mut sizes);
        assert_eq!(ION_BVM.len() + predicted, bytes.len());

        // Boundary check: 13-byte vs 14-byte container payloads and empty Annotated
        for n_items in [0usize, 13, 14, 127, 128] {
            let boundary_val = IonValue::Annotated(
                vec![],
                Box::new(IonValue::List(vec![IonValue::Null; n_items])),
            );
            let mut w = IonWriter::new();
            w.write_bvm();
            w.write_value(&boundary_val);
            let out = w.into_bytes();

            let mut s = Vec::new();
            let pred = collect_container_sizes(&boundary_val, &mut s);
            assert_eq!(
                ION_BVM.len() + pred,
                out.len(),
                "Length mismatch for n_items={n_items}"
            );

            let mut r = IonReader::new(&out);
            let dec = r.decode_all().expect("Boundary list must decode");
            assert_eq!(dec, vec![IonValue::List(vec![IonValue::Null; n_items])]);
        }
    }
}
