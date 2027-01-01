//! Rust implementation of Millennium's CSS root-color parser.
//!
//! This crate is compiled as a `staticlib` (`css_parser_rs`) and exposes a
//! small C ABI consumed by `src/bindings/css_parser.cc`. The C header lives at
//! `src/include/rust/css_parser_rs.h` and is generated with `cbindgen` from
//! `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_css_trim`]: trim ` `, `\t`, `\n`, `\r`.
//! - [`m_css_convert_from_hex`]: convert a hex color into the requested color
//!   type representation (`nullopt` is reported via `has_value == 0`).
//! - [`m_css_convert_to_hex`]: convert rgb/rgba/raw/hex text into `#rrggbb` /
//!   `#rrggbbaa` (`nullopt` is reported via `has_value == 0`).
//! - [`m_css_expand_shorthand_hex`]: expand `#abc` to `#aabbcc`.
//! - [`m_css_try_raw_parse`] / [`m_css_parse_color`]: color type detection.
//! - [`m_css_extract_root_block`]: extract the greedy `:root { ... }` block.
//! - [`m_css_parse_properties`]: parse properties and comments into two
//!   length-prefixed binary maps (see [`util::encode_properties`] and
//!   [`util::encode_property_map`]).
//! - [`m_css_generate_color_metadata`]: decode the two binary maps and return
//!   compact JSON metadata text.
//! - [`m_css_parse_root_colors`]: read a CSS file and return compact JSON
//!   metadata text (`[]` when unreadable or no root block).
//! - [`m_css_free`]: free any buffer returned by the functions above.
//!
//! # Error handling and exception parity
//!
//! Every entry point is wrapped in [`m_ffi::guard_ffi`] so no panic can escape
//! the `extern "C"` boundary. Shared status codes come from `m-ffi`
//! (`M_OK = 0`, `M_ERR_INVALID_INPUT = -1`, `M_ERR_IO = -2`, `M_ERR_NOMEM = -3`,
//! `M_ERR_INTERNAL = -4`). Functions that mirror C++ operations which could
//! throw also accept an optional `uint8_t *error_kind` out parameter:
//!
//! - `0`: unset / not a C++ color exception
//! - [`M_CSS_ERROR_KIND_INVALID_ARGUMENT`] (`1`): throw `std::invalid_argument`
//! - [`M_CSS_ERROR_KIND_OUT_OF_RANGE`] (`2`): throw `std::out_of_range`
//!
//! The C++ shim uses this to rethrow the exact original exception type while
//! `err_buf` carries the detail message.
//!
//! # Thread safety
//!
//! All functions in this crate are pure/stateless and reentrant. There is no
//! global mutable state and no shared cache; byte scans are performed per
//! call. Concurrent calls from multiple threads are safe as long as each call
//! uses distinct output pointers/error buffers and inputs remain valid for the
//! duration of the call. Results are independently owned Rust allocations that
//! may be freed on any thread with [`m_css_free`].
//!
//! # Memory ownership
//!
//! Every successful output buffer is allocated by Rust and returned via
//! `out_data`/`out_len`. Callers must copy the bytes and release the buffer
//! with [`m_css_free(ptr, len)`] using the exact same `len`; never free these
//! buffers with the C/C++ allocator or across CRT heaps. Empty outputs are
//! returned as null/0; `m_css_free(nullptr, 0)` is a no-op.
//!
//! # 32-bit compatibility
//!
//! The crate uses linear ASCII byte scans without a regex dependency or
//! Unicode tables, so there is no SIMD/AVX2
//! requirement. All length conversions from the binary map format go through
//! checked `usize::try_from`/checked addition so 32-bit and 64-bit targets share
//! the same guard semantics.

mod color;
mod parser;
mod util;

// Native services share these Rust APIs instead of crossing the C ABI and
// reparsing data through the host for every color conversion.
pub use color::convert_from_hex;
pub use util::CssError;

pub fn root_color_metadata(content: &[u8]) -> Result<Vec<u8>, CssError> {
    let block = parser::extract_root_block(content);
    let (properties, metadata) = parser::parse_properties(&block);
    parser::generate_color_metadata(&properties, &metadata)
}

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{guard_ffi, MError};

/// Error kind value meaning `std::invalid_argument`.
pub const M_CSS_ERROR_KIND_INVALID_ARGUMENT: u8 = 1;
/// Error kind value meaning `std::out_of_range`.
pub const M_CSS_ERROR_KIND_OUT_OF_RANGE: u8 = 2;

/// Validate and initialize an output pair.
///
/// # Safety
///
/// `out_data`/`out_len` are caller-provided and only dereferenced after null
/// checks.
unsafe fn init_output(out_data: *mut *mut u8, out_len: *mut usize) -> Result<(), MError> {
    if out_data.is_null() || out_len.is_null() {
        return Err(MError::invalid_input("output pointer is null"));
    }
    // SAFETY: both pointers were checked for null and are caller-provided.
    unsafe {
        *out_data = ptr::null_mut();
        *out_len = 0;
    }
    Ok(())
}

/// Borrow a raw `(ptr, len)` byte buffer as a slice.
///
/// # Safety
///
/// When `len > 0`, `ptr` must point to at least `len` readable bytes that stay
/// valid for the duration of the returned slice.
unsafe fn input_bytes<'a>(ptr: *const u8, len: usize, what: &str) -> Result<&'a [u8], MError> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(MError::invalid_input(format!(
            "{what}: null pointer with non-zero length"
        )));
    }
    // SAFETY: guaranteed by the caller of the FFI function.
    Ok(unsafe { core::slice::from_raw_parts(ptr, len) })
}

/// Record the C++ exception kind and convert the error for `guard_ffi`.
///
/// # Safety
///
/// `error_kind` must be null or point to a writable `u8`.
unsafe fn report_css_error(error_kind: *mut u8, err: &util::CssError) -> MError {
    if !error_kind.is_null() {
        // SAFETY: checked for null above; caller provided the pointer.
        unsafe { *error_kind = err.kind() };
    }
    MError::invalid_input(err.message().to_string())
}

/// Initialize an optional `error_kind` out parameter to `0`.
///
/// # Safety
///
/// `error_kind` must be null or point to a writable `u8`.
unsafe fn init_error_kind(error_kind: *mut u8) {
    if !error_kind.is_null() {
        // SAFETY: checked for null above; caller provided the pointer.
        unsafe { *error_kind = 0 };
    }
}

/// Trim ` `, `\t`, `\n` and `\r` from both ends of a byte string.
///
/// # Safety
///
/// `input` must point to `input_len` readable bytes (may be null when
/// `input_len == 0`), and the output/error pointers follow the crate contract.
#[no_mangle]
pub unsafe extern "C" fn m_css_trim(
    input: *const u8,
    input_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe { init_output(out_data, out_len)? };
        let input = unsafe { input_bytes(input, input_len, "trim")? };
        let result = util::trim_bytes(input).to_vec();
        // SAFETY: outputs were initialized and validated above.
        unsafe { m_ffi::write_output(result, out_data, out_len) };
        Ok(())
    })
}

/// Convert a hex color into the representation selected by `color_type`
/// (`1` = RawRGB, `2` = RGB, `3` = RawRGBA, `4` = RGBA, `5` = Hex,
/// `6` = Unknown). On success returns `M_OK`; `*has_value` is `0` for
/// `std::nullopt` and `1` when `out_data`/`out_len` hold the string.
///
/// If the original C++ would throw, returns `M_ERR_INVALID_INPUT` with
/// `error_kind` set to `1`/`2` for `std::invalid_argument`/`std::out_of_range`.
///
/// # Safety
///
/// Pointer arguments follow the crate contract; `has_value` must be non-null,
/// `error_kind` may be null.
#[no_mangle]
pub unsafe extern "C" fn m_css_convert_from_hex(
    color: *const u8,
    color_len: usize,
    color_type: i32,
    has_value: *mut u8,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    error_kind: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe {
            init_output(out_data, out_len)?;
            init_error_kind(error_kind);
        }
        if has_value.is_null() {
            return Err(MError::invalid_input("has_value pointer is null"));
        }
        // SAFETY: checked for null above.
        unsafe { *has_value = 0 };
        let color = unsafe { input_bytes(color, color_len, "convert_from_hex")? };
        match color::convert_from_hex(color, color_type) {
            Ok(Some(value)) => {
                // SAFETY: has_value is non-null and outputs were initialized.
                unsafe {
                    *has_value = 1;
                    m_ffi::write_output(value, out_data, out_len);
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(err) => Err(unsafe { report_css_error(error_kind, &err) }),
        }
    })
}

/// Convert rgb/rgba/raw/hex color text to `#rrggbb` or `#rrggbbaa`.
///
/// On success returns `M_OK`; `*has_value` is `1` for `Some` and `0` for
/// `std::nullopt` (matching `color_type` values outside the handled set).
/// `error_kind` follows the same convention as [`m_css_convert_from_hex`].
///
/// # Safety
///
/// Same contract as [`m_css_convert_from_hex`].
#[no_mangle]
pub unsafe extern "C" fn m_css_convert_to_hex(
    color: *const u8,
    color_len: usize,
    color_type: i32,
    has_value: *mut u8,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    error_kind: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe {
            init_output(out_data, out_len)?;
            init_error_kind(error_kind);
        }
        if has_value.is_null() {
            return Err(MError::invalid_input("has_value pointer is null"));
        }
        // SAFETY: checked for null above.
        unsafe { *has_value = 0 };
        let color = unsafe { input_bytes(color, color_len, "convert_to_hex")? };
        match color::convert_to_hex(color, color_type) {
            Ok(Some(value)) => {
                // SAFETY: has_value is non-null and outputs were initialized.
                unsafe {
                    *has_value = 1;
                    m_ffi::write_output(value, out_data, out_len);
                }
                Ok(())
            }
            Ok(None) => Ok(()),
            Err(err) => Err(unsafe { report_css_error(error_kind, &err) }),
        }
    })
}

/// Expand a four-character `#rgb` shorthand to `#rrggbb`; other inputs are
/// returned unchanged.
///
/// # Safety
///
/// Pointer arguments follow the crate contract.
#[no_mangle]
pub unsafe extern "C" fn m_css_expand_shorthand_hex(
    short_hex: *const u8,
    short_hex_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe { init_output(out_data, out_len)? };
        let short_hex = unsafe { input_bytes(short_hex, short_hex_len, "expand_shorthand_hex")? };
        let result = color::expand_shorthand_hex(short_hex);
        // SAFETY: outputs were initialized and validated above.
        unsafe { m_ffi::write_output(result, out_data, out_len) };
        Ok(())
    })
}

/// Detect raw color syntax (`"r, g, b"` / `"r, g, b, a"` raw forms).
///
/// # Safety
///
/// Pointer arguments follow the crate contract; `out_type` must be non-null.
#[no_mangle]
pub unsafe extern "C" fn m_css_try_raw_parse(
    color: *const u8,
    color_len: usize,
    out_type: *mut i32,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_type.is_null() {
            return Err(MError::invalid_input("out_type pointer is null"));
        }
        // SAFETY: checked for null above.
        unsafe { *out_type = 0 };
        let color = unsafe { input_bytes(color, color_len, "try_raw_parse")? };
        // SAFETY: checked for null above.
        unsafe { *out_type = color::try_raw_parse(color) };
        Ok(())
    })
}

/// Detect the color type of a CSS color value (`rgb(`, `rgba(`, `#`, raw
/// comma forms, else `Unknown`).
///
/// # Safety
///
/// Pointer arguments follow the crate contract; `out_type` must be non-null.
#[no_mangle]
pub unsafe extern "C" fn m_css_parse_color(
    color: *const u8,
    color_len: usize,
    out_type: *mut i32,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_type.is_null() {
            return Err(MError::invalid_input("out_type pointer is null"));
        }
        // SAFETY: checked for null above.
        unsafe { *out_type = 0 };
        let color = unsafe { input_bytes(color, color_len, "parse_color")? };
        // SAFETY: checked for null above.
        unsafe { *out_type = color::parse_color(color) };
        Ok(())
    })
}

/// Extract the greedy `:root { ... }` block from CSS source.
///
/// # Safety
///
/// Pointer arguments follow the crate contract.
#[no_mangle]
pub unsafe extern "C" fn m_css_extract_root_block(
    file_content: *const u8,
    file_content_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe { init_output(out_data, out_len)? };
        let content = unsafe { input_bytes(file_content, file_content_len, "extract_root_block")? };
        let result = parser::extract_root_block(content);
        // SAFETY: outputs were initialized and validated above.
        unsafe { m_ffi::write_output(result, out_data, out_len) };
        Ok(())
    })
}

/// Parse CSS properties (and `@name`/`@description` comment metadata) from a
/// root block.
///
/// Returns two Rust-owned binary blobs, freed with [`m_css_free`]:
///
/// - `out_properties`: `u64_le count`, repeated
///   `u64_le key_len, key bytes, u64_le value_len, value bytes`
/// - `out_property_map`: `u64_le count`, repeated
///   `u64_le key_len, key bytes, u64_le name_len, name bytes, u64_le desc_len, desc bytes`
///
/// Records are sorted by key (byte lexicographic order, matching `std::map`).
///
/// # Safety
///
/// All output pointers must be non-null; input pointer follows the crate
/// contract.
#[no_mangle]
pub unsafe extern "C" fn m_css_parse_properties(
    block: *const u8,
    block_len: usize,
    out_properties: *mut *mut u8,
    out_properties_len: *mut usize,
    out_property_map: *mut *mut u8,
    out_property_map_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe {
            init_output(out_properties, out_properties_len)?;
            init_output(out_property_map, out_property_map_len)?;
        }
        let block = unsafe { input_bytes(block, block_len, "parse_properties")? };
        let (properties, property_map) = parser::parse_properties(block);
        let encoded_properties = util::encode_properties(&properties);
        let encoded_property_map = util::encode_property_map(&property_map);
        // SAFETY: outputs were initialized and validated above.
        unsafe {
            m_ffi::write_output(encoded_properties, out_properties, out_properties_len);
            m_ffi::write_output(encoded_property_map, out_property_map, out_property_map_len);
        }
        Ok(())
    })
}

/// Generate the color metadata JSON array from binary-encoded property maps.
///
/// `properties` and `property_map` use the binary formats documented on
/// [`m_css_parse_properties`]. On success `out_data`/`out_len` hold compact
/// JSON text owned by Rust. If the original C++ would throw, returns
/// `M_ERR_INVALID_INPUT` with `error_kind` set appropriately.
///
/// # Safety
///
/// Input/output pointers follow the crate contract.
#[no_mangle]
pub unsafe extern "C" fn m_css_generate_color_metadata(
    properties: *const u8,
    properties_len: usize,
    property_map: *const u8,
    property_map_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    error_kind: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe {
            init_output(out_data, out_len)?;
            init_error_kind(error_kind);
        }
        let properties_bytes = unsafe {
            input_bytes(
                properties,
                properties_len,
                "generate_color_metadata.properties",
            )?
        };
        let property_map_bytes = unsafe {
            input_bytes(
                property_map,
                property_map_len,
                "generate_color_metadata.property_map",
            )?
        };
        let decoded_properties = util::decode_properties(properties_bytes).map_err(|message| {
            MError::invalid_input(format!("generate_color_metadata: {message}"))
        })?;
        let decoded_property_map =
            util::decode_property_map(property_map_bytes).map_err(|message| {
                MError::invalid_input(format!("generate_color_metadata: {message}"))
            })?;
        match parser::generate_color_metadata(&decoded_properties, &decoded_property_map) {
            Ok(json) => {
                // SAFETY: outputs were initialized and validated above.
                unsafe { m_ffi::write_output(json, out_data, out_len) };
                Ok(())
            }
            Err(err) => Err(unsafe { report_css_error(error_kind, &err) }),
        }
    })
}

/// Parse root colors from a CSS file path (UTF-8 bytes) and return compact JSON
/// metadata text. Missing/unopenable files and files without a root block
/// return `M_OK` with `[]`, matching the original C++ behavior.
///
/// # Safety
///
/// Input/output pointers follow the crate contract.
#[no_mangle]
pub unsafe extern "C" fn m_css_parse_root_colors(
    path: *const u8,
    path_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    error_kind: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe {
            init_output(out_data, out_len)?;
            init_error_kind(error_kind);
        }
        let path = unsafe { input_bytes(path, path_len, "parse_root_colors.path")? };
        match parser::parse_root_colors(path) {
            Ok(json) => {
                // SAFETY: outputs were initialized and validated above.
                unsafe { m_ffi::write_output(json, out_data, out_len) };
                Ok(())
            }
            Err(err) => Err(unsafe { report_css_error(error_kind, &err) }),
        }
    })
}

/// Free a buffer previously returned by this crate.
///
/// `ptr` must be null or a pointer returned via an output pointer from one of
/// the functions above, paired with the exact same `len`. Passing null or
/// `len == 0` is a no-op.
///
/// # Safety
///
/// `ptr` must either be null or an unfreed pointer returned by this crate with
/// the matching length.
#[no_mangle]
pub unsafe extern "C" fn m_css_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract of m_css_free matches m_ffi::free_bytes.
    unsafe { m_ffi::free_bytes(ptr.cast::<u8>(), len) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::{M_ERR_INVALID_INPUT, M_OK};
    use std::ffi::CStr;

    fn take_buffer(out_ptr: *mut u8, out_len: usize) -> Vec<u8> {
        if out_ptr.is_null() {
            assert_eq!(out_len, 0);
            return Vec::new();
        }
        let bytes = unsafe { core::slice::from_raw_parts(out_ptr, out_len) }.to_vec();
        unsafe { m_css_free(out_ptr.cast::<c_void>(), out_len) };
        bytes
    }

    #[test]
    fn ffi_trim_and_shorthand_roundtrip() {
        let input = b" \t\n  #abc \r\n";
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_css_trim(
                input.as_ptr(),
                input.len(),
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(take_buffer(out_ptr, out_len), b"#abc");

        let short = b"#abc";
        let status = unsafe {
            m_css_expand_shorthand_hex(
                short.as_ptr(),
                short.len(),
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(take_buffer(out_ptr, out_len), b"#aabbcc");
    }

    #[test]
    fn ffi_convert_from_hex_reports_nullopt_and_errors() {
        let mut has_value: u8 = 1;
        let mut error_kind: u8 = 0;
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 128];

        let color = b"#10203080";
        let status = unsafe {
            m_css_convert_from_hex(
                color.as_ptr(),
                color.len(),
                color::rgba_type(),
                &mut has_value,
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(has_value, 1);
        assert_eq!(take_buffer(out_ptr, out_len), b"rgba(16, 32, 48, 0.50)");

        let unknown = b"not-a-color";
        let status = unsafe {
            m_css_convert_from_hex(
                unknown.as_ptr(),
                unknown.len(),
                color::unknown_type(),
                &mut has_value,
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(has_value, 0);
        assert!(out_ptr.is_null());
        assert_eq!(out_len, 0);

        let bad = b"abc";
        let status = unsafe {
            m_css_convert_from_hex(
                bad.as_ptr(),
                bad.len(),
                color::hex_type(),
                &mut has_value,
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        assert_eq!(has_value, 0);
        assert_eq!(error_kind, M_CSS_ERROR_KIND_OUT_OF_RANGE);
        assert!(out_ptr.is_null());
        let message = unsafe { CStr::from_ptr(err.as_ptr()) }.to_str().unwrap();
        assert!(message.contains("substr"));
    }

    #[test]
    fn ffi_convert_to_hex_and_type_detection() {
        let mut has_value: u8 = 0;
        let mut error_kind: u8 = 0;
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 128];

        let color = b"rgb(10, 20, 30)";
        let status = unsafe {
            m_css_convert_to_hex(
                color.as_ptr(),
                color.len(),
                color::rgb_type(),
                &mut has_value,
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(has_value, 1);
        assert_eq!(take_buffer(out_ptr, out_len), b"#0a141e");

        let mut type_out: i32 = 0;
        let status = unsafe {
            m_css_parse_color(
                color.as_ptr(),
                color.len(),
                &mut type_out,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(type_out, color::rgb_type());

        let raw = b"1, 2, 3, 4";
        let status = unsafe {
            m_css_try_raw_parse(
                raw.as_ptr(),
                raw.len(),
                &mut type_out,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(type_out, color::raw_rgba_type());

        let huge = b"99999999999999999999, 1, 2";
        let status = unsafe {
            m_css_convert_to_hex(
                huge.as_ptr(),
                huge.len(),
                color::raw_rgb_type(),
                &mut has_value,
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        assert_eq!(error_kind, M_CSS_ERROR_KIND_OUT_OF_RANGE);
    }

    #[test]
    fn ffi_parse_properties_and_generate_metadata() {
        let block = b"/* @name Accent */\n--accent: #66c0f4;\n--short: #abc;\n--skip: nope;\n";
        let mut props_ptr: *mut u8 = ptr::null_mut();
        let mut props_len: usize = 0;
        let mut pm_ptr: *mut u8 = ptr::null_mut();
        let mut pm_len: usize = 0;
        let mut err = [0 as c_char; 128];

        let status = unsafe {
            m_css_parse_properties(
                block.as_ptr(),
                block.len(),
                &mut props_ptr,
                &mut props_len,
                &mut pm_ptr,
                &mut pm_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let encoded_props = unsafe { core::slice::from_raw_parts(props_ptr, props_len) };
        let encoded_pm = unsafe { core::slice::from_raw_parts(pm_ptr, pm_len) };
        let props = util::decode_properties(encoded_props).unwrap();
        let pm = util::decode_property_map(encoded_pm).unwrap();
        assert_eq!(props.len(), 3);
        assert_eq!(pm.get(&b"--accent"[..]).unwrap().0, b"Accent");

        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut error_kind: u8 = 0;
        let status = unsafe {
            m_css_generate_color_metadata(
                props_ptr,
                props_len,
                pm_ptr,
                pm_len,
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let json = take_buffer(out_ptr, out_len);
        assert_eq!(
            String::from_utf8(json).unwrap(),
            "[{\"color\":\"--accent\",\"name\":\"Accent\",\"description\":null,\"type\":5,\"defaultColor\":\"#66c0f4\"},\
             {\"color\":\"--short\",\"name\":null,\"description\":null,\"type\":5,\"defaultColor\":\"#aabbcc\"}]"
        );
        unsafe {
            m_css_free(props_ptr.cast::<c_void>(), props_len);
            m_css_free(pm_ptr.cast::<c_void>(), pm_len);
        }
    }

    #[test]
    fn ffi_parse_root_colors_missing_and_throw() {
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut error_kind: u8 = 0;
        let mut err = [0 as c_char; 128];

        let missing = std::env::temp_dir().join("millennium-css-parser-rs-ffi-missing.css");
        let missing_bytes = missing.to_string_lossy().into_owned();
        let status = unsafe {
            m_css_parse_root_colors(
                missing_bytes.as_ptr(),
                missing_bytes.len(),
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(take_buffer(out_ptr, out_len), b"[]");

        let bad_path = std::env::temp_dir().join(format!(
            "millennium-css-parser-rs-ffi-bad-{}.css",
            std::process::id()
        ));
        std::fs::write(&bad_path, b":root { --bad: rgb(abc, 1, 2); }").unwrap();
        let bad_bytes = bad_path.to_string_lossy().into_owned();
        let status = unsafe {
            m_css_parse_root_colors(
                bad_bytes.as_ptr(),
                bad_bytes.len(),
                &mut out_ptr,
                &mut out_len,
                &mut error_kind,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        assert_eq!(error_kind, M_CSS_ERROR_KIND_INVALID_ARGUMENT);
        assert!(out_ptr.is_null());
        let _ = std::fs::remove_file(&bad_path);
    }

    #[test]
    fn ffi_reports_errors_for_null_outputs_and_null_inputs() {
        let mut err = [0 as c_char; 128];
        let status = unsafe {
            m_css_trim(
                b"x".as_ptr(),
                1,
                ptr::null_mut(),
                ptr::null_mut(),
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        assert!(!unsafe { CStr::from_ptr(err.as_ptr()) }
            .to_str()
            .unwrap()
            .is_empty());

        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let status = unsafe {
            m_css_trim(
                ptr::null(),
                3,
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        assert!(out_ptr.is_null());
        assert_eq!(out_len, 0);
        unsafe { m_css_free(ptr::null_mut(), 0) };
    }
}
