//! Release selection, theme update matching and installer progress policy.
//!
//! This crate is compiled as a `staticlib` (`update_release_rs`) and exposes a
//! C ABI consumed by `src/engine/update_release.cc`. The C header lives at
//! `src/include/rust/update_release_rs.h` and is generated with `cbindgen`
//! from `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_update_release_page`]: decide whether to fetch another page or publish a snapshot.
//! - [`m_theme_updates`]: prepare requests and match local themes to remote entries.
//! - [`progress`]: initialize and throttle caller-owned installer progress state.
//! - [`m_update_release_select_latest`]: pick the newest release for a channel.
//! - [`m_update_release_find_platform_asset`]: find a platform archive asset.
//! - [`m_update_release_find_checksum_asset`]: find the `.sha256` sidecar.
//! - [`m_update_release_parse_sha256`]: parse a sha256sum-style sidecar.
//! - [`m_update_release_free`]: free any buffer returned by this crate.
//!
//! # Memory ownership
//!
//! Output buffers are allocated by Rust and must be released with
//! [`m_update_release_free`] using the exact same length. Error details are
//! written into the caller-provided `err_buf`/`err_cap`.
//!
//! # Thread safety
//!
//! There is no global mutable state. Each thread owns its progress state.

mod logic;
mod progress;
mod themes;
mod view_model;

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{free_bytes, guard_ffi, write_output, MError};

unsafe fn raw_bytes<'a>(ptr: *const c_char, len: usize, what: &str) -> Result<&'a [u8], MError> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(MError::invalid_input(format!(
            "{what}: null pointer with non-zero length"
        )));
    }
    // SAFETY: caller passes a pointer valid for `len` bytes.
    Ok(unsafe { core::slice::from_raw_parts(ptr.cast::<u8>(), len) })
}

unsafe fn raw_str<'a>(ptr: *const c_char, len: usize, what: &str) -> Result<&'a str, MError> {
    let bytes = unsafe { raw_bytes(ptr, len, what)? };
    std::str::from_utf8(bytes).map_err(|_| MError::invalid_input(format!("{what}: invalid UTF-8")))
}

unsafe fn write_optional(
    output: Option<Vec<u8>>,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_found: *mut u8,
) -> Result<(), MError> {
    if let Some(bytes) = output {
        // SAFETY: caller-provided output pointers are valid.
        unsafe {
            *out_found = 1;
            write_output(bytes, out_data, out_len);
        }
    } else {
        // SAFETY: caller-provided output pointers are valid.
        unsafe { *out_found = 0 };
    }
    Ok(())
}

fn check_outputs(
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_found: *mut u8,
) -> Result<(), MError> {
    if out_data.is_null() || out_len.is_null() || out_found.is_null() {
        return Err(MError::invalid_input(
            "update_release: output pointer is null",
        ));
    }
    // SAFETY: outputs were just checked for null.
    unsafe {
        *out_data = ptr::null_mut();
        *out_len = 0;
        *out_found = 0;
    }
    Ok(())
}

/// Select the newest non-draft release for `channel` (`"stable"` or `"beta"`).
///
/// `releases_json` is a JSON array. On success sets `out_found` to `1` and
/// writes the selected release JSON to `out_data`/`out_len` (release with
/// [`m_update_release_free`]); when no release matches, `out_found` is `0` and
/// the output buffer stays null/0.
///
/// # Safety
///
/// Input pointers must be readable for their lengths (null only when the
/// corresponding length is zero); all output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn m_update_release_select_latest(
    releases_json: *const c_char,
    releases_json_len: usize,
    channel: *const c_char,
    channel_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_found: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        check_outputs(out_data, out_len, out_found)?;
        let input = unsafe { raw_str(releases_json, releases_json_len, "releases_json")? };
        let channel_text = unsafe { raw_str(channel, channel_len, "channel")? };
        let result = logic::select_latest_json(input, channel_text)?.map(String::into_bytes);
        unsafe { write_optional(result, out_data, out_len, out_found) }
    })
}

/// Build the theme request, or match candidates if a remote response is supplied.
/// Release the returned JSON with m_update_release_free.
///
/// # Safety
/// Inputs must be readable for their lengths. Outputs and error buffer must be writable.
#[no_mangle]
pub unsafe extern "C" fn m_theme_updates(
    query: *const c_char,
    query_len: usize,
    remote: *const c_char,
    remote_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input("theme updates: missing output"));
        }
        unsafe {
            *out_data = ptr::null_mut();
            *out_len = 0;
        }
        let query = logic::parse_json(unsafe { raw_str(query, query_len, "query")? })?;
        let items = query.as_array().map_or(&[][..], Vec::as_slice);
        let result = if remote_len == 0 {
            themes::request(items)?
        } else {
            let remote = logic::parse_json(unsafe { raw_str(remote, remote_len, "remote")? })?;
            themes::candidates(items, remote.as_array().map_or(&[][..], Vec::as_slice))?
        };
        unsafe { write_output(result.to_string().into_bytes(), out_data, out_len) };
        Ok(())
    })
}

/// Evaluate one GitHub page. Release the returned JSON with m_update_release_free.
///
/// # Safety
/// Inputs must be readable for their lengths. Outputs and error buffer must be writable.
#[no_mangle]
pub unsafe extern "C" fn m_update_release_page(
    page: *const c_char,
    page_len: usize,
    per_page: usize,
    channel: *const c_char,
    channel_len: usize,
    current: *const c_char,
    current_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input("update page: missing output"));
        }
        unsafe {
            *out_data = ptr::null_mut();
            *out_len = 0;
        }
        let page = unsafe { raw_str(page, page_len, "page")? };
        let channel = unsafe { raw_str(channel, channel_len, "channel")? };
        let current = unsafe { raw_str(current, current_len, "current")? };
        let result = view_model::evaluate(page, per_page, channel, current)?;
        unsafe { write_output(result.to_string().into_bytes(), out_data, out_len) };
        Ok(())
    })
}

/// Find the asset named `millennium-<tag>-<platform_suffix>` in `release_json`.
///
/// On success sets `out_found` and writes the matched asset JSON to
/// `out_data`/`out_len` (release with [`m_update_release_free`]).
///
/// # Safety
///
/// Input pointers must be readable for their lengths (null only when the
/// corresponding length is zero); all output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn m_update_release_find_platform_asset(
    release_json: *const c_char,
    release_json_len: usize,
    platform_suffix: *const c_char,
    platform_suffix_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_found: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        check_outputs(out_data, out_len, out_found)?;
        let release = unsafe { raw_str(release_json, release_json_len, "release_json")? };
        let suffix = unsafe { raw_str(platform_suffix, platform_suffix_len, "platform_suffix")? };
        let result = logic::find_platform_asset_json(release, suffix)?.map(String::into_bytes);
        unsafe { write_optional(result, out_data, out_len, out_found) }
    })
}

/// Find the `<asset stem>.sha256` sidecar belonging to `platform_asset_json`.
///
/// On success sets `out_found` and writes the matched asset JSON to
/// `out_data`/`out_len` (release with [`m_update_release_free`]).
///
/// # Safety
///
/// Input pointers must be readable for their lengths (null only when the
/// corresponding length is zero); all output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn m_update_release_find_checksum_asset(
    release_json: *const c_char,
    release_json_len: usize,
    platform_asset_json: *const c_char,
    platform_asset_json_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_found: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        check_outputs(out_data, out_len, out_found)?;
        let release = unsafe { raw_str(release_json, release_json_len, "release_json")? };
        let asset = unsafe {
            raw_str(
                platform_asset_json,
                platform_asset_json_len,
                "platform_asset_json",
            )?
        };
        let result = logic::find_checksum_asset_json(release, asset)?.map(String::into_bytes);
        unsafe { write_optional(result, out_data, out_len, out_found) }
    })
}

/// Parse a sha256sum-compatible sidecar and return a lowercase 64-char digest.
///
/// On success sets `out_found` and writes the lowercase digest to
/// `out_data`/`out_len` (release with [`m_update_release_free`]); malformed
/// contents produce `out_found = 0` rather than an error.
///
/// # Safety
///
/// `contents` must be readable for `contents_len` bytes (null only when the
/// length is zero); all output pointers must be writable.
#[no_mangle]
pub unsafe extern "C" fn m_update_release_parse_sha256(
    contents: *const c_char,
    contents_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_found: *mut u8,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        check_outputs(out_data, out_len, out_found)?;
        let bytes = unsafe { raw_bytes(contents, contents_len, "contents")? };
        let result = logic::parse_sha256(bytes).map(String::into_bytes);
        unsafe { write_optional(result, out_data, out_len, out_found) }
    })
}

/// Free a buffer previously returned by this crate.
///
/// # Safety
///
/// `ptr` must be null or a pointer returned by one of the functions above with
/// the exact same length. Passing null or `len == 0` is a no-op.
#[no_mangle]
pub unsafe extern "C" fn m_update_release_free(ptr: *mut c_void, len: usize) {
    // SAFETY: contract matches `m_ffi::free_bytes`.
    unsafe { free_bytes(ptr.cast::<u8>(), len) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::M_OK;

    #[test]
    fn ffi_select_latest_roundtrip() {
        let input =
            r#"[{"tag_name":"v1.2.0","prerelease":false},{"tag_name":"v2","prerelease":true}]"#;
        let channel = "stable";
        let mut out: *mut u8 = ptr::null_mut();
        let mut len = 0usize;
        let mut found = 0u8;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_update_release_select_latest(
                input.as_ptr().cast::<c_char>(),
                input.len(),
                channel.as_ptr().cast::<c_char>(),
                channel.len(),
                &mut out,
                &mut len,
                &mut found,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(found, 1);
        let bytes = unsafe { core::slice::from_raw_parts(out, len) };
        let value: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        assert_eq!(value["tag_name"], "v1.2.0");
        unsafe { m_update_release_free(out.cast::<c_void>(), len) };
    }

    #[test]
    fn ffi_not_found_sets_zero_without_buffer() {
        let input = "[]";
        let channel = "stable";
        let mut out: *mut u8 = ptr::null_mut();
        let mut len = 0usize;
        let mut found = 1u8;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_update_release_select_latest(
                input.as_ptr().cast::<c_char>(),
                input.len(),
                channel.as_ptr().cast::<c_char>(),
                channel.len(),
                &mut out,
                &mut len,
                &mut found,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(found, 0);
        assert!(out.is_null());
        assert_eq!(len, 0);
    }

    #[test]
    fn ffi_parse_sha256_roundtrip_and_invalid() {
        let digest = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD  file.zip\n";
        let mut out: *mut u8 = ptr::null_mut();
        let mut len = 0usize;
        let mut found = 0u8;
        let mut err = [0 as c_char; 64];
        let status = unsafe {
            m_update_release_parse_sha256(
                digest.as_ptr().cast::<c_char>(),
                digest.len(),
                &mut out,
                &mut len,
                &mut found,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, M_OK);
        assert_eq!(found, 1);
        let bytes = unsafe { core::slice::from_raw_parts(out, len) };
        assert_eq!(
            bytes,
            b"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        unsafe { m_update_release_free(out.cast::<c_void>(), len) };
    }
}
