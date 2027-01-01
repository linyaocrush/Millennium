//! Thread-safe method registry. C++ retains only callback invocation and JSON
//! exception adaptation; the registry owns one reference to each handler.

use crate::listener::{MepListenerReleaseFn, MepListenerRetainFn};
use crate::{guard_default, raw_to_slice};
use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::RwLock;

struct Handler {
    userdata: *mut c_void,
    retain: MepListenerRetainFn,
    release: MepListenerReleaseFn,
}

// Holders are opaque callback objects with thread-safe reference counters.
unsafe impl Send for Handler {}
unsafe impl Sync for Handler {}

impl Drop for Handler {
    fn drop(&mut self) {
        // SAFETY: the registry owns a reference obtained with retain.
        unsafe { (self.release)(self.userdata) };
    }
}

#[derive(Default)]
struct Router {
    handlers: RwLock<HashMap<Vec<u8>, Handler>>,
}

/// Create an empty method registry, or return null on allocation failure.
#[no_mangle]
pub extern "C" fn m_mep_router_create() -> *mut c_void {
    guard_default(core::ptr::null_mut(), || {
        Box::into_raw(Box::new(Router::default())).cast()
    })
}

/// Register or replace a method, retaining a registry reference to userdata.
/// Returns zero on success; the caller keeps its original reference.
///
/// # Safety
///
/// handle must be a live registry. method must be readable for method_len bytes.
/// userdata must be non-null, and retain/release must be thread-safe callbacks
/// that remain valid until every retained handler reference is released.
#[no_mangle]
pub unsafe extern "C" fn m_mep_router_set_handler(
    handle: *mut c_void,
    method: *const u8,
    method_len: usize,
    userdata: *mut c_void,
    retain: MepListenerRetainFn,
    release: MepListenerReleaseFn,
) -> i32 {
    guard_default(-1, || {
        if handle.is_null() || userdata.is_null() {
            return -1;
        }
        let Ok(method) = (unsafe { raw_to_slice(method, method_len) }) else {
            return -1;
        };
        let method = method.to_vec();
        // SAFETY: caller supplies a live registry and callback holder.
        let router = unsafe { &*handle.cast::<Router>() };
        unsafe { retain(userdata) };
        let handler = Handler {
            userdata,
            retain,
            release,
        };
        let previous = router
            .handlers
            .write()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .insert(method, handler);
        // A replaced callback may destroy arbitrary C++ captures. Release it
        // after dropping the registry lock so destructors can register methods.
        drop(previous);
        0
    })
}

/// Acquire a retained callback holder, or null when no method is registered.
/// No registry lock remains held when this function returns.
///
/// # Safety
///
/// handle must be a live registry, and method must be readable. A non-null
/// return must be released once using the holder's supplied release callback.
#[no_mangle]
pub unsafe extern "C" fn m_mep_router_acquire_handler(
    handle: *mut c_void,
    method: *const u8,
    method_len: usize,
) -> *mut c_void {
    guard_default(core::ptr::null_mut(), || {
        if handle.is_null() {
            return core::ptr::null_mut();
        }
        let Ok(method) = (unsafe { raw_to_slice(method, method_len) }) else {
            return core::ptr::null_mut();
        };
        // SAFETY: caller guarantees a live registry.
        let router = unsafe { &*handle.cast::<Router>() };
        let handlers = router
            .handlers
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let Some(handler) = handlers.get(method) else {
            return core::ptr::null_mut();
        };
        unsafe { (handler.retain)(handler.userdata) };
        handler.userdata
    })
}

/// Destroy a registry and release all its registered callback references.
///
/// # Safety
///
/// handle must be null or an unfreed registry handle. All concurrent registry
/// operations must have finished; acquired callback holders may outlive it.
#[no_mangle]
pub unsafe extern "C" fn m_mep_router_destroy(handle: *mut c_void) {
    if !handle.is_null() {
        // SAFETY: caller transfers the Box created by m_mep_router_create.
        drop(unsafe { Box::from_raw(handle.cast::<Router>()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    unsafe extern "C" fn retain(data: *mut c_void) {
        unsafe { &*data.cast::<AtomicUsize>() }.fetch_add(1, Ordering::Relaxed);
    }

    unsafe extern "C" fn release(data: *mut c_void) {
        unsafe { &*data.cast::<AtomicUsize>() }.fetch_sub(1, Ordering::Relaxed);
    }

    #[test]
    fn acquired_callbacks_survive_replacement_and_registry_destruction() {
        let first = AtomicUsize::new(1);
        let second = AtomicUsize::new(1);
        let first_ptr = (&first as *const AtomicUsize).cast_mut().cast();
        let second_ptr = (&second as *const AtomicUsize).cast_mut().cast();
        let router = m_mep_router_create();
        assert!(!router.is_null());
        unsafe {
            assert_eq!(
                m_mep_router_set_handler(router, b"m".as_ptr(), 1, first_ptr, retain, release),
                0
            );
            let acquired = m_mep_router_acquire_handler(router, b"m".as_ptr(), 1);
            assert_eq!(acquired, first_ptr);
            assert_eq!(first.load(Ordering::Relaxed), 3);
            assert_eq!(
                m_mep_router_set_handler(router, b"m".as_ptr(), 1, second_ptr, retain, release),
                0
            );
            assert_eq!(first.load(Ordering::Relaxed), 2);
            m_mep_router_destroy(router);
            assert_eq!(second.load(Ordering::Relaxed), 1);
            release(acquired);
            assert_eq!(first.load(Ordering::Relaxed), 1);
        }
    }

    #[test]
    fn empty_and_embedded_nul_method_names_remain_distinct() {
        let holder = AtomicUsize::new(1);
        let userdata = (&holder as *const AtomicUsize).cast_mut().cast();
        let router = m_mep_router_create();
        unsafe {
            assert_eq!(
                m_mep_router_set_handler(router, core::ptr::null(), 0, userdata, retain, release),
                0
            );
            assert_eq!(
                m_mep_router_set_handler(router, b"a\0b".as_ptr(), 3, userdata, retain, release),
                0
            );
            assert!(m_mep_router_acquire_handler(router, b"a".as_ptr(), 1).is_null());
            let empty = m_mep_router_acquire_handler(router, core::ptr::null(), 0);
            let binary = m_mep_router_acquire_handler(router, b"a\0b".as_ptr(), 3);
            assert_eq!(empty, userdata);
            assert_eq!(binary, userdata);
            release(empty);
            release(binary);
            m_mep_router_destroy(router);
        }
        assert_eq!(holder.load(Ordering::Relaxed), 1);
    }
}
