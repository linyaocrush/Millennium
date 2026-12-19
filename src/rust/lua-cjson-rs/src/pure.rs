//! Pure helpers shared by the JSON encoder/decoder and unit tests.
//!
//! Nothing in this module touches the Lua stack, so it can be compiled and
//! tested without linking LuaJIT. It mirrors the table-driven helpers from the
//! original `api/json.c` (strbuf/fpconv/lua-cjson fork).

#![cfg_attr(test, allow(dead_code))]

use core::ffi::{c_char, c_int};
use core::sync::atomic::{AtomicU8, Ordering};

pub(crate) const DEFAULT_SPARSE_CONVERT: c_int = 0;
pub(crate) const DEFAULT_SPARSE_RATIO: c_int = 2;
pub(crate) const DEFAULT_SPARSE_SAFE: c_int = 10;
pub(crate) const DEFAULT_ENCODE_MAX_DEPTH: c_int = 1000;
pub(crate) const DEFAULT_DECODE_MAX_DEPTH: c_int = 1000;
pub(crate) const DEFAULT_ENCODE_INVALID_NUMBERS: c_int = 0;
pub(crate) const DEFAULT_DECODE_INVALID_NUMBERS: c_int = 1;
pub(crate) const DEFAULT_ENCODE_KEEP_BUFFER: c_int = 1;
pub(crate) const DEFAULT_ENCODE_NUMBER_PRECISION: c_int = 14;
pub(crate) const DEFAULT_ENCODE_EMPTY_TABLE_AS_OBJECT: c_int = 1;
pub(crate) const DEFAULT_DECODE_ARRAY_WITH_ARRAY_MT: c_int = 0;
pub(crate) const DEFAULT_ENCODE_ESCAPE_FORWARD_SLASH: c_int = 1;
pub(crate) const DEFAULT_ENCODE_SKIP_UNSUPPORTED_VALUE_TYPES: c_int = 0;

/// Per-module configuration stored inside a Lua userdata through a `Box`.
pub(crate) struct Config {
    pub(crate) encode_sparse_convert: c_int,
    pub(crate) encode_sparse_ratio: c_int,
    pub(crate) encode_sparse_safe: c_int,
    pub(crate) encode_max_depth: c_int,
    pub(crate) encode_invalid_numbers: c_int,
    pub(crate) encode_number_precision: c_int,
    pub(crate) encode_keep_buffer: c_int,
    pub(crate) encode_empty_table_as_object: c_int,
    pub(crate) encode_escape_forward_slash: c_int,
    pub(crate) decode_invalid_numbers: c_int,
    pub(crate) decode_max_depth: c_int,
    pub(crate) decode_array_with_array_mt: c_int,
    pub(crate) encode_skip_unsupported_value_types: c_int,
    pub(crate) encode_buf: Vec<u8>,
}

impl Config {
    pub(crate) fn new() -> Self {
        Self {
            encode_sparse_convert: DEFAULT_SPARSE_CONVERT,
            encode_sparse_ratio: DEFAULT_SPARSE_RATIO,
            encode_sparse_safe: DEFAULT_SPARSE_SAFE,
            encode_max_depth: DEFAULT_ENCODE_MAX_DEPTH,
            encode_invalid_numbers: DEFAULT_ENCODE_INVALID_NUMBERS,
            encode_number_precision: DEFAULT_ENCODE_NUMBER_PRECISION,
            encode_keep_buffer: DEFAULT_ENCODE_KEEP_BUFFER,
            encode_empty_table_as_object: DEFAULT_ENCODE_EMPTY_TABLE_AS_OBJECT,
            encode_escape_forward_slash: DEFAULT_ENCODE_ESCAPE_FORWARD_SLASH,
            decode_invalid_numbers: DEFAULT_DECODE_INVALID_NUMBERS,
            decode_max_depth: DEFAULT_DECODE_MAX_DEPTH,
            decode_array_with_array_mt: DEFAULT_DECODE_ARRAY_WITH_ARRAY_MT,
            encode_skip_unsupported_value_types: DEFAULT_ENCODE_SKIP_UNSUPPORTED_VALUE_TYPES,
            // Matches the initial strbuf allocation of the C implementation.
            encode_buf: Vec::with_capacity(1023),
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

// On MSVC `snprintf` is a header-inline wrapper around the UCRT; the exported
// CRT entry point available to Rust's default link libraries is `sprintf_s`
// (same call shape and output for our bounded buffers). The original json.c
// uses `sprintf_s` for its JSON section on MSVC as well. The declarations live
// inside a macro so cbindgen does not emit the C runtime symbols into the
// generated header.
macro_rules! declare_crt_ffi {
    () => {
        #[cfg(target_env = "msvc")]
        extern "C" {
            fn sprintf_s(
                buffer: *mut c_char,
                size_of_buffer: usize,
                format: *const c_char,
                ...
            ) -> c_int;
        }

        #[cfg(not(target_env = "msvc"))]
        extern "C" {
            fn snprintf(s: *mut c_char, n: usize, format: *const c_char, ...) -> c_int;
        }
    };
}
declare_crt_ffi!();

#[cfg(target_env = "msvc")]
#[inline]
pub(crate) unsafe fn c_format_f64(
    buf: *mut c_char,
    cap: usize,
    fmt: *const c_char,
    value: f64,
) -> c_int {
    sprintf_s(buf, cap, fmt, value)
}

#[cfg(not(target_env = "msvc"))]
#[inline]
pub(crate) unsafe fn c_format_f64(
    buf: *mut c_char,
    cap: usize,
    fmt: *const c_char,
    value: f64,
) -> c_int {
    snprintf(buf, cap, fmt, value)
}

#[cfg(target_env = "msvc")]
#[inline]
pub(crate) unsafe fn c_format_two_ints(
    buf: *mut c_char,
    cap: usize,
    fmt: *const c_char,
    a: c_int,
    b: c_int,
) -> c_int {
    sprintf_s(buf, cap, fmt, a, b)
}

#[cfg(not(target_env = "msvc"))]
#[inline]
pub(crate) unsafe fn c_format_two_ints(
    buf: *mut c_char,
    cap: usize,
    fmt: *const c_char,
    a: c_int,
    b: c_int,
) -> c_int {
    snprintf(buf, cap, fmt, a, b)
}

// The C implementation keeps a process-wide `locale_decimal_point` updated by
// `fpconv_init()`. Keep the same semantics with an atomic so concurrent Lua
// states do not race on ordinary memory.
static LOCALE_DECIMAL_POINT: AtomicU8 = AtomicU8::new(b'.');

/// The original mutates a process-wide `char2escape['/']` table; the toggle is
/// shared by all module instances, exactly as in `json_cfg_encode_escape_forward_slash`.
static ESCAPE_FORWARD_SLASH: core::sync::atomic::AtomicBool =
    core::sync::atomic::AtomicBool::new(true);

pub(crate) fn set_escape_forward_slash(enabled: bool) {
    ESCAPE_FORWARD_SLASH.store(enabled, Ordering::Relaxed);
}

pub(crate) fn escape_forward_slash() -> bool {
    ESCAPE_FORWARD_SLASH.load(Ordering::Relaxed)
}

pub(crate) fn locale_decimal_point() -> u8 {
    LOCALE_DECIMAL_POINT.load(Ordering::Relaxed)
}

/// Update the cached decimal point locale character, mirroring `fpconv_update_locale`.
pub(crate) fn fpconv_init() {
    let mut buf = [0u8; 8];
    // SAFETY: `buf` is a valid writable buffer of 8 bytes and the format string
    // is NUL-terminated; C varargs promotes f64 as double for `%g`.
    let _ = unsafe {
        c_format_f64(
            buf.as_mut_ptr().cast::<c_char>(),
            buf.len(),
            b"%g\0".as_ptr().cast::<c_char>(),
            0.5f64,
        )
    };
    if buf[0] == b'0' && buf[2] == b'5' && buf[3] == 0 {
        LOCALE_DECIMAL_POINT.store(buf[1], Ordering::Relaxed);
    } else {
        // The C implementation aborts with "Error: wide characters found or
        // printf() bug."; keep running with the standard decimal point instead
        // of terminating the host process.
        LOCALE_DECIMAL_POINT.store(b'.', Ordering::Relaxed);
    }
}

/// Build a printf format string like `%.14g` into `fmt` (6 bytes including NUL).
fn set_number_format(fmt: &mut [u8; 6], precision: c_int) {
    let d1 = precision / 10;
    let d2 = precision % 10;
    fmt[0] = b'%';
    fmt[1] = b'.';
    let mut i = 2usize;
    if d1 != 0 {
        fmt[i] = b'0' + (d1 as u8);
        i += 1;
    }
    fmt[i] = b'0' + (d2 as u8);
    i += 1;
    fmt[i] = b'g';
    i += 1;
    fmt[i] = 0;
}

/// Format a double into `out` using the C library's `%.*g` conversion and
/// translate the locale decimal point back to `.` when required.
///
/// Returns the number of bytes written (same value `snprintf` returns).
pub(crate) fn fpconv_format(out: &mut [u8; 32], num: f64, precision: c_int) -> c_int {
    let mut fmt = [0u8; 6];
    set_number_format(&mut fmt, precision);
    let locale = LOCALE_DECIMAL_POINT.load(Ordering::Relaxed);
    // SAFETY: `out` is a 32-byte writable buffer, `fmt` is NUL terminated and
    // the single variadic argument matches the `%g` conversion.
    unsafe {
        if locale == b'.' {
            return c_format_f64(
                out.as_mut_ptr().cast::<c_char>(),
                32,
                fmt.as_ptr().cast::<c_char>(),
                num,
            );
        }
        let mut buf = [0u8; 32];
        let len = c_format_f64(
            buf.as_mut_ptr().cast::<c_char>(),
            32,
            fmt.as_ptr().cast::<c_char>(),
            num,
        );
        let mut i = 0usize;
        while i < buf.len() {
            let b = buf[i];
            out[i] = if b == locale { b'.' } else { b };
            if b == 0 {
                break;
            }
            i += 1;
        }
        len
    }
}

const fn hex_lower(n: u8) -> u8 {
    if n < 10 {
        b'0' + n
    } else {
        b'a' + (n - 10)
    }
}

const fn build_unicode_escapes() -> [[u8; 6]; 32] {
    let mut arr = [[0u8; 6]; 32];
    let mut i = 0usize;
    while i < 32 {
        arr[i] = [
            b'\\',
            b'u',
            b'0',
            b'0',
            hex_lower((i >> 4) as u8),
            hex_lower((i & 0x0f) as u8),
        ];
        i += 1;
    }
    arr
}

static UNICODE_ESCAPES: [[u8; 6]; 32] = build_unicode_escapes();

/// Look up the JSON escape sequence for a single byte, matching `char2escape`.
/// `escape_slash` reflects the process-wide forward-slash toggle.
pub(crate) fn escape_sequence(byte: u8, escape_slash: bool) -> Option<&'static [u8]> {
    match byte {
        0x08 => Some(b"\\b"),
        0x09 => Some(b"\\t"),
        0x0a => Some(b"\\n"),
        0x0c => Some(b"\\f"),
        0x0d => Some(b"\\r"),
        b'"' => Some(b"\\\""),
        b'\\' => Some(b"\\\\"),
        b'/' => {
            if escape_slash {
                Some(b"\\/")
            } else {
                None
            }
        }
        0x7f => Some(b"\\u007f"),
        0x00..=0x1f => Some(&UNICODE_ESCAPES[byte as usize][..]),
        _ => None,
    }
}

/// Append a JSON-encoded string (including surrounding quotes) to `out`.
pub(crate) fn append_json_string(out: &mut Vec<u8>, src: &[u8], escape_slash: bool) {
    let worst = src.len().saturating_mul(6).saturating_add(2);
    out.reserve(worst);
    out.push(b'"');
    for &b in src {
        if let Some(esc) = escape_sequence(b, escape_slash) {
            out.extend_from_slice(esc);
        } else {
            out.push(b);
        }
    }
    out.push(b'"');
}

/// JSON token types, with discriminants matching `json_token_type_t` so
/// `TOKEN_NAMES` can be indexed directly.
#[repr(u8)]
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub(crate) enum TokenType {
    ObjBegin = 0,
    ObjEnd = 1,
    ArrBegin = 2,
    ArrEnd = 3,
    String = 4,
    Number = 5,
    Integer = 6,
    Boolean = 7,
    Null = 8,
    Colon = 9,
    Comma = 10,
    End = 11,
    Whitespace = 12,
    Error = 13,
    Unknown = 14,
}

pub(crate) const TOKEN_NAMES: [&[u8]; 15] = [
    b"T_OBJ_BEGIN\0",
    b"T_OBJ_END\0",
    b"T_ARR_BEGIN\0",
    b"T_ARR_END\0",
    b"T_STRING\0",
    b"T_NUMBER\0",
    b"T_INTEGER\0",
    b"T_BOOLEAN\0",
    b"T_NULL\0",
    b"T_COLON\0",
    b"T_COMMA\0",
    b"T_END\0",
    b"T_WHITESPACE\0",
    b"T_ERROR\0",
    b"T_UNKNOWN\0",
];

/// Classify a byte using the same table as `cfg->ch2token`.
pub(crate) const fn token_for_byte(ch: u8) -> TokenType {
    match ch {
        b'{' => TokenType::ObjBegin,
        b'}' => TokenType::ObjEnd,
        b'[' => TokenType::ArrBegin,
        b']' => TokenType::ArrEnd,
        b',' => TokenType::Comma,
        b':' => TokenType::Colon,
        0 => TokenType::End,
        b' ' | b'\t' | b'\n' | b'\r' => TokenType::Whitespace,
        b'f' | b'i' | b'I' | b'n' | b'N' | b't' | b'"' | b'+' | b'-' => TokenType::Unknown,
        b'0'..=b'9' => TokenType::Unknown,
        _ => TokenType::Error,
    }
}

/// Decode a single character escape (`escape2char`). Returns 0 for invalid.
pub(crate) const fn escape2char(byte: u8) -> u8 {
    match byte {
        b'"' => b'"',
        b'\\' => b'\\',
        b'/' => b'/',
        b'b' => 0x08,
        b't' => b'\t',
        b'n' => b'\n',
        b'f' => 0x0c,
        b'r' => b'\r',
        b'u' => b'u',
        _ => 0,
    }
}

pub(crate) const fn valid_number_character(ch: u8) -> bool {
    if b'0' <= ch && ch <= b'9' {
        return true;
    }
    if ch == b'-' || ch == b'+' || ch == b'.' {
        return true;
    }
    let lower = ch | 0x20;
    b'a' <= lower && lower <= b'y'
}

pub(crate) const fn hexdigit2int(hex: u8) -> i32 {
    if b'0' <= hex && hex <= b'9' {
        return (hex - b'0') as i32;
    }
    let lower = hex | 0x20;
    if b'a' <= lower && lower <= b'f' {
        return 10 + (lower - b'a') as i32;
    }
    -1
}

/// Convert a Unicode codepoint to UTF-8; returns 0 if out of range.
pub(crate) fn codepoint_to_utf8(utf8: &mut [u8; 4], codepoint: i32) -> usize {
    if codepoint <= 0x7F {
        utf8[0] = codepoint as u8;
        1
    } else if codepoint <= 0x7FF {
        utf8[0] = ((codepoint >> 6) | 0xC0) as u8;
        utf8[1] = ((codepoint & 0x3F) | 0x80) as u8;
        2
    } else if codepoint <= 0xFFFF {
        utf8[0] = ((codepoint >> 12) | 0xE0) as u8;
        utf8[1] = (((codepoint >> 6) & 0x3F) | 0x80) as u8;
        utf8[2] = ((codepoint & 0x3F) | 0x80) as u8;
        3
    } else if codepoint <= 0x1FFFFF {
        utf8[0] = ((codepoint >> 18) | 0xF0) as u8;
        utf8[1] = (((codepoint >> 12) & 0x3F) | 0x80) as u8;
        utf8[2] = (((codepoint >> 6) & 0x3F) | 0x80) as u8;
        utf8[3] = ((codepoint & 0x3F) | 0x80) as u8;
        4
    } else {
        0
    }
}

/// Convert a double to a C `int` like the x86/x64 `cvttsd2si` instruction used
/// by the C implementation: NaN and out-of-range values produce `INT_MIN`.
pub(crate) fn c_double_to_int(v: f64) -> c_int {
    if v.is_nan() || v >= 2147483648.0 || v < -2147483648.0 {
        c_int::MIN
    } else {
        v.trunc() as c_int
    }
}

/// Sparse-array condition from `lua_array_length`, using wrapping multiply to
/// match C's two's-complement `items * ratio`.
pub(crate) fn is_excessively_sparse(max: c_int, items: c_int, ratio: c_int, safe: c_int) -> bool {
    ratio > 0 && max > items.wrapping_mul(ratio) && max > safe
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_defaults_match_original() {
        let cfg = Config::new();
        assert_eq!(cfg.encode_sparse_convert, 0);
        assert_eq!(cfg.encode_sparse_ratio, 2);
        assert_eq!(cfg.encode_sparse_safe, 10);
        assert_eq!(cfg.encode_max_depth, 1000);
        assert_eq!(cfg.decode_max_depth, 1000);
        assert_eq!(cfg.encode_invalid_numbers, 0);
        assert_eq!(cfg.decode_invalid_numbers, 1);
        assert_eq!(cfg.encode_keep_buffer, 1);
        assert_eq!(cfg.encode_number_precision, 14);
        assert_eq!(cfg.encode_empty_table_as_object, 1);
        assert_eq!(cfg.decode_array_with_array_mt, 0);
        assert_eq!(cfg.encode_escape_forward_slash, 1);
        assert_eq!(cfg.encode_skip_unsupported_value_types, 0);
    }

    #[test]
    fn escapes_match_char2escape_table() {
        let mut out = Vec::new();
        append_json_string(
            &mut out,
            &[
                0, 1, 7, 8, 9, 10, 11, 12, 13, 14, 31, 34, 47, 92, 127, 128, 255,
            ],
            true,
        );
        assert_eq!(
            out,
            b"\"\\u0000\\u0001\\u0007\\b\\t\\n\\u000b\\f\\r\\u000e\\u001f\\\"\\/\\\\\\u007f\x80\xff\"".to_vec()
        );
        let mut out2 = Vec::new();
        append_json_string(&mut out2, b"a/b", false);
        assert_eq!(out2, b"\"a/b\"");
        let mut out3 = Vec::new();
        append_json_string(&mut out3, b"a/b", true);
        assert_eq!(out3, b"\"a\\/b\"");
    }

    #[test]
    fn escape_sequence_boundaries() {
        assert_eq!(escape_sequence(0x00, true), Some(&b"\\u0000"[..]));
        assert_eq!(escape_sequence(0x0b, true), Some(&b"\\u000b"[..]));
        assert_eq!(escape_sequence(0x1f, true), Some(&b"\\u001f"[..]));
        assert_eq!(escape_sequence(0x20, true), None);
        assert_eq!(escape_sequence(0x22, true), Some(&b"\\\""[..]));
        assert_eq!(escape_sequence(0x2f, true), Some(&b"\\/"[..]));
        assert_eq!(escape_sequence(0x2f, false), None);
        assert_eq!(escape_sequence(0x5c, true), Some(&b"\\\\"[..]));
        assert_eq!(escape_sequence(0x7f, true), Some(&b"\\u007f"[..]));
        assert_eq!(escape_sequence(0x80, true), None);
        assert_eq!(escape_sequence(b'A', true), None);
    }

    #[test]
    fn fpconv_formats_like_c_snprintf() {
        let mut buf = [0u8; 32];
        let len = fpconv_format(&mut buf, core::f64::consts::PI, 14);
        assert_eq!(&buf[..len as usize], b"3.1415926535898");
        let len = fpconv_format(&mut buf, 0.1, 14);
        assert_eq!(&buf[..len as usize], b"0.1");
        let len = fpconv_format(&mut buf, 1.234567890123456, 16);
        assert_eq!(&buf[..len as usize], b"1.234567890123456");
        let len = fpconv_format(&mut buf, 1e20, 14);
        assert_eq!(&buf[..len as usize], b"1e+20");
        let len = fpconv_format(&mut buf, 1e-7, 14);
        assert_eq!(&buf[..len as usize], b"1e-07");
        let len = fpconv_format(&mut buf, -0.0, 14);
        assert_eq!(&buf[..len as usize], b"-0");
    }

    #[test]
    fn token_table_matches_c() {
        assert_eq!(token_for_byte(0), TokenType::End);
        assert_eq!(token_for_byte(b'{'), TokenType::ObjBegin);
        assert_eq!(token_for_byte(b'}'), TokenType::ObjEnd);
        assert_eq!(token_for_byte(b'['), TokenType::ArrBegin);
        assert_eq!(token_for_byte(b']'), TokenType::ArrEnd);
        assert_eq!(token_for_byte(b','), TokenType::Comma);
        assert_eq!(token_for_byte(b':'), TokenType::Colon);
        for ws in [b' ', b'\t', b'\n', b'\r'] {
            assert_eq!(token_for_byte(ws), TokenType::Whitespace);
        }
        for u in b"fiInNt\"+-0123456789" {
            assert_eq!(token_for_byte(*u), TokenType::Unknown);
        }
        for e in b"abcdeghjklmopqrsuvwxyz@./?" {
            assert_eq!(token_for_byte(*e), TokenType::Error);
        }
        assert_eq!(token_for_byte(b'x'), TokenType::Error);
        assert_eq!(token_for_byte(0xff), TokenType::Error);
    }

    #[test]
    fn escape2char_matches_c() {
        assert_eq!(escape2char(b'"'), b'"');
        assert_eq!(escape2char(b'\\'), b'\\');
        assert_eq!(escape2char(b'/'), b'/');
        assert_eq!(escape2char(b'b'), 0x08);
        assert_eq!(escape2char(b't'), b'\t');
        assert_eq!(escape2char(b'n'), b'\n');
        assert_eq!(escape2char(b'f'), 0x0c);
        assert_eq!(escape2char(b'r'), b'\r');
        assert_eq!(escape2char(b'u'), b'u');
        assert_eq!(escape2char(b'x'), 0);
        assert_eq!(escape2char(0), 0);
    }

    #[test]
    fn unicode_helpers_match_c() {
        assert_eq!(hexdigit2int(b'0'), 0);
        assert_eq!(hexdigit2int(b'9'), 9);
        assert_eq!(hexdigit2int(b'a'), 10);
        assert_eq!(hexdigit2int(b'F'), 15);
        assert_eq!(hexdigit2int(b'g'), -1);
        assert_eq!(hexdigit2int(0), -1);

        let mut utf8 = [0u8; 4];
        let n = codepoint_to_utf8(&mut utf8, 0x7f);
        assert_eq!(&utf8[..n], &[0x7f]);
        let n = codepoint_to_utf8(&mut utf8, 0xe9);
        assert_eq!(&utf8[..n], &[0xc3, 0xa9]);
        let n = codepoint_to_utf8(&mut utf8, 0x4e16);
        assert_eq!(&utf8[..n], &[0xe4, 0xb8, 0x96]);
        let n = codepoint_to_utf8(&mut utf8, 0x1f600);
        assert_eq!(&utf8[..n], &[0xf0, 0x9f, 0x98, 0x80]);
        let n = codepoint_to_utf8(&mut utf8, 0x200000);
        assert_eq!(n, 0);
    }

    #[test]
    fn number_character_rules() {
        for ch in b"0123456789-+.aAyY" {
            assert!(valid_number_character(*ch), "expected valid: {ch}");
        }
        for ch in b"zZ_/ ," {
            assert!(!valid_number_character(*ch), "expected invalid: {ch}");
        }
        assert!(!valid_number_character(0));
    }

    #[test]
    fn sparse_condition_matches_cases() {
        // max=5, items=2, ratio=2, safe=10 => not sparse (max > 4 is true, but max > 10 false)
        assert!(!is_excessively_sparse(5, 2, 2, 10));
        // max=5, items=2, ratio=2, safe=0 => sparse
        assert!(is_excessively_sparse(5, 2, 2, 0));
        // ratio=0 disables the check
        assert!(!is_excessively_sparse(100, 1, 0, 0));
        // ratio=1 always sparse when max > items
        assert!(is_excessively_sparse(2, 1, 1, 0));
        assert!(!is_excessively_sparse(1, 1, 1, 0));
    }

    #[test]
    fn double_to_int_matches_x64_cvt() {
        assert_eq!(c_double_to_int(0.0), 0);
        assert_eq!(c_double_to_int(-0.0), 0);
        assert_eq!(c_double_to_int(2.9), 2);
        assert_eq!(c_double_to_int(-2.9), -2);
        assert_eq!(c_double_to_int(2147483647.0), i32::MAX);
        assert_eq!(c_double_to_int(-2147483648.0), i32::MIN);
        assert_eq!(c_double_to_int(2147483648.0), i32::MIN);
        assert_eq!(c_double_to_int(1e20), i32::MIN);
        assert_eq!(c_double_to_int(f64::INFINITY), i32::MIN);
        assert_eq!(c_double_to_int(f64::NEG_INFINITY), i32::MIN);
        assert_eq!(c_double_to_int(f64::NAN), i32::MIN);
    }
}
