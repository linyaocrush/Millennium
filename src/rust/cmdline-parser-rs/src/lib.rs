//! Rust implementation of Millennium's command-line parser and quoting policy.
//!
//! This crate is compiled as a `staticlib` (`cmdline_parser_rs`) and exposes a
//! C ABI consumed by `src/util/cmdline_parser.cc`. The C header lives at
//! `src/include/rust/cmdline_parser_rs.h` and is generated with `cbindgen`
//! from `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_cmdline_parse`]: tokenize a command line into a length-prefixed blob.
//! - [`m_cmdline_quote_token`]: quote a single token for the current platform.
//! - [`m_cmdline_parser_free`]: free any buffer returned by this crate.
//!
//! # Memory ownership
//!
//! Output buffers are allocated by Rust and must be released with
//! [`m_cmdline_parser_free`] using the exact same length. Error details are
//! written into the caller-provided `err_buf`/`err_cap`.
//!
//! # Thread safety
//!
//! All functions are pure and reentrant; there is no global mutable state.

mod parser;

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{free_bytes, guard_ffi, write_output, MError};

unsafe fn raw_bytes<'a>(ptr: *const c_char, len: usize) -> &'a [u8] {
    if len == 0 || ptr.is_null() {
        return &[];
    }
    // SAFETY: caller passes a pointer valid for `len` bytes.
    unsafe { core::slice::from_raw_parts(ptr.cast::<u8>(), len) }
}

/// Tokenize a command line.
///
/// On success writes a length-prefixed binary blob to `out_data`/`out_len`:
/// `u32le exec_len`, `exec`, `u32le param_count`, then `u32le len` + bytes for
/// each parameter. Release the buffer with [`m_cmdline_parser_free`]. Parsing
/// stops at the first NUL byte, matching the original `const char*` parser.
///
/// # Safety
///
/// `full_cmd` must point to `full_cmd_len` readable bytes (null only when the
/// length is zero), `out_data`/`out_len` must be writable, and
/// `err_buf`/`err_cap` valid.
#[no_mangle]
pub unsafe extern "C" fn m_cmdline_parse(
    full_cmd: *const c_char,
    full_cmd_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input(
                "cmdline_parse: output pointer is null",
            ));
        }
        // SAFETY: caller-provided output pointers were checked above.
        unsafe {
            *out_data = ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { raw_bytes(full_cmd, full_cmd_len) };
        let (exec, params) = parser::parse(input);
        let encoded = parser::encode_parsed(&exec, &params)
            .map_err(|message| MError::invalid_input(message.to_string()))?;
        // SAFETY: outputs were checked above.
        unsafe { write_output(encoded, out_data, out_len) };
        Ok(())
    })
}

/// Quote a single command-line token for the current platform.
///
/// On success writes the quoted token bytes to `out_data`/`out_len`; release
/// them with [`m_cmdline_parser_free`].
///
/// # Safety
///
/// `token` must point to `token_len` readable bytes (null only when the length
/// is zero), `out_data`/`out_len` must be writable, and `err_buf`/`err_cap`
/// valid.
#[no_mangle]
pub unsafe extern "C" fn m_cmdline_quote_token(
    token: *const c_char,
    token_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input(
                "cmdline_quote_token: output pointer is null",
            ));
        }
        // SAFETY: caller-provided output pointers were checked above.
        unsafe {
            *out_data = ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: pointer/length contract documented on the function.
        let input = unsafe { raw_bytes(token, token_len) };
        let quoted = parser::quote_token(input);
        // SAFETY: outputs were checked above.
        unsafe { write_output(quoted, out_data, out_len) };
        Ok(())
    })
}

/// Free a buffer previously returned by this crate.
///
/// # Safety
///
/// `ptr` must be null or a pointer returned by [`m_cmdline_parse`] or
/// [`m_cmdline_quote_token`] with the exact same length. Passing null or
/// `len == 0` is a no-op.
#[no_mangle]
pub unsafe extern "C" fn m_cmdline_parser_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract matches `m_ffi::free_bytes`.
    unsafe { free_bytes(ptr.cast::<u8>(), len) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::M_OK;

    #[test]
    fn ffi_parse_roundtrip() {
        let input = "cmd \"a b\" c";
        let mut out: *mut u8 = ptr::null_mut();
        let mut len = 0usize;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_cmdline_parse(
                input.as_ptr().cast::<c_char>(),
                input.len(),
                &mut out,
                &mut len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let bytes = unsafe { core::slice::from_raw_parts(out, len) };
        assert_eq!(&bytes[..4], &3u32.to_le_bytes());
        assert_eq!(&bytes[4..7], b"cmd");
        assert_eq!(&bytes[7..11], &2u32.to_le_bytes());
        unsafe { m_cmdline_parser_free(out.cast::<c_void>(), len) };
    }

    #[test]
    fn ffi_quote_and_null_contracts() {
        let token = "a b";
        let mut out: *mut u8 = ptr::null_mut();
        let mut len = 0usize;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_cmdline_quote_token(
                token.as_ptr().cast::<c_char>(),
                token.len(),
                &mut out,
                &mut len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let bytes = unsafe { core::slice::from_raw_parts(out, len) };
        assert_eq!(bytes, b"\"a b\"");
        unsafe { m_cmdline_parser_free(out.cast::<c_void>(), len) };

        let status = unsafe {
            m_cmdline_parse(
                ptr::null(),
                0,
                ptr::null_mut(),
                &mut len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_ne!(status, M_OK);
    }
}
