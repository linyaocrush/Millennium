//! Rust implementation of Millennium's semantic version helpers and plugin
//! dependency load ordering.
//!
//! This crate is compiled as a `staticlib` (`plugin_resolver_rs`) and exposes a
//! C ABI consumed by `src/util/semver.cc` and `src/engine/plugin_deps.cc`. The
//! C header lives at `src/include/rust/plugin_resolver_rs.h` and is generated
//! with `cbindgen` from `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_semver_parse`]: parse a version string into an owned [`MSemverVersion`].
//! - [`m_semver_free_version`]: release the owned strings in an [`MSemverVersion`].
//! - [`m_semver_cmp`]: compare two version strings.
//! - [`m_semver_cmp_pre_release`]: compare two prerelease identifiers.
//! - [`m_semver_satisfies`]: evaluate a range such as `>=1.2.0`.
//! - [`m_plugin_deps_resolve`]: compute a dependency-first load order from JSON.
//! - [`m_plugin_resolver_free`]: free any buffer returned by this crate.
//!
//! # Memory ownership
//!
//! Output byte buffers are allocated by Rust and released with
//! [`m_plugin_resolver_free`] using the exact same length. [`MSemverVersion`]
//! string buffers are released with [`m_semver_free_version`]. Error details
//! are written into the caller-provided `err_buf`/`err_cap`.
//!
//! # Error handling
//!
//! Every entry point is wrapped in [`m_ffi::guard_ffi`]; no panic escapes the
//! `extern "C"` boundary. Shared status codes are defined in `m-ffi`
//! (`M_OK = 0`, `M_ERR_INVALID_INPUT = -1`, `M_ERR_IO = -2`,
//! `M_ERR_NOMEM = -3`, `M_ERR_INTERNAL = -4`).
//!
//! # Thread safety
//!
//! All functions are pure and reentrant: there is no global mutable state.

mod deps;
mod runtime;
use m_semver as semver;
pub use runtime::*;

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{free_bytes, guard_ffi, leak_bytes, write_output, MError};

/// Parsed semantic version with Rust-owned prerelease/build strings.
#[repr(C)]
#[derive(Debug)]
pub struct MSemverVersion {
    pub major: i32,
    pub minor: i32,
    pub patch: i32,
    pub prerelease: *mut u8,
    pub prerelease_len: usize,
    pub build: *mut u8,
    pub build_len: usize,
}

impl MSemverVersion {
    fn empty() -> Self {
        Self {
            major: 0,
            minor: 0,
            patch: 0,
            prerelease: ptr::null_mut(),
            prerelease_len: 0,
            build: ptr::null_mut(),
            build_len: 0,
        }
    }
}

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

unsafe fn str_from_raw<'a>(ptr: *const c_char, len: usize, what: &str) -> Result<&'a str, MError> {
    let bytes = unsafe { bytes_from_raw(ptr.cast::<u8>(), len, what)? };
    std::str::from_utf8(bytes).map_err(|_| MError::invalid_input(format!("{what}: invalid UTF-8")))
}

/// Parse a semantic version string.
///
/// On success fills `out` with Rust-owned prerelease/build buffers. Release
/// them with [`m_semver_free_version`]. On failure returns one of the shared
/// `M_ERR_*` codes and writes a NUL-terminated detail into `err_buf`.
///
/// # Safety
///
/// `version` must point to `version_len` readable bytes (may be null only when
/// `version_len == 0`), `out` must be a valid writable pointer, and
/// `err_buf`/`err_cap` must be valid for writing (or `err_buf` null when
/// `err_cap == 0`).
#[no_mangle]
pub unsafe extern "C" fn m_semver_parse(
    version: *const c_char,
    version_len: usize,
    out: *mut MSemverVersion,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out.is_null() {
            return Err(MError::invalid_input("semver_parse: out pointer is null"));
        }
        // SAFETY: validated above and caller-provided.
        unsafe { *out = MSemverVersion::empty() };
        // SAFETY: pointer/length contract is documented on the function.
        let text = unsafe { str_from_raw(version, version_len, "semver_parse")? };
        let parsed = semver::parse(text)?;
        let (prerelease, prerelease_len) = leak_bytes(parsed.prerelease.into_bytes());
        let (build, build_len) = leak_bytes(parsed.build.into_bytes());
        // SAFETY: `out` was checked for null above.
        unsafe {
            *out = MSemverVersion {
                major: parsed.major,
                minor: parsed.minor,
                patch: parsed.patch,
                prerelease,
                prerelease_len,
                build,
                build_len,
            };
        }
        Ok(())
    })
}

/// Free the strings owned by a version returned by [`m_semver_parse`] and
/// reset the structure to empty. Passing null is a no-op.
///
/// # Safety
///
/// `version` must be null or a structure previously filled by
/// [`m_semver_parse`] that has not been freed yet.
#[no_mangle]
pub unsafe extern "C" fn m_semver_free_version(version: *mut MSemverVersion) {
    if version.is_null() {
        return;
    }
    // SAFETY: caller guarantees the structure is valid and not yet freed.
    let current = unsafe { std::mem::replace(&mut *version, MSemverVersion::empty()) };
    // SAFETY: buffers were allocated by `leak_bytes` with matching lengths.
    unsafe {
        free_bytes(current.prerelease, current.prerelease_len);
        free_bytes(current.build, current.build_len);
    }
}

/// Compare two semantic version strings.
///
/// Writes `-1`, `0` or `1` to `out_cmp`. Returns `M_ERR_INVALID_INPUT` when
/// either version is malformed.
///
/// # Safety
///
/// Input pointers must point to their respective lengths (null only when the
/// length is zero), `out_cmp` must be writable, and `err_buf`/`err_cap` valid.
#[no_mangle]
pub unsafe extern "C" fn m_semver_cmp(
    v1: *const c_char,
    v1_len: usize,
    v2: *const c_char,
    v2_len: usize,
    out_cmp: *mut i32,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_cmp.is_null() {
            return Err(MError::invalid_input("semver_cmp: out pointer is null"));
        }
        // SAFETY: pointer/length contracts are documented on the function.
        let s1 = unsafe { str_from_raw(v1, v1_len, "semver_cmp.v1")? };
        let s2 = unsafe { str_from_raw(v2, v2_len, "semver_cmp.v2")? };
        let result = semver::cmp(s1, s2)?;
        // SAFETY: checked above.
        unsafe { *out_cmp = result };
        Ok(())
    })
}

/// Compare two semantic version prerelease identifier strings.
///
/// Writes `-1`, `0` or `1` to `out_cmp`. Returns `M_ERR_INVALID_INPUT` for
/// empty identifiers encountered in the comparison or numeric overflow.
///
/// # Safety
///
/// Input pointers must point to their respective lengths (null only when the
/// length is zero), `out_cmp` must be writable, and `err_buf`/`err_cap` valid.
#[no_mangle]
pub unsafe extern "C" fn m_semver_cmp_pre_release(
    pre1: *const c_char,
    pre1_len: usize,
    pre2: *const c_char,
    pre2_len: usize,
    out_cmp: *mut i32,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_cmp.is_null() {
            return Err(MError::invalid_input(
                "semver_cmp_pre_release: out pointer is null",
            ));
        }
        // SAFETY: pointer/length contracts are documented on the function.
        let s1 = unsafe { str_from_raw(pre1, pre1_len, "semver_cmp_pre_release.pre1")? };
        let s2 = unsafe { str_from_raw(pre2, pre2_len, "semver_cmp_pre_release.pre2")? };
        let result = semver::cmp_prerelease(s1, s2)?;
        // SAFETY: checked above.
        unsafe { *out_cmp = result };
        Ok(())
    })
}

/// Check whether `version` satisfies `range` (for example `>=1.2.0` or an
/// exact version). Unparseable input yields `true` so malformed versions never
/// reject a plugin.
///
/// # Safety
///
/// Input pointers must point to their respective lengths (null only when the
/// length is zero), `out_satisfied` must be writable, and `err_buf`/`err_cap`
/// valid.
#[no_mangle]
pub unsafe extern "C" fn m_semver_satisfies(
    version: *const c_char,
    version_len: usize,
    range: *const c_char,
    range_len: usize,
    out_satisfied: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_satisfied.is_null() {
            return Err(MError::invalid_input(
                "semver_satisfies: out pointer is null",
            ));
        }
        // SAFETY: pointer/length contracts are documented on the function.
        let version_text = unsafe { bytes_from_raw(version.cast::<u8>(), version_len, "version")? };
        let range_text = unsafe { bytes_from_raw(range.cast::<u8>(), range_len, "range")? };
        let (Ok(version_str), Ok(range_str)) = (
            std::str::from_utf8(version_text),
            std::str::from_utf8(range_text),
        ) else {
            // Invalid UTF-8 cannot parse as semver; the lenient contract is true.
            // SAFETY: checked above.
            unsafe { *out_satisfied = 1 };
            return Ok(());
        };
        let satisfied = semver::satisfies(version_str, range_str);
        // SAFETY: checked above.
        unsafe { *out_satisfied = u8::from(satisfied) };
        Ok(())
    })
}

/// Resolve a dependency-first plugin load order.
///
/// `plugins_json` is a JSON array of `{"name": string, "specs": [string]}`.
/// On success writes compact JSON `{"order":[index...],"cycle":[name...]}` to
/// `out_data`/`out_len`; release it with [`m_plugin_resolver_free`].
///
/// # Safety
///
/// `plugins_json` must point to `plugins_json_len` readable bytes (null only
/// when the length is zero), `out_data`/`out_len` must be writable, and
/// `err_buf`/`err_cap` must be valid.
#[no_mangle]
pub unsafe extern "C" fn m_plugin_deps_resolve(
    plugins_json: *const c_char,
    plugins_json_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input("plugin_deps: output pointer is null"));
        }
        // SAFETY: caller-provided output pointers.
        unsafe {
            *out_data = ptr::null_mut();
            *out_len = 0;
        }
        // SAFETY: pointer/length contract is documented on the function.
        let text = unsafe { str_from_raw(plugins_json, plugins_json_len, "plugin_deps")? };
        let output = deps::resolve_to_json(text)?;
        // SAFETY: outputs were checked above.
        unsafe { write_output(output.into_bytes(), out_data, out_len) };
        Ok(())
    })
}

/// Free a buffer previously returned by this crate.
///
/// # Safety
///
/// `ptr` must be null or a pointer returned by [`m_plugin_deps_resolve`] with
/// the exact same length. Passing null or `len == 0` is a no-op.
#[no_mangle]
pub unsafe extern "C" fn m_plugin_resolver_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract matches `m_ffi::free_bytes`.
    unsafe { free_bytes(ptr.cast::<u8>(), len) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::{M_ERR_INVALID_INPUT, M_OK};
    use std::ffi::CStr;

    #[test]
    fn ffi_semver_parse_and_free_roundtrip() {
        let text = "1.2.3-alpha.1+build.7";
        let mut out = MSemverVersion::empty();
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_semver_parse(
                text.as_ptr().cast::<c_char>(),
                text.len(),
                &mut out,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(out.major, 1);
        assert_eq!(out.minor, 2);
        assert_eq!(out.patch, 3);
        let pre = unsafe { core::slice::from_raw_parts(out.prerelease, out.prerelease_len) };
        let build = unsafe { core::slice::from_raw_parts(out.build, out.build_len) };
        assert_eq!(pre, b"alpha.1");
        assert_eq!(build, b"build.7");
        unsafe { m_semver_free_version(&mut out) };
        assert!(out.prerelease.is_null());
        assert_eq!(out.prerelease_len, 0);
    }

    #[test]
    fn ffi_semver_cmp_and_satisfies() {
        let a = "1.0.0-alpha";
        let b = "1.0.0";
        let mut cmp = 0i32;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_semver_cmp(
                a.as_ptr().cast::<c_char>(),
                a.len(),
                b.as_ptr().cast::<c_char>(),
                b.len(),
                &mut cmp,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(cmp, -1);

        let version = "1.2.3";
        let range = ">=1.2.0";
        let mut satisfied = 0u8;
        let status = unsafe {
            m_semver_satisfies(
                version.as_ptr().cast::<c_char>(),
                version.len(),
                range.as_ptr().cast::<c_char>(),
                range.len(),
                &mut satisfied,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(satisfied, 1);

        let bad = "garbage";
        let status = unsafe {
            m_semver_cmp(
                bad.as_ptr().cast::<c_char>(),
                bad.len(),
                b.as_ptr().cast::<c_char>(),
                b.len(),
                &mut cmp,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_ERR_INVALID_INPUT);
        let message = unsafe { CStr::from_ptr(err.as_ptr()) }.to_str().unwrap();
        assert!(message.contains("Invalid semver format"));
    }

    #[test]
    fn ffi_plugin_deps_resolve_roundtrip() {
        let input = r#"[{"name":"c","specs":["b"]},{"name":"b","specs":["a@>=1.0.0"]},{"name":"a","specs":[]}]"#;
        let mut out_ptr: *mut u8 = ptr::null_mut();
        let mut out_len = 0usize;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_plugin_deps_resolve(
                input.as_ptr().cast::<c_char>(),
                input.len(),
                &mut out_ptr,
                &mut out_len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        let bytes = unsafe { core::slice::from_raw_parts(out_ptr, out_len) };
        let output: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        assert_eq!(output["order"], serde_json::json!([2, 1, 0]));
        assert_eq!(output["cycle"], serde_json::json!([]));
        unsafe { m_plugin_resolver_free(out_ptr.cast::<c_void>(), out_len) };
    }
}
