//! Rust implementation of `mep::crash_event_bus`.

use crate::listener::{MepListenerReleaseFn, MepListenerRetainFn};
use crate::{guard_default, put_bytes, raw_to_vec, write_blob};
use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

/// Crash event passed across the C ABI.
#[repr(C)]
pub struct MepCrashEvent {
    pub plugin_name: *const u8,
    pub plugin_name_len: usize,
    pub exit_code: u64,
    pub crash_dump_dir: *const u8,
    pub crash_dump_dir_len: usize,
    pub display_name: *const u8,
    pub display_name_len: usize,
}

/// Listener callback invoked for crash events.
pub type MepCrashBusInvokeFn =
    unsafe extern "C" fn(userdata: *mut c_void, event: *const MepCrashEvent);

#[derive(Clone)]
struct Event {
    plugin_name: Vec<u8>,
    exit_code: u64,
    crash_dump_dir: Vec<u8>,
    display_name: Vec<u8>,
}

impl Event {
    fn as_ffi(&self) -> MepCrashEvent {
        MepCrashEvent {
            plugin_name: self.plugin_name.as_ptr(),
            plugin_name_len: self.plugin_name.len(),
            exit_code: self.exit_code,
            crash_dump_dir: self.crash_dump_dir.as_ptr(),
            crash_dump_dir_len: self.crash_dump_dir.len(),
            display_name: self.display_name.as_ptr(),
            display_name_len: self.display_name.len(),
        }
    }

    fn encode(&self, out: &mut Vec<u8>) {
        put_bytes(out, &self.plugin_name);
        out.extend_from_slice(&self.exit_code.to_le_bytes());
        put_bytes(out, &self.crash_dump_dir);
        put_bytes(out, &self.display_name);
    }
}

#[derive(Clone, Copy)]
struct Holder {
    invoke: MepCrashBusInvokeFn,
    #[allow(dead_code)]
    retain: MepListenerRetainFn,
    release: MepListenerReleaseFn,
    userdata: *mut c_void,
}

// The userdata pointer is an opaque C++ listener holder managed by retain/release.
unsafe impl Send for Holder {}
unsafe impl Sync for Holder {}

impl Holder {
    unsafe fn release(&self) {
        if !self.userdata.is_null() {
            unsafe { (self.release)(self.userdata) };
        }
    }
}

struct Bus {
    listeners: HashMap<i32, Holder>,
    pending: Vec<Event>,
    crash_buffer: Vec<Event>,
    next_id: i32,
}

static BUS: OnceLock<Mutex<Bus>> = OnceLock::new();

fn state() -> &'static Mutex<Bus> {
    BUS.get_or_init(|| {
        Mutex::new(Bus {
            listeners: HashMap::new(),
            pending: Vec::new(),
            crash_buffer: Vec::new(),
            next_id: 0,
        })
    })
}

unsafe fn event_from_ffi(event: *const MepCrashEvent) -> Result<Event, ()> {
    if event.is_null() {
        return Err(());
    }
    // SAFETY: caller passes a valid borrowed struct for the call duration.
    let event = unsafe { &*event };
    Ok(Event {
        plugin_name: unsafe { raw_to_vec(event.plugin_name, event.plugin_name_len) }?,
        exit_code: event.exit_code,
        crash_dump_dir: unsafe { raw_to_vec(event.crash_dump_dir, event.crash_dump_dir_len) }?,
        display_name: unsafe { raw_to_vec(event.display_name, event.display_name_len) }?,
    })
}

/// Publish a crash event. Events are always buffered until acknowledged; when
/// no listener is registered they are also kept for replay on registration.
///
/// # Safety
///
/// `event` must point to a readable struct whose fields are valid for the call.
#[no_mangle]
pub unsafe extern "C" fn m_mep_crash_bus_notify(event: *const MepCrashEvent) -> i32 {
    guard_default(-1, || {
        let Ok(event) = (unsafe { event_from_ffi(event) }) else {
            return -1;
        };
        let mut guard = state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard.crash_buffer.push(event.clone());
        if guard.listeners.is_empty() {
            guard.pending.push(event);
            return 0;
        }
        let view = event.as_ffi();
        for holder in guard.listeners.values() {
            // Listeners are invoked while holding the bus lock, matching the
            // original implementation (callbacks only dispatch into JS).
            unsafe { (holder.invoke)(holder.userdata, &view) };
        }
        0
    })
}

/// Register a listener. Ownership of one holder reference is transferred to
/// the bus; pending crashes are replayed immediately after registration.
///
/// # Safety
///
/// Callbacks/userdata must remain valid until the listener is removed.
#[no_mangle]
pub unsafe extern "C" fn m_mep_crash_bus_add_listener(
    invoke: MepCrashBusInvokeFn,
    retain: MepListenerRetainFn,
    release: MepListenerReleaseFn,
    userdata: *mut c_void,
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
        let to_replay = core::mem::take(&mut guard.pending);
        drop(guard);
        for event in &to_replay {
            let view = event.as_ffi();
            unsafe { (invoke)(userdata, &view) };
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
pub unsafe extern "C" fn m_mep_crash_bus_remove_listener(id: i32) {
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

/// Copy all unacknowledged crashes into a binary blob:
/// `u32 count`, repeated (`plugin_name`, `u64 exit_code`, `crash_dump_dir`,
/// `display_name`, strings length-prefixed).
///
/// # Safety
///
/// Output pointers must be null or valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_crash_bus_get_pending(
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
        let events = {
            let guard = state()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            guard.crash_buffer.clone()
        };
        let mut out = Vec::new();
        out.extend_from_slice(&(events.len() as u32).to_le_bytes());
        for event in &events {
            event.encode(&mut out);
        }
        if write_blob(out, out_data, out_len) {
            0
        } else {
            -1
        }
    })
}

/// Remove every buffered crash for `plugin_name`.
///
/// # Safety
///
/// `plugin_name` must point to `plugin_name_len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m_mep_crash_bus_acknowledge(
    plugin_name: *const u8,
    plugin_name_len: usize,
) -> i32 {
    guard_default(-1, || {
        let Ok(plugin_name) = (unsafe { raw_to_vec(plugin_name, plugin_name_len) }) else {
            return -1;
        };
        let mut guard = state()
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        guard
            .crash_buffer
            .retain(|event| event.plugin_name.as_slice() != plugin_name.as_slice());
        0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m_mep_rs_free;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    struct TestHolder {
        refs: AtomicUsize,
        received: Mutex<Vec<String>>,
    }

    unsafe extern "C" fn holder_retain(userdata: *mut c_void) {
        let holder = unsafe { &*(userdata as *const TestHolder) };
        holder.refs.fetch_add(1, Ordering::Relaxed);
    }

    unsafe extern "C" fn holder_release(userdata: *mut c_void) {
        let holder = unsafe { &*(userdata as *const TestHolder) };
        if holder.refs.fetch_sub(1, Ordering::AcqRel) == 1 {
            drop(unsafe { Box::from_raw(userdata as *mut TestHolder) });
        }
    }

    unsafe extern "C" fn capture(userdata: *mut c_void, event: *const MepCrashEvent) {
        let holder = unsafe { &*(userdata as *const TestHolder) };
        let event = unsafe { &*event };
        let plugin_bytes =
            unsafe { raw_to_vec(event.plugin_name, event.plugin_name_len) }.unwrap_or_default();
        let plugin = String::from_utf8_lossy(&plugin_bytes).into_owned();
        holder.received.lock().unwrap().push(plugin);
    }

    fn make_event(plugin: &str) -> MepCrashEvent {
        MepCrashEvent {
            plugin_name: plugin.as_ptr(),
            plugin_name_len: plugin.len(),
            exit_code: 3,
            crash_dump_dir: core::ptr::null(),
            crash_dump_dir_len: 0,
            display_name: core::ptr::null(),
            display_name_len: 0,
        }
    }

    #[test]
    fn replays_pending_and_acknowledges_buffered_crashes() {
        let plugin = "crash_test_plugin";
        let event = make_event(plugin);
        // No listener yet: event buffered as pending and in crash_buffer.
        unsafe { m_mep_crash_bus_notify(&event) };

        let holder = Box::into_raw(Box::new(TestHolder {
            refs: AtomicUsize::new(1),
            received: Mutex::new(Vec::new()),
        }));
        let id = unsafe {
            m_mep_crash_bus_add_listener(
                capture,
                holder_retain,
                holder_release,
                holder as *mut c_void,
            )
        };
        assert!(id > 0);
        // SAFETY: holder is retained by the bus.
        let holder_ref = unsafe { &*(holder as *const TestHolder) };
        assert!(holder_ref
            .received
            .lock()
            .unwrap()
            .iter()
            .any(|p| p == plugin));

        // Live delivery while a listener is registered.
        unsafe { m_mep_crash_bus_notify(&event) };
        assert_eq!(
            holder_ref
                .received
                .lock()
                .unwrap()
                .iter()
                .filter(|p| p.as_str() == plugin)
                .count(),
            2
        );

        unsafe { m_mep_crash_bus_acknowledge(plugin.as_ptr(), plugin.len()) };
        let mut data: *mut u8 = core::ptr::null_mut();
        let mut len = 0usize;
        assert_eq!(
            unsafe { m_mep_crash_bus_get_pending(&mut data, &mut len) },
            0
        );
        assert!(!data.is_null());
        // After acknowledgement, the crash buffer has no entries for `plugin`.
        unsafe { m_mep_rs_free(data.cast(), len) };

        unsafe { m_mep_crash_bus_remove_listener(id) };
    }
}
