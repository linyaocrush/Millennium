//! Shared FFI foundation for Millennium's Rust crates.
//!
//! This crate is an `rlib` (not a `staticlib`) that is linked into every Rust
//! staticlib crate and provides:
//!
//! - the shared status codes returned across the C ABI;
//! - an error type carrying a status code and human readable detail;
//! - safe helpers for writing error details into caller-provided buffers;
//! - a panic-catching guard for `extern "C"` entry points;
//! - allocation helpers for Rust-owned buffers that are later released by the
//!   crate's exported `m_<name>_free` function.
//!
//! # Thread safety
//!
//! Everything in this crate is stateless and thread-safe. There is no global
//! mutable state. Error buffers are owned by the caller and are only written by
//! the FFI call they are passed to; buffers returned to C are owned by Rust and
//! must be freed by the matching exported free function, never by the C/C++
//! allocator.
//!
//! # 32-bit and portability note
//!
//! This crate has no external dependencies and performs no SIMD-specific
//! operations. All arithmetic whose `usize` width could matter on 32-bit
//! targets is written explicitly so callers can use the same crate on 32-bit
//! and 64-bit targets.

use core::ffi::c_char;
use core::fmt;
use std::any::Any;

/// Operation succeeded.
pub const M_OK: i32 = 0;
/// Caller passed malformed/invalid input (bad data, bad path, malformed stream).
pub const M_ERR_INVALID_INPUT: i32 = -1;
/// Filesystem or other I/O operation failed.
pub const M_ERR_IO: i32 = -2;
/// Memory allocation failed.
pub const M_ERR_NOMEM: i32 = -3;
/// Unexpected internal failure, including caught Rust panics.
pub const M_ERR_INTERNAL: i32 = -4;

/// Error returned by Millennium Rust crates across the C ABI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MError {
    /// One of the `M_ERR_*` status codes (normally negative).
    pub code: i32,
    /// Human-readable error detail written to the caller's error buffer.
    pub message: String,
}

impl MError {
    /// Construct an error with an explicit status code and detail message.
    pub fn new(code: i32, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }

    /// Construct an `M_ERR_INVALID_INPUT` error.
    pub fn invalid_input(message: impl Into<String>) -> Self {
        Self::new(M_ERR_INVALID_INPUT, message)
    }

    /// Construct an `M_ERR_IO` error.
    pub fn io(message: impl Into<String>) -> Self {
        Self::new(M_ERR_IO, message)
    }

    /// Construct an `M_ERR_NOMEM` error.
    pub fn nomem(message: impl Into<String>) -> Self {
        Self::new(M_ERR_NOMEM, message)
    }

    /// Construct an `M_ERR_INTERNAL` error.
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(M_ERR_INTERNAL, message)
    }

    /// Return the status code.
    pub fn code(&self) -> i32 {
        self.code
    }

    /// Return the error detail.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl fmt::Display for MError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for MError {}

/// Write a NUL-terminated error detail into a caller-provided `char*` buffer.
///
/// The buffer is always NUL terminated when `err_buf` is non-null and
/// `err_cap > 0`; messages longer than `err_cap - 1` bytes are truncated. When
/// `err_buf` is null or `err_cap == 0` this is a no-op.
///
/// # Safety
///
/// `err_buf` must either be null or point to at least `err_cap` writable bytes.
pub unsafe fn write_err(err_buf: *mut c_char, err_cap: usize, message: &str) {
    if err_buf.is_null() || err_cap == 0 {
        return;
    }
    // SAFETY: caller guarantees `err_buf` is valid for `err_cap` bytes.
    let dst = unsafe { core::slice::from_raw_parts_mut(err_buf.cast::<u8>(), err_cap) };
    let bytes = message.as_bytes();
    let copy_len = core::cmp::min(bytes.len(), err_cap - 1);
    dst[..copy_len].copy_from_slice(&bytes[..copy_len]);
    dst[copy_len] = 0;
}

/// Extract a printable message from a caught panic payload.
fn panic_detail(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "unknown panic".to_string()
    }
}

/// Run an FFI body, translating errors and panics into a status code.
///
/// `f` returns `Ok(())` on success or an [`MError`] on failure. Any panic that
/// unwinds out of `f` is caught here and reported as [`M_ERR_INTERNAL`] with a
/// `panic: ...` detail written into `err_buf`. Panics never cross the
/// `extern "C"` boundary.
///
/// # Safety
/// `err_buf` must be null or writable for `err_cap` bytes until the call returns.
pub unsafe fn guard_ffi<F>(err_buf: *mut c_char, err_cap: usize, f: F) -> i32
where
    F: FnOnce() -> Result<(), MError>,
{
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(Ok(())) => M_OK,
        Ok(Err(err)) => {
            // SAFETY: `err_buf`/`err_cap` come from the caller of the FFI function.
            unsafe { write_err(err_buf, err_cap, &err.message) };
            if err.code == M_OK {
                M_ERR_INTERNAL
            } else {
                err.code
            }
        }
        Err(payload) => {
            let message = format!("panic: {}", panic_detail(payload.as_ref()));
            // SAFETY: `err_buf`/`err_cap` come from the caller of the FFI function.
            unsafe { write_err(err_buf, err_cap, &message) };
            M_ERR_INTERNAL
        }
    }
}

/// Allocate a zero-initialized byte vector, reporting allocation failure as
/// [`M_ERR_NOMEM`] instead of aborting.
pub fn try_alloc_zeroed(len: usize) -> Result<Vec<u8>, MError> {
    let mut out: Vec<u8> = Vec::new();
    out.try_reserve_exact(len)
        .map_err(|_| MError::nomem(format!("failed to allocate {len} bytes")))?;
    out.resize(len, 0);
    Ok(out)
}

/// Transfer ownership of a byte vector to C.
///
/// Returns `(ptr, len)`. For an empty vector returns `(null, 0)`. The pointer
/// must later be passed back to [`free_bytes`] together with the same `len`
/// from within the same crate's exported `m_<name>_free` function.
pub fn leak_bytes(bytes: Vec<u8>) -> (*mut u8, usize) {
    if bytes.is_empty() {
        return (core::ptr::null_mut(), 0);
    }
    let boxed = bytes.into_boxed_slice();
    let len = boxed.len();
    let ptr = Box::into_raw(boxed).cast::<u8>();
    (ptr, len)
}

/// Free a buffer previously returned by [`leak_bytes`].
///
/// # Safety
///
/// `ptr` must be null or a pointer returned by [`leak_bytes`] for a slice of
/// exactly `len` bytes, and it must not have been freed before.
pub unsafe fn free_bytes(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let slice = core::ptr::slice_from_raw_parts_mut(ptr, len);
    // SAFETY: `slice` was created by `Box::into_raw` on a boxed slice of length `len`.
    drop(unsafe { Box::from_raw(slice) });
}

/// Transfer Rust-owned output bytes into caller-provided out pointers.
///
/// # Safety
///
/// `out_data` and `out_len` must be valid writable pointers (they are checked
/// for null here as a defensive measure).
pub unsafe fn write_output(bytes: Vec<u8>, out_data: *mut *mut u8, out_len: *mut usize) {
    if out_data.is_null() || out_len.is_null() {
        return;
    }
    let (ptr, len) = leak_bytes(bytes);
    // SAFETY: caller provided valid pointers.
    unsafe {
        *out_data = ptr;
        *out_len = len;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_codes_match_contract() {
        assert_eq!(M_OK, 0);
        assert_eq!(M_ERR_INVALID_INPUT, -1);
        assert_eq!(M_ERR_IO, -2);
        assert_eq!(M_ERR_NOMEM, -3);
        assert_eq!(M_ERR_INTERNAL, -4);
    }

    #[test]
    fn write_err_truncates_and_terminates() {
        let mut buf = [0i8; 8];
        unsafe { write_err(buf.as_mut_ptr(), buf.len(), "hello world") };
        let expected = [b'h', b'e', b'l', b'l', b'o', b' ', b'w', 0];
        for (i, byte) in expected.iter().enumerate() {
            assert_eq!(buf[i] as u8, *byte);
        }
    }

    #[test]
    fn write_err_handles_null_and_zero_capacity() {
        unsafe {
            write_err(core::ptr::null_mut(), 16, "ignored");
            let mut buf = [1i8; 4];
            write_err(buf.as_mut_ptr(), 0, "ignored");
            assert_eq!(buf, [1i8; 4]);
        }
    }

    #[test]
    fn guard_ffi_reports_success_error_and_panic() {
        let mut buf = [0i8; 64];
        let status = unsafe { guard_ffi(buf.as_mut_ptr(), buf.len(), || Ok(())) };
        assert_eq!(status, M_OK);

        let status =
            unsafe { guard_ffi(buf.as_mut_ptr(), buf.len(), || Err(MError::io("disk full"))) };
        assert_eq!(status, M_ERR_IO);
        let text = unsafe { core::ffi::CStr::from_ptr(buf.as_ptr()) }
            .to_str()
            .unwrap();
        assert_eq!(text, "disk full");

        let status = unsafe { guard_ffi(buf.as_mut_ptr(), buf.len(), || panic!("boom")) };
        assert_eq!(status, M_ERR_INTERNAL);
        let text = unsafe { core::ffi::CStr::from_ptr(buf.as_ptr()) }
            .to_str()
            .unwrap();
        assert!(text.contains("panic: boom"));
    }

    #[test]
    fn alloc_and_free_roundtrip() {
        let mut data = try_alloc_zeroed(4).unwrap();
        assert_eq!(data, [0, 0, 0, 0]);
        data.copy_from_slice(b"test");
        let (ptr, len) = leak_bytes(data);
        assert!(!ptr.is_null());
        assert_eq!(len, 4);
        unsafe { free_bytes(ptr, len) };

        let (empty_ptr, empty_len) = leak_bytes(Vec::new());
        assert!(empty_ptr.is_null());
        assert_eq!(empty_len, 0);
        unsafe { free_bytes(empty_ptr, empty_len) };
    }

    #[test]
    fn absurd_allocation_is_reported_as_nomem() {
        let err = try_alloc_zeroed(usize::MAX).unwrap_err();
        assert_eq!(err.code(), M_ERR_NOMEM);
    }
}
