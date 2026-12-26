//! Rust implementation of Millennium's URL parsing and injection policy.
//!
//! This crate is compiled as a `staticlib` (`url_policy_rs`) and exposes a C
//! ABI consumed by `src/engine/target_url.cc`. The C header lives at
//! `src/include/rust/url_policy_rs.h` and is generated with `cbindgen` from
//! `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_url_policy_parse`]: parse `scheme://[userinfo@]host[:port]...` and
//!   return owned scheme/host buffers plus a validity flag.
//! - [`m_url_policy_is_domain_match`]: exact/subdomain suffix matching.
//! - [`m_url_policy_is_safe_for_network_hooks`], [`m_url_policy_is_safe_for_js`],
//!   [`m_url_policy_is_steam_owned`], [`m_url_policy_webkit_gate`]: policy checks.
//! - [`m_url_policy_free`]: free buffers returned by this crate.
//!
//! # Memory ownership
//!
//! Output buffers are allocated by Rust and must be released with
//! [`m_url_policy_free`] using the exact same length. Error details are
//! written into the caller-provided `err_buf`/`err_cap`.
//!
//! # Thread safety
//!
//! All functions are pure and reentrant; there is no global mutable state.

mod access;
mod policy;
pub use access::*;

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{free_bytes, guard_ffi, leak_bytes, MError};
use std::panic::{catch_unwind, AssertUnwindSafe};

unsafe fn raw_bytes<'a>(ptr: *const u8, len: usize) -> &'a [u8] {
    if len == 0 || ptr.is_null() {
        return &[];
    }
    // SAFETY: caller passes a pointer valid for `len` bytes.
    unsafe { core::slice::from_raw_parts(ptr, len) }
}

fn guarded_bool(f: impl FnOnce() -> bool) -> u8 {
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(value) => u8::from(value),
        Err(_) => 0,
    }
}

/// Parse a URL into scheme and host components.
///
/// On `M_OK`, writes Rust-owned scheme/host buffers (null/0 when empty or
/// invalid) and sets `out_valid` to `1` when the URL parsed successfully.
/// Release the buffers with [`m_url_policy_free`].
///
/// # Safety
///
/// `url` must point to `url_len` readable bytes (null only when length is
/// zero), all output pointers must be writable, and `err_buf`/`err_cap` valid.
#[no_mangle]
pub unsafe extern "C" fn m_url_policy_parse(
    url: *const c_char,
    url_len: usize,
    out_scheme: *mut *mut u8,
    out_scheme_len: *mut usize,
    out_host: *mut *mut u8,
    out_host_len: *mut usize,
    out_valid: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_scheme.is_null()
            || out_scheme_len.is_null()
            || out_host.is_null()
            || out_host_len.is_null()
            || out_valid.is_null()
        {
            return Err(MError::invalid_input(
                "url_policy_parse: output pointer is null",
            ));
        }
        // SAFETY: caller-provided output pointers were checked above.
        unsafe {
            *out_scheme = ptr::null_mut();
            *out_scheme_len = 0;
            *out_host = ptr::null_mut();
            *out_host_len = 0;
            *out_valid = 0;
        }

        // SAFETY: pointer/length contract documented on the function.
        let raw = unsafe { raw_bytes(url.cast::<u8>(), url_len) };
        let parsed = policy::parse(raw);
        if parsed.valid {
            let (scheme_ptr, scheme_len) = leak_bytes(parsed.scheme);
            let (host_ptr, host_len) = leak_bytes(parsed.host);
            // SAFETY: checked above.
            unsafe {
                *out_scheme = scheme_ptr;
                *out_scheme_len = scheme_len;
                *out_host = host_ptr;
                *out_host_len = host_len;
                *out_valid = 1;
            }
        }
        Ok(())
    })
}

/// Exact or subdomain suffix match.
///
/// # Safety
///
/// Input pointers must be readable for their lengths (null only when the
/// corresponding length is zero).
#[no_mangle]
pub unsafe extern "C" fn m_url_policy_is_domain_match(
    host: *const c_char,
    host_len: usize,
    domain: *const c_char,
    domain_len: usize,
) -> u8 {
    let host = unsafe { raw_bytes(host.cast::<u8>(), host_len) };
    let domain = unsafe { raw_bytes(domain.cast::<u8>(), domain_len) };
    guarded_bool(|| policy::is_domain_match(host, domain))
}

/// Check whether the URL may receive network hooks (CCS/CSS injection).
///
/// # Safety
///
/// Input pointers must be readable for their lengths (null only when the
/// corresponding length is zero).
#[no_mangle]
pub unsafe extern "C" fn m_url_policy_is_safe_for_network_hooks(
    scheme: *const u8,
    scheme_len: usize,
    host: *const u8,
    host_len: usize,
    valid: u8,
) -> u8 {
    let scheme = unsafe { raw_bytes(scheme, scheme_len) };
    let host = unsafe { raw_bytes(host, host_len) };
    guarded_bool(|| policy::is_safe_for_network_hooks(scheme, host, valid != 0))
}

/// Check whether the URL may receive JavaScript injection.
///
/// # Safety
///
/// Input pointers must be readable for their lengths (null only when the
/// corresponding length is zero).
#[no_mangle]
pub unsafe extern "C" fn m_url_policy_is_safe_for_js(
    scheme: *const u8,
    scheme_len: usize,
    host: *const u8,
    host_len: usize,
    valid: u8,
) -> u8 {
    let scheme = unsafe { raw_bytes(scheme, scheme_len) };
    let host = unsafe { raw_bytes(host, host_len) };
    guarded_bool(|| policy::is_safe_for_js(scheme, host, valid != 0))
}

/// Check whether the host belongs to Steam.
///
/// # Safety
///
/// `host` must be readable for `host_len` bytes (null only when length is 0).
#[no_mangle]
pub unsafe extern "C" fn m_url_policy_is_steam_owned(
    host: *const u8,
    host_len: usize,
    valid: u8,
) -> u8 {
    let host = unsafe { raw_bytes(host, host_len) };
    guarded_bool(|| policy::is_steam_owned(host, valid != 0))
}

/// Classify the WebKit injection policy:
/// `0` = deny, `1` = allow (Steam-owned), `2` = defer to user hook regexes.
///
/// # Safety
///
/// Input pointers must be readable for their lengths (null only when the
/// corresponding length is zero).
#[no_mangle]
pub unsafe extern "C" fn m_url_policy_webkit_gate(
    scheme: *const u8,
    scheme_len: usize,
    host: *const u8,
    host_len: usize,
    valid: u8,
) -> u8 {
    let scheme = unsafe { raw_bytes(scheme, scheme_len) };
    let host = unsafe { raw_bytes(host, host_len) };
    match catch_unwind(AssertUnwindSafe(|| {
        policy::webkit_gate(scheme, host, valid != 0)
    })) {
        Ok(gate) => gate,
        Err(_) => policy::M_URL_POLICY_GATE_DENY,
    }
}

/// Free a buffer previously returned by this crate.
///
/// # Safety
///
/// `ptr` must be null or a pointer returned by [`m_url_policy_parse`] with the
/// exact same length. Passing null or `len == 0` is a no-op.
#[no_mangle]
pub unsafe extern "C" fn m_url_policy_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract matches `m_ffi::free_bytes`.
    unsafe { free_bytes(ptr.cast::<u8>(), len) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::M_OK;

    #[test]
    fn ffi_parse_roundtrip_and_invalid() {
        let url = "HTTPS://user@STORE.STEAMPOWERED.COM:443/x";
        let mut scheme: *mut u8 = ptr::null_mut();
        let mut scheme_len = 0usize;
        let mut host: *mut u8 = ptr::null_mut();
        let mut host_len = 0usize;
        let mut valid = 0u8;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_url_policy_parse(
                url.as_ptr().cast::<c_char>(),
                url.len(),
                &mut scheme,
                &mut scheme_len,
                &mut host,
                &mut host_len,
                &mut valid,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(valid, 1);
        let scheme_bytes = unsafe { core::slice::from_raw_parts(scheme, scheme_len) };
        let host_bytes = unsafe { core::slice::from_raw_parts(host, host_len) };
        assert_eq!(scheme_bytes, b"https");
        assert_eq!(host_bytes, b"store.steampowered.com");
        unsafe {
            m_url_policy_free(scheme.cast::<c_void>(), scheme_len);
            m_url_policy_free(host.cast::<c_void>(), host_len);
        }

        let invalid = "file:///C:/x";
        let status = unsafe {
            m_url_policy_parse(
                invalid.as_ptr().cast::<c_char>(),
                invalid.len(),
                &mut scheme,
                &mut scheme_len,
                &mut host,
                &mut host_len,
                &mut valid,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(valid, 0);
        assert!(scheme.is_null());
        assert!(host.is_null());
    }

    #[test]
    fn ffi_policy_functions() {
        let scheme = b"https";
        let host = b"store.steampowered.com";
        assert_eq!(
            unsafe {
                m_url_policy_is_safe_for_network_hooks(
                    scheme.as_ptr(),
                    scheme.len(),
                    host.as_ptr(),
                    host.len(),
                    1,
                )
            },
            1
        );
        assert_eq!(
            unsafe {
                m_url_policy_webkit_gate(
                    scheme.as_ptr(),
                    scheme.len(),
                    host.as_ptr(),
                    host.len(),
                    1,
                )
            },
            policy::M_URL_POLICY_GATE_ALLOW
        );
        let fake = b"fakesteampowered.com";
        assert_eq!(
            unsafe { m_url_policy_is_steam_owned(fake.as_ptr(), fake.len(), 1) },
            0
        );
        let host_name = "www.paypal.com";
        let domain = "paypal.com";
        assert_eq!(
            unsafe {
                m_url_policy_is_domain_match(
                    host_name.as_ptr().cast::<c_char>(),
                    host_name.len(),
                    domain.as_ptr().cast::<c_char>(),
                    domain.len(),
                )
            },
            1
        );
    }
}
