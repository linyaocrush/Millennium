//! Rust implementation of `mep::patch_stream_recorder`.

use crate::listener::{MepListenerReleaseFn, MepListenerRetainFn};
use crate::{guard_default, put_bytes, raw_to_slice, raw_to_vec, write_blob};
use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

const RING_SIZE: usize = 512;

/// Patch stream event passed across the C ABI.
#[repr(C)]
pub struct MepPatchEvent {
    pub event_type: *const u8,
    pub event_type_len: usize,
    pub plugin_name: *const u8,
    pub plugin_name_len: usize,
    pub other_plugin: *const u8,
    pub other_plugin_len: usize,
    pub filename: *const u8,
    pub filename_len: usize,
    pub detail: *const u8,
    pub detail_len: usize,
    pub find_pattern: *const u8,
    pub find_pattern_len: usize,
    pub transform_patterns: *const u8,
    pub transform_patterns_len: usize,
    pub before_text: *const u8,
    pub before_text_len: usize,
    pub after_text: *const u8,
    pub after_text_len: usize,
    pub timestamp_ms: u64,
}

/// Listener callback invoked for matching patch events.
pub type MepPatchRecorderInvokeFn =
    unsafe extern "C" fn(userdata: *mut c_void, event: *const MepPatchEvent);

#[derive(Clone)]
struct PatchEvent {
    event_type: Vec<u8>,
    plugin_name: Vec<u8>,
    other_plugin: Vec<u8>,
    filename: Vec<u8>,
    detail: Vec<u8>,
    find_pattern: Vec<u8>,
    transform_patterns: Vec<u8>,
    before_text: Vec<u8>,
    after_text: Vec<u8>,
    timestamp_ms: u64,
}

impl PatchEvent {
    fn as_ffi(&self) -> MepPatchEvent {
        MepPatchEvent {
            event_type: self.event_type.as_ptr(),
            event_type_len: self.event_type.len(),
            plugin_name: self.plugin_name.as_ptr(),
            plugin_name_len: self.plugin_name.len(),
            other_plugin: self.other_plugin.as_ptr(),
            other_plugin_len: self.other_plugin.len(),
            filename: self.filename.as_ptr(),
            filename_len: self.filename.len(),
            detail: self.detail.as_ptr(),
            detail_len: self.detail.len(),
            find_pattern: self.find_pattern.as_ptr(),
            find_pattern_len: self.find_pattern.len(),
            transform_patterns: self.transform_patterns.as_ptr(),
            transform_patterns_len: self.transform_patterns.len(),
            before_text: self.before_text.as_ptr(),
            before_text_len: self.before_text.len(),
            after_text: self.after_text.as_ptr(),
            after_text_len: self.after_text.len(),
            timestamp_ms: self.timestamp_ms,
        }
    }

    fn encode(&self, out: &mut Vec<u8>) {
        put_bytes(out, &self.event_type);
        put_bytes(out, &self.plugin_name);
        put_bytes(out, &self.other_plugin);
        put_bytes(out, &self.filename);
        put_bytes(out, &self.detail);
        put_bytes(out, &self.find_pattern);
        put_bytes(out, &self.transform_patterns);
        put_bytes(out, &self.before_text);
        put_bytes(out, &self.after_text);
        out.extend_from_slice(&self.timestamp_ms.to_le_bytes());
    }
}

#[derive(Clone, Copy)]
struct Holder {
    invoke: MepPatchRecorderInvokeFn,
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

struct PatchRecorder {
    ring: Vec<Arc<PatchEvent>>,
    write_pos: usize,
    listeners: HashMap<i32, (Vec<u8>, Holder)>,
    next_id: i32,
}

static RECORDER: OnceLock<Mutex<PatchRecorder>> = OnceLock::new();

fn state() -> &'static Mutex<PatchRecorder> {
    RECORDER.get_or_init(|| {
        Mutex::new(PatchRecorder {
            ring: Vec::new(),
            write_pos: 0,
            listeners: HashMap::new(),
            next_id: 0,
        })
    })
}

unsafe fn event_from_ffi(event: *const MepPatchEvent) -> Result<PatchEvent, ()> {
    if event.is_null() {
        return Err(());
    }
    // SAFETY: caller passes a valid borrowed struct for the call duration.
    let event = unsafe { &*event };
    Ok(PatchEvent {
        event_type: unsafe { raw_to_vec(event.event_type, event.event_type_len) }?,
        plugin_name: unsafe { raw_to_vec(event.plugin_name, event.plugin_name_len) }?,
        other_plugin: unsafe { raw_to_vec(event.other_plugin, event.other_plugin_len) }?,
        filename: unsafe { raw_to_vec(event.filename, event.filename_len) }?,
        detail: unsafe { raw_to_vec(event.detail, event.detail_len) }?,
        find_pattern: unsafe { raw_to_vec(event.find_pattern, event.find_pattern_len) }?,
        transform_patterns: unsafe {
            raw_to_vec(event.transform_patterns, event.transform_patterns_len)
        }?,
        before_text: unsafe { raw_to_vec(event.before_text, event.before_text_len) }?,
        after_text: unsafe { raw_to_vec(event.after_text, event.after_text_len) }?,
        timestamp_ms: event.timestamp_ms,
    })
}

fn is_global_event(kind: &[u8]) -> bool {
    kind == b"url_seen" || kind == b"syntax_error"
}

fn listener_matches(holder_plugin: &[u8], event: &PatchEvent) -> bool {
    if is_global_event(&event.event_type) {
        true
    } else if event.event_type == b"conflict" {
        holder_plugin == event.plugin_name.as_slice()
            || holder_plugin == event.other_plugin.as_slice()
    } else {
        holder_plugin == event.plugin_name.as_slice()
    }
}

fn entry_matches(plugin: &[u8], event: &PatchEvent) -> bool {
    if is_global_event(&event.event_type) {
        true
    } else if event.event_type == b"conflict" {
        event.plugin_name.as_slice() == plugin || event.other_plugin.as_slice() == plugin
    } else {
        event.plugin_name.as_slice() == plugin
    }
}

/// Record a patch event, update the ring and notify matching listeners.
///
/// # Safety
///
/// `event` must point to a readable struct whose fields are valid for the call.
#[no_mangle]
pub unsafe extern "C" fn m_mep_patch_recorder_notify(event: *const MepPatchEvent) -> i32 {
    guard_default(-1, || {
        let Ok(event) = (unsafe { event_from_ffi(event) }).map(Arc::new) else {
            return -1;
        };
        let mut targets = Vec::new();
        {
            let mut guard = state()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if guard.ring.len() < RING_SIZE {
                guard.ring.push(event.clone());
            } else {
                let pos = guard.write_pos % RING_SIZE;
                guard.ring[pos] = event.clone();
            }
            guard.write_pos = guard.write_pos.wrapping_add(1);
            for (plugin, holder) in guard.listeners.values() {
                if listener_matches(plugin, &event) {
                    unsafe { holder.retain() };
                    targets.push(*holder);
                }
            }
        }
        let ffi_event = event.as_ffi();
        for holder in targets {
            unsafe { (holder.invoke)(holder.userdata, &ffi_event) };
            unsafe { holder.release() };
        }
        0
    })
}

/// Copy matching recent events into a binary blob (`u32 count`, repeated
/// `event` with 9 length-prefixed byte strings and u64 timestamp_ms).
///
/// # Safety
///
/// Output pointers must be null or valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_patch_recorder_get_recent(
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
        let count = core::cmp::min(max, total);
        let start = if total < RING_SIZE {
            0
        } else {
            guard.write_pos % RING_SIZE
        };
        let mut selected = Vec::new();
        for i in 0..total {
            if selected.len() >= count {
                break;
            }
            let event = &guard.ring[(start + i) % total];
            if entry_matches(plugin, event) {
                selected.push(event.clone());
            }
        }
        drop(guard);
        let mut out = Vec::new();
        out.extend_from_slice(&(selected.len() as u32).to_le_bytes());
        for event in &selected {
            event.encode(&mut out);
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
/// `plugin` must be readable; callbacks/userdata must remain valid until the
/// listener is removed or released.
#[no_mangle]
pub unsafe extern "C" fn m_mep_patch_recorder_add_listener(
    plugin: *const u8,
    plugin_len: usize,
    invoke: MepPatchRecorderInvokeFn,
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
pub unsafe extern "C" fn m_mep_patch_recorder_remove_listener(id: i32) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::m_mep_rs_free;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Mutex;

    struct TestHolder {
        refs: AtomicUsize,
        events: Mutex<Vec<(String, String)>>,
    }

    unsafe extern "C" fn holder_retain(userdata: *mut c_void) {
        // SAFETY: userdata is a live TestHolder.
        let holder = unsafe { &*(userdata as *const TestHolder) };
        holder.refs.fetch_add(1, Ordering::Relaxed);
    }

    unsafe extern "C" fn holder_release(userdata: *mut c_void) {
        // SAFETY: userdata is a live TestHolder.
        let holder = unsafe { &*(userdata as *const TestHolder) };
        if holder.refs.fetch_sub(1, Ordering::AcqRel) == 1 {
            // SAFETY: last reference; box was allocated with Box::into_raw.
            drop(unsafe { Box::from_raw(userdata as *mut TestHolder) });
        }
    }

    unsafe extern "C" fn capture(userdata: *mut c_void, event: *const MepPatchEvent) {
        // SAFETY: userdata is a live TestHolder and event is valid for the call.
        let holder = unsafe { &*(userdata as *const TestHolder) };
        let event = unsafe { &*event };
        let kind_bytes =
            unsafe { raw_to_vec(event.event_type, event.event_type_len) }.unwrap_or_default();
        let kind = String::from_utf8_lossy(&kind_bytes).into_owned();
        let plugin_bytes =
            unsafe { raw_to_vec(event.plugin_name, event.plugin_name_len) }.unwrap_or_default();
        let plugin = String::from_utf8_lossy(&plugin_bytes).into_owned();
        holder.events.lock().unwrap().push((kind, plugin));
    }

    fn make_event(kind: &str, plugin: &str, other: &str) -> MepPatchEvent {
        let mut event = MepPatchEvent {
            event_type: core::ptr::null(),
            event_type_len: 0,
            plugin_name: plugin.as_ptr(),
            plugin_name_len: plugin.len(),
            other_plugin: other.as_ptr(),
            other_plugin_len: other.len(),
            filename: core::ptr::null(),
            filename_len: 0,
            detail: core::ptr::null(),
            detail_len: 0,
            find_pattern: core::ptr::null(),
            find_pattern_len: 0,
            transform_patterns: core::ptr::null(),
            transform_patterns_len: 0,
            before_text: core::ptr::null(),
            before_text_len: 0,
            after_text: core::ptr::null(),
            after_text_len: 0,
            timestamp_ms: 1,
        };
        // Caller keeps `kind` alive at least until notify returns; encode pointer
        // separately to keep the struct literal straightforward.
        event.event_type = kind.as_ptr();
        event.event_type_len = kind.len();
        event
    }

    #[test]
    fn filters_listeners_and_recent_entries() {
        let plugin = "patch_test_plugin_a";
        let other = "patch_test_plugin_b";
        let holder = Box::into_raw(Box::new(TestHolder {
            refs: AtomicUsize::new(1),
            events: Mutex::new(Vec::new()),
        }));
        let id = unsafe {
            m_mep_patch_recorder_add_listener(
                plugin.as_ptr(),
                plugin.len(),
                capture,
                holder_retain,
                holder_release,
                holder as *mut c_void,
            )
        };
        assert!(id > 0);

        let url_event = make_event("url_seen", other, "");
        let conflict = make_event("conflict", other, plugin);
        let mine = make_event("patched", plugin, "");
        let theirs = make_event("patched", other, "");
        for event in [&url_event, &conflict, &mine, &theirs] {
            unsafe { m_mep_patch_recorder_notify(event as *const MepPatchEvent) };
        }

        // SAFETY: holder was retained by the recorder and the listener is live.
        let holder_ref = unsafe { &*(holder as *const TestHolder) };
        let received = holder_ref.events.lock().unwrap().clone();
        assert_eq!(
            received,
            vec![
                ("url_seen".to_string(), other.to_string()),
                ("conflict".to_string(), other.to_string()),
                ("patched".to_string(), plugin.to_string()),
            ]
        );

        let mut data: *mut u8 = core::ptr::null_mut();
        let mut len = 0usize;
        assert_eq!(
            unsafe {
                m_mep_patch_recorder_get_recent(
                    plugin.as_ptr(),
                    plugin.len(),
                    100,
                    &mut data,
                    &mut len,
                )
            },
            0
        );
        assert!(!data.is_null());
        // count prefix + at least the three matching events were encoded.
        let count = u32::from_le_bytes(
            unsafe { core::slice::from_raw_parts(data, 4) }
                .try_into()
                .unwrap(),
        );
        assert!(count >= 3);
        unsafe { m_mep_rs_free(data.cast(), len) };

        assert_eq!(
            unsafe {
                m_mep_patch_recorder_get_recent(
                    plugin.as_ptr(),
                    plugin.len(),
                    0,
                    &mut data,
                    &mut len,
                )
            },
            0
        );
        assert_eq!(len, 4);
        assert_eq!(
            unsafe { core::slice::from_raw_parts(data, len) },
            &[0, 0, 0, 0]
        );
        unsafe { m_mep_rs_free(data.cast(), len) };

        unsafe { m_mep_patch_recorder_remove_listener(id) };
    }
}
