//! Rust implementation of `mep::sdk_ready_event` / `mep::sdk_ready_bus`.

use crate::listener::{MepListenerReleaseFn, MepListenerRetainFn};
use crate::{guard_default, put_bytes, raw_to_vec, view_to_vec, write_blob, MepStringView};
use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// SDK readiness event passed across the C ABI.
///
/// `api_missing` points to an array of borrowed string views valid for the
/// duration of the call or callback.
#[repr(C)]
pub struct MepSdkReadyEvent {
    pub sdk_version: *const u8,
    pub sdk_version_len: usize,
    pub millennium_version: *const u8,
    pub millennium_version_len: usize,
    pub api_total: i32,
    pub api_missing: *const MepStringView,
    pub api_missing_count: usize,
}

/// Listener callback invoked for SDK readiness events.
pub type MepSdkReadyInvokeFn =
    unsafe extern "C" fn(userdata: *mut c_void, event: *const MepSdkReadyEvent);

#[derive(Clone)]
struct Event {
    sdk_version: Vec<u8>,
    millennium_version: Vec<u8>,
    api_total: i32,
    api_missing: Vec<Vec<u8>>,
}

impl Event {
    fn ffi_view<'a>(&'a self, missing_views: &'a mut Vec<MepStringView>) -> MepSdkReadyEvent {
        missing_views.clear();
        missing_views.reserve(self.api_missing.len());
        for missing in &self.api_missing {
            missing_views.push(MepStringView {
                data: missing.as_ptr(),
                len: missing.len(),
            });
        }
        MepSdkReadyEvent {
            sdk_version: self.sdk_version.as_ptr(),
            sdk_version_len: self.sdk_version.len(),
            millennium_version: self.millennium_version.as_ptr(),
            millennium_version_len: self.millennium_version.len(),
            api_total: self.api_total,
            api_missing: if missing_views.is_empty() {
                core::ptr::null()
            } else {
                missing_views.as_ptr()
            },
            api_missing_count: missing_views.len(),
        }
    }
}

#[derive(Clone, Copy)]
struct Holder {
    invoke: MepSdkReadyInvokeFn,
    retain: MepListenerRetainFn,
    release: MepListenerReleaseFn,
    userdata: *mut c_void,
}

// The userdata pointer is an opaque C++ listener holder managed by retain/release.
unsafe impl Send for Holder {}
unsafe impl Sync for Holder {}

impl Holder {
    unsafe fn retain(&self) {
        if !self.userdata.is_null() {
            unsafe { (self.retain)(self.userdata) };
        }
    }
    unsafe fn release(&self) {
        if !self.userdata.is_null() {
            unsafe { (self.release)(self.userdata) };
        }
    }
}

struct Bus {
    listeners: HashMap<i32, Holder>,
    last: Option<Event>,
    next_id: i32,
}

static BUS: OnceLock<Mutex<Bus>> = OnceLock::new();

fn state() -> &'static Mutex<Bus> {
    BUS.get_or_init(|| {
        Mutex::new(Bus {
            listeners: HashMap::new(),
            last: None,
            next_id: 0,
        })
    })
}

unsafe fn event_from_ffi(event: *const MepSdkReadyEvent) -> Result<Event, ()> {
    if event.is_null() {
        return Err(());
    }
    // SAFETY: caller passes a valid borrowed struct for the call duration.
    let event = unsafe { &*event };
    let sdk_version = unsafe { raw_to_vec(event.sdk_version, event.sdk_version_len) }?;
    let millennium_version =
        unsafe { raw_to_vec(event.millennium_version, event.millennium_version_len) }?;
    let mut api_missing = Vec::new();
    if event.api_missing_count > 0 {
        if event.api_missing.is_null() {
            return Err(());
        }
        // SAFETY: caller guarantees an array of `api_missing_count` views.
        let views =
            unsafe { core::slice::from_raw_parts(event.api_missing, event.api_missing_count) };
        api_missing.reserve(views.len());
        for view in views {
            api_missing.push(unsafe { view_to_vec(view) }?);
        }
    }
    Ok(Event {
        sdk_version,
        millennium_version,
        api_total: event.api_total,
        api_missing,
    })
}

/// Publish a readiness event to all listeners (and remember it for replay).
///
/// # Safety
///
/// `event` must point to a readable struct whose string views are valid for
/// the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn m_mep_sdk_ready_notify(event: *const MepSdkReadyEvent) -> i32 {
    guard_default(-1, || {
        let Ok(event) = (unsafe { event_from_ffi(event) }) else {
            return -1;
        };
        let mut targets = Vec::new();
        {
            let mut guard = state()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.last = Some(event.clone());
            for holder in guard.listeners.values() {
                unsafe { holder.retain() };
                targets.push(*holder);
            }
        }
        let mut missing_views = Vec::new();
        let view = event.ffi_view(&mut missing_views);
        for holder in targets {
            unsafe { (holder.invoke)(holder.userdata, &view) };
            unsafe { holder.release() };
        }
        0
    })
}

/// Register a listener. Ownership of one holder reference is transferred to
/// the bus; returns the listener id (or `-1` on failure). When `replay_last`
/// is non-zero and an event was published before, it is replayed immediately.
///
/// # Safety
///
/// Callbacks/userdata must remain valid until the listener is removed.
#[no_mangle]
pub unsafe extern "C" fn m_mep_sdk_ready_add_listener(
    invoke: MepSdkReadyInvokeFn,
    retain: MepListenerRetainFn,
    release: MepListenerReleaseFn,
    userdata: *mut c_void,
    replay_last: u8,
) -> i32 {
    guard_default(-1, || {
        let mut guard = state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.next_id = guard.next_id.wrapping_add(1);
        let id = guard.next_id;
        let holder = Holder {
            invoke,
            retain,
            release,
            userdata,
        };
        guard.listeners.insert(id, holder);
        let replay = if replay_last != 0 {
            guard.last.clone()
        } else {
            None
        };
        if let Some(event) = replay {
            unsafe { holder.retain() };
            drop(guard);
            let mut missing_views = Vec::new();
            let view = event.ffi_view(&mut missing_views);
            unsafe { (holder.invoke)(holder.userdata, &view) };
            unsafe { holder.release() };
        }
        id
    })
}

/// Remove a listener, releasing its holder reference.
///
/// # Safety
///
/// `id` must be an id returned by `add_listener`.
#[no_mangle]
pub unsafe extern "C" fn m_mep_sdk_ready_remove_listener(id: i32) {
    guard_default((), || {
        let removed = {
            let mut guard = state()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.listeners.remove(&id)
        };
        if let Some(holder) = removed {
            unsafe { holder.release() };
        }
    })
}

/// Copy the last event into a binary blob:
/// `sdk_version`, `millennium_version` (length-prefixed), `i32 api_total`,
/// `u32 api_missing_count`, repeated length-prefixed missing names.
/// Returns `1` when an event was written and `0` when none exists.
///
/// # Safety
///
/// Output pointers must be null or valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_sdk_ready_get_last(
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> u8 {
    guard_default(0, || {
        if !out_data.is_null() {
            unsafe { *out_data = core::ptr::null_mut() };
        }
        if !out_len.is_null() {
            unsafe { *out_len = 0 };
        }
        let last = {
            let guard = state()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.last.clone()
        };
        let Some(event) = last else {
            return 0;
        };
        let mut out = Vec::new();
        put_bytes(&mut out, &event.sdk_version);
        put_bytes(&mut out, &event.millennium_version);
        out.extend_from_slice(&event.api_total.to_le_bytes());
        out.extend_from_slice(&(event.api_missing.len() as u32).to_le_bytes());
        for missing in &event.api_missing {
            put_bytes(&mut out, missing);
        }
        if write_blob(out, out_data, out_len) {
            1
        } else {
            0
        }
    })
}
