//! Theme configuration planning. Filesystem snapshots and parsed CSS remain in
//! Rust; CONFIG mutation, regular expressions and hook publication stay in C++.

use crate::theme_scan::{CachedTheme, ThemeScanner};
use core::ffi::{c_char, c_void};
use m_ffi::MError;
use serde::de::{IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::SystemTime;

static NEXT_COLOR_REVISION: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub(crate) struct ThemeRuntime {
    definitions: HashMap<String, (u64, Value)>,
    colors: HashMap<PathBuf, ColorFile>,
    color_revision: u64,
    last_colors: Value,
    #[cfg(test)]
    pub(crate) css_reads: usize,
    #[cfg(test)]
    pub(crate) definition_parses: usize,
}

// Ignore unrelated metadata without constructing its tree. IgnoredAny handles
// deeply nested extension data iteratively, as the discovery validator does.
#[derive(Default)]
struct ThemeDefinition {
    conditions: Option<Value>,
    root_colors: Option<Value>,
    patches: Option<Value>,
}

impl<'de> Deserialize<'de> for ThemeDefinition {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct DefinitionVisitor;
        impl<'de> Visitor<'de> for DefinitionVisitor {
            type Value = ThemeDefinition;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a theme definition object")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
                let mut definition = ThemeDefinition::default();
                while let Some(key) = map.next_key::<String>()? {
                    // nlohmann accepts duplicate members and keeps the last value.
                    // A derived struct visitor rejects them as duplicate fields.
                    match key.as_str() {
                        "Conditions" => definition.conditions = Some(map.next_value()?),
                        "RootColors" => definition.root_colors = Some(map.next_value()?),
                        "Patches" => definition.patches = Some(map.next_value()?),
                        _ => {
                            let _: IgnoredAny = map.next_value()?;
                        }
                    }
                }
                Ok(definition)
            }
        }
        deserializer.deserialize_map(DefinitionVisitor)
    }
}

fn parse_definition(raw: &[u8]) -> Value {
    // IgnoredAny skips unknown scalar validation. Apply the scanner's complete
    // syntax/scalar check once before selecting the fields used by the runtime.
    let parsed = if crate::theme_scan::valid_json(raw) {
        let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
        serde_json::from_slice::<ThemeDefinition>(raw).unwrap_or_else(|_| {
            // The selected fields can themselves contain unrelated extension
            // data deeper than serde_json's default Value recursion limit.
            if let Ok(Value::Object(mut fields)) = runtime_json(raw) {
                ThemeDefinition {
                    conditions: fields.remove("Conditions"),
                    root_colors: fields.remove("RootColors"),
                    patches: fields.remove("Patches"),
                }
            } else {
                ThemeDefinition::default()
            }
        })
    } else {
        ThemeDefinition::default()
    };
    json!({"Conditions":parsed.conditions, "RootColors":parsed.root_colors, "Patches":parsed.patches})
}

// Keep serde_json's normal fast path. Only a valid tree that exceeds its
// default Value recursion limit needs iterative container construction. The
// shared validator checks the complete grammar, Unicode and finite numbers
// first; serde_json still decodes every scalar below. No limit is disabled on
// recursive descent, and duplicate object keys retain the last value.
fn runtime_json(raw: &[u8]) -> Result<Value, MError> {
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(raw);
    match serde_json::from_slice(raw) {
        Ok(value) => return Ok(value),
        Err(error) if !crate::theme_scan::valid_json(raw) => {
            return Err(MError::invalid_input(error.to_string()));
        }
        Err(_) => {}
    }
    enum Frame {
        Array(Vec<Value>),
        Object(Map<String, Value>, Option<String>),
    }
    fn append(value: Value, stack: &mut [Frame], root: &mut Option<Value>) {
        match stack.last_mut() {
            Some(Frame::Array(values)) => values.push(value),
            Some(Frame::Object(values, key)) => {
                values.insert(key.take().expect("validated object value has a key"), value);
            }
            None => *root = Some(value),
        }
    }
    let mut stack = Vec::new();
    let mut root = None;
    let mut index = 0;
    while index < raw.len() {
        match raw[index] {
            b'{' => {
                stack.push(Frame::Object(Map::new(), None));
                index += 1;
            }
            b'[' => {
                stack.push(Frame::Array(Vec::new()));
                index += 1;
            }
            b'}' | b']' => {
                let value = match stack.pop().expect("validated closing container") {
                    Frame::Array(values) => Value::Array(values),
                    Frame::Object(values, _) => Value::Object(values),
                };
                append(value, &mut stack, &mut root);
                index += 1;
            }
            b'"' => {
                let start = index;
                index += 1;
                while raw[index] != b'"' {
                    if raw[index] == b'\\' {
                        index += 1;
                    }
                    index += 1;
                }
                index += 1;
                let value: String = serde_json::from_slice(&raw[start..index])
                    .map_err(|error| MError::invalid_input(error.to_string()))?;
                if let Some(Frame::Object(_, key @ None)) = stack.last_mut() {
                    *key = Some(value);
                } else {
                    append(Value::String(value), &mut stack, &mut root);
                }
            }
            b':' | b',' | b' ' | b'\n' | b'\r' | b'\t' => index += 1,
            _ => {
                let start = index;
                while index < raw.len()
                    && !matches!(
                        raw[index],
                        b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t'
                    )
                {
                    index += 1;
                }
                let value = serde_json::from_slice(&raw[start..index])
                    .map_err(|error| MError::invalid_input(error.to_string()))?;
                append(value, &mut stack, &mut root);
            }
        }
    }
    root.ok_or_else(|| MError::invalid_input("empty JSON input"))
}

#[cfg(test)]
mod definition_parity_tests {
    use super::parse_definition;
    use serde_json::json;

    #[test]
    fn deep_extensions_in_runtime_fields_preserve_root_colors() {
        let extension = format!("{}0{}", "[".repeat(160), "]".repeat(160));
        for (field, value) in [
            ("Conditions", format!("{{\"x\":{{\"slider\":{{}},\"extension\":{extension}}}}}")),
            ("Patches", format!("[{{\"MatchRegexString\":\".*\",\"TargetCss\":\"x.css\",\"extension\":{extension}}}]")),
        ] {
            let raw = format!("{{\"RootColors\":\"old.css\",\"RootColors\":\"colors.css\",\"{field}\":{value}}}");
            assert!(crate::theme_scan::valid_json(raw.as_bytes()));
            assert_eq!(parse_definition(raw.as_bytes())["RootColors"], "colors.css", "{field}");
            let bom = [b"\xef\xbb\xbf".as_slice(), raw.as_bytes()].concat();
            assert_eq!(parse_definition(&bom)["RootColors"], "colors.css", "BOM {field}");
        }
    }

    #[test]
    fn deep_config_extensions_are_accepted_and_preserved() {
        let raw = format!("{{\"conditions\":{{\"theme\":{{\"choice\":\"saved\",\"extension\":{}0{}}}}},\"themeColors\":{{}},\"extra\":{}1{}}}",
            "[".repeat(160), "]".repeat(160), "[".repeat(160), "]".repeat(160));
        assert!(crate::theme_scan::valid_json(raw.as_bytes()));
        let parsed =
            unsafe { super::input_json(raw.as_ptr(), raw.len()) }.expect("valid deep config");
        assert_eq!(parsed["conditions"]["theme"]["choice"], "saved");
        assert!(parsed["extra"].is_array());
        assert!(parsed["conditions"]["theme"]["extension"].is_array());
        let mut saved_extension = &parsed["conditions"]["theme"]["extension"];
        for _ in 0..160 {
            saved_extension = &saved_extension[0];
        }
        assert_eq!(*saved_extension, json!(0));
        let serialized = serde_json::to_vec(&parsed).unwrap();
        assert_eq!(super::runtime_json(&serialized).unwrap(), parsed);
    }

    #[test]
    fn deep_json_fallback_keeps_duplicate_last_values_bom_and_scalars() {
        let leaf = json!({"string":"引号\"和括号}]\\","uint":u64::MAX,"float":-250.5,"boolean":true,"null":null});
        let nested = format!("{}{}{}", "[".repeat(160), leaf, "]".repeat(160));
        let raw = format!("{{\"conditions\":{{\"theme\":{{\"choice\":\"old\",\"choice\":\"saved\",\"extension\":{nested}}}}},\"themeColors\":{{\"theme\":{{\"extra\":{nested}}}}},\"repeated\":1,\"repeated\":2}}");
        let bom = [b"\xef\xbb\xbf".as_slice(), raw.as_bytes()].concat();
        let parsed = unsafe { super::input_json(bom.as_ptr(), bom.len()) }.unwrap();
        assert_eq!(parsed["repeated"], 2);
        assert_eq!(parsed["conditions"]["theme"]["choice"], "saved");
        for mut nested in [
            &parsed["conditions"]["theme"]["extension"],
            &parsed["themeColors"]["theme"]["extra"],
        ] {
            for _ in 0..160 {
                nested = &nested[0];
            }
            assert_eq!(*nested, leaf);
        }
    }

    #[test]
    fn deep_json_fallback_rejects_invalid_scalars_and_trailing_data() {
        let nested = format!("{}0{}", "[".repeat(160), "]".repeat(160));
        for suffix in [
            ",\"bad\":1e400}",
            ",\"bad\":\"\\uD800\"}",
            "} {}",
            "} trailing",
            ",}",
        ] {
            let raw = format!("{{\"extension\":{nested}{suffix}");
            assert!(super::runtime_json(raw.as_bytes()).is_err(), "{suffix}");
            assert!(parse_definition(raw.as_bytes())["RootColors"].is_null());
        }
    }

    #[test]
    fn duplicate_runtime_fields_keep_the_last_value() {
        let definition = parse_definition(
            br#"{
            "Conditions":{"old":{}}, "RootColors":"old.css", "Patches":["old"],
            "Conditions":{"new":{"slider":{"min":5}}}, "RootColors":"new.css", "Patches":["new"]
        }"#,
        );
        assert_eq!(
            definition,
            json!({
                "Conditions":{"new":{"slider":{"min":5}}},
                "RootColors":"new.css", "Patches":["new"]
            })
        );
        let null_last = parse_definition(br#"{"RootColors":"old.css","RootColors":null}"#);
        assert!(null_last["RootColors"].is_null());
    }

    #[test]
    fn unknown_deep_trees_are_skipped_but_invalid_scalars_reject_the_definition() {
        let raw = format!(
            "{{\"RootColors\":\"colors.css\",\"extension\":{}0{}}}",
            "[".repeat(1024),
            "]".repeat(1024)
        );
        assert_eq!(parse_definition(raw.as_bytes())["RootColors"], "colors.css");
        for invalid in [
            br#"{"RootColors":"colors.css","extension":1e400}"#.as_slice(),
            br#"{"RootColors":"colors.css","extension":"\uD800"}"#.as_slice(),
        ] {
            assert_eq!(
                parse_definition(invalid),
                json!({"Conditions":null,"RootColors":null,"Patches":null})
            );
        }
    }
}

struct ColorFile {
    stamp: Option<(u64, Option<SystemTime>)>,
    readable: bool,
    metadata: Value,
    defaults: Map<String, Value>,
}

fn object(value: &Value) -> Map<String, Value> {
    value.as_object().cloned().unwrap_or_default()
}

fn int_string(value: &Value) -> Option<String> {
    value
        .as_i64()
        .map(|number| (number as i32).to_string())
        .or_else(|| value.as_u64().map(|number| (number as i32).to_string()))
        .or_else(|| value.as_f64().map(|number| (number as i32).to_string()))
}

fn normalize_conditions(definition: &Value, saved: &mut Map<String, Value>) {
    let Some(conditions) = definition.get("Conditions").and_then(Value::as_object) else {
        return;
    };
    for (name, condition) in conditions {
        let slider = condition.get("slider").filter(|value| value.is_object());
        let values = condition
            .get("values")
            .and_then(Value::as_object)
            .filter(|values| !values.is_empty());
        if let Some(slider) = slider {
            if saved.get(name).is_some_and(Value::is_string) {
                continue;
            }
            let default = condition
                .get("default")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| condition.get("default").and_then(int_string))
                .or_else(|| slider.get("min").and_then(int_string))
                .unwrap_or_else(|| "0".to_owned());
            saved.insert(name.clone(), Value::String(default));
        } else if let Some(values) = values {
            if saved
                .get(name)
                .and_then(Value::as_str)
                .is_some_and(|value| values.contains_key(value))
            {
                continue;
            }
            // serde_json's default map ordering matches nlohmann::json here.
            // skin.json insertion order must not choose the default option.
            let default = condition
                .get("default")
                .and_then(Value::as_str)
                .filter(|value| values.contains_key(*value))
                .unwrap_or_else(|| values.keys().next().expect("nonempty values"));
            saved.insert(name.clone(), Value::String(default.to_owned()));
        }
    }
}

pub(crate) fn slider_css(definition: &Value, saved: &Value) -> String {
    let Some(conditions) = definition.get("Conditions").and_then(Value::as_object) else {
        return ":root {}".to_owned();
    };
    if conditions.is_empty() || !saved.is_object() {
        return ":root {}".to_owned();
    }
    let mut css = ":root {".to_owned();
    for (name, condition) in conditions {
        let Some(slider) = condition.get("slider").and_then(Value::as_object) else {
            continue;
        };
        let Some(variable) = slider.get("cssVariable").and_then(Value::as_str) else {
            continue;
        };
        let Some(value) = saved.get(name).and_then(Value::as_str) else {
            continue;
        };
        let unit = slider.get("unit").and_then(Value::as_str).unwrap_or("");
        css.push_str(&format!(" {variable}: {value}{unit};"));
    }
    css.push_str(" }");
    css
}

pub(crate) fn select_patches(definition: &Value, saved: &Value) -> Result<Value, MError> {
    let mut result = Vec::new();
    let mut seen = HashSet::new();
    let mut push = |pattern: &str, path: &str, kind: &str| {
        // Preserve the existing pattern/path identity, including across types.
        if seen.insert(format!("{pattern}|{path}")) {
            result.push(json!({"match_pattern":pattern, "path":path, "fileType":kind}));
        }
    };
    if let Some(conditions) = definition.get("Conditions").and_then(Value::as_object) {
        for (name, condition) in conditions {
            let Some(current) = saved.get(name).and_then(Value::as_str) else {
                continue;
            };
            let Some(flows) = condition
                .get("values")
                .and_then(|values| values.get(current))
                .and_then(Value::as_object)
            else {
                continue;
            };
            for (kind, flow) in flows {
                let Some(affects) = flow.get("affects").and_then(Value::as_array) else {
                    continue;
                };
                let Some(path) = flow.get("src").and_then(Value::as_str) else {
                    continue;
                };
                for pattern in affects.iter().filter_map(Value::as_str) {
                    push(pattern, path, kind);
                }
            }
        }
    }
    if let Some(patches) = definition.get("Patches").and_then(Value::as_array) {
        for patch in patches {
            let Some(pattern) = patch.get("MatchRegexString") else {
                continue;
            };
            let pattern = pattern
                .as_str()
                .ok_or_else(|| MError::invalid_input("MatchRegexString must be a string"))?;
            for kind in ["TargetCss", "TargetJs"] {
                let Some(targets) = patch.get(kind) else {
                    continue;
                };
                match targets {
                    Value::String(path) => push(pattern, path, kind),
                    Value::Array(paths) => {
                        for path in paths.iter().filter_map(Value::as_str) {
                            push(pattern, path, kind);
                        }
                    }
                    Value::Object(paths) => {
                        for path in paths.values().filter_map(Value::as_str) {
                            push(pattern, path, kind);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    Ok(Value::Array(result))
}

impl ThemeRuntime {
    fn color_file(&mut self, path: &Path) -> Result<&ColorFile, MError> {
        let stamp = fs::metadata(path)
            .ok()
            .filter(fs::Metadata::is_file)
            .map(|metadata| (metadata.len(), metadata.modified().ok()));
        let reliable_stamp = stamp
            .as_ref()
            .is_none_or(|(_, modified)| modified.is_some());
        let reuse = reliable_stamp
            && self
                .colors
                .get(path)
                .is_some_and(|cached| cached.stamp == stamp && cached.readable);
        if !reuse {
            let (content, readable) = if stamp.is_some() {
                #[cfg(test)]
                {
                    self.css_reads += 1;
                }
                match fs::read(path) {
                    Ok(bytes) => (bytes, true),
                    Err(_) => (Vec::new(), false),
                }
            } else {
                (Vec::new(), true)
            };
            let bytes = css_parser_rs::root_color_metadata(&content)
                .map_err(|error| MError::invalid_input(error.message()))?;
            let metadata: Value = serde_json::from_slice(&bytes)
                .map_err(|error| MError::internal(error.to_string()))?;
            let mut defaults = Map::new();
            for color in metadata.as_array().into_iter().flatten() {
                if let (Some(name), Some(hex), Some(kind)) = (
                    color["color"].as_str(),
                    color["defaultColor"].as_str(),
                    color["type"].as_i64(),
                ) {
                    if let Some(value) =
                        css_parser_rs::convert_from_hex(hex.as_bytes(), kind as i32)
                            .map_err(|error| MError::invalid_input(error.message()))?
                    {
                        defaults.insert(
                            name.to_owned(),
                            Value::String(
                                String::from_utf8(value)
                                    .map_err(|error| MError::invalid_input(error.to_string()))?,
                            ),
                        );
                    }
                }
            }
            self.colors.insert(
                path.to_owned(),
                ColorFile {
                    stamp,
                    readable,
                    metadata,
                    defaults,
                },
            );
        }
        Ok(&self.colors[path])
    }

    pub(crate) fn plan(
        &mut self,
        root: &Path,
        entries: &[CachedTheme],
        settings: &Value,
        active: &str,
        known_colors: u64,
    ) -> Result<Value, MError> {
        let mut conditions = object(&settings["conditions"]);
        let mut saved_colors = object(&settings["themeColors"]);
        let mut all_colors = Map::new();
        let mut names = HashSet::new();
        let mut paths = HashSet::new();
        for entry in entries {
            let name = entry.name();
            let Some(raw) = entry.json() else {
                continue;
            };
            names.insert(name.to_owned());
            if !self
                .definitions
                .get(name)
                .is_some_and(|(revision, _)| *revision == entry.revision())
            {
                #[cfg(test)]
                {
                    self.definition_parses += 1;
                }
                let definition = parse_definition(raw);
                self.definitions
                    .insert(name.to_owned(), (entry.revision(), definition));
            }
            let definition = &self.definitions[name].1;
            let mut current = object(conditions.get(name).unwrap_or(&Value::Null));
            normalize_conditions(definition, &mut current);
            if !current.is_empty() {
                conditions.insert(name.to_owned(), Value::Object(current));
            }
            let path = definition
                .get("RootColors")
                .and_then(Value::as_str)
                .map(|relative| root.join(name).join(relative));
            if let Some(path) = path {
                paths.insert(path.clone());
                let colors = self.color_file(&path)?;
                all_colors.insert(name.to_owned(), colors.metadata.clone());
                let mut current = object(saved_colors.get(name).unwrap_or(&Value::Null));
                for (color, default) in &colors.defaults {
                    if !current.get(color).is_some_and(Value::is_string) {
                        current.insert(color.clone(), default.clone());
                    }
                }
                saved_colors.insert(name.to_owned(), Value::Object(current));
            }
        }
        self.definitions.retain(|name, _| names.contains(name));
        self.colors.retain(|path, _| paths.contains(path));
        let all_colors = Value::Object(all_colors);
        if self.last_colors != all_colors || self.color_revision == 0 {
            // Include scanner lifetime: a recreated scanner must never compare
            // equal to an old published snapshot after a C++ parse failure.
            self.color_revision = NEXT_COLOR_REVISION.fetch_add(1, Ordering::Relaxed);
            self.last_colors = all_colors;
        }
        let definition = self
            .definitions
            .get(active)
            .map(|(_, value)| value)
            .unwrap_or(&Value::Null);
        let current = conditions.get(active).unwrap_or(&Value::Null);
        // A malformed legacy patch used to be caught by add_conditional_data;
        // it must not discard base hooks or stop default/color repair.
        let (patches, patch_error) = match select_patches(definition, current) {
            Ok(patches) => (patches, Value::Null),
            Err(error) => (json!([]), Value::String(error.to_string())),
        };
        Ok(json!({
            "conditions":conditions,
            "themeColors":saved_colors,
            "colorRevision":self.color_revision,
            "colors":if known_colors != self.color_revision { self.last_colors.clone() } else { Value::Null },
            "sliderCss":slider_css(definition, current),
            "patches":patches,
            "patchError":patch_error,
        }))
    }
}

unsafe fn input_json(data: *const u8, len: usize) -> Result<Value, MError> {
    if data.is_null() && len != 0 {
        return Err(MError::invalid_input("null JSON input"));
    }
    let bytes = if len == 0 {
        &[][..]
    } else {
        unsafe { core::slice::from_raw_parts(data, len) }
    };
    runtime_json(bytes)
}

/// Build a theme configuration plan from the scanner's current snapshot.
/// No skin files are reread; only changed RootColors files are read/parsed.
///
/// # Safety
/// Handle is a live, exclusively borrowed scanner. Inputs are readable for
/// their lengths; outputs and the optional error buffer are writable.
#[no_mangle]
pub unsafe extern "C" fn m_theme_scan_plan(
    handle: *mut c_void,
    settings_data: *const u8,
    settings_len: usize,
    active_data: *const u8,
    active_len: usize,
    known_colors: u64,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    unsafe {
        m_ffi::guard_ffi(err_buf, err_cap, || {
            if !out_data.is_null() {
                *out_data = core::ptr::null_mut();
            }
            if !out_len.is_null() {
                *out_len = 0;
            }
            if handle.is_null() || out_data.is_null() || out_len.is_null() {
                return Err(MError::invalid_input(
                    "invalid theme plan handle or outputs",
                ));
            }
            let settings = input_json(settings_data, settings_len)?;
            if active_data.is_null() && active_len != 0 {
                return Err(MError::invalid_input("null active theme"));
            }
            let active = if active_len == 0 {
                ""
            } else {
                std::str::from_utf8(core::slice::from_raw_parts(active_data, active_len))
                    .map_err(|error| MError::invalid_input(error.to_string()))?
            };
            let plan =
                (&mut *handle.cast::<ThemeScanner>()).plan(&settings, active, known_colors)?;
            let bytes =
                serde_json::to_vec(&plan).map_err(|error| MError::internal(error.to_string()))?;
            m_ffi::write_output(bytes, out_data, out_len);
            Ok(())
        })
    }
}

/// Select conditional and legacy theme patches without regex compilation.
///
/// # Safety
/// Inputs are readable for their lengths; outputs and optional error buffer writable.
#[no_mangle]
pub unsafe extern "C" fn m_theme_select_patches(
    definition_data: *const u8,
    definition_len: usize,
    saved_data: *const u8,
    saved_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    unsafe {
        m_ffi::guard_ffi(err_buf, err_cap, || {
            if !out_data.is_null() {
                *out_data = core::ptr::null_mut();
            }
            if !out_len.is_null() {
                *out_len = 0;
            }
            if out_data.is_null() || out_len.is_null() {
                return Err(MError::invalid_input("invalid patch outputs"));
            }
            if definition_data.is_null() && definition_len != 0 {
                return Err(MError::invalid_input("null patch definition"));
            }
            let definition = parse_definition(if definition_len == 0 {
                &[]
            } else {
                core::slice::from_raw_parts(definition_data, definition_len)
            });
            let saved = input_json(saved_data, saved_len)?;
            let bytes = serde_json::to_vec(&select_patches(&definition, &saved)?)
                .map_err(|error| MError::internal(error.to_string()))?;
            m_ffi::write_output(bytes, out_data, out_len);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            static NEXT: AtomicUsize = AtomicUsize::new(0);
            let path = std::env::temp_dir().join(format!(
                "millennium-theme-runtime-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
        fn write(&self, name: &str, definition: &Value) {
            fs::create_dir_all(self.0.join(name)).unwrap();
            fs::write(
                self.0.join(name).join("skin.json"),
                serde_json::to_vec(definition).unwrap(),
            )
            .unwrap();
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn definition() -> Value {
        json!({"RootColors":"colors.css", "Conditions":{
            "choice":{"default":"missing","values":{"zeta":{},"alpha":{"TargetCss":{"affects":[".*"],"src":"choice.css"}}}},
            "size":{"default":2.9,"slider":{"min":1,"cssVariable":"--size","unit":"px"}},
            "minimum":{"slider":{"min":-3,"cssVariable":"--min"}},
            "zero":{"slider":{}}
        }})
    }

    #[test]
    fn defaults_preserve_strings_sorted_choices_and_slider_format() {
        let mut saved = Map::new();
        saved.insert("minimum".to_owned(), json!("custom"));
        saved.insert("choice".to_owned(), json!("removed"));
        normalize_conditions(&definition(), &mut saved);
        assert_eq!(
            saved,
            object(&json!({"choice":"alpha","size":"2","minimum":"custom","zero":"0"}))
        );
        assert_eq!(
            slider_css(&definition(), &Value::Object(saved)),
            ":root { --min: custom; --size: 2px; }"
        );
        assert_eq!(slider_css(&json!({}), &json!({})), ":root {}");
        assert_eq!(
            slider_css(&json!({"Conditions":{"x":{}}}), &json!({})),
            ":root { }"
        );
    }

    #[test]
    fn patch_selection_retains_iteration_order_dedup_and_legacy_targets() {
        let mut data = definition();
        data["Patches"] = json!([
            {"MatchRegexString":".*","TargetCss":["choice.css","second.css"],"TargetJs":"second.css"},
            {"MatchRegexString":"unicode","TargetCss":{"z":"终.css","a":"初.css"}},
            {"MatchRegexString":"skip","TargetCss":[null,42,false,"ok.css"]}
        ]);
        let selected = select_patches(&data, &json!({"choice":"alpha"})).unwrap();
        assert_eq!(
            selected
                .as_array()
                .unwrap()
                .iter()
                .map(|row| row["path"].as_str().unwrap())
                .collect::<Vec<_>>(),
            ["choice.css", "second.css", "初.css", "终.css", "ok.css"]
        );
        data["Patches"][0]["MatchRegexString"] = json!(7);
        assert!(select_patches(&data, &json!({})).is_err());
    }

    #[test]
    fn definitions_ignore_deep_unrelated_metadata() {
        let raw = format!(
            "{{\"Conditions\":{{\"x\":{{\"slider\":{{}}}}}},\"metadata\":{}0{}}}",
            "[".repeat(1000),
            "]".repeat(1000)
        );
        let parsed = parse_definition(raw.as_bytes());
        assert!(parsed["Conditions"]["x"]["slider"].is_object());
    }

    #[test]
    fn snapshot_and_color_cache_are_incremental_recover_and_remove_themes() {
        let fixture = Fixture::new();
        fixture.write("主题", &definition());
        fs::write(
            fixture.0.join("主题/colors.css"),
            b":root { --color: #123456; }",
        )
        .unwrap();
        let mut scanner = ThemeScanner::default();
        assert!(scanner.refresh(&fixture.0).unwrap());
        let first = scanner.plan(&json!({}), "主题", 0).unwrap();
        assert_eq!(scanner.test_counts(), (1, 1, 1));
        assert_eq!(first["conditions"]["主题"]["choice"], "alpha");
        let revision = first["colorRevision"].as_u64().unwrap();
        let saved = json!({"conditions":first["conditions"],"themeColors":first["themeColors"]});
        assert!(!scanner.refresh(&fixture.0).unwrap());
        assert!(scanner.plan(&saved, "主题", revision).unwrap()["colors"].is_null());
        assert_eq!(scanner.test_counts(), (1, 1, 1));
        // An older publisher must still get full metadata even when another
        // caller already planned the same revision.
        assert!(scanner.plan(&saved, "主题", 0).unwrap()["colors"].is_object());
        fs::write(
            fixture.0.join("主题/colors.css"),
            b":root { --color: #123456; --other: #abcdef; }",
        )
        .unwrap();
        assert!(!scanner.refresh(&fixture.0).unwrap());
        let changed = scanner.plan(&saved, "主题", revision).unwrap();
        assert!(changed["colorRevision"].as_u64().unwrap() > revision);
        assert_eq!(scanner.test_counts(), (1, 1, 2));
        // Reproduce a transient read failure without platform permission assumptions.
        let mut runtime = ThemeRuntime::default();
        let path = fixture.0.join("主题/colors.css");
        runtime.color_file(&path).unwrap();
        runtime.colors.get_mut(&path).unwrap().readable = false;
        runtime.color_file(&path).unwrap();
        assert_eq!(runtime.css_reads, 2);
        // Recreating a scanner cannot reuse an old publisher's color token.
        let changed_revision = changed["colorRevision"].as_u64().unwrap();
        let mut recreated = ThemeScanner::default();
        recreated.refresh(&fixture.0).unwrap();
        let recreated_plan = recreated.plan(&saved, "主题", changed_revision).unwrap();
        assert_ne!(
            recreated_plan["colorRevision"].as_u64().unwrap(),
            changed_revision
        );
        assert!(recreated_plan["colors"].is_object());
        fs::remove_file(fixture.0.join("主题/skin.json")).unwrap();
        scanner.refresh(&fixture.0).unwrap();
        assert_eq!(
            scanner.plan(&saved, "主题", revision).unwrap()["sliderCss"],
            ":root {}"
        );
        fs::remove_dir_all(fixture.0.join("主题")).unwrap();
        scanner.refresh(&fixture.0).unwrap();
        let removed = scanner.plan(&saved, "主题", revision).unwrap();
        assert_eq!(removed["sliderCss"], ":root {}");
        assert_eq!(removed["colors"], json!({}));
    }

    #[test]
    fn deep_extensions_roundtrip_through_theme_plan_ffi() {
        let fixture = Fixture::new();
        fs::create_dir_all(fixture.0.join("theme")).unwrap();
        let nested = format!("{}{{\"leaf\":true}}{}", "[".repeat(160), "]".repeat(160));
        let deep_object = format!("{}false{}", "{\"level\":".repeat(160), "}".repeat(160));
        let raw = format!("{{\"RootColors\":\"colors.css\",\"Conditions\":{{\"x\":{{\"slider\":{{\"cssVariable\":\"--size\",\"unit\":\"px\"}},\"extension\":{nested}}}}},\"Patches\":[{{\"MatchRegexString\":\".*\",\"TargetCss\":\"x.css\",\"extension\":{deep_object}}}]}}");
        fs::write(fixture.0.join("theme/skin.json"), raw).unwrap();
        fs::write(
            fixture.0.join("theme/colors.css"),
            b":root { --color: #123456; }",
        )
        .unwrap();
        let saved = format!("{{\"conditions\":{{\"theme\":{{\"x\":\"saved\",\"extension\":{nested}}}}},\"themeColors\":{{\"theme\":{{\"extra\":{deep_object}}}}},\"unused\":{nested}}}");
        let mut scanner = ThemeScanner::default();
        scanner.refresh(&fixture.0).unwrap();
        let mut output = core::ptr::null_mut();
        let mut length = 0;
        let mut error = [0 as c_char; 256];
        let status = unsafe {
            m_theme_scan_plan(
                (&mut scanner as *mut ThemeScanner).cast(),
                saved.as_ptr(),
                saved.len(),
                b"theme".as_ptr(),
                5,
                0,
                &mut output,
                &mut length,
                error.as_mut_ptr(),
                error.len(),
            )
        };
        assert_eq!(status, 0);
        let bytes = unsafe { core::slice::from_raw_parts(output, length) };
        let plan = runtime_json(bytes).unwrap();
        unsafe {
            crate::m_engine_free(output.cast(), length);
        }
        assert_eq!(plan["sliderCss"], ":root { --size: savedpx; }");
        assert_eq!(plan["colors"]["theme"].as_array().unwrap().len(), 1);
        assert_eq!(plan["patches"][0]["path"], "x.css");
        let mut extension = &plan["conditions"]["theme"]["extension"];
        let mut extra = &plan["themeColors"]["theme"]["extra"];
        for _ in 0..160 {
            extension = &extension[0];
            extra = &extra["level"];
        }
        assert_eq!(extension, &json!({"leaf":true}));
        assert_eq!(extra, &json!(false));
    }

    #[test]
    fn plan_reports_patch_error_and_initializes_outputs() {
        let fixture = Fixture::new();
        fixture.write("theme", &json!({"Patches":[{"MatchRegexString":5}]}));
        let mut scanner = ThemeScanner::default();
        scanner.refresh(&fixture.0).unwrap();
        let plan = scanner.plan(&json!({}), "theme", 0).unwrap();
        assert!(plan["patchError"].is_string());
        assert_eq!(plan["patches"], json!([]));
        let mut output = std::ptr::dangling_mut::<u8>();
        let mut len = 42;
        unsafe {
            assert!(
                m_theme_scan_plan(
                    core::ptr::null_mut(),
                    core::ptr::null(),
                    0,
                    core::ptr::null(),
                    0,
                    0,
                    &mut output,
                    &mut len,
                    core::ptr::null_mut(),
                    0
                ) < 0
            );
        }
        assert!(output.is_null());
        assert_eq!(len, 0);
    }

    #[test]
    #[ignore = "offline theme planning benchmark"]
    fn benchmark_incremental_theme_planning() {
        let fixture = Fixture::new();
        for index in 0..128 {
            let name = format!("theme-{index:03}");
            fixture.write(&name, &definition());
            fs::write(
                fixture.0.join(&name).join("colors.css"),
                b":root { --color: #123456; }",
            )
            .unwrap();
        }
        let mut scanner = ThemeScanner::default();
        scanner.refresh(&fixture.0).unwrap();
        let first = scanner.plan(&json!({}), "theme-000", 0).unwrap();
        let revision = first["colorRevision"].as_u64().unwrap();
        let saved = json!({"conditions":first["conditions"],"themeColors":first["themeColors"]});
        let mut cold = Vec::new();
        let mut warm = Vec::new();
        let baseline = scanner.test_counts();
        for _ in 0..101 {
            let started = Instant::now();
            let mut uncached = ThemeScanner::default();
            uncached.refresh(&fixture.0).unwrap();
            std::hint::black_box(uncached.plan(&saved, "theme-000", 0).unwrap());
            assert_eq!(uncached.test_counts(), (128, 128, 128));
            cold.push(started.elapsed().as_secs_f64() * 1000.0);
            let started = Instant::now();
            scanner.refresh(&fixture.0).unwrap();
            std::hint::black_box(scanner.plan(&saved, "theme-000", revision).unwrap());
            warm.push(started.elapsed().as_secs_f64() * 1000.0);
        }
        cold.sort_by(f64::total_cmp);
        warm.sort_by(f64::total_cmp);
        let counts = scanner.test_counts();
        let added = (
            counts.0 - baseline.0,
            counts.1 - baseline.1,
            counts.2 - baseline.2,
        );
        println!("theme planner 128 themes, 101 samples: cold median={:.3}ms p95={:.3}ms; warm median={:.3}ms p95={:.3}ms; cold reads/parses/css=128/128/128 per operation; warm additional={added:?}; warm colors ABI payload=null", cold[50], cold[95], warm[50], warm[95]);
        assert_eq!(scanner.test_counts(), (128, 128, 128));
    }
}
