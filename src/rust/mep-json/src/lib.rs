//! Rust implementation of MEP message framing, MessagePack codec and
//! request/response conversion helpers for Millennium.
//!
//! This crate is compiled as a `staticlib` (`mep_json`) and exposes a C ABI
//! consumed by `src/mep/mep_message.cc` and `src/mep/mep_server.cc`. The C
//! header lives at `src/include/rust/mep_json_rs.h` and is generated with
//! `cbindgen` from `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_mep_parse_frame_header`] / [`m_mep_write_frame_header`]: validate and
//!   format the 4-byte little-endian MEP frame header used by the socket path.
//! - [`m_mep_parse_frame`] / [`m_mep_serialize_frame`]: complete frame
//!   `[len LE][payload]` parsing/serialization helpers.
//! - [`m_mep_msgpack_to_json`] / [`m_mep_json_to_msgpack`]: MessagePack <->
//!   compact JSON text codec matching `nlohmann::json::from_msgpack` /
//!   `to_msgpack` for JSON-compatible values.
//! - [`m_mep_request_from_json_text`], [`m_mep_request_to_json_text`],
//!   [`m_mep_response_to_json_text`]: request/response envelope conversion
//!   semantics for `mep_message.cc`.
//! - [`m_mep_decode_request_msgpack`] / [`m_mep_encode_response_msgpack`]:
//!   fast wire-path helpers that avoid re-encoding the entire request/response
//!   envelope through JSON text.
//! - [`m_mep_free`]: free any buffer returned by the functions above.
//!
//! # Memory ownership
//!
//! Every successful output buffer is allocated by Rust and returned via
//! `out_*`/`out_*_len`. The caller must release it with
//! `m_mep_free(ptr, len)` using the exact same length, never with the C/C++
//! allocator or across CRT heaps. Error details are written into the
//! caller-provided `char* err_buf` of capacity `err_cap` and are always
//! NUL-terminated when capacity is non-zero.
//!
//! # Error handling
//!
//! All entry points are wrapped in [`m_ffi::guard_ffi`]; no panic can escape
//! the `extern "C"` boundary. Shared status codes are defined in `m-ffi`:
//! `M_OK = 0`, `M_ERR_INVALID_INPUT = -1`, `M_ERR_IO = -2`,
//! `M_ERR_NOMEM = -3`, `M_ERR_INTERNAL = -4`.
//!
//! # Thread safety
//!
//! All functions are pure and reentrant: there is no global mutable state and
//! no shared cache. Concurrent calls from multiple threads are safe as long as
//! each call uses distinct output pointers/error buffers and the input buffer
//! remains valid and immutable for the duration of the call. Rust-owned output
//! buffers may be freed on any thread with [`m_mep_free`].
//!
//! # Protocol notes
//!
//! MEP frames are `[4-byte little-endian length][msgpack payload]`. The server
//! rejects zero-length frames and frames exceeding `MAX_MESSAGE_SIZE` (4 MiB).
//! MessagePack encoding matches nlohmann::json byte-for-byte for JSON-compatible
//! values (null, bool, signed/unsigned integers, finite floats with nlohmann's
//! compact float32 rule, UTF-8 strings, arrays and lexicographically sorted
//! object keys). MessagePack binary/ext values decode to nlohmann's JSON dump
//! representation (`{"bytes":[...],"subtype":...}`) for JSON text APIs; the
//! wire request/response helpers preserve raw MessagePack slices instead.
//!
//! # 32-bit compatibility
//!
//! The crate has no SIMD-forcing dependencies and only depends on `m-ffi`,
//! `m-json` and `serde_json`, all pure Rust. Frame and MessagePack length
//! conversions explicitly check overflow before converting between `usize` and
//! `u32` so 32-bit and 64-bit targets behave consistently.

mod frame;
mod message;
mod msgpack;

pub use msgpack::{
    decode_request_msgpack, decode_request_msgpack_view, encode_response_msgpack, RequestView,
};

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{free_bytes, guard_ffi, write_output, MError};

/// Validate and initialize one caller-provided output pair.
///
/// # Safety
///
/// `out_data`/`out_len` are provided by the C caller and may be null; they are
/// only dereferenced after the null check.
unsafe fn init_output(out_data: *mut *mut u8, out_len: *mut usize) -> Result<(), MError> {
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

/// Validate a frame header and return the declared payload length.
///
/// The 4-byte little-endian header is validated exactly like the original
/// `server::read_frame`: a zero length or a length larger than `max_size` is
/// rejected with `M_ERR_INVALID_INPUT`.
///
/// # Safety
///
/// `header` must point to `header_len` readable bytes, and `out_payload_len`
/// must be a valid writable pointer. `err_buf` may be null when `err_cap == 0`.
#[no_mangle]
pub unsafe extern "C" fn m_mep_parse_frame_header(
    header: *const u8,
    header_len: usize,
    max_size: u32,
    out_payload_len: *mut u32,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_payload_len.is_null() {
            return Err(MError::invalid_input("out_payload_len is null"));
        }
        // SAFETY: checked for null above.
        unsafe { *out_payload_len = 0 };
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { bytes_from_raw(header, header_len, "parse_frame_header")? };
        let length = frame::parse_header(input, max_size)?;
        // SAFETY: checked for null above.
        unsafe { *out_payload_len = length };
        Ok(())
    })
}

/// Write a 4-byte little-endian frame header for `payload_len`.
///
/// # Safety
///
/// `out_header` must point to `out_header_len` writable bytes (exactly 4 bytes
/// are required). `err_buf` may be null when `err_cap == 0`.
#[no_mangle]
pub unsafe extern "C" fn m_mep_write_frame_header(
    payload_len: u32,
    out_header: *mut u8,
    out_header_len: usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_header.is_null() || out_header_len != 4 {
            return Err(MError::invalid_input(
                "frame: output header must be a non-null 4-byte buffer",
            ));
        }
        // SAFETY: checked non-null and exactly 4 bytes above.
        let dst = unsafe { core::slice::from_raw_parts_mut(out_header, out_header_len) };
        frame::write_header(payload_len, dst)
    })
}

/// Parse a complete `[len LE][payload]` frame buffer and return a Rust-owned
/// copy of the payload (free with [`m_mep_free`]).
///
/// # Safety
///
/// `frame` must point to `frame_len` readable bytes; `out_payload` and
/// `out_payload_len` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_parse_frame(
    frame: *const u8,
    frame_len: usize,
    max_size: u32,
    out_payload: *mut *mut u8,
    out_payload_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe { init_output(out_payload, out_payload_len)? };
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { bytes_from_raw(frame, frame_len, "parse_frame")? };
        let payload = frame::parse_frame(input, max_size)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(payload, out_payload, out_payload_len) };
        Ok(())
    })
}

/// Serialize `payload` into a complete `[len LE][payload]` frame buffer
/// (free with [`m_mep_free`]).
///
/// # Safety
///
/// `payload` must point to `payload_len` readable bytes; `out_frame` and
/// `out_frame_len` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_serialize_frame(
    payload: *const u8,
    payload_len: usize,
    out_frame: *mut *mut u8,
    out_frame_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe { init_output(out_frame, out_frame_len)? };
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { bytes_from_raw(payload, payload_len, "serialize_frame")? };
        let encoded = frame::serialize_frame(input)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(encoded, out_frame, out_frame_len) };
        Ok(())
    })
}

/// Decode a MessagePack payload into compact JSON text (free with
/// [`m_mep_free`]). Trailing bytes, malformed MessagePack, invalid UTF-8
/// strings and non-finite floats are rejected with `M_ERR_INVALID_INPUT`.
///
/// # Safety
///
/// `payload` must point to `payload_len` readable bytes; `out_json` and
/// `out_json_len` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_msgpack_to_json(
    payload: *const u8,
    payload_len: usize,
    out_json: *mut *mut u8,
    out_json_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe { init_output(out_json, out_json_len)? };
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { bytes_from_raw(payload, payload_len, "msgpack_to_json")? };
        let value = msgpack::decode_msgpack_to_value(input)?;
        let json = m_json::to_vec(&value)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(json, out_json, out_json_len) };
        Ok(())
    })
}

/// Encode compact JSON text into MessagePack bytes matching nlohmann::json
/// (free with [`m_mep_free`]).
///
/// # Safety
///
/// `json` must point to `json_len` readable bytes; `out_msgpack` and
/// `out_msgpack_len` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_json_to_msgpack(
    json: *const u8,
    json_len: usize,
    out_msgpack: *mut *mut u8,
    out_msgpack_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe { init_output(out_msgpack, out_msgpack_len)? };
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { bytes_from_raw(json, json_len, "json_to_msgpack")? };
        let value = m_json::parse_bytes(input)?;
        let encoded = msgpack::encode_value_to_msgpack(&value)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(encoded, out_msgpack, out_msgpack_len) };
        Ok(())
    })
}

/// Validate a request JSON document and extract raw `id`, raw `method` and
/// canonical `params` JSON text (each output freed with [`m_mep_free`]).
///
/// # Safety
///
/// All input buffers must point to their declared readable lengths; all output
/// pointer pairs must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_request_from_json_text(
    json: *const u8,
    json_len: usize,
    out_id: *mut *mut u8,
    out_id_len: *mut usize,
    out_method: *mut *mut u8,
    out_method_len: *mut usize,
    out_params_json: *mut *mut u8,
    out_params_json_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe {
            init_output(out_id, out_id_len)?;
            init_output(out_method, out_method_len)?;
            init_output(out_params_json, out_params_json_len)?;
        }
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { bytes_from_raw(json, json_len, "request_from_json_text")? };
        let (id, method, params_json) = message::request_from_json_text(input)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe {
            write_output(id, out_id, out_id_len);
            write_output(method, out_method, out_method_len);
            write_output(params_json, out_params_json, out_params_json_len);
        }
        Ok(())
    })
}

/// Build a request JSON document `{id, method, params}` (free with
/// [`m_mep_free`]).
///
/// # Safety
///
/// `id`, `method` and `params_json` must point to their declared readable
/// lengths; `out_json`/`out_json_len` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_request_to_json_text(
    id: *const u8,
    id_len: usize,
    method: *const u8,
    method_len: usize,
    params_json: *const u8,
    params_len: usize,
    out_json: *mut *mut u8,
    out_json_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe { init_output(out_json, out_json_len)? };
        // SAFETY: pointer/length contract documented on the function.
        let id = unsafe { bytes_from_raw(id, id_len, "request_to_json_text id")? };
        let method = unsafe { bytes_from_raw(method, method_len, "request_to_json_text method")? };
        let params =
            unsafe { bytes_from_raw(params_json, params_len, "request_to_json_text params")? };
        let encoded = message::request_to_json_text(id, method, params)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(encoded, out_json, out_json_len) };
        Ok(())
    })
}

/// Build a response JSON document `{id, result, error}` (free with
/// [`m_mep_free`]).
///
/// # Safety
///
/// `id`, `result_json` and (when `has_error != 0`) `error` must point to their
/// declared readable lengths; `out_json`/`out_json_len` must be valid writable
/// pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_response_to_json_text(
    id: *const u8,
    id_len: usize,
    result_json: *const u8,
    result_len: usize,
    error: *const u8,
    error_len: usize,
    has_error: i32,
    out_json: *mut *mut u8,
    out_json_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe { init_output(out_json, out_json_len)? };
        // SAFETY: pointer/length contract documented on the function.
        let id = unsafe { bytes_from_raw(id, id_len, "response_to_json_text id")? };
        let result =
            unsafe { bytes_from_raw(result_json, result_len, "response_to_json_text result")? };
        let error_bytes = if has_error != 0 {
            // SAFETY: pointer/length contract documented on the function.
            unsafe { bytes_from_raw(error, error_len, "response_to_json_text error")? }
        } else {
            &[]
        };
        let encoded = message::response_to_json_text(id, result, error_bytes, has_error != 0)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(encoded, out_json, out_json_len) };
        Ok(())
    })
}

/// Decode and validate a Request-shaped MessagePack payload directly from the
/// wire.
///
/// On success `*out_malformed` is `0` and the outputs receive raw `id` bytes,
/// raw `method` bytes and the raw MessagePack encoding of `params` (all freed
/// with [`m_mep_free`]). If the payload is valid MessagePack but not an object
/// with string `id`/`method`, returns `M_OK` with `*out_malformed = 1` and
/// null/0 outputs. If the payload is not valid MessagePack, returns
/// `M_ERR_INVALID_INPUT`.
///
/// # Safety
///
/// `payload` must point to `payload_len` readable bytes; all output pointer
/// pairs and `out_malformed` must be valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_decode_request_msgpack(
    payload: *const u8,
    payload_len: usize,
    out_id: *mut *mut u8,
    out_id_len: *mut usize,
    out_method: *mut *mut u8,
    out_method_len: *mut usize,
    out_params_msgpack: *mut *mut u8,
    out_params_msgpack_len: *mut usize,
    out_malformed: *mut i32,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe {
            init_output(out_id, out_id_len)?;
            init_output(out_method, out_method_len)?;
            init_output(out_params_msgpack, out_params_msgpack_len)?;
            if out_malformed.is_null() {
                return Err(MError::invalid_input("out_malformed is null"));
            }
            *out_malformed = 0;
        }
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { bytes_from_raw(payload, payload_len, "decode_request_msgpack")? };
        match msgpack::decode_request_msgpack(input)? {
            None => {
                // SAFETY: checked non-null above.
                unsafe { *out_malformed = 1 };
            }
            Some((id, method, params_msgpack)) => {
                // SAFETY: outputs were initialized and validated above.
                unsafe {
                    write_output(id, out_id, out_id_len);
                    write_output(method, out_method, out_method_len);
                    write_output(params_msgpack, out_params_msgpack, out_params_msgpack_len);
                }
            }
        }
        Ok(())
    })
}

/// Encode a response MessagePack payload `{error, id, result}` where `result`
/// is already MessagePack-encoded (free with [`m_mep_free`]).
///
/// # Safety
///
/// `result_msgpack` must contain exactly one structurally valid MessagePack
/// value; `id` and (when `has_error != 0`) `error` must point to their declared
/// readable lengths; `out_msgpack`/`out_msgpack_len` must be valid writable
/// pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_encode_response_msgpack(
    id: *const u8,
    id_len: usize,
    result_msgpack: *const u8,
    result_msgpack_len: usize,
    error: *const u8,
    error_len: usize,
    has_error: i32,
    out_msgpack: *mut *mut u8,
    out_msgpack_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: caller-provided output pointers.
        unsafe { init_output(out_msgpack, out_msgpack_len)? };
        // SAFETY: pointer/length contract documented on the function.
        let id = unsafe { bytes_from_raw(id, id_len, "encode_response_msgpack id")? };
        let result = unsafe {
            bytes_from_raw(
                result_msgpack,
                result_msgpack_len,
                "encode_response_msgpack result",
            )?
        };
        let error_bytes = if has_error != 0 {
            // SAFETY: pointer/length contract documented on the function.
            unsafe { bytes_from_raw(error, error_len, "encode_response_msgpack error")? }
        } else {
            &[]
        };
        let encoded = msgpack::encode_response_msgpack(id, result, error_bytes, has_error != 0)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(encoded, out_msgpack, out_msgpack_len) };
        Ok(())
    })
}

/// Free a buffer previously returned by this crate. Passing null or
/// `len == 0` is a safe no-op.
///
/// # Safety
///
/// `ptr` must either be null or an unfreed pointer returned by this crate with
/// the matching length.
#[no_mangle]
pub unsafe extern "C" fn m_mep_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract of m_mep_free matches m_ffi::free_bytes.
    unsafe { free_bytes(ptr.cast::<u8>(), len) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ffi::CStr;
    use m_ffi::{M_ERR_INVALID_INPUT, M_OK};
    use serde_json::Value;
    use std::path::{Path, PathBuf};

    const MAX_MESSAGE_SIZE: u32 = 4 * 1024 * 1024;

    fn fixture_root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../tests/fixtures/rust_parity/mep")
    }

    fn read_bytes(path: &Path) -> Vec<u8> {
        std::fs::read(path).unwrap_or_else(|err| panic!("failed to read {}: {err}", path.display()))
    }

    fn sorted_files(dir: &Path, extension: &str) -> Vec<std::path::PathBuf> {
        let mut files: Vec<_> = std::fs::read_dir(dir)
            .unwrap_or_else(|err| panic!("failed to read dir {}: {err}", dir.display()))
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().and_then(|ext| ext.to_str()) == Some(extension))
            .collect();
        files.sort();
        files
    }

    fn call_json_to_msgpack(input: &[u8]) -> Result<Vec<u8>, i32> {
        let mut out: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0i8; 128];
        let status = unsafe {
            m_mep_json_to_msgpack(
                input.as_ptr(),
                input.len(),
                &mut out,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        if status != M_OK {
            return Err(status);
        }
        let bytes = unsafe { core::slice::from_raw_parts(out, out_len) }.to_vec();
        unsafe { m_mep_free(out.cast(), out_len) };
        Ok(bytes)
    }

    fn call_msgpack_to_json(input: &[u8]) -> Result<Vec<u8>, i32> {
        let mut out: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0i8; 128];
        let status = unsafe {
            m_mep_msgpack_to_json(
                input.as_ptr(),
                input.len(),
                &mut out,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        if status != M_OK {
            return Err(status);
        }
        let bytes = unsafe { core::slice::from_raw_parts(out, out_len) }.to_vec();
        unsafe { m_mep_free(out.cast(), out_len) };
        Ok(bytes)
    }

    fn parse_json(bytes: &[u8]) -> Value {
        m_json::parse_bytes(bytes).unwrap()
    }

    #[test]
    fn msgpack_fixtures_match_nlohmann_bytes() {
        let codec_dir = fixture_root().join("codec");
        for json_path in sorted_files(&codec_dir, "json") {
            let stem = json_path.file_stem().unwrap().to_str().unwrap();
            let json_bytes = read_bytes(&json_path);
            let mp_bytes = read_bytes(&codec_dir.join(format!("{stem}.mp")));
            let frame_bytes = read_bytes(&codec_dir.join(format!("{stem}.frame")));
            let is_binary = stem.starts_with("binary_");

            if !is_binary {
                let value = parse_json(&json_bytes);
                assert_eq!(
                    msgpack::encode_value_to_msgpack(&value).unwrap(),
                    mp_bytes,
                    "encode mismatch for {stem}"
                );
            }

            let decoded = msgpack::decode_msgpack_to_value(&mp_bytes)
                .unwrap_or_else(|err| panic!("decode failed for {stem}: {err}"));
            let expected = parse_json(&json_bytes);
            assert_eq!(decoded, expected, "decode mismatch for {stem}");
            let ffi_json = call_msgpack_to_json(&mp_bytes)
                .unwrap_or_else(|status| panic!("ffi decode failed for {stem}: {status}"));
            assert_eq!(
                parse_json(&ffi_json),
                expected,
                "ffi decode mismatch for {stem}"
            );

            if !is_binary {
                assert_eq!(
                    msgpack::encode_value_to_msgpack(&decoded).unwrap(),
                    mp_bytes,
                    "roundtrip mismatch for {stem}"
                );
            }

            assert_eq!(
                frame::parse_frame(&frame_bytes, MAX_MESSAGE_SIZE).unwrap(),
                mp_bytes,
                "frame parse mismatch for {stem}"
            );
            assert_eq!(
                frame::serialize_frame(&mp_bytes).unwrap(),
                frame_bytes,
                "frame serialize mismatch for {stem}"
            );
        }
    }

    #[test]
    fn invalid_msgpack_fixtures_are_rejected() {
        let dir = fixture_root().join("codec_invalid");
        let files = sorted_files(&dir, "mp");
        assert!(!files.is_empty());
        for path in files {
            let input = read_bytes(&path);
            let stem = path.file_stem().unwrap().to_str().unwrap();
            assert!(
                msgpack::decode_msgpack_to_value(&input).is_err(),
                "expected decode failure for {stem}"
            );
            if stem == "invalid_utf8_string" {
                // Structurally valid for nlohmann; JSON text conversion rejects invalid UTF-8.
                assert!(msgpack::validate_msgpack(&input).is_ok());
            } else {
                assert!(
                    msgpack::validate_msgpack(&input).is_err(),
                    "expected structural failure for {stem}"
                );
            }
        }
    }

    #[test]
    fn invalid_frame_fixtures_are_rejected() {
        let dir = fixture_root().join("frames");
        for path in sorted_files(&dir.join("invalid"), "frame") {
            let input = read_bytes(&path);
            assert!(
                frame::parse_frame(&input, MAX_MESSAGE_SIZE).is_err(),
                "expected frame rejection for {}",
                path.display()
            );
        }
        let parse_h =
            |name: &str| frame::parse_header(&read_bytes(&dir.join(name)), MAX_MESSAGE_SIZE);
        assert_eq!(parse_h("header_max_ok.bin").unwrap(), MAX_MESSAGE_SIZE);
        assert!(parse_h("header_max_plus_one.bin").is_err());
        assert!(parse_h("header_zero.bin").is_err());
        assert_eq!(parse_h("header_len_1.bin").unwrap(), 1);
        assert!(parse_h("header_u32_max.bin").is_err());
        let mut header = [0u8; 4];
        frame::write_header(0, &mut header).unwrap();
        assert_eq!(
            header.to_vec(),
            read_bytes(&dir.join("serialize_empty.frame"))
        );
    }

    #[test]
    fn request_fixture_conversion_matches_goldens() {
        let dir = fixture_root().join("messages").join("requests");
        let mut checked = 0;
        for json_path in sorted_files(&dir, "json") {
            let stem = json_path.file_stem().unwrap().to_str().unwrap();
            let input = read_bytes(&json_path);
            let reject = dir.join(format!("{stem}.reject")).exists();
            if reject {
                assert!(
                    message::request_from_json_text(&input).is_err(),
                    "expected request rejection for {stem}"
                );
                continue;
            }
            let (id, method, params_json) = message::request_from_json_text(&input)
                .unwrap_or_else(|err| panic!("request failed for {stem}: {err}"));
            let out_bytes = read_bytes(&dir.join(format!("{stem}.out")));
            let out = parse_json(&out_bytes);
            assert_eq!(
                std::str::from_utf8(&id).unwrap(),
                out["id"].as_str().unwrap(),
                "id mismatch for {stem}"
            );
            assert_eq!(
                std::str::from_utf8(&method).unwrap(),
                out["method"].as_str().unwrap(),
                "method mismatch for {stem}"
            );
            assert_eq!(
                parse_json(&params_json),
                out["params"],
                "params mismatch for {stem}"
            );

            let rebuilt = message::request_to_json_text(&id, &method, &params_json).unwrap();
            assert_eq!(parse_json(&rebuilt), out, "rebuild mismatch for {stem}");
            let encoded = msgpack::encode_value_to_msgpack(&parse_json(&rebuilt)).unwrap();
            assert_eq!(
                encoded,
                read_bytes(&dir.join(format!("{stem}.mp"))),
                "request msgpack mismatch for {stem}"
            );
            assert_eq!(
                frame::serialize_frame(&encoded).unwrap(),
                read_bytes(&dir.join(format!("{stem}.frame")))
            );
            checked += 1;
        }
        assert!(checked >= 10);
    }

    #[test]
    fn response_fixture_conversion_matches_goldens() {
        let dir = fixture_root().join("messages").join("responses");
        let mut checked = 0;
        for input_path in sorted_files(&dir, "json") {
            let name = input_path.file_name().unwrap().to_str().unwrap();
            let stem = name.strip_suffix(".in.json").unwrap();
            let desc = parse_json(&read_bytes(&input_path));
            let id = desc["id"].as_str().unwrap().as_bytes();
            let result_json = m_json::to_vec(&desc["result"]).unwrap();
            let has_error = desc["error"].is_string();
            let error = desc["error"].as_str().unwrap_or("").as_bytes();
            let rebuilt =
                message::response_to_json_text(id, &result_json, error, has_error).unwrap();
            let out = parse_json(&read_bytes(&dir.join(format!("{stem}.out"))));
            assert_eq!(
                parse_json(&rebuilt),
                out,
                "response rebuild mismatch for {stem}"
            );
            let encoded = msgpack::encode_value_to_msgpack(&parse_json(&rebuilt)).unwrap();
            assert_eq!(
                encoded,
                read_bytes(&dir.join(format!("{stem}.mp"))),
                "response msgpack mismatch for {stem}"
            );
            checked += 1;
        }
        assert!(checked >= 20);
    }

    #[test]
    fn invalid_json_fixtures_are_rejected() {
        let root = fixture_root();
        for path in sorted_files(&root.join("json_invalid"), "json") {
            let input = read_bytes(&path);
            assert!(
                call_json_to_msgpack(&input).is_err(),
                "expected json rejection for {}",
                path.display()
            );
        }
        for path in sorted_files(&root.join("request_json_invalid"), "json") {
            let input = read_bytes(&path);
            assert!(
                message::request_from_json_text(&input).is_err(),
                "expected request json rejection for {}",
                path.display()
            );
        }
    }

    #[test]
    fn ffi_frame_and_decode_helpers_roundtrip() {
        let payload = br#"{"id":"1","method":"plugin.get","params":{"name":"demo"}}"#;
        let mut msgpack_out: *mut u8 = ptr::null_mut();
        let mut msgpack_len: usize = 0;
        let mut err = [0i8; 128];
        let status = unsafe {
            m_mep_json_to_msgpack(
                payload.as_ptr(),
                payload.len(),
                &mut msgpack_out,
                &mut msgpack_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let mp = unsafe { core::slice::from_raw_parts(msgpack_out, msgpack_len) }.to_vec();
        unsafe { m_mep_free(msgpack_out.cast(), msgpack_len) };

        let mut out_id: *mut u8 = ptr::null_mut();
        let mut out_id_len: usize = 0;
        let mut out_method: *mut u8 = ptr::null_mut();
        let mut out_method_len: usize = 0;
        let mut out_params: *mut u8 = ptr::null_mut();
        let mut out_params_len: usize = 0;
        let mut malformed: i32 = -1;
        let status = unsafe {
            m_mep_decode_request_msgpack(
                mp.as_ptr(),
                mp.len(),
                &mut out_id,
                &mut out_id_len,
                &mut out_method,
                &mut out_method_len,
                &mut out_params,
                &mut out_params_len,
                &mut malformed,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(malformed, 0);
        let id = unsafe { core::slice::from_raw_parts(out_id, out_id_len) }.to_vec();
        let method = unsafe { core::slice::from_raw_parts(out_method, out_method_len) }.to_vec();
        let params = unsafe { core::slice::from_raw_parts(out_params, out_params_len) }.to_vec();
        unsafe {
            m_mep_free(out_id.cast(), out_id_len);
            m_mep_free(out_method.cast(), out_method_len);
            m_mep_free(out_params.cast(), out_params_len);
        }
        assert_eq!(id, b"1");
        assert_eq!(method, b"plugin.get");
        let params_value = msgpack::decode_msgpack_to_value(&params).unwrap();
        assert_eq!(params_value["name"], "demo");

        // Valid msgpack but not a request.
        let not_request = [0x80u8]; // empty map
        let status = unsafe {
            m_mep_decode_request_msgpack(
                not_request.as_ptr(),
                not_request.len(),
                &mut out_id,
                &mut out_id_len,
                &mut out_method,
                &mut out_method_len,
                &mut out_params,
                &mut out_params_len,
                &mut malformed,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(malformed, 1);
        assert!(out_id.is_null());
        assert!(out_params.is_null());

        // Invalid msgpack.
        let bad = [0xC1u8];
        let status = unsafe {
            m_mep_decode_request_msgpack(
                bad.as_ptr(),
                bad.len(),
                &mut out_id,
                &mut out_id_len,
                &mut out_method,
                &mut out_method_len,
                &mut out_params,
                &mut out_params_len,
                &mut malformed,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        let text = unsafe { CStr::from_ptr(err.as_ptr()) }.to_str().unwrap();
        assert!(text.contains("0xC1"));
    }

    #[test]
    fn ffi_response_wire_encoding_matches_golden() {
        let result = br#"{"name":"demo-plugin","running":true,"enabled":true}"#;
        let result_mp = msgpack::encode_value_to_msgpack(&parse_json(result)).unwrap();
        let mut out: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0i8; 128];
        let status = unsafe {
            m_mep_encode_response_msgpack(
                b"2".as_ptr(),
                1,
                result_mp.as_ptr(),
                result_mp.len(),
                ptr::null(),
                0,
                0,
                &mut out,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let encoded = unsafe { core::slice::from_raw_parts(out, out_len) }.to_vec();
        unsafe { m_mep_free(out.cast(), out_len) };
        let fixture = fixture_root().join("messages/responses/plugin_get_ok.mp");
        assert_eq!(encoded, read_bytes(&fixture));
    }

    #[test]
    fn ffi_error_branches_and_null_checks() {
        let mut out: *mut u8 = ptr::null_mut();
        let mut out_len: usize = 0;
        let mut err = [0i8; 64];
        let status = unsafe {
            m_mep_json_to_msgpack(
                ptr::null(),
                1,
                &mut out,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        let text = unsafe { CStr::from_ptr(err.as_ptr()) }.to_str().unwrap();
        assert!(text.contains("null pointer"));

        let status = unsafe {
            m_mep_json_to_msgpack(
                b"{}".as_ptr(),
                2,
                ptr::null_mut(),
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);

        let mut len32: u32 = 1;
        let status = unsafe {
            m_mep_parse_frame_header(
                ptr::null(),
                0,
                MAX_MESSAGE_SIZE,
                &mut len32,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        assert_eq!(len32, 0);

        // Freeing null/zero is a no-op.
        unsafe {
            m_mep_free(ptr::null_mut(), 0);
            m_mep_free(ptr::null_mut(), 4);
            m_mep_free(std::ptr::dangling_mut::<c_void>(), 0);
        }
    }

    #[test]
    fn json_text_roundtrip_for_requests_and_responses() {
        let mut out_id: *mut u8 = ptr::null_mut();
        let mut out_id_len = 0usize;
        let mut out_method: *mut u8 = ptr::null_mut();
        let mut out_method_len = 0usize;
        let mut out_params: *mut u8 = ptr::null_mut();
        let mut out_params_len = 0usize;
        let mut err = [0i8; 128];
        let input = br#"{"id":"x","method":"m","params":{"b":1,"a":2}}"#;
        let status = unsafe {
            m_mep_request_from_json_text(
                input.as_ptr(),
                input.len(),
                &mut out_id,
                &mut out_id_len,
                &mut out_method,
                &mut out_method_len,
                &mut out_params,
                &mut out_params_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let id = unsafe { core::slice::from_raw_parts(out_id, out_id_len) }.to_vec();
        let method = unsafe { core::slice::from_raw_parts(out_method, out_method_len) }.to_vec();
        let params = unsafe { core::slice::from_raw_parts(out_params, out_params_len) }.to_vec();
        unsafe {
            m_mep_free(out_id.cast(), out_id_len);
            m_mep_free(out_method.cast(), out_method_len);
            m_mep_free(out_params.cast(), out_params_len);
        }
        assert_eq!(id, b"x");
        assert_eq!(method, b"m");
        assert_eq!(params, br#"{"a":2,"b":1}"#);
    }
}
