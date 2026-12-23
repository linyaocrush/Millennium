//! Rust implementation of `plugin_webkit_store`: a mutex-protected list of
//! webkit script items keyed by plugin name + absolute path + plugin format.

use crate::{guard_default, put_bytes, raw_to_vec, write_blob};
use core::ffi::c_void;
use std::sync::Mutex;

#[derive(Clone)]
struct Item {
    plugin_name: Vec<u8>,
    path: Vec<u8>,
    format: i32,
}

struct Store {
    items: Vec<Item>,
}

type StoreHandle = Mutex<Store>;

/// Create an empty webkit store. Returns null on allocation failure.
#[no_mangle]
pub extern "C" fn m_webkit_store_create() -> *mut c_void {
    guard_default(core::ptr::null_mut(), || {
        let store: StoreHandle = Mutex::new(Store { items: Vec::new() });
        Box::into_raw(Box::new(store)) as *mut c_void
    })
}

/// Encode all items into a binary blob:
/// `u32 count`, repeated (`plugin_name`, `path` length-prefixed bytes,
/// `i32 format` little-endian).
///
/// # Safety
///
/// `handle` must be a valid store handle; output pointers valid writable.
#[no_mangle]
pub unsafe extern "C" fn m_webkit_store_get(
    handle: *mut c_void,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    guard_default(-1, || {
        if !out_data.is_null() {
            unsafe { *out_data = core::ptr::null_mut() };
        }
        if !out_len.is_null() {
            unsafe { *out_len = 0 };
        }
        if handle.is_null() {
            return -1;
        }
        // SAFETY: handle was returned by m_webkit_store_create.
        let store = unsafe { &*(handle as *const StoreHandle) };
        let guard = store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut out = Vec::new();
        out.extend_from_slice(&(guard.items.len() as u32).to_le_bytes());
        for item in &guard.items {
            put_bytes(&mut out, &item.plugin_name);
            put_bytes(&mut out, &item.path);
            out.extend_from_slice(&item.format.to_le_bytes());
        }
        drop(guard);
        if write_blob(out, out_data, out_len) {
            0
        } else {
            -1
        }
    })
}

/// Append an item to the store.
///
/// # Safety
///
/// `handle` valid; `plugin_name`/`path` readable for their lengths.
#[no_mangle]
pub unsafe extern "C" fn m_webkit_store_add(
    handle: *mut c_void,
    plugin_name: *const u8,
    plugin_name_len: usize,
    path: *const u8,
    path_len: usize,
    format: i32,
) -> i32 {
    guard_default(-1, || {
        if handle.is_null() {
            return -1;
        }
        let Ok(plugin_name) = (unsafe { raw_to_vec(plugin_name, plugin_name_len) }) else {
            return -1;
        };
        let Ok(path) = (unsafe { raw_to_vec(path, path_len) }) else {
            return -1;
        };
        // SAFETY: handle was returned by m_webkit_store_create.
        let store = unsafe { &*(handle as *const StoreHandle) };
        let mut guard = store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.items.push(Item {
            plugin_name,
            path,
            format,
        });
        0
    })
}

/// Remove the first matching item. Returns `1` when removed, `0` otherwise.
///
/// # Safety
///
/// `handle` valid; `plugin_name`/`path` readable for their lengths.
#[no_mangle]
pub unsafe extern "C" fn m_webkit_store_remove(
    handle: *mut c_void,
    plugin_name: *const u8,
    plugin_name_len: usize,
    path: *const u8,
    path_len: usize,
    format: i32,
) -> u8 {
    guard_default(0, || {
        if handle.is_null() {
            return 0;
        }
        let Ok(plugin_name) = (unsafe { raw_to_vec(plugin_name, plugin_name_len) }) else {
            return 0;
        };
        let Ok(path) = (unsafe { raw_to_vec(path, path_len) }) else {
            return 0;
        };
        // SAFETY: handle was returned by m_webkit_store_create.
        let store = unsafe { &*(handle as *const StoreHandle) };
        let mut guard = store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if let Some(index) = guard.items.iter().position(|item| {
            item.plugin_name.as_slice() == plugin_name.as_slice()
                && item.path.as_slice() == path.as_slice()
                && item.format == format
        }) {
            guard.items.remove(index);
            1
        } else {
            0
        }
    })
}

/// Remove all items.
///
/// # Safety
///
/// `handle` must be a valid store handle.
#[no_mangle]
pub unsafe extern "C" fn m_webkit_store_clear(handle: *mut c_void) {
    guard_default((), || {
        if handle.is_null() {
            return;
        }
        // SAFETY: handle was returned by m_webkit_store_create.
        let store = unsafe { &*(handle as *const StoreHandle) };
        store
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .items
            .clear();
    })
}

/// Destroy a store handle.
///
/// # Safety
///
/// `handle` must be null or an unfreed pointer from m_webkit_store_create.
#[no_mangle]
pub unsafe extern "C" fn m_webkit_store_destroy(handle: *mut c_void) {
    guard_default((), || {
        if handle.is_null() {
            return;
        }
        // SAFETY: handle was created by Box::into_raw in create.
        drop(unsafe { Box::from_raw(handle as *mut StoreHandle) });
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_get_remove_and_clear_match_store_semantics() {
        let handle = m_webkit_store_create();
        assert!(!handle.is_null());
        let add = |name: &str, path: &str, format: i32| unsafe {
            m_webkit_store_add(
                handle,
                name.as_ptr(),
                name.len(),
                path.as_ptr(),
                path.len(),
                format,
            )
        };
        assert_eq!(add("p", "/a.js", 0), 0);
        assert_eq!(add("p", "/a.js", 0), 0);
        assert_eq!(add("p", "/b.js", 1), 0);

        let mut data: *mut u8 = core::ptr::null_mut();
        let mut len = 0usize;
        assert_eq!(
            unsafe { m_webkit_store_get(handle, &mut data, &mut len) },
            0
        );
        let blob = unsafe { core::slice::from_raw_parts(data, len) }.to_vec();
        unsafe { m_ffi::free_bytes(data, len) };
        assert_eq!(&blob[..4], &3u32.to_le_bytes());

        let removed =
            unsafe { m_webkit_store_remove(handle, b"p".as_ptr(), 1, b"/a.js".as_ptr(), 5, 0) };
        assert_eq!(removed, 1);
        let removed_again =
            unsafe { m_webkit_store_remove(handle, b"p".as_ptr(), 1, b"/a.js".as_ptr(), 5, 0) };
        assert_eq!(removed_again, 1);
        let removed_b =
            unsafe { m_webkit_store_remove(handle, b"p".as_ptr(), 1, b"/b.js".as_ptr(), 5, 1) };
        assert_eq!(removed_b, 1);
        let missing =
            unsafe { m_webkit_store_remove(handle, b"p".as_ptr(), 1, b"/b.js".as_ptr(), 5, 1) };
        assert_eq!(missing, 0);

        unsafe { m_webkit_store_clear(handle) };
        let mut data2: *mut u8 = core::ptr::null_mut();
        let mut len2 = 0usize;
        assert_eq!(
            unsafe { m_webkit_store_get(handle, &mut data2, &mut len2) },
            0
        );
        assert_eq!(len2, 4);
        unsafe { m_ffi::free_bytes(data2, len2) };
        unsafe { m_webkit_store_destroy(handle) };
    }
}
