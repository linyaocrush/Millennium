//! Rust implementation of STAR container decoding for Millennium.
//!
//! This crate is compiled as a `staticlib` (`star_codec`) and exposes a small
//! C ABI consumed by `src/include/millennium/star_parser.h` and
//! `src/engine/star_parser.cc`. The C header lives at
//! `src/include/rust/star_codec.h` and is generated with `cbindgen` from
//! `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_star_decompress`]: decompress an LZ4-variant STAR payload.
//! - [`m_star_read_javascript`]: read the primary JavaScript entry from a STAR
//!   file's frontend (`0`) or webkit (`1`) section.
//! - [`m_star_read_asset_index`]: read the raw asset table index from a STAR
//!   file and return a length-prefixed binary blob.
//! - [`m_star_free`]: free any buffer returned by the functions above.
//!
//! # Memory ownership
//!
//! Every successful output buffer is allocated by Rust and returned via
//! `out_data`/`out_len`. The caller must copy/use the bytes and then release the
//! buffer with `m_star_free(ptr, len)` using the exact same `len`. Callers must
//! never free these buffers with the C/C++ allocator or cross CRT heaps. Error
//! strings are written into a caller-provided `char* err_buf` of capacity
//! `err_cap` and are always NUL-terminated when capacity is non-zero.
//!
//! # Error handling
//!
//! All entry points use `std::panic::catch_unwind` through
//! [`m_ffi::guard_ffi`]; no panic can escape the `extern "C"` boundary. Shared
//! status codes are defined in `m-ffi`: `M_OK = 0`,
//! `M_ERR_INVALID_INPUT = -1`, `M_ERR_IO = -2`, `M_ERR_NOMEM = -3`,
//! `M_ERR_INTERNAL = -4`. Error details are written to `err_buf`.
//!
//! # Thread safety
//!
//! All functions in this crate are pure/reentrant: there is no global mutable
//! state, no shared cache, and every output buffer is independently owned.
//! Concurrent calls from multiple threads are safe as long as each call uses
//! distinct output pointers/error buffers (and the input pointer remains valid
//! and immutable for the duration of the call). Because each caller receives
//! its own Rust-owned allocation, results may be freed on any thread using
//! `m_star_free`.
//!
//! # 32-bit compatibility
//!
//! The crate has no SIMD-forcing dependencies and only depends on `m-ffi`
//! (which has no external dependencies). All arithmetic that follows C++
//! `size_t` casts uses `usize` with explicit guarding so behavior matches on
//! 32-bit and 64-bit targets.

mod decompress;
mod format;

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{guard_ffi, MError};

/// Read and validate a STAR plugin using the same bounded decoder as the C ABI.
/// Native scanners use this entry point to avoid a serialize/copy/free FFI roundtrip.
pub fn parse_plugin(path: &std::path::Path) -> Result<serde_json::Value, MError> {
    format::parse_plugin(path)
}

/// Validate and initialize the caller-provided output pair.
///
/// # Safety
///
/// `out_data`/`out_len` are provided by the C caller and may be null; they are
/// only dereferenced after the null check.
unsafe fn init_outputs(out_data: *mut *mut u8, out_len: *mut usize) -> Result<(), MError> {
    if out_data.is_null() || out_len.is_null() {
        return Err(MError::invalid_input("output pointer is null"));
    }
    // SAFETY: both pointers were just checked for null and are caller-provided.
    unsafe {
        *out_data = ptr::null_mut();
        *out_len = 0;
    }
    Ok(())
}

/// Borrow a raw `(ptr, len)` byte buffer as a Rust slice.
///
/// # Safety
///
/// When `len > 0`, `ptr` must point to at least `len` readable bytes that stay
/// valid for the duration of the returned slice.
unsafe fn bytes_from_raw<'a>(ptr: *const u8, len: usize, what: &str) -> Result<&'a [u8], MError> {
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

/// Convert a UTF-8 path prefix buffer to a `PathBuf`.
///
/// # Safety
///
/// Same requirements as [`bytes_from_raw`].
unsafe fn path_from_raw(ptr: *const c_char, len: usize) -> Result<std::path::PathBuf, MError> {
    // SAFETY: delegated to bytes_from_raw; `c_char` and `u8` have the same size.
    let bytes = unsafe { bytes_from_raw(ptr.cast::<u8>(), len, "path")? };
    let text =
        std::str::from_utf8(bytes).map_err(|_| MError::invalid_input("path is not valid UTF-8"))?;
    Ok(std::path::PathBuf::from(text))
}

/// Decompress a STAR LZ4-variant stream.
///
/// On success returns `M_OK` and stores a Rust-owned output buffer in
/// `*out_data`/`*out_len` (null/0 for an empty result), which must be freed
/// with [`m_star_free`]. On failure returns one of the shared `M_ERR_*` codes
/// and writes a NUL-terminated detail into `err_buf`.
///
/// # Safety
///
/// `src` must point to `src_len` readable bytes (may be null only when
/// `src_len == 0`), and `out_data`/`out_len`/`err_buf` must be valid writable
/// pointers (or `err_buf` may be null when `err_cap == 0`).
#[no_mangle]
pub unsafe extern "C" fn m_star_decompress(
    src: *const u8,
    src_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe { init_outputs(out_data, out_len)? };
        // SAFETY: pointer/length contract is documented on the function.
        let input = unsafe { bytes_from_raw(src, src_len, "star_decompress")? };
        let output = decompress::star_decompress(input)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { m_ffi::write_output(output, out_data, out_len) };
        Ok(())
    })
}

/// Read the JavaScript bundle from a STAR file.
///
/// `section` matches the C++ `star_js_section` enum values: `0` = frontend,
/// `1` = webkit. Any other value is rejected as invalid input. Missing files,
/// malformed headers, and sections that cannot be decoded return `M_OK` with an
/// empty output (the C++ shim logs extraction errors from `err_buf` and returns
/// an empty string, matching the original behavior).
///
/// # Safety
///
/// `path_utf8` must point to `path_len` bytes of UTF-8 (may be null only when
/// `path_len == 0`), and `out_data`/`out_len`/`err_buf` must be valid writable
/// pointers (or `err_buf` may be null when `err_cap == 0`).
#[no_mangle]
pub unsafe extern "C" fn m_star_read_javascript(
    path_utf8: *const c_char,
    path_len: usize,
    section: u32,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe { init_outputs(out_data, out_len)? };
        let target_id = match section {
            0 => format::SEC_FRONTEND,
            1 => format::SEC_WEBKIT,
            other => {
                return Err(MError::invalid_input(format!(
                    "unknown javascript section {other}"
                )))
            }
        };
        // SAFETY: pointer/length contract is documented on the function.
        let path = unsafe { path_from_raw(path_utf8, path_len)? };
        let output = format::read_javascript(&path, target_id)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { m_ffi::write_output(output, out_data, out_len) };
        Ok(())
    })
}

/// Read the raw asset index from a STAR file.
///
/// Returns a length-prefixed binary blob in `*out_data`/`*out_len` (owned by
/// Rust, freed with [`m_star_free`]):
///
/// - `u32` little-endian entry count
/// - repeated: `u32` name length, name bytes, `u64` file offset, `u64`
///   compressed length, `u64` uncompressed length (all little-endian)
///
/// Missing/invalid files, non-raw asset sections, bogus counts, and truncated
/// tables produce `M_OK` with an empty entry list or the partial entries
/// collected before truncation, matching the original C++ behavior. Only
/// invalid arguments/panics produce an error status.
///
/// # Safety
///
/// `path_utf8` must point to `path_len` bytes of UTF-8 (may be null only when
/// `path_len == 0`), and `out_data`/`out_len`/`err_buf` must be valid writable
/// pointers (or `err_buf` may be null when `err_cap == 0`).
#[no_mangle]
pub unsafe extern "C" fn m_star_read_asset_index(
    path_utf8: *const c_char,
    path_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe { init_outputs(out_data, out_len)? };
        // SAFETY: pointer/length contract is documented on the function.
        let path = unsafe { path_from_raw(path_utf8, path_len)? };
        let entries = format::read_asset_index(&path)?;
        let blob = format::encode_asset_index(&entries);
        // SAFETY: outputs were initialized and validated above.
        unsafe { m_ffi::write_output(blob, out_data, out_len) };
        Ok(())
    })
}

/// Parse a STAR file into plugin metadata.
///
/// On success writes a JSON object to `out_data`/`out_len` (release with
/// [`m_star_free`]) describing `plugin_json`, `plugin_name`, `is_trusted`,
/// `has_frontend_js`, `has_webkit_js` and `backend_entry`. Missing or malformed
/// files return an error status with a detail message in `err_buf`; the C++
/// facade logs it and returns `std::nullopt`.
///
/// # Safety
///
/// `path_utf8` must point to `path_len` bytes of UTF-8 (may be null only when
/// `path_len == 0`), and `out_data`/`out_len`/`err_buf` must be valid writable
/// pointers (or `err_buf` may be null when `err_cap == 0`).
#[no_mangle]
pub unsafe extern "C" fn m_star_parse_plugin(
    path_utf8: *const c_char,
    path_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: pointer arguments come from the C caller.
        unsafe { init_outputs(out_data, out_len)? };
        // SAFETY: pointer/length contract is documented on the function.
        let path = unsafe { path_from_raw(path_utf8, path_len)? };
        let info = format::parse_plugin(&path)?;
        let encoded = serde_json::to_vec(&info)
            .map_err(|err| MError::internal(format!("star_parse_plugin: encode result: {err}")))?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { m_ffi::write_output(encoded, out_data, out_len) };
        Ok(())
    })
}

/// Free a buffer previously returned by this crate.
///
/// `ptr` must be null or a pointer returned via an output pointer from
/// [`m_star_decompress`], [`m_star_read_javascript`],
/// [`m_star_read_asset_index`] or [`m_star_parse_plugin`], paired with the
/// exact same `len`. Passing null or `len == 0` is a no-op.
///
/// # Safety
///
/// `ptr` must either be null or an unfreed pointer returned by this crate with
/// the matching length.
#[no_mangle]
pub unsafe extern "C" fn m_star_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract of m_star_free matches m_ffi::free_bytes.
    unsafe { m_ffi::free_bytes(ptr.cast::<u8>(), len) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::{M_ERR_INVALID_INPUT, M_OK};
    use std::ffi::CStr;

    #[test]
    fn ffi_decompress_roundtrip_and_free() {
        let input = [5u8, 0, 0, 0, 0x50, b'h', b'e', b'l', b'l', b'o'];
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_star_decompress(
                input.as_ptr(),
                input.len(),
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(out_len, 5);
        let output = unsafe { core::slice::from_raw_parts(out_ptr, out_len) };
        assert_eq!(output, b"hello");
        unsafe { m_star_free(out_ptr.cast::<c_void>(), out_len) };
    }

    #[test]
    fn ffi_decompress_error_writes_err_buf() {
        let input = [1u8, 2, 3];
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_star_decompress(
                input.as_ptr(),
                input.len(),
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        assert!(out_ptr.is_null());
        assert_eq!(out_len, 0);
        let message = unsafe { CStr::from_ptr(err.as_ptr()) }.to_str().unwrap();
        assert_eq!(message, "star_decompress: input too short");
    }

    #[test]
    fn ffi_null_input_with_zero_length_reports_too_short() {
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_star_decompress(
                ptr::null(),
                0,
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        let message = unsafe { CStr::from_ptr(err.as_ptr()) }.to_str().unwrap();
        assert_eq!(message, "star_decompress: input too short");
    }

    #[test]
    fn ffi_asset_index_returns_binary_blob() {
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 64];
        let missing = std::env::temp_dir().join("millennium-star-codec-definitely-missing.star");
        let path = missing.to_string_lossy().into_owned();
        let status = unsafe {
            m_star_read_asset_index(
                path.as_ptr().cast::<c_char>(),
                path.len(),
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(out_len, 4);
        let blob = unsafe { core::slice::from_raw_parts(out_ptr, out_len) };
        assert_eq!(blob, &[0, 0, 0, 0]);
        unsafe { m_star_free(out_ptr.cast::<c_void>(), out_len) };
    }

    #[test]
    fn ffi_rejects_unknown_js_section() {
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_star_read_javascript(
                ptr::null(),
                0,
                7,
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        let message = unsafe { CStr::from_ptr(err.as_ptr()) }.to_str().unwrap();
        assert!(message.contains("unknown javascript section 7"));
    }
}
