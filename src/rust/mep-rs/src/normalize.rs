//! Rust implementation of `mep::log_normalize` helpers.

use crate::patch_stream_recorder::MepPatchEvent;
use crate::{guard_default, raw_to_vec, write_blob};
use serde_json::{Map, Value};

fn bytes_to_string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn write_json(value: &Value, out_data: *mut *mut u8, out_len: *mut usize) -> i32 {
    match serde_json::to_vec(value) {
        Ok(bytes) => {
            if write_blob(bytes, out_data, out_len) {
                0
            } else {
                -1
            }
        }
        Err(_) => -1,
    }
}

fn init_outputs(out_data: *mut *mut u8, out_len: *mut usize) {
    if !out_data.is_null() {
        unsafe { *out_data = core::ptr::null_mut() };
    }
    if !out_len.is_null() {
        unsafe { *out_len = 0 };
    }
}

/// Normalize a backend log entry into a compact JSON object.
///
/// `level` matches `logger_base::log_level` (`0` info, `1` warn, `2` error).
///
/// # Safety
///
/// String pointers must be readable for their lengths; output pointers must be
/// null or valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_normalize_log_entry(
    level: i32,
    message: *const u8,
    message_len: usize,
    file: *const u8,
    file_len: usize,
    line: i32,
    timestamp_us: u64,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    guard_default(-1, || {
        init_outputs(out_data, out_len);
        let Ok(message) = (unsafe { raw_to_vec(message, message_len) }) else {
            return -1;
        };
        let Ok(file) = (unsafe { raw_to_vec(file, file_len) }) else {
            return -1;
        };
        let level = match level {
            1 => "warn",
            2 => "error",
            _ => "info",
        };
        let mut obj = Map::new();
        obj.insert("source".into(), Value::String("backend".into()));
        obj.insert("level".into(), Value::String(level.into()));
        obj.insert("message".into(), Value::String(bytes_to_string(&message)));
        obj.insert(
            "timestamp_us".into(),
            Value::Number(serde_json::Number::from(timestamp_us)),
        );
        if !file.is_empty() {
            obj.insert("file".into(), Value::String(bytes_to_string(&file)));
            obj.insert("line".into(), Value::Number(serde_json::Number::from(line)));
        }
        write_json(&Value::Object(obj), out_data, out_len)
    })
}

/// Normalize a CDP `Runtime.consoleAPICalled` params JSON document.
///
/// # Safety
///
/// `raw_json` must be readable for `raw_json_len`; output pointers valid.
#[no_mangle]
pub unsafe extern "C" fn m_mep_normalize_console_entry(
    raw_json: *const u8,
    raw_json_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    guard_default(-1, || {
        init_outputs(out_data, out_len);
        let Ok(raw) = (unsafe { raw_to_vec(raw_json, raw_json_len) }) else {
            return -1;
        };
        let Ok(r) = serde_json::from_slice::<Value>(&raw) else {
            return -1;
        };
        let ts = r.get("millennium_ts").and_then(Value::as_u64).unwrap_or(0);

        let mut level = "log".to_string();
        if let Some(Value::String(text)) = r.get("level") {
            level = text.clone();
        } else if let Some(Value::String(text)) = r.get("type") {
            level = text.clone();
        }

        let message = r
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();

        let mut src_file = String::new();
        let mut src_line: i32 = 0;
        if let Some(Value::String(file)) = r.get("file") {
            src_file = file.clone();
            if let Some(line) = r.get("line").and_then(Value::as_i64) {
                src_line = line as i32;
            }
        } else if let Some(stack) = r.get("stackTrace").and_then(Value::as_object) {
            if let Some(Value::Array(frames)) = stack.get("callFrames") {
                for frame in frames {
                    let Some(url) = frame.get("url").and_then(Value::as_str) else {
                        continue;
                    };
                    if url.is_empty()
                        || url.starts_with("chrome://")
                        || url.starts_with("chrome-extension://")
                    {
                        continue;
                    }
                    let mut path = url;
                    for prefix in ["file://", "https://", "http://"] {
                        if let Some(rest) = url.strip_prefix(prefix) {
                            path = rest;
                            break;
                        }
                    }
                    src_file = match path.rfind('/') {
                        Some(slash) => path[slash + 1..].to_string(),
                        None => path.to_string(),
                    };
                    if let Some(line_number) = frame.get("lineNumber").and_then(Value::as_i64) {
                        src_line = line_number as i32 + 1;
                    }
                    break;
                }
            }
        }

        let source = r
            .get("millennium_source")
            .and_then(Value::as_str)
            .unwrap_or("frontend")
            .to_string();

        let mut obj = Map::new();
        obj.insert("source".into(), Value::String(source));
        obj.insert("level".into(), Value::String(level));
        obj.insert("message".into(), Value::String(message));
        obj.insert(
            "timestamp_us".into(),
            Value::Number(serde_json::Number::from(ts)),
        );
        if !src_file.is_empty() {
            obj.insert("file".into(), Value::String(src_file));
            obj.insert(
                "line".into(),
                Value::Number(serde_json::Number::from(src_line)),
            );
        }
        write_json(&Value::Object(obj), out_data, out_len)
    })
}

/// Normalize a patch event into a compact JSON object.
///
/// # Safety
///
/// `event` must point to a readable struct with valid string views; output
/// pointers must be null or valid writable pointers.
#[no_mangle]
pub unsafe extern "C" fn m_mep_normalize_patch_entry(
    event: *const MepPatchEvent,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> i32 {
    guard_default(-1, || {
        init_outputs(out_data, out_len);
        if event.is_null() {
            return -1;
        }
        // SAFETY: caller passes a valid borrowed struct for the call duration.
        let event = unsafe { &*event };
        let Ok(event_type) = (unsafe { raw_to_vec(event.event_type, event.event_type_len) }) else {
            return -1;
        };
        let Ok(plugin_name) = (unsafe { raw_to_vec(event.plugin_name, event.plugin_name_len) })
        else {
            return -1;
        };
        let Ok(other_plugin) = (unsafe { raw_to_vec(event.other_plugin, event.other_plugin_len) })
        else {
            return -1;
        };
        let Ok(filename) = (unsafe { raw_to_vec(event.filename, event.filename_len) }) else {
            return -1;
        };
        let Ok(detail) = (unsafe { raw_to_vec(event.detail, event.detail_len) }) else {
            return -1;
        };
        let Ok(find_pattern) = (unsafe { raw_to_vec(event.find_pattern, event.find_pattern_len) })
        else {
            return -1;
        };
        let Ok(transform_patterns) =
            (unsafe { raw_to_vec(event.transform_patterns, event.transform_patterns_len) })
        else {
            return -1;
        };
        let Ok(before_text) = (unsafe { raw_to_vec(event.before_text, event.before_text_len) })
        else {
            return -1;
        };
        let Ok(after_text) = (unsafe { raw_to_vec(event.after_text, event.after_text_len) }) else {
            return -1;
        };

        let event_type = bytes_to_string(&event_type);
        let plugin_name = bytes_to_string(&plugin_name);
        let other_plugin = bytes_to_string(&other_plugin);
        let filename = bytes_to_string(&filename);
        let detail = bytes_to_string(&detail);

        let mut message = if event_type == "conflict" {
            format!("patch conflict with '{other_plugin}' on {filename}")
        } else if event_type == "syntax_error" {
            format!("regex syntax error in {filename}")
        } else if event_type == "url_seen" {
            format!("resource seen: {filename}")
        } else {
            format!("{event_type} on {filename}")
        };
        if !detail.is_empty() {
            message.push_str(": ");
            message.push_str(&detail);
        }

        let mut obj = Map::new();
        obj.insert("source".into(), Value::String("hhx64".into()));
        obj.insert("event_type".into(), Value::String(event_type));
        obj.insert("plugin".into(), Value::String(plugin_name));
        obj.insert("filename".into(), Value::String(filename));
        obj.insert("message".into(), Value::String(message));
        obj.insert("detail".into(), Value::String(detail));
        obj.insert("other_plugin".into(), Value::String(other_plugin));
        obj.insert(
            "find_pattern".into(),
            Value::String(bytes_to_string(&find_pattern)),
        );
        obj.insert(
            "transform_patterns".into(),
            Value::String(bytes_to_string(&transform_patterns)),
        );
        obj.insert(
            "before_text".into(),
            Value::String(bytes_to_string(&before_text)),
        );
        obj.insert(
            "after_text".into(),
            Value::String(bytes_to_string(&after_text)),
        );
        obj.insert(
            "timestamp_ms".into(),
            Value::Number(serde_json::Number::from(event.timestamp_ms)),
        );
        obj.insert(
            "timestamp_us".into(),
            Value::Number(serde_json::Number::from(
                event.timestamp_ms.saturating_mul(1000),
            )),
        );
        write_json(&Value::Object(obj), out_data, out_len)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_output(out: *mut u8, len: usize) -> Value {
        let bytes = unsafe { core::slice::from_raw_parts(out, len) }.to_vec();
        unsafe { m_ffi::free_bytes(out, len) };
        serde_json::from_slice(&bytes).unwrap()
    }

    #[test]
    fn normalizes_backend_and_console_entries_like_original() {
        let mut out: *mut u8 = core::ptr::null_mut();
        let mut len = 0usize;
        let status = unsafe {
            m_mep_normalize_log_entry(
                1,
                b"warn message".as_ptr(),
                12,
                b"/a.lua".as_ptr(),
                6,
                42,
                1234,
                &mut out,
                &mut len,
            )
        };
        assert_eq!(status, 0);
        let value = parse_output(out, len);
        assert_eq!(value["source"], "backend");
        assert_eq!(value["level"], "warn");
        assert_eq!(value["message"], "warn message");
        assert_eq!(value["file"], "/a.lua");
        assert_eq!(value["line"], 42);
        assert_eq!(value["timestamp_us"], 1234);

        let raw = br#"{
            "level":"error",
            "message":"boom",
            "millennium_ts":77,
            "stackTrace":{"callFrames":[
                {"url":"chrome://foo/bar.js","lineNumber":1},
                {"url":"https://example.com/assets/main.js","lineNumber":9}
            ]}
        }"#;
        let status =
            unsafe { m_mep_normalize_console_entry(raw.as_ptr(), raw.len(), &mut out, &mut len) };
        assert_eq!(status, 0);
        let value = parse_output(out, len);
        assert_eq!(value["source"], "frontend");
        assert_eq!(value["level"], "error");
        assert_eq!(value["file"], "main.js");
        assert_eq!(value["line"], 10);
        assert_eq!(value["timestamp_us"], 77);
    }
}
