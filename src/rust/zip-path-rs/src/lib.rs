//! Rust implementation of Millennium's ZIP entry path validation.
//!
//! This crate is compiled as a `staticlib` (`zip_path_rs`) and exposes a C ABI
//! consumed by `src/util/zip.cc`. The C header lives at
//! `src/include/rust/zip_path_rs.h` and is generated with `cbindgen` from
//! `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_zip_normalize_entry_path`]: validate and lexically normalize an
//!   archive entry path.
//! - [`m_zip_path_free`]: free any buffer returned by this crate.
//!
//! # Memory ownership
//!
//! Output buffers are allocated by Rust and must be released with
//! [`m_zip_path_free`] using the exact same length. Error details are written
//! into the caller-provided `err_buf`/`err_cap`.
//!
//! # Thread safety
//!
//! All functions are pure and reentrant; there is no global mutable state.

mod path;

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

/// Validate and normalize a ZIP entry path.
///
/// On success sets `out_valid` to `1` when the path is safe and writes the
/// normalized relative path (with `/` separators) to `out_data`/`out_len`;
/// release it with [`m_zip_path_free`]. Unsafe or malformed entry paths produce
/// `out_valid = 0` with no output buffer, while still returning `M_OK`.
///
/// # Safety
///
/// `filename` must point to `filename_len` readable bytes (null only when the
/// length is zero), and all output pointers plus `err_buf`/`err_cap` must be
/// valid writable locations.
#[no_mangle]
pub unsafe extern "C" fn m_zip_normalize_entry_path(
    filename: *const c_char,
    filename_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_valid: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() || out_valid.is_null() {
            return Err(MError::invalid_input(
                "zip_normalize_entry_path: output pointer is null",
            ));
        }
        // SAFETY: caller-provided output pointers were checked above.
        unsafe {
            *out_data = ptr::null_mut();
            *out_len = 0;
            *out_valid = 0;
        }
        // SAFETY: pointer/length contract documented on the function.
        let raw = unsafe { raw_bytes(filename, filename_len) };
        if let Some(normalized) = path::normalize_entry_path(raw) {
            // SAFETY: outputs were checked above.
            unsafe {
                *out_valid = 1;
                write_output(normalized, out_data, out_len);
            }
        }
        Ok(())
    })
}

/// Free a buffer previously returned by this crate.
///
/// # Safety
///
/// `ptr` must be null or a pointer returned by [`m_zip_normalize_entry_path`]
/// with the exact same length. Passing null or `len == 0` is a no-op.
#[no_mangle]
pub unsafe extern "C" fn m_zip_path_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract matches `m_ffi::free_bytes`.
    unsafe { free_bytes(ptr.cast::<u8>(), len) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::M_OK;

    #[test]
    fn ffi_normalize_roundtrip_and_reject() {
        let input = "nested\\file.txt";
        let mut out: *mut u8 = ptr::null_mut();
        let mut len = 0usize;
        let mut valid = 0u8;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_zip_normalize_entry_path(
                input.as_ptr().cast::<c_char>(),
                input.len(),
                &mut out,
                &mut len,
                &mut valid,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(valid, 1);
        let bytes = unsafe { core::slice::from_raw_parts(out, len) };
        assert_eq!(bytes, b"nested/file.txt");
        unsafe { m_zip_path_free(out.cast::<c_void>(), len) };

        let bad = "../escape.txt";
        let status = unsafe {
            m_zip_normalize_entry_path(
                bad.as_ptr().cast::<c_char>(),
                bad.len(),
                &mut out,
                &mut len,
                &mut valid,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(valid, 0);
        assert!(out.is_null());
        assert_eq!(len, 0);
    }
}
