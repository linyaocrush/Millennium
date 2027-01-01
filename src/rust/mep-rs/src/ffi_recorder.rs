//! Rust implementation of `mep::ffi_recorder`.

use crate::listener::{MepListenerReleaseFn, MepListenerRetainFn};
use crate::{guard_default, put_bytes, raw_to_slice, raw_to_vec, write_blob};
use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

const RING_SIZE: usize = 512;

/// FFI call record passed to listeners or as input to `record`.
#[repr(C)]
pub struct MepFfiCallEntry {
    pub plugin: *const u8,
    pub plugin_len: usize,
    pub method: *const u8,
    pub method_len: usize,
    pub direction: *const u8,
    pub direction_len: usize,
    pub args: *const u8,
    pub args_len: usize,
    pub result: *const u8,
    pub result_len: usize,
    pub duration_ms: f64,
    pub timestamp_ns: u64,
    pub caller: *const u8,
    pub caller_len: usize,
}

/// Listener callback invoked for matching records.
pub type MepFfiRecorderInvokeFn =
    unsafe extern "C" fn(userdata: *mut c_void, entry: *const MepFfiCallEntry);

#[derive(Clone)]
struct Entry {
    plugin: Vec<u8>,
    method: Vec<u8>,
    direction: Vec<u8>,
    args: Vec<u8>,
    result: Vec<u8>,
    duration_ms: f64,
    timestamp_ns: u64,
    caller: Vec<u8>,
}

impl Entry {
    fn as_ffi(&self) -> MepFfiCallEntry {
        MepFfiCallEntry {
            plugin: self.plugin.as_ptr(),
            plugin_len: self.plugin.len(),
            method: self.method.as_ptr(),
            method_len: self.method.len(),
            direction: self.direction.as_ptr(),
            direction_len: self.direction.len(),
            args: self.args.as_ptr(),
            args_len: self.args.len(),
            result: self.result.as_ptr(),
            result_len: self.result.len(),
            duration_ms: self.duration_ms,
            timestamp_ns: self.timestamp_ns,
            caller: self.caller.as_ptr(),
            caller_len: self.caller.len(),
        }
    }

    fn encode(&self, out: &mut Vec<u8>) {
        put_bytes(out, &self.plugin);
        put_bytes(out, &self.method);
        put_bytes(out, &self.direction);
        put_bytes(out, &self.args);
        put_bytes(out, &self.result);
        out.extend_from_slice(&self.duration_ms.to_le_bytes());
        out.extend_from_slice(&self.timestamp_ns.to_le_bytes());
        put_bytes(out, &self.caller);
    }
}

#[derive(Clone, Copy)]
struct Holder {
    invoke: MepFfiRecorderInvokeFn,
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

struct FfiRecorder {
    ring: Vec<Arc<Entry>>,
    write_pos: usize,
    listeners: HashMap<i32, (Vec<u8>, Holder)>,
    next_id: i32,
}

static RECORDER: OnceLock<Mutex<FfiRecorder>> = OnceLock::new();

fn state() -> &'static Mutex<FfiRecorder> {
    RECORDER.get_or_init(|| {
        Mutex::new(FfiRecorder {
            ring: Vec::new(),
            write_pos: 0,
            listeners: HashMap::new(),
            next_id: 0,
        })
    })
}

unsafe fn entry_from_ffi(entry: *const MepFfiCallEntry) -> Result<Entry, ()> {
    if entry.is_null() {
        return Err(());
    }
    // SAFETY: caller passes a valid borrowed struct for the call duration.
    let entry = unsafe { &*entry };
    Ok(Entry {
        plugin: unsafe { raw_to_vec(entry.plugin, entry.plugin_len) }?,
        method: unsafe { raw_to_vec(entry.method, entry.method_len) }?,
        direction: unsafe { raw_to_vec(entry.direction, entry.direction_len) }?,
        args: unsafe { raw_to_vec(entry.args, entry.args_len) }?,
        result: unsafe { raw_to_vec(entry.result, entry.result_len) }?,
        duration_ms: entry.duration_ms,
        timestamp_ns: entry.timestamp_ns,
        caller: unsafe { raw_to_vec(entry.caller, entry.caller_len) }?,
    })
}

/// Record one FFI call and notify matching listeners before updating the ring.
///
/// # Safety
///
/// `entry` must point to a readable struct whose string pointers are valid for
/// the duration of the call.
#[no_mangle]
pub unsafe extern "C" fn m_mep_ffi_recorder_record(entry: *const MepFfiCallEntry) -> i32 {
    guard_default(-1, || {
        let Ok(entry) = (unsafe { entry_from_ffi(entry) }).map(Arc::new) else {
            return -1;
        };

        let mut targets = Vec::new();
        {
            let guard = state()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            for (plugin, holder) in guard.listeners.values() {
                if plugin.as_slice() == entry.plugin.as_slice() {
                    // Hold a retained reference so removal cannot free the callback.
                    unsafe { holder.retain() };
                    targets.push(*holder);
                }
            }
        }
        let ffi_entry = entry.as_ffi();
        for holder in targets {
            unsafe { (holder.invoke)(holder.userdata, &ffi_entry) };
            unsafe { holder.release() };
        }

        let mut guard = state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if guard.ring.len() < RING_SIZE {
            guard.ring.push(entry);
        } else {
            let pos = guard.write_pos % RING_SIZE;
            guard.ring[pos] = entry;
        }
        guard.write_pos = guard.write_pos.wrapping_add(1);
        0
    })
}

/// Return whether any listener is registered for `plugin`.
///
/// # Safety
///
/// `plugin` must point to `plugin_len` readable bytes (may be null when 0).
#[no_mangle]
pub unsafe extern "C" fn m_mep_ffi_recorder_has_listener_for(
    plugin: *const u8,
    plugin_len: usize,
) -> u8 {
    guard_default(0, || {
        let Ok(plugin) = (unsafe { raw_to_slice(plugin, plugin_len) }) else {
            return 0;
        };
        let guard = state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let found = guard
            .listeners
            .values()
            .any(|(name, _)| name.as_slice() == plugin);
        u8::from(found)
    })
}

/// Copy matching entries (oldest first) into a binary blob:
/// `u32 count`, repeated `entry` (7 length-prefixed byte strings, f64
/// duration, u64 timestamp_ns). Free with `m_mep_rs_free`.
///
/// # Safety
///
/// Output pointers must be null or valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_ffi_recorder_get_recent(
    plugin: *const u8,
    plugin_len: usize,
    max: usize,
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
        let Ok(plugin) = (unsafe { raw_to_slice(plugin, plugin_len) }) else {
            return -1;
        };
        let guard = state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let total = guard.ring.len();
        let start = if guard.write_pos > 0 {
            guard.write_pos - 1
        } else {
            0
        };
        let mut entries = Vec::new();
        for i in 0..total {
            if entries.len() >= max {
                break;
            }
            let idx = if total < RING_SIZE {
                total - 1 - i
            } else {
                start.wrapping_sub(i).wrapping_add(RING_SIZE) % RING_SIZE
            };
            let entry = &guard.ring[idx];
            if entry.plugin.as_slice() == plugin {
                entries.push(entry.clone());
            }
        }
        drop(guard);
        entries.reverse();
        let mut out = Vec::new();
        out.extend_from_slice(&(entries.len() as u32).to_le_bytes());
        for entry in &entries {
            entry.encode(&mut out);
        }
        if !write_blob(out, out_data, out_len) {
            return -1;
        }
        0
    })
}

/// Register a listener for `plugin`. Ownership of one holder reference is
/// transferred to the recorder; returns the listener id (or `-1` on failure).
///
/// # Safety
///
/// `plugin` must be readable; callbacks/userdata must stay valid until the
/// listener is removed or released.
#[no_mangle]
pub unsafe extern "C" fn m_mep_ffi_recorder_add_listener(
    plugin: *const u8,
    plugin_len: usize,
    invoke: MepFfiRecorderInvokeFn,
    retain: MepListenerRetainFn,
    release: MepListenerReleaseFn,
    userdata: *mut c_void,
) -> i32 {
    guard_default(-1, || {
        let Ok(plugin) = (unsafe { raw_to_vec(plugin, plugin_len) }) else {
            return -1;
        };
        let mut guard = state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.next_id = guard.next_id.wrapping_add(1);
        let id = guard.next_id;
        guard.listeners.insert(
            id,
            (
                plugin,
                Holder {
                    invoke,
                    retain,
                    release,
                    userdata,
                },
            ),
        );
        id
    })
}

/// Remove a listener, releasing its holder reference.
///
/// # Safety
///
/// `id` must be an id returned by `add_listener`.
#[no_mangle]
pub unsafe extern "C" fn m_mep_ffi_recorder_remove_listener(id: i32) {
    guard_default((), || {
        let removed = {
            let mut guard = state()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.listeners.remove(&id)
        };
        if let Some((_, holder)) = removed {
            unsafe { holder.release() };
        }
    })
}
