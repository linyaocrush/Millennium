//! Rust implementation of the Millennium theme class remapper.
//!
//! This crate is compiled as a `staticlib` (`class_remapper_rs`) and exposes a
//! C ABI consumed by `src/engine/theme_class_remapper.cc`. The C header lives
//! at `src/include/rust/class_remapper_rs.h` and is generated with `cbindgen`
//! from `cbindgen.toml`.
//!
//! # Exported functions
//!
//! - [`m_remapper_create`]: create an opaque remapper handle from C callbacks.
//! - [`m_remapper_destroy`]: destroy a handle created by [`m_remapper_create`].
//! - [`m_remapper_active`]: run lazy initialization once and report whether the
//!   remapper is active.
//! - [`m_remapper_status`]: copy the status string into a Rust-owned buffer.
//! - [`m_remapper_rewrite`]: rewrite a stylesheet (CSS).
//! - [`m_remapper_rewrite_script`]: rewrite a JavaScript source string.
//! - [`m_remapper_scan_class_tokens`]: scan CSS for class-name tokens and
//!   return a length-prefixed binary blob.
//! - [`m_remapper_free`]: free any buffer returned by the functions above.
//!
//! # Memory ownership
//!
//! Every successful output buffer is allocated by Rust and returned via
//! `out_data`/`out_len`, then released with [`m_remapper_free`] using the exact
//! same length. The handle is owned by Rust and released with
//! [`m_remapper_destroy`]. Error details are written into the caller-provided
//! `err_buf`/`err_cap`. No buffer may be freed by the C/C++ allocator.
//!
//! # Error handling
//!
//! Every `extern "C"` entry point is wrapped in [`m_ffi::guard_ffi`], which
//! catches panics and maps errors to the shared `M_OK`/`M_ERR_*` status codes
//! (`M_OK = 0`, `M_ERR_INVALID_INPUT = -1`, `M_ERR_NOMEM = -3`,
//! `M_ERR_INTERNAL = -4`). No panic can escape the C ABI. Callback failures and
//! C++ exceptions caught by the C++ trampoline are converted into the original
//! `"inactive, failed to load the class table: ..."` status string.
//!
//! # Thread safety
//!
//! `rewrite`, `rewrite_script`, `active` and `status` are safe to call
//! concurrently on the same handle from multiple threads. Lazy initialization
//! uses a per-handle `OnceLock`, matching the original `std::once_flag`; the
//! loader callbacks are invoked at most once, by the winning thread, and after
//! initialization the table data is immutable and contains only owned values.
//! The caller must guarantee that the loader callbacks (and their context) are
//! valid for the lifetime of the handle and that callback side effects are safe
//! on whichever thread triggers initialization. Returned buffers are
//! independently owned and may be freed from any thread with
//! [`m_remapper_free`].
//!
//! # 32-bit compatibility
//!
//! The crate has no SIMD-forcing dependencies; it depends on `m-ffi`, `m-json`
//! and `serde_json` (via `m-json`), all of which are pure Rust. All sizes use
//! `usize`/`size_t` consistently.

mod remapper;
mod scan;

use core::ffi::{c_char, c_void};
use core::ptr;
use m_ffi::{free_bytes, guard_ffi, write_output, MError};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::OnceLock;

use crate::remapper::{LiveSource, Remapper, Stats};

/// Statistics returned by rewrite operations.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MRemapperStats {
    pub remapped: usize,
    pub expanded: usize,
    pub unmapped: usize,
}

/// Table loader callback.
///
/// Returns `M_OK` on success and sets `out_data`/`out_len` to caller-owned
/// bytes valid until the callback returns (Rust copies them immediately). On
/// failure returns a negative status code and writes a NUL-terminated message
/// into `err_buf`/`err_cap`.
pub type MRemapperTableLoader = Option<
    unsafe extern "C" fn(
        ctx: *mut c_void,
        out_data: *mut *const u8,
        out_len: *mut usize,
        err_buf: *mut c_char,
        err_cap: usize,
    ) -> i32,
>;

/// Live class loader callback.
///
/// Returns `M_OK` on success and sets `out_items`/`out_count` to `count`
/// NUL-terminated strings valid until the callback returns (Rust copies them
/// immediately). On failure returns a negative status code and writes a
/// NUL-terminated message into `err_buf`/`err_cap`.
pub type MRemapperLiveLoader = Option<
    unsafe extern "C" fn(
        ctx: *mut c_void,
        out_items: *mut *const *const c_char,
        out_count: *mut usize,
        err_buf: *mut c_char,
        err_cap: usize,
    ) -> i32,
>;

/// Callback table passed to [`m_remapper_create`].
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MRemapperCallbacks {
    pub table_loader: MRemapperTableLoader,
    pub live_loader: MRemapperLiveLoader,
    pub ctx: *mut c_void,
}

unsafe fn init_outputs(out_data: *mut *mut u8, out_len: *mut usize) -> Result<(), MError> {
    // Initialize each supplied output even if its companion is invalid.
    unsafe {
        if !out_data.is_null() {
            *out_data = ptr::null_mut();
        }
        if !out_len.is_null() {
            *out_len = 0;
        }
    }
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

unsafe fn bytes_from_raw<'a>(ptr: *const u8, len: usize, what: &str) -> Result<&'a [u8], MError> {
    if len == 0 {
        return Ok(&[]);
    }
    if ptr.is_null() {
        return Err(MError::invalid_input(format!(
            "{what}: null pointer with non-zero length"
        )));
    }
    // SAFETY: the caller guarantees `ptr` is readable for `len` bytes.
    Ok(unsafe { core::slice::from_raw_parts(ptr, len) })
}

unsafe fn handle_ref<'a>(handle: *mut c_void, what: &str) -> Result<&'a Remapper, MError> {
    if handle.is_null() {
        return Err(MError::invalid_input(format!(
            "{what}: remapper handle is null"
        )));
    }
    // SAFETY: the handle must be a live pointer returned by `m_remapper_create`.
    Ok(unsafe { &*handle.cast::<Remapper>() })
}

unsafe fn write_stats(stats: &Stats, out_stats: *mut MRemapperStats) {
    if out_stats.is_null() {
        return;
    }
    // SAFETY: caller provided a writable pointer or null.
    unsafe {
        *out_stats = MRemapperStats {
            remapped: stats.remapped,
            expanded: stats.expanded,
            unmapped: stats.unmapped,
        };
    }
}

/// Create an opaque remapper handle.
///
/// The returned handle must be released with [`m_remapper_destroy`]. The
/// callbacks and `ctx` must remain valid for the lifetime of the handle.
///
/// # Safety
///
/// `callbacks` must point to a readable [`MRemapperCallbacks`] structure,
/// `out_handle` must be a writable pointer, and `err_buf`/`err_cap` must be
/// valid for writing (or `err_buf` null when `err_cap == 0`).
#[no_mangle]
pub unsafe extern "C" fn m_remapper_create(
    callbacks: *const MRemapperCallbacks,
    out_handle: *mut *mut c_void,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_handle.is_null() {
            return Err(MError::invalid_input("out_handle is null"));
        }
        // SAFETY: out_handle was just checked for null.
        unsafe { *out_handle = ptr::null_mut() };
        if callbacks.is_null() {
            return Err(MError::invalid_input("callbacks is null"));
        }
        // SAFETY: callbacks points to a readable structure per the caller contract.
        let callbacks = unsafe { *callbacks };
        let Some(table_loader) = callbacks.table_loader else {
            return Err(MError::invalid_input("table_loader callback is null"));
        };
        let Some(live_loader) = callbacks.live_loader else {
            return Err(MError::invalid_input("live_loader callback is null"));
        };
        let remapper = Box::new(Remapper {
            table_loader,
            live_source: LiveSource::Callback(live_loader),
            ctx: callbacks.ctx,
            cell: OnceLock::new(),
        });
        // SAFETY: ownership of the boxed remapper is transferred to the caller.
        unsafe { *out_handle = Box::into_raw(remapper).cast::<c_void>() };
        Ok(())
    })
}

/// Create a lazy remapper whose Steam UI filesystem scan stays entirely in Rust.
/// The path is copied now; no files or callbacks are read until first use.
/// The resulting table remains immutable until this handle is destroyed.
///
/// # Safety
/// The callback context must outlive the handle. root_data is readable for
/// root_len bytes; out_handle and the optional error buffer are writable.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_create_for_steam_ui(
    table_loader: MRemapperTableLoader,
    ctx: *mut c_void,
    root_data: *const u8,
    root_len: usize,
    out_handle: *mut *mut c_void,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_handle.is_null() {
            return Err(MError::invalid_input("out_handle is null"));
        }
        unsafe {
            *out_handle = ptr::null_mut();
        }
        let table_loader =
            table_loader.ok_or_else(|| MError::invalid_input("table_loader callback is null"))?;
        let root = unsafe { bytes_from_raw(root_data, root_len, "Steam UI path")? };
        let root = scan::path_from_bytes(root)?;
        let handle = Box::new(Remapper {
            table_loader,
            live_source: LiveSource::SteamUi(root),
            ctx,
            cell: OnceLock::new(),
        });
        unsafe {
            *out_handle = Box::into_raw(handle).cast();
        }
        Ok(())
    })
}

/// Scan a directory in Rust, returning the existing length-prefixed token format.
/// With module_only true, index.html must contain the existing module marker.
///
/// # Safety
/// Path bytes are readable for path_len; outputs and optional error buffer writable.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_scan_directory(
    path_data: *const u8,
    path_len: usize,
    module_only: bool,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        unsafe {
            init_outputs(out_data, out_len)?;
        }
        let path =
            scan::path_from_bytes(unsafe { bytes_from_raw(path_data, path_len, "scan path")? })?;
        let mut tokens = std::collections::HashSet::new();
        let mut collect = |token: &[u8]| {
            tokens.insert(token.to_vec());
        };
        if module_only {
            scan::visit_steam_ui(&path, &mut collect);
        } else {
            scan::visit_directory(&path, &mut collect);
        }
        let mut tokens: Vec<_> = tokens.into_iter().collect();
        tokens.sort_unstable();
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&(tokens.len() as u32).to_le_bytes());
        for token in tokens {
            bytes.extend_from_slice(&(token.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&token);
        }
        unsafe {
            write_output(bytes, out_data, out_len);
        }
        Ok(())
    })
}

/// Destroy a handle created by [`m_remapper_create`].
///
/// Passing null is a no-op. No other function may be called with the handle
/// after it has been destroyed.
///
/// # Safety
///
/// `handle` must be null or a live handle returned by [`m_remapper_create`]
/// that has not already been destroyed.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_destroy(handle: *mut c_void) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !handle.is_null() {
            // SAFETY: handle was created by `m_remapper_create` and is not reused.
            drop(unsafe { Box::from_raw(handle.cast::<Remapper>()) });
        }
    }));
}

/// Ensure the handle is initialized and report whether it is active.
///
/// # Safety
///
/// `handle` must be a live handle (or null, which is rejected), `out_active`
/// must be writable, and `err_buf`/`err_cap` must be valid for writing.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_active(
    handle: *mut c_void,
    out_active: *mut bool,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_active.is_null() {
            return Err(MError::invalid_input("out_active is null"));
        }
        // SAFETY: out_active was checked for null.
        unsafe { *out_active = false };
        // SAFETY: handle is validated below.
        let remapper = unsafe { handle_ref(handle, "m_remapper_active")? };
        let data = remapper.data();
        // SAFETY: out_active is writable.
        unsafe { *out_active = data.active };
        Ok(())
    })
}

/// Copy the status string into a Rust-owned buffer.
///
/// On success `*out_data`/`*out_len` hold the status bytes (no trailing NUL)
/// and must be freed with [`m_remapper_free`].
///
/// # Safety
///
/// `handle` must be a live handle, `out_data`/`out_len` must be writable, and
/// `err_buf`/`err_cap` must be valid for writing.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_status(
    handle: *mut c_void,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: output pointers are checked inside.
        unsafe { init_outputs(out_data, out_len)? };
        // SAFETY: handle is validated by handle_ref.
        let remapper = unsafe { handle_ref(handle, "m_remapper_status")? };
        let data = remapper.data();
        let bytes = data.status.as_bytes().to_vec();
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(bytes, out_data, out_len) };
        Ok(())
    })
}

/// Rewrite a stylesheet (CSS).
///
/// When the remapper is inactive the input is returned unchanged and `out_stats`
/// is zeroed. `out_stats` may be null.
///
/// # Safety
///
/// `handle` must be a live handle, `input` must point to `input_len` readable
/// bytes (null only when `input_len == 0`), `out_data`/`out_len` must be
/// writable, `out_stats` must be null or writable, and `err_buf`/`err_cap`
/// must be valid for writing.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_rewrite(
    handle: *mut c_void,
    input: *const u8,
    input_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_stats: *mut MRemapperStats,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: output pointers are checked inside.
        unsafe { init_outputs(out_data, out_len)? };
        // SAFETY: handle is validated by handle_ref.
        let remapper = unsafe { handle_ref(handle, "m_remapper_rewrite")? };
        // SAFETY: input pointer/length contract is documented above.
        let input = unsafe { bytes_from_raw(input, input_len, "m_remapper_rewrite")? };
        let (output, stats) = remapper.data().rewrite(input);
        // SAFETY: outputs were initialized and validated above.
        unsafe {
            write_output(output, out_data, out_len);
            write_stats(&stats, out_stats);
        }
        Ok(())
    })
}

/// Rewrite a JavaScript source string.
///
/// When the remapper is inactive the input is returned unchanged and `out_stats`
/// is zeroed. `out_stats` may be null.
///
/// # Safety
///
/// `handle` must be a live handle, `input` must point to `input_len` readable
/// bytes (null only when `input_len == 0`), `out_data`/`out_len` must be
/// writable, `out_stats` must be null or writable, and `err_buf`/`err_cap`
/// must be valid for writing.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_rewrite_script(
    handle: *mut c_void,
    input: *const u8,
    input_len: usize,
    expand_names: bool,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    out_stats: *mut MRemapperStats,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: output pointers are checked inside.
        unsafe { init_outputs(out_data, out_len)? };
        // SAFETY: handle is validated by handle_ref.
        let remapper = unsafe { handle_ref(handle, "m_remapper_rewrite_script")? };
        // SAFETY: input pointer/length contract is documented above.
        let input = unsafe { bytes_from_raw(input, input_len, "m_remapper_rewrite_script")? };
        let (output, stats) = remapper.data().rewrite_script(input, expand_names);
        // SAFETY: outputs were initialized and validated above.
        unsafe {
            write_output(output, out_data, out_len);
            write_stats(&stats, out_stats);
        }
        Ok(())
    })
}

fn encode_tokens(tokens: Vec<Vec<u8>>) -> Result<Vec<u8>, MError> {
    let count =
        u32::try_from(tokens.len()).map_err(|_| MError::internal("too many class tokens"))?;
    let mut total = 4usize;
    for token in &tokens {
        let len =
            u32::try_from(token.len()).map_err(|_| MError::internal("class token is too long"))?;
        total = total
            .checked_add(4)
            .and_then(|value| value.checked_add(len as usize))
            .ok_or_else(|| MError::nomem("output size overflow"))?;
    }
    let mut out = Vec::new();
    out.try_reserve_exact(total)
        .map_err(|_| MError::nomem(format!("failed to allocate {total} bytes")))?;
    out.extend_from_slice(&count.to_le_bytes());
    for token in tokens {
        let len =
            u32::try_from(token.len()).map_err(|_| MError::internal("class token is too long"))?;
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&token);
    }
    Ok(out)
}

/// Scan CSS text for class-name tokens.
///
/// Returns a Rust-owned binary blob in `*out_data`/`*out_len` (freed with
/// [`m_remapper_free`]):
///
/// - `u32` little-endian token count
/// - repeated: `u32` little-endian token length, token bytes
///
/// Tokens are sorted in ascending byte order and deduplicated. Comments,
/// strings and backslash escapes are skipped like the original scanner.
///
/// # Safety
///
/// `input` must point to `input_len` readable bytes (null only when
/// `input_len == 0`), `out_data`/`out_len` must be writable, and
/// `err_buf`/`err_cap` must be valid for writing.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_scan_class_tokens(
    input: *const u8,
    input_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        // SAFETY: output pointers are checked inside.
        unsafe { init_outputs(out_data, out_len)? };
        // SAFETY: input pointer/length contract is documented above.
        let input = unsafe { bytes_from_raw(input, input_len, "m_remapper_scan_class_tokens")? };
        let tokens = crate::remapper::scan_class_tokens(input);
        let blob = encode_tokens(tokens)?;
        // SAFETY: outputs were initialized and validated above.
        unsafe { write_output(blob, out_data, out_len) };
        Ok(())
    })
}

/// Free a buffer previously returned by this crate.
///
/// `ptr` must be null or a pointer returned via an output pointer from
/// [`m_remapper_status`], [`m_remapper_rewrite`],
/// [`m_remapper_rewrite_script`] or [`m_remapper_scan_class_tokens`], paired
/// with the exact same length. Passing null or `len == 0` is a no-op.
///
/// # Safety
///
/// `ptr` must either be null or an unfreed pointer returned by this crate with
/// the matching length.
#[no_mangle]
pub unsafe extern "C" fn m_remapper_free(ptr: *mut c_void, len: usize) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: delegated to the caller contract documented above.
        unsafe { free_bytes(ptr.cast::<u8>(), len) };
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::OnceLock;

    const STABLE_A: &str = "_3gY0aBuNR8_NPTpXIYfkby";
    const STABLE_B: &str = "_1IigUZ3GHaZS2Y-3V3T2rT";

    #[test]
    fn path_handle_laziness_concurrent_initialization_and_scan_counts() {
        let fixture = crate::scan::tests::Fixture::new();
        std::fs::write(
            fixture.0.join("index.html"),
            b"<script type=\"module\"></script>",
        )
        .unwrap();
        std::fs::write(
            fixture.0.join("classes.css"),
            b".cGtmpwuGgRg- ._9wgVBRkm6zw- .other {}",
        )
        .unwrap();
        let path = fixture.0.to_str().unwrap().as_bytes();
        let context = TestCtx::new(&table_source(), &[]);
        let mut handle = ptr::null_mut();
        unsafe {
            assert_eq!(
                m_remapper_create_for_steam_ui(
                    Some(table_trampoline),
                    context.ptr(),
                    path.as_ptr(),
                    path.len(),
                    &mut handle,
                    ptr::null_mut(),
                    0
                ),
                0
            );
        }
        assert_eq!(context.table_calls.load(Ordering::SeqCst), 0);
        std::thread::scope(|scope| {
            for _ in 0..8 {
                let address = handle as usize;
                scope.spawn(move || {
                    assert!(
                        fetch_status(address as *mut c_void).contains("2/2 mapped classes present")
                    );
                });
            }
        });
        assert_eq!(context.table_calls.load(Ordering::SeqCst), 1);
        assert_eq!(context.live_calls.load(Ordering::SeqCst), 0);
        unsafe {
            m_remapper_destroy(handle);
        }
    }

    #[test]
    #[ignore = "offline full class remapper initialization benchmark"]
    fn benchmark_full_path_initialization() {
        use std::collections::HashSet;
        use std::time::Instant;
        let fixture = crate::scan::tests::Fixture::new();
        std::fs::write(
            fixture.0.join("index.html"),
            b"<script type=\"module\"></script>",
        )
        .unwrap();
        for file in 0..128 {
            let mut css = String::from(".cGtmpwuGgRg- ._9wgVBRkm6zw- {}\n");
            for token in 0..256 {
                css.push_str(&format!(".class_{file}_{token} {{ color: red; }}\n"));
            }
            std::fs::write(fixture.0.join(format!("{file}.css")), css).unwrap();
        }
        let table = table_source();
        let path = fixture.0.to_str().unwrap().as_bytes();
        let mut old_samples = Vec::new();
        let mut new_samples = Vec::new();
        let mut observed_unique = 0;
        let mut observed_abi_tokens = 0;
        for _ in 0..51 {
            // Reproduce the former host bridge: per-file scanner ABI blobs,
            // host-owned set/CStrings, then the live-loader callback into Rust.
            let started = Instant::now();
            let index = std::fs::read(fixture.0.join("index.html")).unwrap();
            assert!(index.windows(13).any(|window| window == b"type=\"module\""));
            let mut live = HashSet::new();
            let mut reads = 1;
            let mut abi_tokens = 0;
            for entry in std::fs::read_dir(&fixture.0).unwrap() {
                let entry = entry.unwrap();
                if entry
                    .path()
                    .extension()
                    .is_none_or(|extension| extension != "css")
                {
                    continue;
                }
                let css = std::fs::read(entry.path()).unwrap();
                reads += 1;
                let mut output = ptr::null_mut();
                let mut len = 0;
                unsafe {
                    assert_eq!(
                        m_remapper_scan_class_tokens(
                            css.as_ptr(),
                            css.len(),
                            &mut output,
                            &mut len,
                            ptr::null_mut(),
                            0
                        ),
                        0
                    );
                }
                let bytes = unsafe { core::slice::from_raw_parts(output, len) };
                let mut position = 4;
                let count = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
                abi_tokens += count;
                for _ in 0..count {
                    let size = u32::from_le_bytes(bytes[position..position + 4].try_into().unwrap())
                        as usize;
                    position += 4;
                    live.insert(
                        std::str::from_utf8(&bytes[position..position + size])
                            .unwrap()
                            .to_owned(),
                    );
                    position += size;
                }
                unsafe {
                    m_remapper_free(output.cast(), len);
                }
            }
            observed_unique = live.len();
            observed_abi_tokens = abi_tokens;
            let refs = live.iter().map(String::as_str).collect::<Vec<_>>();
            let context = TestCtx::new(&table, &refs);
            let old_handle = create_handle(&context);
            assert!(fetch_status(old_handle).contains("2/2 mapped classes present"));
            unsafe {
                m_remapper_destroy(old_handle);
            }
            old_samples.push(started.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(reads, 129);
            assert_eq!(context.live_calls.load(Ordering::SeqCst), 1);

            crate::scan::take_counts();
            let started = Instant::now();
            let context = TestCtx::new(&table, &[]);
            let mut handle = ptr::null_mut();
            unsafe {
                assert_eq!(
                    m_remapper_create_for_steam_ui(
                        Some(table_trampoline),
                        context.ptr(),
                        path.as_ptr(),
                        path.len(),
                        &mut handle,
                        ptr::null_mut(),
                        0
                    ),
                    0
                );
            }
            assert!(fetch_status(handle).contains("2/2 mapped classes present"));
            unsafe {
                m_remapper_destroy(handle);
            }
            new_samples.push(started.elapsed().as_secs_f64() * 1000.0);
            assert_eq!(crate::scan::take_counts(), (129, 128));
            assert_eq!(context.live_calls.load(Ordering::SeqCst), 0);
        }
        old_samples.sort_by(f64::total_cmp);
        new_samples.sort_by(f64::total_cmp);
        println!("class initialization 128 CSS files x 256 unrelated tokens, 51 samples: legacy ABI bridge median={:.3}ms p95={:.3}ms; native path median={:.3}ms p95={:.3}ms; measured files read=129->129, CSS scans=128->128, per-file token blobs=128->0, outward tokens={observed_abi_tokens}->0, callback set={observed_unique}->0, native retained coverage=2/2", old_samples[25],old_samples[48],new_samples[25],new_samples[48]);
    }

    #[test]
    fn scan_directory_initializes_valid_output_on_invalid_companion() {
        let mut data = std::ptr::dangling_mut::<u8>();
        let mut length = 42;
        unsafe {
            assert!(
                m_remapper_scan_directory(
                    ptr::null(),
                    0,
                    false,
                    &mut data,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0
                ) < 0
            );
            assert!(data.is_null());
            assert!(
                m_remapper_scan_directory(
                    ptr::null(),
                    0,
                    false,
                    ptr::null_mut(),
                    &mut length,
                    ptr::null_mut(),
                    0
                ) < 0
            );
            assert_eq!(length, 0);
        }
    }

    fn table_source() -> String {
        format!(
            r#"{{"build":3,"map":{{"{STABLE_A}":"cGtmpwuGgRg-","{STABLE_B}":"_9wgVBRkm6zw-"}},"multi":{{"_4TiedHashAbcdefghijKLm":["TTTTTTTTTTT-","UUUUUUUUUUU-"]}},"names":{{"Title":["AAAAAAAAAAA-","BBBBBBBBBBB-"],"Solo":["SSSSSSSSSSS-"],"DialogButton":["DDDDDDDDDDD-"]}}}}"#
        )
    }

    struct TestCtx {
        table: Vec<u8>,
        _live: Vec<CString>,
        live_ptrs: Vec<*const c_char>,
        table_calls: AtomicUsize,
        live_calls: AtomicUsize,
        fail_table: Option<&'static str>,
        fail_live: Option<&'static str>,
    }

    impl TestCtx {
        fn new(table: &str, live: &[&str]) -> Self {
            let live: Vec<CString> = live
                .iter()
                .map(|item| CString::new(*item).unwrap())
                .collect();
            let live_ptrs: Vec<*const c_char> = live.iter().map(|item| item.as_ptr()).collect();
            Self {
                table: table.as_bytes().to_vec(),
                _live: live,
                live_ptrs,
                table_calls: AtomicUsize::new(0),
                live_calls: AtomicUsize::new(0),
                fail_table: None,
                fail_live: None,
            }
        }

        fn failing_table(table: &str, message: &'static str) -> Self {
            let mut ctx = Self::new(table, &[]);
            ctx.fail_table = Some(message);
            ctx
        }

        fn failing_live(table: &str, message: &'static str) -> Self {
            let mut ctx = Self::new(table, &[]);
            ctx.fail_live = Some(message);
            ctx
        }

        fn ptr(&self) -> *mut c_void {
            (self as *const TestCtx).cast_mut().cast::<c_void>()
        }
    }

    unsafe extern "C" fn table_trampoline(
        ctx: *mut c_void,
        out_data: *mut *const u8,
        out_len: *mut usize,
        err_buf: *mut c_char,
        err_cap: usize,
    ) -> i32 {
        let ctx = unsafe { &*(ctx as *const TestCtx) };
        ctx.table_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(message) = ctx.fail_table {
            unsafe { m_ffi::write_err(err_buf, err_cap, message) };
            return m_ffi::M_ERR_INTERNAL;
        }
        unsafe {
            *out_data = if ctx.table.is_empty() {
                ptr::null()
            } else {
                ctx.table.as_ptr()
            };
            *out_len = ctx.table.len();
        }
        m_ffi::M_OK
    }

    unsafe extern "C" fn live_trampoline(
        ctx: *mut c_void,
        out_items: *mut *const *const c_char,
        out_count: *mut usize,
        err_buf: *mut c_char,
        err_cap: usize,
    ) -> i32 {
        let ctx = unsafe { &*(ctx as *const TestCtx) };
        ctx.live_calls.fetch_add(1, Ordering::SeqCst);
        if let Some(message) = ctx.fail_live {
            unsafe { m_ffi::write_err(err_buf, err_cap, message) };
            return m_ffi::M_ERR_INTERNAL;
        }
        unsafe {
            *out_items = if ctx.live_ptrs.is_empty() {
                ptr::null()
            } else {
                ctx.live_ptrs.as_ptr()
            };
            *out_count = ctx.live_ptrs.len();
        }
        m_ffi::M_OK
    }

    fn create_handle(ctx: &TestCtx) -> *mut c_void {
        let callbacks = MRemapperCallbacks {
            table_loader: Some(table_trampoline),
            live_loader: Some(live_trampoline),
            ctx: ctx.ptr(),
        };
        let mut handle: *mut c_void = ptr::null_mut();
        let mut err = [0 as c_char; 256];
        let status =
            unsafe { m_remapper_create(&callbacks, &mut handle, err.as_mut_ptr(), err.len()) };
        assert_eq!(status, m_ffi::M_OK);
        assert!(!handle.is_null());
        handle
    }

    fn err_text(buf: &[c_char]) -> String {
        let end = buf.iter().position(|&ch| ch == 0).unwrap_or(buf.len());
        String::from_utf8_lossy(unsafe {
            core::slice::from_raw_parts(buf.as_ptr().cast::<u8>(), end)
        })
        .into_owned()
    }

    fn fetch_status(handle: *mut c_void) -> String {
        let mut data: *mut u8 = ptr::null_mut();
        let mut len: usize = 0;
        let mut err = [0 as c_char; 128];
        let status =
            unsafe { m_remapper_status(handle, &mut data, &mut len, err.as_mut_ptr(), err.len()) };
        assert_eq!(status, m_ffi::M_OK, "{}", err_text(&err));
        let bytes = if len == 0 {
            Vec::new()
        } else {
            unsafe { core::slice::from_raw_parts(data, len) }.to_vec()
        };
        unsafe { m_remapper_free(data.cast::<c_void>(), len) };
        String::from_utf8(bytes).unwrap()
    }

    fn call_rewrite(handle: *mut c_void, input: &[u8]) -> (Vec<u8>, MRemapperStats) {
        let mut data: *mut u8 = ptr::null_mut();
        let mut len: usize = 0;
        let mut stats = MRemapperStats::default();
        let mut err = [0 as c_char; 256];
        let status = unsafe {
            m_remapper_rewrite(
                handle,
                input.as_ptr(),
                input.len(),
                &mut data,
                &mut len,
                &mut stats,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, m_ffi::M_OK, "{}", err_text(&err));
        let bytes = if len == 0 {
            Vec::new()
        } else {
            unsafe { core::slice::from_raw_parts(data, len) }.to_vec()
        };
        unsafe { m_remapper_free(data.cast::<c_void>(), len) };
        (bytes, stats)
    }

    fn call_rewrite_script(
        handle: *mut c_void,
        input: &[u8],
        expand_names: bool,
    ) -> (Vec<u8>, MRemapperStats) {
        let mut data: *mut u8 = ptr::null_mut();
        let mut len: usize = 0;
        let mut stats = MRemapperStats::default();
        let mut err = [0 as c_char; 256];
        let status = unsafe {
            m_remapper_rewrite_script(
                handle,
                input.as_ptr(),
                input.len(),
                expand_names,
                &mut data,
                &mut len,
                &mut stats,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, m_ffi::M_OK, "{}", err_text(&err));
        let bytes = if len == 0 {
            Vec::new()
        } else {
            unsafe { core::slice::from_raw_parts(data, len) }.to_vec()
        };
        unsafe { m_remapper_free(data.cast::<c_void>(), len) };
        (bytes, stats)
    }

    fn call_scan(input: &[u8]) -> Vec<Vec<u8>> {
        let mut data: *mut u8 = ptr::null_mut();
        let mut len: usize = 0;
        let mut err = [0 as c_char; 128];
        let status = unsafe {
            m_remapper_scan_class_tokens(
                input.as_ptr(),
                input.len(),
                &mut data,
                &mut len,
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, m_ffi::M_OK, "{}", err_text(&err));
        let blob = if len == 0 {
            Vec::new()
        } else {
            unsafe { core::slice::from_raw_parts(data, len) }.to_vec()
        };
        unsafe { m_remapper_free(data.cast::<c_void>(), len) };
        assert!(blob.len() >= 4);
        let count = u32::from_le_bytes(blob[0..4].try_into().unwrap()) as usize;
        let mut tokens = Vec::with_capacity(count);
        let mut offset = 4;
        for _ in 0..count {
            let token_len =
                u32::from_le_bytes(blob[offset..offset + 4].try_into().unwrap()) as usize;
            offset += 4;
            tokens.push(blob[offset..offset + token_len].to_vec());
            offset += token_len;
        }
        assert_eq!(offset, blob.len());
        tokens
    }

    #[test]
    fn ffi_lifecycle_statuses_rewrite_and_scan() {
        let live = [
            "cGtmpwuGgRg-",
            "_9wgVBRkm6zw-",
            "AAAAAAAAAAA-",
            "BBBBBBBBBBB-",
            "SSSSSSSSSSS-",
            "DDDDDDDDDDD-",
            "DialogButton",
        ];
        let ctx = TestCtx::new(&table_source(), &live);
        let handle = create_handle(&ctx);

        let mut active = false;
        let mut err = [0 as c_char; 128];
        let status = unsafe { m_remapper_active(handle, &mut active, err.as_mut_ptr(), err.len()) };
        assert_eq!(status, m_ffi::M_OK);
        assert!(active);
        assert_eq!(ctx.table_calls.load(Ordering::SeqCst), 1);
        assert_eq!(ctx.live_calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            fetch_status(handle),
            "active for table build 3 (2/2 mapped classes present)"
        );
        assert_eq!(
            fetch_status(handle),
            "active for table build 3 (2/2 mapped classes present)"
        );
        assert_eq!(ctx.table_calls.load(Ordering::SeqCst), 1);
        assert_eq!(ctx.live_calls.load(Ordering::SeqCst), 1);

        let (out, stats) = call_rewrite(
            handle,
            format!(".{STABLE_A} .Title {{ color: red }}").as_bytes(),
        );
        assert_eq!(
            String::from_utf8(out).unwrap(),
            ".cGtmpwuGgRg- :is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-) { color: red }"
        );
        assert_eq!(
            stats,
            MRemapperStats {
                remapped: 1,
                expanded: 1,
                unmapped: 0
            }
        );

        let (out, stats) =
            call_rewrite_script(handle, format!("q('.{STABLE_A} .Solo');").as_bytes(), true);
        assert_eq!(
            String::from_utf8(out).unwrap(),
            "q('.cGtmpwuGgRg- :is(.Solo,.SSSSSSSSSSS-)');"
        );
        assert_eq!(
            stats,
            MRemapperStats {
                remapped: 1,
                expanded: 1,
                unmapped: 0
            }
        );

        let (out, stats) =
            call_rewrite_script(handle, format!("q('.{STABLE_A} .Solo');").as_bytes(), false);
        assert_eq!(String::from_utf8(out).unwrap(), "q('.cGtmpwuGgRg- .Solo');");
        assert_eq!(
            stats,
            MRemapperStats {
                remapped: 1,
                expanded: 0,
                unmapped: 0
            }
        );

        let tokens = call_scan(b".a .b-c{content:\".hidden\"} /* .commented */ .d_e:hover");
        assert_eq!(
            tokens,
            vec![b"a".to_vec(), b"b-c".to_vec(), b"d_e".to_vec()]
        );
        assert_eq!(call_scan(b""), Vec::<Vec<u8>>::new());

        unsafe { m_remapper_destroy(handle) };
        unsafe { m_remapper_destroy(ptr::null_mut()) };
        unsafe { m_remapper_free(ptr::null_mut(), 0) };
    }

    #[test]
    fn ffi_inactive_and_callback_error_statuses() {
        let ctx = TestCtx::new("", &["a"]);
        let handle = create_handle(&ctx);
        let mut active = true;
        let mut err = [0 as c_char; 128];
        assert_eq!(
            unsafe { m_remapper_active(handle, &mut active, err.as_mut_ptr(), err.len()) },
            m_ffi::M_OK
        );
        assert!(!active);
        assert_eq!(fetch_status(handle), "inactive, no class table is bundled");
        let input = format!(".{STABLE_A}{{a:b}}");
        let (out, stats) = call_rewrite(handle, input.as_bytes());
        assert_eq!(out, input.as_bytes());
        assert_eq!(stats, MRemapperStats::default());
        let (out, stats) = call_rewrite_script(handle, input.as_bytes(), true);
        assert_eq!(out, input.as_bytes());
        assert_eq!(stats, MRemapperStats::default());
        unsafe { m_remapper_destroy(handle) };

        let ctx = TestCtx::new(&table_source(), &[]);
        let handle = create_handle(&ctx);
        assert_eq!(
            fetch_status(handle),
            "inactive, this Steam UI does not use the module build"
        );
        unsafe { m_remapper_destroy(handle) };

        let ctx = TestCtx::new(r#"{"build":1,"map":{},"names":{}}"#, &["a"]);
        let handle = create_handle(&ctx);
        assert_eq!(fetch_status(handle), "inactive, the class table is empty");
        unsafe { m_remapper_destroy(handle) };

        let ctx = TestCtx::new(&table_source(), &["somethingelse"]);
        let handle = create_handle(&ctx);
        assert_eq!(
            fetch_status(handle),
            "active for table build 3 (0/2 mapped classes present, the table is out of date for this Steam UI)"
        );
        unsafe { m_remapper_destroy(handle) };

        let ctx = TestCtx::new("{not json", &["a"]);
        let handle = create_handle(&ctx);
        let status = fetch_status(handle);
        assert!(status.starts_with("inactive, failed to load the class table: "));
        assert!(status.contains("json:"));
        unsafe { m_remapper_destroy(handle) };

        let ctx = TestCtx::failing_table(&table_source(), "table exploded");
        let handle = create_handle(&ctx);
        assert_eq!(
            fetch_status(handle),
            "inactive, failed to load the class table: table exploded"
        );
        unsafe { m_remapper_destroy(handle) };

        let ctx = TestCtx::failing_live(&table_source(), "live exploded");
        let handle = create_handle(&ctx);
        assert_eq!(
            fetch_status(handle),
            "inactive, failed to load the class table: live exploded"
        );
        unsafe { m_remapper_destroy(handle) };
    }

    #[test]
    fn ffi_validation_and_buffer_edges() {
        let mut err = [0 as c_char; 128];
        let mut handle: *mut c_void = ptr::null_mut();
        let callbacks = MRemapperCallbacks {
            table_loader: None,
            live_loader: None,
            ctx: ptr::null_mut(),
        };

        let status =
            unsafe { m_remapper_create(ptr::null(), &mut handle, err.as_mut_ptr(), err.len()) };
        assert_eq!(status, m_ffi::M_ERR_INVALID_INPUT);
        assert!(err_text(&err).contains("callbacks"));

        let status =
            unsafe { m_remapper_create(&callbacks, ptr::null_mut(), err.as_mut_ptr(), err.len()) };
        assert_eq!(status, m_ffi::M_ERR_INVALID_INPUT);
        assert!(err_text(&err).contains("out_handle"));

        let status =
            unsafe { m_remapper_create(&callbacks, &mut handle, err.as_mut_ptr(), err.len()) };
        assert_eq!(status, m_ffi::M_ERR_INVALID_INPUT);
        assert!(err_text(&err).contains("table_loader"));
        assert!(handle.is_null());

        let mut active = false;
        assert_eq!(
            unsafe { m_remapper_active(ptr::null_mut(), &mut active, err.as_mut_ptr(), err.len()) },
            m_ffi::M_ERR_INVALID_INPUT
        );
        assert_eq!(
            unsafe { m_remapper_active(ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), 0) },
            m_ffi::M_ERR_INVALID_INPUT
        );

        let ctx = TestCtx::new(&table_source(), &["cGtmpwuGgRg-", "_9wgVBRkm6zw-"]);
        let handle = create_handle(&ctx);
        let mut data: *mut u8 = ptr::null_mut();
        let mut len: usize = 0;
        assert_eq!(
            unsafe {
                m_remapper_status(
                    handle,
                    ptr::null_mut(),
                    &mut len,
                    err.as_mut_ptr(),
                    err.len(),
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );
        assert_eq!(
            unsafe {
                m_remapper_rewrite(
                    handle,
                    ptr::null(),
                    5,
                    &mut data,
                    &mut len,
                    ptr::null_mut(),
                    err.as_mut_ptr(),
                    err.len(),
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );
        assert_eq!(
            unsafe {
                m_remapper_rewrite_script(
                    handle,
                    ptr::null(),
                    5,
                    true,
                    &mut data,
                    &mut len,
                    ptr::null_mut(),
                    err.as_mut_ptr(),
                    err.len(),
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );
        assert_eq!(
            unsafe {
                m_remapper_scan_class_tokens(
                    ptr::null(),
                    5,
                    &mut data,
                    &mut len,
                    err.as_mut_ptr(),
                    err.len(),
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );
        assert!(data.is_null());
        assert_eq!(len, 0);

        // Empty inputs with null pointers are valid; stats may be null.
        assert_eq!(
            unsafe {
                m_remapper_rewrite(
                    handle,
                    ptr::null(),
                    0,
                    &mut data,
                    &mut len,
                    ptr::null_mut(),
                    err.as_mut_ptr(),
                    err.len(),
                )
            },
            m_ffi::M_OK
        );
        assert!(data.is_null());
        assert_eq!(len, 0);

        // Error buffer may be null / zero capacity.
        assert_eq!(
            unsafe {
                m_remapper_rewrite(
                    ptr::null_mut(),
                    b"x".as_ptr(),
                    1,
                    &mut data,
                    &mut len,
                    ptr::null_mut(),
                    ptr::null_mut(),
                    0,
                )
            },
            m_ffi::M_ERR_INVALID_INPUT
        );

        let empty_scan = call_scan(b"");
        assert!(empty_scan.is_empty());

        unsafe { m_remapper_destroy(handle) };
    }

    #[test]
    fn ffi_concurrent_init_and_calls() {
        static TABLE_CALLS: AtomicUsize = AtomicUsize::new(0);
        static LIVE_CALLS: AtomicUsize = AtomicUsize::new(0);

        struct SharedCtx {
            table: Vec<u8>,
            _live: Vec<CString>,
            live_ptrs: Vec<*const c_char>,
        }
        unsafe extern "C" fn table_cb(
            ctx: *mut c_void,
            out_data: *mut *const u8,
            out_len: *mut usize,
            _err: *mut c_char,
            _cap: usize,
        ) -> i32 {
            let ctx = unsafe { &*(ctx as *const SharedCtx) };
            TABLE_CALLS.fetch_add(1, Ordering::SeqCst);
            unsafe {
                *out_data = ctx.table.as_ptr();
                *out_len = ctx.table.len();
            }
            m_ffi::M_OK
        }
        unsafe extern "C" fn live_cb(
            ctx: *mut c_void,
            out_items: *mut *const *const c_char,
            out_count: *mut usize,
            _err: *mut c_char,
            _cap: usize,
        ) -> i32 {
            let ctx = unsafe { &*(ctx as *const SharedCtx) };
            LIVE_CALLS.fetch_add(1, Ordering::SeqCst);
            unsafe {
                *out_items = ctx.live_ptrs.as_ptr();
                *out_count = ctx.live_ptrs.len();
            }
            m_ffi::M_OK
        }

        let table = table_source();
        let live: Vec<CString> = [
            "cGtmpwuGgRg-",
            "_9wgVBRkm6zw-",
            "AAAAAAAAAAA-",
            "BBBBBBBBBBB-",
        ]
        .iter()
        .map(|item| CString::new(*item).unwrap())
        .collect();
        let live_ptrs: Vec<*const c_char> = live.iter().map(|item| item.as_ptr()).collect();
        let ctx = SharedCtx {
            table: table.into_bytes(),
            _live: live,
            live_ptrs,
        };
        let callbacks = MRemapperCallbacks {
            table_loader: Some(table_cb),
            live_loader: Some(live_cb),
            ctx: (&ctx as *const SharedCtx).cast_mut().cast::<c_void>(),
        };
        let mut handle: *mut c_void = ptr::null_mut();
        let mut err = [0 as c_char; 128];
        assert_eq!(
            unsafe { m_remapper_create(&callbacks, &mut handle, err.as_mut_ptr(), err.len()) },
            m_ffi::M_OK
        );
        let handle_addr = handle as usize;

        let css = format!(".{STABLE_A} .Title {{ color: red }}");
        let css_expected = ".cGtmpwuGgRg- :is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-) { color: red }";
        let js = format!("q('.{STABLE_A} .Solo');");
        let js_expected = "q('.cGtmpwuGgRg- :is(.Solo,.SSSSSSSSSSS-)');";

        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let handle = handle_addr as *mut c_void;
                    for _ in 0..50 {
                        let mut active = false;
                        let mut local_err = [0 as c_char; 128];
                        assert_eq!(
                            unsafe {
                                m_remapper_active(
                                    handle,
                                    &mut active,
                                    local_err.as_mut_ptr(),
                                    local_err.len(),
                                )
                            },
                            m_ffi::M_OK
                        );
                        assert!(active);
                        assert_eq!(
                            fetch_status(handle),
                            "active for table build 3 (2/2 mapped classes present)"
                        );

                        let (out, stats) = call_rewrite(handle, css.as_bytes());
                        assert_eq!(String::from_utf8(out).unwrap(), css_expected);
                        assert_eq!(
                            stats,
                            MRemapperStats {
                                remapped: 1,
                                expanded: 1,
                                unmapped: 0
                            }
                        );

                        let (out, stats) = call_rewrite_script(handle, js.as_bytes(), true);
                        assert_eq!(String::from_utf8(out).unwrap(), js_expected);
                        assert_eq!(
                            stats,
                            MRemapperStats {
                                remapped: 1,
                                expanded: 1,
                                unmapped: 0
                            }
                        );
                    }
                });
            }
        });

        assert_eq!(TABLE_CALLS.load(Ordering::SeqCst), 1);
        assert_eq!(LIVE_CALLS.load(Ordering::SeqCst), 1);
        unsafe { m_remapper_destroy(handle) };
    }

    #[test]
    fn once_lock_is_sync_for_handle_state() {
        // Compile-time assertion that the lazily initialized data is Send + Sync.
        fn assert_sync<T: Send + Sync>() {}
        assert_sync::<Remapper>();
        let _: fn() = || {
            let _ = OnceLock::<u8>::new();
        };
    }
}
