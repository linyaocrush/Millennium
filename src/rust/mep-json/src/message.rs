//! MEP request/response JSON conversion helpers.
//!
//! Public `mep::request_t` / `mep::response_t` structs hold `nlohmann::json`
//! values, so the C++ shim converts the outer envelope at the nlohmann
//! boundary. These helpers implement the exact conversion/validation semantics
//! in Rust over UTF-8 JSON text.

use m_ffi::MError;
use serde_json::{Map, Value};

fn invalid_request(reason: &str) -> MError {
    MError::invalid_input(format!("request: {reason}"))
}

/// Convert a request JSON document into raw `id`, raw `method` and canonical
/// `params` JSON text. Missing `params` defaults to JSON `null`.
pub fn request_from_json_text(input: &[u8]) -> Result<RequestParts, MError> {
    let value = m_json::parse_bytes(input)?;
    let map = match value {
        Value::Object(map) => map,
        _ => return Err(invalid_request("must be a JSON object")),
    };
    let id = match map.get("id") {
        Some(Value::String(text)) => text.as_bytes().to_vec(),
        Some(_) => return Err(invalid_request("id must be a string")),
        None => return Err(invalid_request("missing id")),
    };
    let method = match map.get("method") {
        Some(Value::String(text)) => text.as_bytes().to_vec(),
        Some(_) => return Err(invalid_request("method must be a string")),
        None => return Err(invalid_request("missing method")),
    };
    let params = map.get("params").cloned().unwrap_or(Value::Null);
    let params_json = m_json::to_vec(&params)?;
    Ok((id, method, params_json))
}

pub type RequestParts = (Vec<u8>, Vec<u8>, Vec<u8>);

/// Build a request JSON document `{id, method, params}` from raw fields.
pub fn request_to_json_text(
    id: &[u8],
    method: &[u8],
    params_json: &[u8],
) -> Result<Vec<u8>, MError> {
    let id_text = std::str::from_utf8(id)
        .map_err(|_| MError::invalid_input("request: id is not valid UTF-8"))?;
    let method_text = std::str::from_utf8(method)
        .map_err(|_| MError::invalid_input("request: method is not valid UTF-8"))?;
    let params = m_json::parse_bytes(params_json)?;
    let mut map = Map::new();
    map.insert("id".to_string(), Value::String(id_text.to_string()));
    map.insert("method".to_string(), Value::String(method_text.to_string()));
    map.insert("params".to_string(), params);
    m_json::to_vec(&Value::Object(map))
}

/// Build a response JSON document `{id, result, error}` from raw fields.
pub fn response_to_json_text(
    id: &[u8],
    result_json: &[u8],
    error: &[u8],
    has_error: bool,
) -> Result<Vec<u8>, MError> {
    let id_text = std::str::from_utf8(id)
        .map_err(|_| MError::invalid_input("response: id is not valid UTF-8"))?;
    let result = m_json::parse_bytes(result_json)?;
    let error_value = if has_error {
        let error_text = std::str::from_utf8(error)
            .map_err(|_| MError::invalid_input("response: error is not valid UTF-8"))?;
        Value::String(error_text.to_string())
    } else {
        Value::Null
    };
    let mut map = Map::new();
    map.insert("id".to_string(), Value::String(id_text.to_string()));
    map.insert("result".to_string(), result);
    map.insert("error".to_string(), error_value);
    m_json::to_vec(&Value::Object(map))
}
