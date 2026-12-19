//! Small JSON wrapper around `serde_json` shared by Millennium's Rust crates.
//!
//! The crate intentionally exposes a tiny API surface so later crates (`mep-json`,
//! `lua-cjson-rs`, etc.) do not need to depend on `serde_json` directly and so
//! status codes/messages stay consistent across FFI modules.
//!
//! # Thread safety
//!
//! All functions here are pure helpers over locally owned values or files and
//! have no global state, so they are thread-safe. `serde_json::Value` is `Send`
//! and `Sync` (when built with the default `std` feature) and can be moved
//! between threads freely.
//!
//! # Error mapping
//!
//! JSON parse/serialize failures use [`m_ffi::M_ERR_INVALID_INPUT`]; filesystem
//! read/write failures use [`m_ffi::M_ERR_IO`].

use m_ffi::MError;
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

fn parse_error(err: serde_json::Error) -> MError {
    MError::invalid_input(format!("json: {err}"))
}

fn write_error(err: serde_json::Error) -> MError {
    MError::invalid_input(format!("json: {err}"))
}

/// Parse a JSON document from UTF-8 text.
pub fn parse_str(input: &str) -> Result<Value, MError> {
    serde_json::from_str(input).map_err(parse_error)
}

/// Parse a JSON document from a UTF-8 byte slice.
pub fn parse_bytes(input: &[u8]) -> Result<Value, MError> {
    serde_json::from_slice(input).map_err(parse_error)
}

/// Read and parse a JSON document from a file.
pub fn read_file(path: &Path) -> Result<Value, MError> {
    let bytes = std::fs::read(path)
        .map_err(|err| MError::io(format!("json: read {}: {err}", path.display())))?;
    parse_bytes(&bytes)
}

/// Serialize a JSON value to compact JSON text.
pub fn to_string(value: &Value) -> Result<String, MError> {
    serde_json::to_string(value).map_err(write_error)
}

/// Serialize a JSON value to pretty-printed JSON text.
pub fn to_string_pretty(value: &Value) -> Result<String, MError> {
    serde_json::to_string_pretty(value).map_err(write_error)
}

/// Serialize a JSON value to compact UTF-8 bytes.
pub fn to_vec(value: &Value) -> Result<Vec<u8>, MError> {
    serde_json::to_vec(value).map_err(write_error)
}

/// Serialize a JSON value and write it to a file.
pub fn write_file(path: &Path, value: &Value) -> Result<(), MError> {
    let bytes = to_vec(value)?;
    std::fs::write(path, bytes)
        .map_err(|err| MError::io(format!("json: write {}: {err}", path.display())))
}

/// Convert a serializable Rust value to a `serde_json::Value`.
pub fn to_value<T: Serialize>(value: &T) -> Result<Value, MError> {
    serde_json::to_value(value).map_err(write_error)
}

/// Convert a `serde_json::Value` into a deserializable Rust value.
pub fn from_value<T: DeserializeOwned>(value: Value) -> Result<T, MError> {
    serde_json::from_value(value).map_err(parse_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use m_ffi::{M_ERR_INVALID_INPUT, M_ERR_IO};
    use serde::{Deserialize, Serialize};

    #[derive(Debug, PartialEq, Serialize, Deserialize)]
    struct Sample {
        name: String,
        count: u32,
    }

    #[test]
    fn parse_and_serialize_roundtrip() {
        let value = parse_str(r#"{"name":"demo","count":7}"#).unwrap();
        assert_eq!(value["name"], "demo");
        assert_eq!(to_string(&value).unwrap(), r#"{"count":7,"name":"demo"}"#);
        assert!(to_string_pretty(&value).unwrap().contains('\n'));
        let bytes = to_vec(&value).unwrap();
        assert_eq!(parse_bytes(&bytes).unwrap(), value);
    }

    #[test]
    fn invalid_json_maps_to_invalid_input() {
        let err = parse_str("{not json").unwrap_err();
        assert_eq!(err.code(), M_ERR_INVALID_INPUT);
        assert!(err.message().contains("json:"));
    }

    #[test]
    fn typed_conversion_uses_serde_derive() {
        let sample = Sample {
            name: "x".into(),
            count: 3,
        };
        let value = to_value(&sample).unwrap();
        let decoded: Sample = from_value(value).unwrap();
        assert_eq!(decoded, sample);
    }

    #[test]
    fn file_helpers_map_io_errors() {
        let missing = std::env::temp_dir().join("millennium-m-json-definitely-missing-file.json");
        let err = read_file(&missing).unwrap_err();
        assert_eq!(err.code(), M_ERR_IO);

        let path = std::env::temp_dir().join(format!(
            "millennium-m-json-test-{}.json",
            std::process::id()
        ));
        let value = parse_str(r#"{"ok":true}"#).unwrap();
        write_file(&path, &value).unwrap();
        assert_eq!(read_file(&path).unwrap(), value);
        let _ = std::fs::remove_file(&path);
    }
}
