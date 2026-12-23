//! Shared helpers that mirror the C++ standard library behavior used by the
//! original `src/bindings/css_parser.cc` implementation.
//!
//! Everything here is pure and stateless. Functions operate on raw byte slices
//! so non-ASCII UTF-8 (and even arbitrary bytes) are handled byte-for-byte the
//! same way `std::string` does.

use std::collections::BTreeMap;

/// Errors that eventually map back to the two C++ exception types the original
/// implementation could throw (`std::invalid_argument` / `std::out_of_range`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CssError {
    InvalidArgument(String),
    OutOfRange(String),
}

impl CssError {
    pub fn invalid(message: impl Into<String>) -> Self {
        CssError::InvalidArgument(message.into())
    }

    pub fn out_of_range(message: impl Into<String>) -> Self {
        CssError::OutOfRange(message.into())
    }

    /// Error kind reported to the C++ shim through the `error_kind` out
    /// parameter: `1` = `std::invalid_argument`, `2` = `std::out_of_range`.
    pub fn kind(&self) -> u8 {
        match self {
            CssError::InvalidArgument(_) => 1,
            CssError::OutOfRange(_) => 2,
        }
    }

    pub fn message(&self) -> &str {
        match self {
            CssError::InvalidArgument(message) | CssError::OutOfRange(message) => message,
        }
    }
}

pub fn is_cpp_trim_whitespace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\r')
}

pub fn is_cpp_isspace(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'\n' | b'\x0b' | b'\x0c' | b'\r')
}

/// `head::css_parser::trim`: strips only ` `, `\t`, `\n` and `\r`.
pub fn trim_bytes(input: &[u8]) -> &[u8] {
    let start = input.iter().position(|&byte| !is_cpp_trim_whitespace(byte));
    let Some(start) = start else {
        return &[];
    };
    let end = input
        .iter()
        .rposition(|&byte| !is_cpp_trim_whitespace(byte))
        .expect("non-empty trimmed slice has an end");
    &input[start..=end]
}

pub fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Split on `,` the same way a `while (std::getline(ss, token, ','))` loop does.
///
/// A trailing delimiter does not produce a final empty token, and an empty
/// input produces no tokens at all.
pub fn split_getline_comma(input: &[u8]) -> Vec<&[u8]> {
    if input.is_empty() {
        return Vec::new();
    }
    let mut tokens = Vec::new();
    let mut start = 0usize;
    for (index, &byte) in input.iter().enumerate() {
        if byte == b',' {
            tokens.push(&input[start..index]);
            start = index + 1;
        }
    }
    if start < input.len() {
        tokens.push(&input[start..]);
    }
    tokens
}

/// Reimplementation of `std::string::substr(pos, count)` bounds and exception
/// behavior (`std::out_of_range` when `pos > len`).
pub fn cpp_substr(input: &[u8], pos: usize, count: usize) -> Result<&[u8], CssError> {
    if pos > input.len() {
        return Err(CssError::out_of_range(format!(
            "basic_string::substr: __pos (which is {}) > this->size() (which is {})",
            pos,
            input.len()
        )));
    }
    let available = input.len() - pos;
    let take = count.min(available);
    Ok(&input[pos..pos + take])
}

/// Reimplementation of MSVC's `std::stoi(input, nullptr, base)` for base 10
/// and base 16 (the only bases used by the original CSS parser).
///
/// Matches MSVC behaviors observed in the parity fixtures: leading ASCII
/// whitespace, optional sign, `0x`/`0X` prefix for base 16 requiring at least
/// one following hex digit, prefix-only parsing, and `int` range checking.
pub fn cpp_stoi(input: &[u8], base: u32) -> Result<i32, CssError> {
    let invalid = || CssError::invalid("invalid stoi argument");
    let out_of_range = || CssError::out_of_range("stoi argument out of range");
    if base != 10 && base != 16 {
        return Err(invalid());
    }

    let mut index = 0usize;
    while index < input.len() && is_cpp_isspace(input[index]) {
        index += 1;
    }

    let mut negative = false;
    if index < input.len() && (input[index] == b'+' || input[index] == b'-') {
        negative = input[index] == b'-';
        index += 1;
    }

    if base == 16
        && index + 1 < input.len()
        && input[index] == b'0'
        && (input[index + 1] == b'x' || input[index + 1] == b'X')
    {
        // MSVC treats a bare "0x"/"0X" prefix as a malformed argument instead
        // of falling back to parsing the leading zero.
        index += 2;
    }

    let digits_start = index;
    let mut value: u64 = 0;
    let mut overflow = false;
    while index < input.len() {
        let byte = input[index];
        if byte == 0 {
            // std::stoi operates on the string's c_str(); an embedded NUL ends
            // the subject sequence.
            break;
        }
        let digit = match byte {
            b'0'..=b'9' => u64::from(byte - b'0'),
            b'a'..=b'f' if base == 16 => u64::from(byte - b'a') + 10,
            b'A'..=b'F' if base == 16 => u64::from(byte - b'A') + 10,
            _ => break,
        };
        if digit >= u64::from(base) {
            break;
        }
        index += 1;
        if !overflow {
            match value
                .checked_mul(u64::from(base))
                .and_then(|accumulated| accumulated.checked_add(digit))
            {
                Some(next) if next <= 0xffff_ffff => {
                    value = next;
                }
                _ => {
                    overflow = true;
                }
            }
        }
    }

    if index == digits_start {
        return Err(invalid());
    }

    let limit: u64 = if negative {
        2_147_483_648
    } else {
        2_147_483_647
    };
    if overflow || value > limit {
        return Err(out_of_range());
    }

    let signed = if negative {
        -(value as i64)
    } else {
        value as i64
    };
    if signed < i64::from(i32::MIN) || signed > i64::from(i32::MAX) {
        return Err(out_of_range());
    }
    Ok(signed as i32)
}

/// Format an `int` the way C++ `std::format("{:02x}", value)` does on MSVC:
/// non-negative values use zero-padded lowercase hex (minimum width 2), while
/// negative values render as `-` followed by the lowercase hex magnitude (the
/// minimum width applies to the total length, so `-1` is `-1` not `-01`).
pub fn format_hex2(value: i32) -> String {
    if value < 0 {
        let magnitude = (i64::from(value)).unsigned_abs();
        format!("-{:x}", magnitude)
    } else {
        format!("{:02x}", value as u32)
    }
}

/// Append a JSON string literal to a byte buffer without losing arbitrary
/// UTF-8 byte sequences. Bytes >= 0x20 are copied verbatim (except `"` and
/// `\`), which keeps multi-byte UTF-8 sequences intact.
pub fn push_json_string(out: &mut Vec<u8>, bytes: &[u8]) {
    out.push(b'"');
    for &byte in bytes {
        match byte {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            0x08 => out.extend_from_slice(b"\\b"),
            0x0c => out.extend_from_slice(b"\\f"),
            0x00..=0x1f => {
                let escaped = format!("\\u{:04x}", byte);
                out.extend_from_slice(escaped.as_bytes());
            }
            _ => out.push(byte),
        }
    }
    out.push(b'"');
}

/// Encode a property map for the C ABI:
/// `u64_le count` followed by `count` records of
/// `u64_le key_len, key bytes, u64_le value_len, value bytes`.
pub fn encode_properties(properties: &BTreeMap<Vec<u8>, Vec<u8>>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(properties.len() as u64).to_le_bytes());
    for (key, value) in properties {
        push_blob(&mut out, key);
        push_blob(&mut out, value);
    }
    out
}

/// Encode a property metadata map for the C ABI:
/// `u64_le count` followed by `count` records of
/// `u64_le key_len, key bytes, u64_le name_len, name bytes, u64_le desc_len, desc bytes`.
pub fn encode_property_map(property_map: &BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(&(property_map.len() as u64).to_le_bytes());
    for (key, (name, description)) in property_map {
        push_blob(&mut out, key);
        push_blob(&mut out, name);
        push_blob(&mut out, description);
    }
    out
}

fn push_blob(out: &mut Vec<u8>, bytes: &[u8]) {
    out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
    out.extend_from_slice(bytes);
}

fn read_u64(data: &[u8], pos: &mut usize) -> Result<u64, String> {
    let end = pos
        .checked_add(8)
        .ok_or_else(|| "length overflow".to_string())?;
    if end > data.len() {
        return Err("truncated u64".to_string());
    }
    let mut raw = [0u8; 8];
    raw.copy_from_slice(&data[*pos..end]);
    *pos = end;
    Ok(u64::from_le_bytes(raw))
}

fn read_blob(data: &[u8], pos: &mut usize) -> Result<Vec<u8>, String> {
    let len_u64 = read_u64(data, pos)?;
    let len =
        usize::try_from(len_u64).map_err(|_| "blob length does not fit size_t".to_string())?;
    let end = pos
        .checked_add(len)
        .ok_or_else(|| "length overflow".to_string())?;
    if end > data.len() {
        return Err("truncated blob".to_string());
    }
    let blob = data[*pos..end].to_vec();
    *pos = end;
    Ok(blob)
}

pub fn decode_properties(data: &[u8]) -> Result<BTreeMap<Vec<u8>, Vec<u8>>, String> {
    let mut pos = 0usize;
    let count_u64 = read_u64(data, &mut pos)?;
    let count =
        usize::try_from(count_u64).map_err(|_| "map count does not fit size_t".to_string())?;
    let mut map = BTreeMap::new();
    for _ in 0..count {
        let key = read_blob(data, &mut pos)?;
        let value = read_blob(data, &mut pos)?;
        map.insert(key, value);
    }
    if pos != data.len() {
        return Err("trailing bytes in property map".to_string());
    }
    Ok(map)
}

pub type PropertyMap = BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>)>;

pub fn decode_property_map(data: &[u8]) -> Result<PropertyMap, String> {
    let mut pos = 0usize;
    let count_u64 = read_u64(data, &mut pos)?;
    let count =
        usize::try_from(count_u64).map_err(|_| "map count does not fit size_t".to_string())?;
    let mut map = BTreeMap::new();
    for _ in 0..count {
        let key = read_blob(data, &mut pos)?;
        let name = read_blob(data, &mut pos)?;
        let description = read_blob(data, &mut pos)?;
        map.insert(key, (name, description));
    }
    if pos != data.len() {
        return Err("trailing bytes in property metadata map".to_string());
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_matches_cpp_character_set() {
        assert_eq!(trim_bytes(b""), b"");
        assert_eq!(trim_bytes(b"   "), b"");
        assert_eq!(trim_bytes(b" \t\n\rabc \r\n"), b"abc");
        assert_eq!(trim_bytes(b" a b "), b"a b");
        assert_eq!(trim_bytes(b"\x0babc\x0c"), b"\x0babc\x0c");
        assert_eq!(
            trim_bytes("\u{00a0}abc\u{00a0}".as_bytes()),
            "\u{00a0}abc\u{00a0}".as_bytes()
        );
    }

    #[test]
    fn split_getline_matches_trailing_comma_semantics() {
        assert!(split_getline_comma(b"").is_empty());
        assert_eq!(split_getline_comma(b"a"), vec![&b"a"[..]]);
        assert_eq!(split_getline_comma(b"a,b"), vec![&b"a"[..], &b"b"[..]]);
        assert_eq!(split_getline_comma(b"a,"), vec![&b"a"[..]]);
        assert_eq!(split_getline_comma(b","), vec![&b""[..]]);
        assert_eq!(split_getline_comma(b",,"), vec![&b""[..], &b""[..]]);
        assert_eq!(split_getline_comma(b",a"), vec![&b""[..], &b"a"[..]]);
        assert_eq!(
            split_getline_comma(b"1,,3"),
            vec![&b"1"[..], &b""[..], &b"3"[..]]
        );
    }

    #[test]
    fn cpp_substr_reports_out_of_range_like_std_string() {
        assert_eq!(cpp_substr(b"abc", 0, 2).unwrap(), b"ab");
        assert_eq!(cpp_substr(b"abc", 2, 2).unwrap(), b"c");
        assert_eq!(cpp_substr(b"abc", 3, 2).unwrap(), b"");
        assert!(matches!(
            cpp_substr(b"abc", 4, 2),
            Err(CssError::OutOfRange(_))
        ));
    }

    #[test]
    fn cpp_stoi_matches_msvc_edge_cases() {
        assert_eq!(cpp_stoi(b"ff", 16).unwrap(), 255);
        assert_eq!(cpp_stoi(b" 1", 16).unwrap(), 1);
        assert_eq!(cpp_stoi(b"-1", 16).unwrap(), -1);
        assert_eq!(cpp_stoi(b"+f", 16).unwrap(), 15);
        assert_eq!(cpp_stoi(b"0x12", 16).unwrap(), 18);
        assert!(matches!(
            cpp_stoi(b"0x", 16),
            Err(CssError::InvalidArgument(_))
        ));
        assert!(matches!(
            cpp_stoi(b"0X", 16),
            Err(CssError::InvalidArgument(_))
        ));
        assert!(matches!(
            cpp_stoi(b"", 16),
            Err(CssError::InvalidArgument(_))
        ));
        assert_eq!(cpp_stoi(b"0x10", 10).unwrap(), 0);
        assert_eq!(cpp_stoi(b"12.9", 10).unwrap(), 12);
        assert_eq!(cpp_stoi(b"2147483647", 10).unwrap(), i32::MAX);
        assert_eq!(cpp_stoi(b"-2147483648", 10).unwrap(), i32::MIN);
        assert!(matches!(
            cpp_stoi(b"2147483648", 10),
            Err(CssError::OutOfRange(_))
        ));
        assert!(matches!(
            cpp_stoi(b"-2147483649", 10),
            Err(CssError::OutOfRange(_))
        ));
        assert!(matches!(
            cpp_stoi(b"99999999999999999999", 10),
            Err(CssError::OutOfRange(_))
        ));
        assert_eq!(cpp_stoi(b"1\x002", 10).unwrap(), 1);
    }

    #[test]
    fn hex_formatting_matches_std_format_on_msvc() {
        assert_eq!(format_hex2(0), "00");
        assert_eq!(format_hex2(5), "05");
        assert_eq!(format_hex2(15), "0f");
        assert_eq!(format_hex2(16), "10");
        assert_eq!(format_hex2(255), "ff");
        assert_eq!(format_hex2(510), "1fe");
        assert_eq!(format_hex2(-1), "-1");
        assert_eq!(format_hex2(-15), "-f");
        assert_eq!(format_hex2(-16), "-10");
        assert_eq!(format_hex2(-255), "-ff");
        assert_eq!(format_hex2(i32::MAX), "7fffffff");
        assert_eq!(format_hex2(i32::MIN), "-80000000");
    }

    #[test]
    fn json_string_escaping_keeps_utf8_and_escapes_controls() {
        let mut out = Vec::new();
        push_json_string(&mut out, "主色 \"x\"\\\n\t\x08\x0c\x01".as_bytes());
        assert_eq!(
            std::str::from_utf8(&out).unwrap(),
            "\"主色 \\\"x\\\"\\\\\\n\\t\\b\\f\\u0001\""
        );
    }

    #[test]
    fn map_encoding_roundtrips() {
        let mut props = BTreeMap::new();
        props.insert(b"--a".to_vec(), b"#fff".to_vec());
        props.insert(b"--b".to_vec(), Vec::new());
        let encoded = encode_properties(&props);
        assert_eq!(decode_properties(&encoded).unwrap(), props);

        let mut pm = BTreeMap::new();
        pm.insert(b"--a".to_vec(), (b"Name".to_vec(), b"Desc".to_vec()));
        pm.insert(b"--b".to_vec(), (Vec::new(), Vec::new()));
        let encoded_pm = encode_property_map(&pm);
        assert_eq!(decode_property_map(&encoded_pm).unwrap(), pm);
        assert!(decode_properties(&encoded[..encoded.len() - 1]).is_err());
    }
}
