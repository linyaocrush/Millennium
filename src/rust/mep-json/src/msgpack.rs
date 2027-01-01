//! MessagePack codec matching nlohmann::json's MessagePack dialect.
//!
//! The MEP protocol encodes JSON values as MessagePack payloads produced by
//! `nlohmann::json::to_msgpack` and decoded by `nlohmann::json::from_msgpack`.
//! This module implements a small purpose-built serializer/decoder so the byte
//! encoding matches nlohmann for every JSON-compatible value (including compact
//! float32 encoding and unsigned/signed integer widths).

use m_ffi::MError;
use serde_json::{Map, Number, Value};

/// Maximum nesting depth accepted while decoding MessagePack into a JSON value.
/// Matches serde_json's default parser limit closely enough for MEP messages
/// and prevents stack exhaustion on hostile payloads.
pub(crate) const MAX_JSON_DEPTH: usize = 128;

/// Maximum nesting depth accepted by the structural scanner used on the wire
/// path (which does not materialize a JSON value).
pub(crate) const MAX_SCAN_DEPTH: usize = 1024;

struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len() - self.pos
    }

    fn read_u8(&mut self) -> Result<u8, MError> {
        if self.pos >= self.data.len() {
            return Err(MError::invalid_input("msgpack: unexpected end of input"));
        }
        let byte = self.data[self.pos];
        self.pos += 1;
        Ok(byte)
    }

    fn read_exact(&mut self, len: usize) -> Result<&'a [u8], MError> {
        let end = self
            .pos
            .checked_add(len)
            .ok_or_else(|| MError::invalid_input("msgpack: length overflow"))?;
        if end > self.data.len() {
            return Err(MError::invalid_input("msgpack: unexpected end of input"));
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn skip(&mut self, len: usize) -> Result<(), MError> {
        self.read_exact(len).map(|_| ())
    }

    fn read_u16_be(&mut self) -> Result<u16, MError> {
        let bytes = self.read_exact(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn read_u32_be(&mut self) -> Result<u32, MError> {
        let bytes = self.read_exact(4)?;
        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn read_u64_be(&mut self) -> Result<u64, MError> {
        let bytes = self.read_exact(8)?;
        Ok(u64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }
}

fn is_string_marker(marker: u8) -> bool {
    (0xA0..=0xBF).contains(&marker) || marker == 0xD9 || marker == 0xDA || marker == 0xDB
}

fn read_str_len(cursor: &mut Cursor, marker: u8) -> Result<usize, MError> {
    match marker {
        0xA0..=0xBF => Ok((marker & 0x1F) as usize),
        0xD9 => Ok(cursor.read_u8()? as usize),
        0xDA => Ok(cursor.read_u16_be()? as usize),
        0xDB => Ok(cursor.read_u32_be()? as usize),
        _ => Err(MError::invalid_input(format!(
            "msgpack: expected string marker, got 0x{marker:02X}"
        ))),
    }
}

fn read_str_raw<'a>(cursor: &mut Cursor<'a>, marker: u8) -> Result<&'a [u8], MError> {
    let len = read_str_len(cursor, marker)?;
    cursor.read_exact(len)
}

#[derive(Clone, Copy, Default)]
struct ScanContainer {
    remaining: usize,
    is_map: bool,
}

// Ordinary requests stay entirely on this small inline stack. Deep valid wire
// values use a bounded heap stack instead of exhausting the native thread stack.
#[derive(Default)]
struct ScanStack {
    inline: [ScanContainer; 16],
    overflow: Vec<ScanContainer>,
    len: usize,
}

impl ScanStack {
    fn push(&mut self, value: ScanContainer) {
        if self.len < self.inline.len() {
            self.inline[self.len] = value;
        } else {
            self.overflow.push(value);
        }
        self.len += 1;
    }

    fn last_mut(&mut self) -> Option<&mut ScanContainer> {
        if self.len > self.inline.len() {
            self.overflow.last_mut()
        } else {
            self.len.checked_sub(1).map(|index| &mut self.inline[index])
        }
    }

    fn pop(&mut self) {
        if self.len > self.inline.len() {
            self.overflow.pop();
        }
        self.len -= 1;
    }
}

fn skip_map_key(cursor: &mut Cursor) -> Result<(), MError> {
    let marker = cursor.read_u8()?;
    if !is_string_marker(marker) {
        return Err(MError::invalid_input("msgpack: map key is not a string"));
    }
    let len = read_str_len(cursor, marker)?;
    cursor.skip(len)
}

fn skip_value(cursor: &mut Cursor, depth: usize) -> Result<(), MError> {
    let mut stack = ScanStack::default();
    loop {
        if depth + stack.len > MAX_SCAN_DEPTH {
            return Err(MError::invalid_input("msgpack: nesting depth exceeded"));
        }
        let marker = cursor.read_u8()?;
        let container = match marker {
            0x80..=0x8F => Some(((marker & 0x0F) as usize, true)),
            0x90..=0x9F => Some(((marker & 0x0F) as usize, false)),
            0xDC => Some((cursor.read_u16_be()? as usize, false)),
            0xDD => Some((cursor.read_u32_be()? as usize, false)),
            0xDE => Some((cursor.read_u16_be()? as usize, true)),
            0xDF => Some((cursor.read_u32_be()? as usize, true)),
            _ => {
                match marker {
                    0x00..=0x7F | 0xC0 | 0xC2 | 0xC3 | 0xE0..=0xFF => {}
                    0xA0..=0xBF => cursor.skip((marker & 0x1F) as usize)?,
                    0xC1 => return Err(MError::invalid_input("msgpack: invalid byte 0xC1")),
                    0xC4 | 0xD9 => {
                        let len = cursor.read_u8()? as usize;
                        cursor.skip(len)?;
                    }
                    0xC5 | 0xDA => {
                        let len = cursor.read_u16_be()? as usize;
                        cursor.skip(len)?;
                    }
                    0xC6 | 0xDB => {
                        let len = cursor.read_u32_be()? as usize;
                        cursor.skip(len)?;
                    }
                    0xC7..=0xC9 => {
                        let len = match marker {
                            0xC7 => cursor.read_u8()? as usize,
                            0xC8 => cursor.read_u16_be()? as usize,
                            _ => cursor.read_u32_be()? as usize,
                        };
                        cursor.skip(1)?;
                        cursor.skip(len)?;
                    }
                    0xCA | 0xCE | 0xD2 => cursor.skip(4)?,
                    0xCB | 0xCF | 0xD3 => cursor.skip(8)?,
                    0xCC | 0xD0 => cursor.skip(1)?,
                    0xCD | 0xD1 | 0xD4 => cursor.skip(2)?,
                    0xD5 => cursor.skip(3)?,
                    0xD6 => cursor.skip(5)?,
                    0xD7 => cursor.skip(9)?,
                    0xD8 => cursor.skip(17)?,
                    _ => unreachable!("container markers handled above"),
                }
                None
            }
        };
        if let Some((remaining, is_map)) = container {
            if remaining > cursor.remaining() / if is_map { 2 } else { 1 } {
                return Err(MError::invalid_input("msgpack: unexpected end of input"));
            }
            if remaining != 0 {
                stack.push(ScanContainer { remaining, is_map });
                if is_map {
                    skip_map_key(cursor)?;
                }
                continue;
            }
        }
        loop {
            let Some(parent) = stack.last_mut() else {
                return Ok(());
            };
            parent.remaining -= 1;
            if parent.remaining != 0 {
                if parent.is_map {
                    skip_map_key(cursor)?;
                }
                break;
            }
            stack.pop();
        }
    }
}

/// Validate that `input` is exactly one structurally valid MessagePack value.
///
/// This accepts all MessagePack types nlohmann accepts (including binary, ext,
/// non-finite floats and arbitrary string bytes) and only checks structure.
pub fn validate_msgpack(input: &[u8]) -> Result<(), MError> {
    let mut cursor = Cursor::new(input);
    skip_value(&mut cursor, 0)?;
    if cursor.pos != input.len() {
        return Err(MError::invalid_input("msgpack: trailing bytes after value"));
    }
    Ok(())
}

fn number_from_u64(value: u64) -> Value {
    Value::Number(Number::from(value))
}

fn number_from_i64(value: i64) -> Value {
    Value::Number(Number::from(value))
}

fn number_from_f64(value: f64) -> Result<Value, MError> {
    Number::from_f64(value).map(Value::Number).ok_or_else(|| {
        MError::invalid_input("msgpack: non-finite float cannot be represented as JSON")
    })
}

fn decode_binary(bytes: Vec<u8>, subtype: Option<u8>) -> Value {
    let mut map = Map::new();
    map.insert(
        "bytes".to_string(),
        Value::Array(
            bytes
                .into_iter()
                .map(|b| number_from_u64(b as u64))
                .collect(),
        ),
    );
    map.insert(
        "subtype".to_string(),
        match subtype {
            Some(value) => number_from_u64(value as u64),
            None => Value::Null,
        },
    );
    Value::Object(map)
}

fn decode_value(cursor: &mut Cursor, depth: usize) -> Result<Value, MError> {
    if depth > MAX_JSON_DEPTH {
        return Err(MError::invalid_input("msgpack: nesting depth exceeded"));
    }
    let marker = cursor.read_u8()?;
    match marker {
        0x00..=0x7F => Ok(number_from_u64(marker as u64)),
        0x80..=0x8F => decode_map(cursor, (marker & 0x0F) as usize, depth),
        0x90..=0x9F => decode_array(cursor, (marker & 0x0F) as usize, depth),
        0xA0..=0xBF => decode_string(cursor, marker),
        0xC0 => Ok(Value::Null),
        0xC1 => Err(MError::invalid_input("msgpack: invalid byte 0xC1")),
        0xC2 => Ok(Value::Bool(false)),
        0xC3 => Ok(Value::Bool(true)),
        0xC4 => {
            let len = cursor.read_u8()? as usize;
            Ok(decode_binary(cursor.read_exact(len)?.to_vec(), None))
        }
        0xC5 => {
            let len = cursor.read_u16_be()? as usize;
            Ok(decode_binary(cursor.read_exact(len)?.to_vec(), None))
        }
        0xC6 => {
            let len = cursor.read_u32_be()? as usize;
            Ok(decode_binary(cursor.read_exact(len)?.to_vec(), None))
        }
        0xC7 => {
            let len = cursor.read_u8()? as usize;
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(
                cursor.read_exact(len)?.to_vec(),
                Some(subtype),
            ))
        }
        0xC8 => {
            let len = cursor.read_u16_be()? as usize;
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(
                cursor.read_exact(len)?.to_vec(),
                Some(subtype),
            ))
        }
        0xC9 => {
            let len = cursor.read_u32_be()? as usize;
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(
                cursor.read_exact(len)?.to_vec(),
                Some(subtype),
            ))
        }
        0xCA => {
            let bits = cursor.read_u32_be()?;
            let value = f32::from_bits(bits) as f64;
            number_from_f64(value)
        }
        0xCB => {
            let bits = cursor.read_u64_be()?;
            let value = f64::from_bits(bits);
            number_from_f64(value)
        }
        0xCC => Ok(number_from_u64(cursor.read_u8()? as u64)),
        0xCD => Ok(number_from_u64(cursor.read_u16_be()? as u64)),
        0xCE => Ok(number_from_u64(cursor.read_u32_be()? as u64)),
        0xCF => Ok(number_from_u64(cursor.read_u64_be()?)),
        0xD0 => Ok(number_from_i64(cursor.read_u8()? as i8 as i64)),
        0xD1 => Ok(number_from_i64(cursor.read_u16_be()? as i16 as i64)),
        0xD2 => Ok(number_from_i64(cursor.read_u32_be()? as i32 as i64)),
        0xD3 => Ok(number_from_i64(cursor.read_u64_be()? as i64)),
        0xD4 => {
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(cursor.read_exact(1)?.to_vec(), Some(subtype)))
        }
        0xD5 => {
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(cursor.read_exact(2)?.to_vec(), Some(subtype)))
        }
        0xD6 => {
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(cursor.read_exact(4)?.to_vec(), Some(subtype)))
        }
        0xD7 => {
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(cursor.read_exact(8)?.to_vec(), Some(subtype)))
        }
        0xD8 => {
            let subtype = cursor.read_u8()?;
            Ok(decode_binary(
                cursor.read_exact(16)?.to_vec(),
                Some(subtype),
            ))
        }
        0xD9..=0xDB => decode_string(cursor, marker),
        0xDC => {
            let len = cursor.read_u16_be()? as usize;
            decode_array(cursor, len, depth)
        }
        0xDD => {
            let len = cursor.read_u32_be()? as usize;
            decode_array(cursor, len, depth)
        }
        0xDE => {
            let len = cursor.read_u16_be()? as usize;
            decode_map(cursor, len, depth)
        }
        0xDF => {
            let len = cursor.read_u32_be()? as usize;
            decode_map(cursor, len, depth)
        }
        0xE0..=0xFF => Ok(number_from_i64((marker as i8) as i64)),
    }
}

fn decode_string(cursor: &mut Cursor, marker: u8) -> Result<Value, MError> {
    let raw = read_str_raw(cursor, marker)?;
    let text = std::str::from_utf8(raw)
        .map_err(|_| MError::invalid_input("msgpack: string is not valid UTF-8"))?;
    Ok(Value::String(text.to_string()))
}

fn decode_array(cursor: &mut Cursor, len: usize, depth: usize) -> Result<Value, MError> {
    if len > cursor.remaining() {
        return Err(MError::invalid_input("msgpack: unexpected end of input"));
    }
    let mut values = Vec::new();
    values.try_reserve_exact(len).map_err(|_| {
        MError::nomem(format!(
            "msgpack: failed to allocate array of {len} elements"
        ))
    })?;
    for _ in 0..len {
        values.push(decode_value(cursor, depth + 1)?);
    }
    Ok(Value::Array(values))
}

fn decode_map(cursor: &mut Cursor, len: usize, depth: usize) -> Result<Value, MError> {
    if len > cursor.remaining() / 2 {
        return Err(MError::invalid_input("msgpack: unexpected end of input"));
    }
    let mut map = Map::new();
    for _ in 0..len {
        let marker = cursor.read_u8()?;
        if !is_string_marker(marker) {
            return Err(MError::invalid_input("msgpack: map key is not a string"));
        }
        let raw_key = read_str_raw(cursor, marker)?;
        let key = std::str::from_utf8(raw_key)
            .map_err(|_| MError::invalid_input("msgpack: map key is not valid UTF-8"))?
            .to_string();
        let value = decode_value(cursor, depth + 1)?;
        map.insert(key, value);
    }
    Ok(Value::Object(map))
}

/// Decode exactly one MessagePack value into a JSON value.
pub fn decode_msgpack_to_value(input: &[u8]) -> Result<Value, MError> {
    let mut cursor = Cursor::new(input);
    let value = decode_value(&mut cursor, 0)?;
    if cursor.pos != input.len() {
        return Err(MError::invalid_input("msgpack: trailing bytes after value"));
    }
    Ok(value)
}

fn string_header_size(len: usize) -> Result<usize, MError> {
    if len <= 31 {
        Ok(1)
    } else if len <= u8::MAX as usize {
        Ok(2)
    } else if len <= u16::MAX as usize {
        Ok(3)
    } else if (len as u64) <= u32::MAX as u64 {
        Ok(5)
    } else {
        Err(MError::invalid_input("msgpack: string is too large"))
    }
}

fn array_header_size(len: usize) -> Result<usize, MError> {
    if len <= 15 {
        Ok(1)
    } else if len <= u16::MAX as usize {
        Ok(3)
    } else if (len as u64) <= u32::MAX as u64 {
        Ok(5)
    } else {
        Err(MError::invalid_input("msgpack: array is too large"))
    }
}

fn map_header_size(len: usize) -> Result<usize, MError> {
    if len <= 15 {
        Ok(1)
    } else if len <= u16::MAX as usize {
        Ok(3)
    } else if (len as u64) <= u32::MAX as u64 {
        Ok(5)
    } else {
        Err(MError::invalid_input("msgpack: object is too large"))
    }
}

fn string_encoded_size(len: usize) -> Result<usize, MError> {
    let header = string_header_size(len)?;
    header
        .checked_add(len)
        .ok_or_else(|| MError::invalid_input("msgpack: string size overflow"))
}

fn unsigned_encoded_size(value: u64) -> usize {
    if value < 128 {
        1
    } else if value <= u8::MAX as u64 {
        2
    } else if value <= u16::MAX as u64 {
        3
    } else if value <= u32::MAX as u64 {
        5
    } else {
        9
    }
}

fn signed_encoded_size(value: i64) -> usize {
    if (-32..0).contains(&value) {
        1
    } else if value >= i8::MIN as i64 && value <= i8::MAX as i64 {
        2
    } else if value >= i16::MIN as i64 && value <= i16::MAX as i64 {
        3
    } else if value >= i32::MIN as i64 && value <= i32::MAX as i64 {
        5
    } else {
        9
    }
}

fn float_encoded_size(value: f64) -> usize {
    if value >= f32::MIN as f64 && value <= f32::MAX as f64 && (value as f32) as f64 == value {
        5
    } else {
        9
    }
}

struct Sizer {
    total: usize,
}

impl Sizer {
    fn add(&mut self, len: usize) -> Result<(), MError> {
        self.total = self
            .total
            .checked_add(len)
            .ok_or_else(|| MError::invalid_input("msgpack: encoded size overflow"))?;
        Ok(())
    }

    fn value(&mut self, value: &Value, depth: usize) -> Result<(), MError> {
        if depth > MAX_JSON_DEPTH {
            return Err(MError::invalid_input("msgpack: nesting depth exceeded"));
        }
        match value {
            Value::Null | Value::Bool(_) => self.add(1),
            Value::Number(number) => self.add(number_encoded_size(number)),
            Value::String(text) => self.add(string_encoded_size(text.len())?),
            Value::Array(values) => {
                self.add(array_header_size(values.len())?)?;
                for item in values {
                    self.value(item, depth + 1)?;
                }
                Ok(())
            }
            Value::Object(map) => {
                self.add(map_header_size(map.len())?)?;
                for (key, item) in map {
                    self.add(string_encoded_size(key.len())?)?;
                    self.value(item, depth + 1)?;
                }
                Ok(())
            }
        }
    }
}

fn number_encoded_size(number: &Number) -> usize {
    if let Some(value) = number.as_u64() {
        unsigned_encoded_size(value)
    } else if let Some(value) = number.as_i64() {
        signed_encoded_size(value)
    } else if let Some(value) = number.as_f64() {
        float_encoded_size(value)
    } else {
        1
    }
}

struct Writer<'a> {
    out: &'a mut [u8],
    pos: usize,
}

impl<'a> Writer<'a> {
    fn write_u8(&mut self, value: u8) {
        self.out[self.pos] = value;
        self.pos += 1;
    }

    fn write_bytes(&mut self, bytes: &[u8]) {
        let end = self.pos + bytes.len();
        self.out[self.pos..end].copy_from_slice(bytes);
        self.pos = end;
    }

    fn write_u16_be(&mut self, value: u16) {
        self.write_bytes(&value.to_be_bytes());
    }

    fn write_u32_be(&mut self, value: u32) {
        self.write_bytes(&value.to_be_bytes());
    }

    fn write_u64_be(&mut self, value: u64) {
        self.write_bytes(&value.to_be_bytes());
    }

    fn string_header(&mut self, len: usize) {
        if len <= 31 {
            self.write_u8(0xA0 | (len as u8));
        } else if len <= u8::MAX as usize {
            self.write_u8(0xD9);
            self.write_u8(len as u8);
        } else if len <= u16::MAX as usize {
            self.write_u8(0xDA);
            self.write_u16_be(len as u16);
        } else {
            self.write_u8(0xDB);
            self.write_u32_be(len as u32);
        }
    }

    fn string_bytes(&mut self, bytes: &[u8]) {
        self.string_header(bytes.len());
        self.write_bytes(bytes);
    }

    fn array_header(&mut self, len: usize) {
        if len <= 15 {
            self.write_u8(0x90 | (len as u8));
        } else if len <= u16::MAX as usize {
            self.write_u8(0xDC);
            self.write_u16_be(len as u16);
        } else {
            self.write_u8(0xDD);
            self.write_u32_be(len as u32);
        }
    }

    fn map_header(&mut self, len: usize) {
        if len <= 15 {
            self.write_u8(0x80 | (len as u8));
        } else if len <= u16::MAX as usize {
            self.write_u8(0xDE);
            self.write_u16_be(len as u16);
        } else {
            self.write_u8(0xDF);
            self.write_u32_be(len as u32);
        }
    }

    fn unsigned(&mut self, value: u64) {
        if value < 128 {
            self.write_u8(value as u8);
        } else if value <= u8::MAX as u64 {
            self.write_u8(0xCC);
            self.write_u8(value as u8);
        } else if value <= u16::MAX as u64 {
            self.write_u8(0xCD);
            self.write_u16_be(value as u16);
        } else if value <= u32::MAX as u64 {
            self.write_u8(0xCE);
            self.write_u32_be(value as u32);
        } else {
            self.write_u8(0xCF);
            self.write_u64_be(value);
        }
    }

    fn signed(&mut self, value: i64) {
        if value >= -32 {
            self.write_u8(value as i8 as u8);
        } else if value >= i8::MIN as i64 && value <= i8::MAX as i64 {
            self.write_u8(0xD0);
            self.write_u8(value as i8 as u8);
        } else if value >= i16::MIN as i64 && value <= i16::MAX as i64 {
            self.write_u8(0xD1);
            self.write_bytes(&(value as i16).to_be_bytes());
        } else if value >= i32::MIN as i64 && value <= i32::MAX as i64 {
            self.write_u8(0xD2);
            self.write_bytes(&(value as i32).to_be_bytes());
        } else {
            self.write_u8(0xD3);
            self.write_bytes(&value.to_be_bytes());
        }
    }

    fn float(&mut self, value: f64) {
        if value >= f32::MIN as f64 && value <= f32::MAX as f64 && (value as f32) as f64 == value {
            self.write_u8(0xCA);
            self.write_u32_be((value as f32).to_bits());
        } else {
            self.write_u8(0xCB);
            self.write_u64_be(value.to_bits());
        }
    }

    fn value(&mut self, value: &Value, depth: usize) -> Result<(), MError> {
        if depth > MAX_JSON_DEPTH {
            return Err(MError::invalid_input("msgpack: nesting depth exceeded"));
        }
        match value {
            Value::Null => self.write_u8(0xC0),
            Value::Bool(false) => self.write_u8(0xC2),
            Value::Bool(true) => self.write_u8(0xC3),
            Value::Number(number) => {
                if let Some(value) = number.as_u64() {
                    self.unsigned(value);
                } else if let Some(value) = number.as_i64() {
                    self.signed(value);
                } else if let Some(value) = number.as_f64() {
                    self.float(value);
                } else {
                    self.write_u8(0xC0);
                }
            }
            Value::String(text) => self.string_bytes(text.as_bytes()),
            Value::Array(values) => {
                self.array_header(values.len());
                for item in values {
                    self.value(item, depth + 1)?;
                }
            }
            Value::Object(map) => {
                self.map_header(map.len());
                for (key, item) in map {
                    self.string_bytes(key.as_bytes());
                    self.value(item, depth + 1)?;
                }
            }
        }
        Ok(())
    }
}

/// Encode a JSON value using the same MessagePack bytes as nlohmann::json.
pub fn encode_value_to_msgpack(value: &Value) -> Result<Vec<u8>, MError> {
    let mut sizer = Sizer { total: 0 };
    sizer.value(value, 0)?;
    let mut out = m_ffi::try_alloc_zeroed(sizer.total)?;
    let mut writer = Writer {
        out: &mut out,
        pos: 0,
    };
    writer.value(value, 0)?;
    debug_assert_eq!(writer.pos, out.len());
    Ok(out)
}

/// Append raw msgpack string bytes to a pre-sized writer (internal helper).
fn writer_string_bytes(writer: &mut Writer, bytes: &[u8]) {
    writer.string_bytes(bytes);
}

/// Decode a Request-shaped MessagePack payload directly from the wire.
///
/// Returns `Ok(None)` when the payload is valid MessagePack but not a valid
/// request object (missing or non-string `id`/`method`). Returns `Ok(Some(..))`
/// with raw `id`/`method` bytes and the raw MessagePack slice of `params`
/// (or `0xC0` when `params` is absent). Returns `Err` when the payload is not
/// valid MessagePack.
pub fn decode_request_msgpack(
    input: &[u8],
) -> Result<Option<crate::message::RequestParts>, MError> {
    Ok(decode_request_msgpack_view(input)?.map(|request| {
        (
            request.id.to_vec(),
            request.method.to_vec(),
            request.params.to_vec(),
        )
    }))
}

/// Validated request fields borrowed directly from a complete wire payload.
/// The input must remain alive until dispatch has finished using these slices.
pub struct RequestView<'a> {
    pub id: &'a [u8],
    pub method: &'a [u8],
    pub params: &'a [u8],
}

/// Validate and extract a request in one structural pass without copying its
/// fields. Like the owned API, duplicate keys use their final occurrence.
pub fn decode_request_msgpack_view(input: &[u8]) -> Result<Option<RequestView<'_>>, MError> {
    let mut cursor = Cursor::new(input);
    let marker = cursor.read_u8()?;
    let count = match marker {
        0x80..=0x8F => (marker & 0x0F) as usize,
        0xDE => cursor.read_u16_be()? as usize,
        0xDF => cursor.read_u32_be()? as usize,
        _ => {
            validate_msgpack(input)?;
            return Ok(None);
        }
    };
    if count > cursor.remaining() / 2 {
        return Err(MError::invalid_input("msgpack: unexpected end of input"));
    }

    let mut id = None;
    let mut method = None;
    let mut params = None;

    for _ in 0..count {
        let key_marker = cursor.read_u8()?;
        if !is_string_marker(key_marker) {
            return Err(MError::invalid_input("msgpack: map key is not a string"));
        }
        let key = read_str_raw(&mut cursor, key_marker)?;
        let value_start = cursor.pos;
        let value_marker = cursor.read_u8()?;
        cursor.pos = value_start;
        skip_value(&mut cursor, 1)?;
        let value_end = cursor.pos;

        if key == b"id" || key == b"method" {
            let raw_value = &input[value_start..value_end];
            let string_payload = if is_string_marker(value_marker) {
                let mut vc = Cursor::new(raw_value);
                let marker = vc.read_u8()?;
                read_str_raw(&mut vc, marker)?
            } else {
                &[]
            };
            let entry = (value_marker, string_payload);
            if key == b"id" {
                id = Some(entry);
            } else {
                method = Some(entry);
            }
        } else if key == b"params" {
            params = Some(&input[value_start..value_end]);
        }
    }
    if cursor.pos != input.len() {
        return Err(MError::invalid_input("msgpack: trailing bytes after value"));
    }

    let (id_value, method_value) = match (id, method) {
        (Some(id_value), Some(method_value)) => (id_value, method_value),
        _ => return Ok(None),
    };
    if !is_string_marker(id_value.0) || !is_string_marker(method_value.0) {
        return Ok(None);
    }
    Ok(Some(RequestView {
        id: id_value.1,
        method: method_value.1,
        params: params.unwrap_or(&[0xC0]),
    }))
}

/// Encode a response payload matching `response_t::to_json()` -> `to_msgpack`
/// where the `result` value bytes are already MessagePack-encoded.
pub fn encode_response_msgpack(
    id: &[u8],
    result_msgpack: &[u8],
    error: &[u8],
    has_error: bool,
) -> Result<Vec<u8>, MError> {
    validate_msgpack(result_msgpack)?;

    let mut total: usize = 1; // fixmap(3)
    total = total
        .checked_add(1 + 5)
        .and_then(|v| {
            v.checked_add(if has_error {
                string_encoded_size(error.len()).ok()?
            } else {
                1
            })
        })
        .and_then(|v| v.checked_add(1 + 2))
        .and_then(|v| v.checked_add(string_encoded_size(id.len()).ok()?))
        .and_then(|v| v.checked_add(1 + 6))
        .and_then(|v| v.checked_add(result_msgpack.len()))
        .ok_or_else(|| MError::invalid_input("msgpack: response size overflow"))?;

    let mut out = m_ffi::try_alloc_zeroed(total)?;
    let mut writer = Writer {
        out: &mut out,
        pos: 0,
    };
    writer.write_u8(0x83);
    writer_string_bytes(&mut writer, b"error");
    if has_error {
        writer_string_bytes(&mut writer, error);
    } else {
        writer.write_u8(0xC0);
    }
    writer_string_bytes(&mut writer, b"id");
    writer_string_bytes(&mut writer, id);
    writer_string_bytes(&mut writer, b"result");
    writer.write_bytes(result_msgpack);
    debug_assert_eq!(writer.pos, total);
    Ok(out)
}

#[cfg(test)]
mod request_view_tests {
    use super::*;

    #[test]
    fn fields_borrow_the_packet_and_preserve_binary_params() {
        let payload = [
            0x83, 0xA2, b'i', b'd', 0xA1, 0xFF, 0xA6, b'm', b'e', b't', b'h', b'o', b'd', 0xA1,
            b'm', 0xA6, b'p', b'a', b'r', b'a', b'm', b's', 0xC4, 0x02, 0x01, 0x02,
        ];
        let view = decode_request_msgpack_view(&payload).unwrap().unwrap();
        assert_eq!(view.id, &[0xFF]);
        assert_eq!(view.method, b"m");
        assert_eq!(view.params, &[0xC4, 0x02, 0x01, 0x02]);
        assert_eq!(view.id.as_ptr(), payload[5..].as_ptr());
        assert_eq!(view.method.as_ptr(), payload[14..].as_ptr());
        assert_eq!(view.params.as_ptr(), payload[22..].as_ptr());
    }

    #[test]
    fn duplicate_fields_use_the_last_value_including_invalid_types() {
        let mut payload = vec![
            0x83, 0xA2, b'i', b'd', 0xA1, b'a', 0xA2, b'i', b'd', 0xA1, b'b', 0xA6, b'm', b'e',
            b't', b'h', b'o', b'd', 0xA1, b'm',
        ];
        let view = decode_request_msgpack_view(&payload).unwrap().unwrap();
        assert_eq!(view.id, b"b");
        assert_eq!(view.params, &[0xC0]);

        payload[0] = 0x84;
        payload.extend_from_slice(&[0xA2, b'i', b'd', 0xC0]);
        assert!(decode_request_msgpack_view(&payload).unwrap().is_none());
        payload.push(0xC0);
        assert!(decode_request_msgpack_view(&payload).is_err());
    }

    #[test]
    fn every_truncated_prefix_and_malformed_unknown_field_is_rejected() {
        let payload = encode_value_to_msgpack(&serde_json::json!({
            "id": "1", "method": "plugin.get", "params": {"name": "demo"}
        }))
        .unwrap();
        for end in 0..payload.len() {
            assert!(
                decode_request_msgpack_view(&payload[..end]).is_err(),
                "prefix {end}"
            );
        }
        let mut malformed = payload;
        malformed[0] = 0x84;
        malformed.extend_from_slice(&[0xA1, b'x', 0xC1]);
        assert!(decode_request_msgpack_view(&malformed).is_err());
        assert!(decode_request_msgpack_view(&[0xC0]).unwrap().is_none());
        assert!(decode_request_msgpack_view(&[0xC0, 0xC0]).is_err());
    }

    #[test]
    fn structural_depth_limit_includes_the_request_envelope() {
        let mut payload = vec![
            0x83, 0xA2, b'i', b'd', 0xA1, b'1', 0xA6, b'm', b'e', b't', b'h', b'o', b'd', 0xA1,
            b'm', 0xA6, b'p', b'a', b'r', b'a', b'm', b's',
        ];
        payload.extend(std::iter::repeat_n(0x91, MAX_SCAN_DEPTH - 1));
        payload.push(0xC0);
        assert!(decode_request_msgpack_view(&payload).unwrap().is_some());
        payload.insert(payload.len() - 1, 0x91);
        assert!(decode_request_msgpack_view(&payload).is_err());
    }
}
