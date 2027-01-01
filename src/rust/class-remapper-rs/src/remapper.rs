//! Core theme class remapper logic.
//!
//! The implementation is a byte-for-byte port of the original C++
//! `theme_class_remapper` implementation. All text is handled as raw bytes so
//! arbitrary (including non-UTF-8) CSS and JS inputs round-trip unchanged
//! outside of rewritten tokens. The only lazily initialized state lives in a
//! [`OnceLock`] owned by the FFI handle; once initialized, [`TableData`] is
//! immutable and can be shared across threads.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

pub(crate) const K_OUTDATED_TABLE_PRESENCE: f64 = 0.5;
const K_STABLE_HASH_MIN_LENGTH: usize = 21;
const K_STABLE_HASH_MAX_LENGTH: usize = 23;

const K_UNEXPANDED_NAMES: [&[u8]; 4] = [b"gpfocus", b"gpfocuswithin", b"Focusable", b"Panel"];
const K_RULE_CONTAINER_AT_RULES: [&[u8]; 8] = [
    b"media",
    b"supports",
    b"layer",
    b"container",
    b"document",
    b"-moz-document",
    b"scope",
    b"starting-style",
];

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Stats {
    pub remapped: usize,
    pub expanded: usize,
    pub unmapped: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ParsedTable {
    pub build: i64,
    pub map: HashMap<Vec<u8>, Vec<u8>>,
    pub multi: HashMap<Vec<u8>, Vec<Vec<u8>>>,
    pub names: HashMap<Vec<u8>, Vec<Vec<u8>>>,
}

#[derive(Debug)]
pub(crate) struct TableData {
    pub map: HashMap<Vec<u8>, Vec<u8>>,
    pub multi: HashMap<Vec<u8>, Vec<Vec<u8>>>,
    pub names: HashMap<Vec<u8>, Vec<Vec<u8>>>,
    pub active: bool,
    pub status: String,
}

impl TableData {
    pub(crate) fn inactive(status: String) -> Self {
        Self {
            map: HashMap::new(),
            multi: HashMap::new(),
            names: HashMap::new(),
            active: false,
            status,
        }
    }

    pub(crate) fn from_parsed(parsed: ParsedTable, live: HashSet<Vec<u8>>) -> Self {
        let targets: HashSet<&[u8]> = parsed.map.values().map(Vec::as_slice).collect();
        let present = targets
            .iter()
            .filter(|target| live.contains(**target))
            .count();
        let target_count = targets.len();
        Self::from_coverage(parsed, !live.is_empty(), present, target_count)
    }

    pub(crate) fn from_coverage(
        parsed: ParsedTable,
        has_live: bool,
        present: usize,
        target_count: usize,
    ) -> Self {
        if !has_live {
            return Self::inactive(
                "inactive, this Steam UI does not use the module build".to_string(),
            );
        }

        if target_count == 0 {
            return Self::inactive("inactive, the class table is empty".to_string());
        }

        let ratio = present as f64 / target_count as f64;
        let suffix = if ratio < K_OUTDATED_TABLE_PRESENCE {
            ", the table is out of date for this Steam UI"
        } else {
            ""
        };
        let status = format!(
            "active for table build {} ({}/{} mapped classes present{})",
            parsed.build, present, target_count, suffix
        );
        Self {
            map: parsed.map,
            multi: parsed.multi,
            names: parsed.names,
            active: true,
            status,
        }
    }
}

#[inline]
fn is_ascii_alpha(c: u8) -> bool {
    c.is_ascii_alphabetic()
}

pub(crate) fn is_class_start(c: u8) -> bool {
    c == b'-' || c == b'_' || is_ascii_alpha(c)
}

pub(crate) fn is_class_char(c: u8) -> bool {
    c == b'-' || c == b'_' || is_ascii_alpha(c) || c.is_ascii_digit()
}

fn is_ascii_space(c: u8) -> bool {
    matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')
}

pub(crate) fn is_stable_hash_shape(token: &[u8]) -> bool {
    if token.len() < K_STABLE_HASH_MIN_LENGTH || token.len() > K_STABLE_HASH_MAX_LENGTH {
        return false;
    }
    let mut has_marker = false;
    let mut uppercase: usize = 0;
    for &c in token {
        if !is_class_char(c) {
            return false;
        }
        if c.is_ascii_digit() || c == b'_' || c == b'-' {
            has_marker = true;
        }
        if c.is_ascii_uppercase() {
            uppercase += 1;
        }
    }
    if has_marker {
        return true;
    }
    !contains_subslice(token, b"CustomCSS") && uppercase * 10 >= token.len() * 3
}

pub(crate) fn is_valid_identifier(token: &[u8]) -> bool {
    if token.is_empty() {
        return false;
    }
    if token[0] == b'-' {
        return token.len() > 1
            && (token[1] == b'-' || token[1] == b'_' || is_ascii_alpha(token[1]));
    }
    token[0] == b'_' || is_ascii_alpha(token[0])
}

fn find_subslice(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > haystack.len() {
        return None;
    }
    if needle.is_empty() {
        return Some(from);
    }
    let slice = &haystack[from..];
    if slice.len() < needle.len() {
        return None;
    }
    slice
        .windows(needle.len())
        .position(|window| window == needle)
        .map(|pos| pos + from)
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    find_subslice(haystack, needle, 0).is_some()
}

pub(crate) fn skip_string(text: &[u8], i: usize) -> usize {
    let quote = text[i];
    let mut j = i + 1;
    while j < text.len() && text[j] != quote {
        j += if text[j] == b'\\' { 2 } else { 1 };
    }
    (j + 1).min(text.len())
}

pub(crate) fn skip_comment(text: &[u8], i: usize) -> usize {
    match find_subslice(text, b"*/", i + 2) {
        Some(end) => end + 2,
        None => text.len(),
    }
}

fn is_identifier_char(c: u8) -> bool {
    c.is_ascii_alphanumeric() || c == b'_' || c == b'$'
}

fn regex_allowed_after(emitted: &[u8]) -> bool {
    let mut end = emitted.len();
    while end > 0 && is_ascii_space(emitted[end - 1]) {
        end -= 1;
    }
    if end == 0 {
        return true;
    }
    let last = emitted[end - 1];
    if is_identifier_char(last) {
        let mut begin = end;
        while begin > 0 && is_identifier_char(emitted[begin - 1]) {
            begin -= 1;
        }
        if begin > 0 && emitted[begin - 1] == b'.' {
            return false;
        }
        let word = &emitted[begin..end];
        return matches!(
            word,
            b"return"
                | b"typeof"
                | b"instanceof"
                | b"in"
                | b"of"
                | b"new"
                | b"delete"
                | b"void"
                | b"throw"
                | b"case"
                | b"do"
                | b"else"
                | b"yield"
                | b"await"
        );
    }
    b"(,=:[!&|?{};+-*%<>~^".contains(&last)
}

fn regex_literal_end(script: &[u8], start: usize) -> Option<usize> {
    let mut in_class = false;
    let mut i = start + 1;
    while i < script.len() {
        let c = script[i];
        if c == b'\\' {
            i += 2;
            continue;
        }
        if c == b'\n' || c == b'\r' {
            return None;
        }
        if in_class {
            if c == b']' {
                in_class = false;
            }
        } else if c == b'[' {
            in_class = true;
        } else if c == b'/' {
            return Some(i + 1);
        }
        i += 1;
    }
    None
}

pub(crate) fn skip_url(text: &[u8], i: usize) -> usize {
    let mut j = i + 4;
    while j < text.len() && matches!(text[j], b' ' | b'\t' | b'\n' | b'\r') {
        j += 1;
    }
    if j < text.len() && (text[j] == b'"' || text[j] == b'\'') {
        return i + 4;
    }
    while j < text.len() && text[j] != b')' {
        j += if text[j] == b'\\' { 2 } else { 1 };
    }
    (j + 1).min(text.len())
}

pub(crate) fn starts_with_url(text: &[u8], i: usize) -> bool {
    if i + 4 > text.len() {
        return false;
    }
    if i > 0 && (text[i - 1].is_ascii_alphanumeric() || text[i - 1] == b'-' || text[i - 1] == b'_')
    {
        return false;
    }
    (text[i] == b'u' || text[i] == b'U')
        && (text[i + 1] == b'r' || text[i + 1] == b'R')
        && (text[i + 2] == b'l' || text[i + 2] == b'L')
        && text[i + 3] == b'('
}

pub(crate) fn trim(text: &[u8]) -> &[u8] {
    let mut begin = 0;
    let mut end = text.len();
    while begin < end && is_ascii_space(text[begin]) {
        begin += 1;
    }
    while end > begin && is_ascii_space(text[end - 1]) {
        end -= 1;
    }
    &text[begin..end]
}

pub(crate) fn at_rule_name(prelude: &[u8]) -> Vec<u8> {
    let prelude = trim(prelude);
    if prelude.is_empty() || prelude[0] != b'@' {
        return Vec::new();
    }
    let mut end = 1;
    while end < prelude.len() && (prelude[end].is_ascii_alphanumeric() || prelude[end] == b'-') {
        end += 1;
    }
    prelude[1..end]
        .iter()
        .map(|byte| byte.to_ascii_lowercase())
        .collect()
}

pub(crate) fn is_animation_property(property: &[u8]) -> bool {
    property == b"animation"
        || property == b"animation-name"
        || property == b"-webkit-animation"
        || property == b"-webkit-animation-name"
}

pub(crate) fn is_keyframes_at_rule(name: &[u8]) -> bool {
    name.len() >= 9 && &name[name.len() - 9..] == b"keyframes"
}

pub(crate) fn is_custom_property_opening(prelude: &[u8]) -> bool {
    let prelude = trim(prelude);
    if prelude.len() < 3 || prelude[0] != b'-' || prelude[1] != b'-' {
        return false;
    }
    let Some(colon) = prelude.iter().position(|&byte| byte == b':') else {
        return false;
    };
    trim(&prelude[colon + 1..]).is_empty()
}

pub(crate) fn is_class_chain(text: &[u8], dot_index: usize) -> bool {
    let mut k = dot_index.min(text.len());
    while k > 0 && is_class_char(text[k - 1]) {
        k -= 1;
    }
    k > 0 && text[k - 1] == b'.'
}

fn json_type_name(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Emulate `nlohmann::json::items()` for a value.
///
/// Objects yield `(key, value)` pairs, arrays yield stringified indices, null
/// yields no items, and scalar values yield a single item with an empty key.
fn json_items(value: &Value) -> Vec<(Vec<u8>, &Value)> {
    match value {
        Value::Object(map) => map
            .iter()
            .map(|(key, item)| (key.as_bytes().to_vec(), item))
            .collect(),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .map(|(index, item)| (index.to_string().into_bytes(), item))
            .collect(),
        Value::Null => Vec::new(),
        other => vec![(Vec::new(), other)],
    }
}

fn json_string(value: &Value) -> Result<Vec<u8>, String> {
    match value {
        Value::String(text) => Ok(text.as_bytes().to_vec()),
        other => Err(format!(
            "type must be string, but is {}",
            json_type_name(other)
        )),
    }
}

fn json_string_array(value: &Value) -> Result<Vec<Vec<u8>>, String> {
    match value {
        Value::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(json_string(item)?);
            }
            Ok(out)
        }
        // Matches `nlohmann::json::get<std::vector<std::string>>()`, which
        // rejects non-array values including null.
        other => Err(format!(
            "type must be array, but is {}",
            json_type_name(other)
        )),
    }
}

pub(crate) fn parse_table(raw: &[u8]) -> Result<ParsedTable, String> {
    let parsed = m_json::parse_bytes(raw).map_err(|err| err.message().to_string())?;
    let Value::Object(root) = &parsed else {
        return Err(format!(
            "cannot use value() with {}",
            json_type_name(&parsed)
        ));
    };

    let build = match root.get("build") {
        None => 0i64,
        Some(Value::Number(number)) => {
            if let Some(value) = number.as_i64() {
                value
            } else if let Some(value) = number.as_u64() {
                // Matches nlohmann's `static_cast<long long>` conversion of an
                // unsigned JSON integer (two's complement wrap on overflow).
                value as i64
            } else if let Some(value) = number.as_f64() {
                // Matches nlohmann's truncating conversion of a float value.
                value as i64
            } else {
                return Err("type must be number".to_string());
            }
        }
        Some(other) => {
            return Err(format!(
                "type must be number, but is {}",
                json_type_name(other)
            ))
        }
    };

    let map_value = root
        .get("map")
        .ok_or_else(|| "key 'map' not found".to_string())?;
    let mut map = HashMap::new();
    for (key, value) in json_items(map_value) {
        map.insert(key, json_string(value)?);
    }

    let mut multi = HashMap::new();
    if let Some(multi_value) = root.get("multi") {
        for (key, value) in json_items(multi_value) {
            multi.insert(key, json_string_array(value)?);
        }
    }

    let names_value = root
        .get("names")
        .ok_or_else(|| "key 'names' not found".to_string())?;
    let mut names = HashMap::new();
    for (key, value) in json_items(names_value) {
        names.insert(key, json_string_array(value)?);
    }

    Ok(ParsedTable {
        build,
        map,
        multi,
        names,
    })
}

fn format_expansion(members: Vec<Vec<u8>>) -> Vec<u8> {
    if members.is_empty() {
        return Vec::new();
    }
    if members.len() == 1 {
        return members[0].clone();
    }
    let mut joined = Vec::with_capacity(members.iter().map(|m| m.len() + 1).sum::<usize>() + 5);
    joined.extend_from_slice(b":is(");
    for (index, member) in members.iter().enumerate() {
        if index > 0 {
            joined.push(b',');
        }
        joined.extend_from_slice(member);
    }
    joined.push(b')');
    joined
}

impl TableData {
    pub(crate) fn expand_multi(&self, token: &[u8]) -> Vec<u8> {
        let Some(beta_classes) = self.multi.get(token) else {
            return Vec::new();
        };
        let mut members = Vec::new();
        for beta_class in beta_classes {
            if is_valid_identifier(beta_class) {
                let mut member = Vec::with_capacity(beta_class.len() + 1);
                member.push(b'.');
                member.extend_from_slice(beta_class);
                members.push(member);
            }
        }
        format_expansion(members)
    }

    pub(crate) fn expand_name(&self, token: &[u8]) -> Vec<u8> {
        let Some(named_classes) = self.names.get(token) else {
            return Vec::new();
        };
        if K_UNEXPANDED_NAMES.contains(&token) {
            return Vec::new();
        }
        let mut members = Vec::new();
        let mut lead = Vec::with_capacity(token.len() + 1);
        lead.push(b'.');
        lead.extend_from_slice(token);
        members.push(lead);
        for beta_class in named_classes {
            if is_valid_identifier(beta_class) {
                let mut member = Vec::with_capacity(beta_class.len() + 1);
                member.push(b'.');
                member.extend_from_slice(beta_class);
                members.push(member);
            }
        }
        format_expansion(members)
    }

    pub(crate) fn rewrite_animation_names(&self, text: &[u8], counters: &mut Stats) -> Vec<u8> {
        let mut out = Vec::with_capacity(text.len());
        let mut i = 0;
        while i < text.len() {
            if !is_class_char(text[i]) {
                out.push(text[i]);
                i += 1;
                continue;
            }
            let mut j = i;
            while j < text.len() && is_class_char(text[j]) {
                j += 1;
            }
            let token = &text[i..j];
            i = j;

            if !is_stable_hash_shape(token) {
                out.extend_from_slice(token);
                continue;
            }
            if let Some(mapped) = self.map.get(token) {
                out.extend_from_slice(mapped);
                counters.remapped += 1;
            } else {
                out.extend_from_slice(token);
                counters.unmapped += 1;
            }
        }
        out
    }

    fn rewrite_selector_unmapped(
        &self,
        selector: &[u8],
        dot: usize,
        token: &[u8],
        counters: &mut Stats,
        out: &mut Vec<u8>,
    ) -> Option<usize> {
        let tied = self.expand_multi(token);
        if !tied.is_empty() {
            out.extend_from_slice(&tied);
            counters.remapped += 1;
        } else if is_stable_hash_shape(token) {
            out.push(b'.');
            out.extend_from_slice(token);
            counters.unmapped += 1;
        } else {
            let expanded = self.expand_name(token);
            if !expanded.is_empty() {
                let expanded_is_list = expanded.starts_with(b":is(");
                let members = if expanded_is_list {
                    &expanded[4..expanded.len() - 1]
                } else {
                    &[][..]
                };
                let already_expanded = expanded_is_list
                    && out.ends_with(b":is(")
                    && selector[dot..].starts_with(members)
                    && selector[dot + members.len()..].starts_with(b")");
                if already_expanded {
                    out.extend_from_slice(members);
                    return Some(dot + members.len());
                }
                out.extend_from_slice(&expanded);
                counters.expanded += 1;
            } else {
                out.push(b'.');
                out.extend_from_slice(token);
            }
        }
        None
    }

    pub(crate) fn rewrite_selector(&self, selector: &[u8], counters: &mut Stats) -> Vec<u8> {
        let mut out = Vec::with_capacity(selector.len() + 32);
        let mut i = 0;
        while i < selector.len() {
            let c = selector[i];

            if c == b'\\' {
                let end = (i + 2).min(selector.len());
                out.extend_from_slice(&selector[i..end]);
                i += 2;
                continue;
            }
            if c == b'/' && i + 1 < selector.len() && selector[i + 1] == b'*' {
                let end = skip_comment(selector, i);
                out.extend_from_slice(&selector[i..end]);
                i = end;
                continue;
            }
            if c == b'"' || c == b'\'' {
                let end = skip_string(selector, i);
                out.extend_from_slice(&selector[i..end]);
                i = end;
                continue;
            }
            if c == b'[' {
                let mut j = i + 1;
                while j < selector.len() && selector[j] != b']' {
                    if selector[j] == b'"' || selector[j] == b'\'' {
                        j = skip_string(selector, j);
                    } else {
                        j += 1;
                    }
                }
                let end = (j + 1).min(selector.len());
                out.extend_from_slice(&selector[i..end]);
                i = end;
                continue;
            }
            if c == b'.' && i + 1 < selector.len() && is_class_start(selector[i + 1]) {
                let mut j = i + 1;
                while j < selector.len() && is_class_char(selector[j]) {
                    j += 1;
                }
                let token = &selector[i + 1..j];

                if let Some(mapped) = self.map.get(token) {
                    if is_valid_identifier(mapped.as_slice()) {
                        out.push(b'.');
                        out.extend_from_slice(mapped);
                        counters.remapped += 1;
                        i = j;
                        continue;
                    }
                }
                if let Some(next) =
                    self.rewrite_selector_unmapped(selector, i, token, counters, &mut out)
                {
                    i = next;
                    continue;
                }
                i = j;
                continue;
            }

            out.push(c);
            i += 1;
        }
        out
    }

    pub(crate) fn rewrite_script(&self, script: &[u8], expand_names: bool) -> (Vec<u8>, Stats) {
        let mut counters = Stats::default();
        if !self.active {
            return (script.to_vec(), counters);
        }

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum Mode {
            Code,
            Quote,
            Tmpl,
        }
        #[derive(Clone, Copy)]
        struct Frame {
            kind: Mode,
            quote: u8,
            depth: i32,
        }

        let mut out = Vec::with_capacity(script.len());
        let mut stack = vec![Frame {
            kind: Mode::Code,
            quote: 0,
            depth: 0,
        }];
        let mut i = 0;

        while i < script.len() {
            let c = script[i];
            let kind = stack.last().expect("stack is never empty").kind;
            let quote = stack.last().expect("stack is never empty").quote;

            if kind == Mode::Quote {
                if c == b'\\' && i + 1 < script.len() {
                    out.push(c);
                    out.push(script[i + 1]);
                    i += 2;
                    continue;
                }
                if c == quote {
                    stack.pop();
                    out.push(c);
                    i += 1;
                    continue;
                }
            } else if kind == Mode::Tmpl {
                if c == b'\\' && i + 1 < script.len() {
                    out.push(c);
                    out.push(script[i + 1]);
                    i += 2;
                    continue;
                }
                if c == b'`' {
                    stack.pop();
                    out.push(c);
                    i += 1;
                    continue;
                }
                if c == b'$' && i + 1 < script.len() && script[i + 1] == b'{' {
                    out.extend_from_slice(b"${");
                    stack.push(Frame {
                        kind: Mode::Code,
                        quote: 0,
                        depth: 0,
                    });
                    i += 2;
                    continue;
                }
            } else {
                if c == b'"' || c == b'\'' {
                    stack.push(Frame {
                        kind: Mode::Quote,
                        quote: c,
                        depth: 0,
                    });
                    out.push(c);
                    i += 1;
                    continue;
                }
                if c == b'`' {
                    stack.push(Frame {
                        kind: Mode::Tmpl,
                        quote: 0,
                        depth: 0,
                    });
                    out.push(c);
                    i += 1;
                    continue;
                }
                if c == b'{' {
                    stack.last_mut().expect("stack is never empty").depth += 1;
                } else if c == b'}' {
                    let top_depth = stack.last().expect("stack is never empty").depth;
                    if top_depth == 0 && stack.len() > 1 {
                        stack.pop();
                        out.push(c);
                        i += 1;
                        continue;
                    }
                    if let Some(top) = stack.last_mut() {
                        if top.depth > 0 {
                            top.depth -= 1;
                        }
                    }
                }
                if c == b'/' && i + 1 < script.len() && script[i + 1] == b'/' {
                    let end = find_subslice(script, b"\n", i).unwrap_or(script.len());
                    out.extend_from_slice(&script[i..end]);
                    i = end;
                    continue;
                }
                if c == b'/' && i + 1 < script.len() && script[i + 1] == b'*' {
                    let stop = find_subslice(script, b"*/", i + 2)
                        .map(|end| end + 2)
                        .unwrap_or(script.len());
                    out.extend_from_slice(&script[i..stop]);
                    i = stop;
                    continue;
                }
                if c == b'/' && regex_allowed_after(&out) {
                    if let Some(stop) = regex_literal_end(script, i) {
                        out.extend_from_slice(&script[i..stop]);
                        i = stop;
                        continue;
                    }
                }
            }

            if !is_class_char(c) {
                out.push(c);
                i += 1;
                continue;
            }

            let mut j = i;
            while j < script.len() && is_class_char(script[j]) {
                j += 1;
            }
            let token = &script[i..j];
            let in_string = stack.last().expect("stack is never empty").kind != Mode::Code;
            let after_dot = in_string && i > 0 && script[i - 1] == b'.';
            let selector_position = after_dot
                && (i == 1 || !is_class_char(script[i - 2]) || is_class_chain(script, i - 1));

            if is_stable_hash_shape(token) {
                if let Some(mapped) = self.map.get(token) {
                    out.extend_from_slice(mapped);
                    counters.remapped += 1;
                } else {
                    let tied = if after_dot {
                        self.expand_multi(token)
                    } else {
                        Vec::new()
                    };
                    if !tied.is_empty() {
                        out.pop();
                        out.extend_from_slice(&tied);
                        counters.remapped += 1;
                    } else {
                        out.extend_from_slice(token);
                        counters.unmapped += 1;
                    }
                }
            } else if selector_position && expand_names {
                let expanded = self.expand_name(token);
                if expanded.is_empty() {
                    out.extend_from_slice(token);
                } else {
                    out.pop();
                    out.extend_from_slice(&expanded);
                    counters.expanded += 1;
                }
            } else {
                out.extend_from_slice(token);
            }
            i = j;
        }

        (out, counters)
    }

    pub(crate) fn rewrite(&self, css: &[u8]) -> (Vec<u8>, Stats) {
        let mut counters = Stats::default();
        if !self.active {
            return (css.to_vec(), counters);
        }

        #[derive(Clone, Copy, PartialEq, Eq)]
        enum BlockKind {
            Root,
            Rules,
            Declarations,
            Opaque,
        }

        #[allow(clippy::too_many_arguments)]
        fn rewrite_declaration(
            table: &TableData,
            css: &[u8],
            begin: usize,
            end: usize,
            out: &mut Vec<u8>,
            flushed: &mut usize,
            counters: &mut Stats,
        ) {
            let declaration = &css[begin..end];
            let Some(colon) = declaration.iter().position(|&byte| byte == b':') else {
                return;
            };
            let property: Vec<u8> = trim(&declaration[..colon])
                .iter()
                .map(|byte| byte.to_ascii_lowercase())
                .collect();
            if !is_animation_property(&property) {
                return;
            }
            out.extend_from_slice(&css[*flushed..begin + colon + 1]);
            out.extend_from_slice(
                &table.rewrite_animation_names(&declaration[colon + 1..], counters),
            );
            *flushed = end;
        }

        let mut out = Vec::with_capacity(css.len() + css.len() / 8);
        let mut stack = vec![BlockKind::Root];
        let mut flushed = 0;
        let mut prelude_start = 0;
        let mut i = 0;

        while i < css.len() {
            let c = css[i];

            if c == b'/' && i + 1 < css.len() && css[i + 1] == b'*' {
                i = skip_comment(css, i);
                continue;
            }
            if c == b'"' || c == b'\'' {
                i = skip_string(css, i);
                continue;
            }
            if c == b'\\' {
                i += 2;
                continue;
            }
            if starts_with_url(css, i) {
                i = skip_url(css, i);
                continue;
            }

            if c == b';' {
                if *stack.last().expect("stack is never empty") == BlockKind::Declarations {
                    rewrite_declaration(
                        self,
                        css,
                        prelude_start,
                        i,
                        &mut out,
                        &mut flushed,
                        &mut counters,
                    );
                }
                prelude_start = i + 1;
                i += 1;
                continue;
            }

            if c == b'{' {
                let prelude = &css[prelude_start..i];
                let context = *stack.last().expect("stack is never empty");
                let next;

                if context == BlockKind::Opaque
                    || (context == BlockKind::Declarations && is_custom_property_opening(prelude))
                {
                    next = BlockKind::Opaque;
                } else {
                    let at_rule = at_rule_name(prelude);
                    if !at_rule.is_empty() {
                        let container = K_RULE_CONTAINER_AT_RULES.contains(&at_rule.as_slice());
                        if is_keyframes_at_rule(&at_rule) {
                            out.extend_from_slice(&css[flushed..prelude_start]);
                            out.extend_from_slice(
                                &self.rewrite_animation_names(prelude, &mut counters),
                            );
                            flushed = i;
                            next = BlockKind::Opaque;
                        } else if !container {
                            next = BlockKind::Opaque;
                        } else {
                            next = if context == BlockKind::Declarations {
                                BlockKind::Declarations
                            } else {
                                BlockKind::Rules
                            };
                        }
                    } else {
                        out.extend_from_slice(&css[flushed..prelude_start]);
                        out.extend_from_slice(&self.rewrite_selector(prelude, &mut counters));
                        flushed = i;
                        next = BlockKind::Declarations;
                    }
                }

                stack.push(next);
                prelude_start = i + 1;
                i += 1;
                continue;
            }

            if c == b'}' {
                if *stack.last().expect("stack is never empty") == BlockKind::Declarations {
                    rewrite_declaration(
                        self,
                        css,
                        prelude_start,
                        i,
                        &mut out,
                        &mut flushed,
                        &mut counters,
                    );
                }
                if stack.len() > 1 {
                    stack.pop();
                }
                prelude_start = i + 1;
                i += 1;
                continue;
            }

            i += 1;
        }

        out.extend_from_slice(&css[flushed..]);
        (out, counters)
    }
}

pub(crate) fn scan_class_tokens(css: &[u8]) -> Vec<Vec<u8>> {
    let mut found: std::collections::BTreeSet<Vec<u8>> = std::collections::BTreeSet::new();
    visit_class_tokens(css, |token| {
        found.insert(token.to_vec());
    });
    found.into_iter().collect()
}

pub(crate) fn visit_class_tokens(css: &[u8], mut visit: impl FnMut(&[u8])) {
    let mut i = 0;
    while i < css.len() {
        let c = css[i];
        if c == b'/' && i + 1 < css.len() && css[i + 1] == b'*' {
            i = skip_comment(css, i);
            continue;
        }
        if c == b'"' || c == b'\'' {
            i = skip_string(css, i);
            continue;
        }
        if c == b'\\' {
            i += 2;
            continue;
        }
        if c == b'.' && i + 1 < css.len() && is_class_start(css[i + 1]) {
            let mut j = i + 1;
            while j < css.len() && is_class_char(css[j]) {
                j += 1;
            }
            visit(&css[i + 1..j]);
            i = j;
            continue;
        }
        i += 1;
    }
}

fn error_message(buffer: &[u8]) -> String {
    let end = buffer
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(buffer.len());
    if end == 0 {
        "unknown error".to_string()
    } else {
        String::from_utf8_lossy(&buffer[..end]).into_owned()
    }
}

pub(crate) unsafe fn read_live_classes(
    live_loader: unsafe extern "C" fn(
        *mut core::ffi::c_void,
        *mut *const *const core::ffi::c_char,
        *mut usize,
        *mut core::ffi::c_char,
        usize,
    ) -> i32,
    ctx: *mut core::ffi::c_void,
) -> Result<HashSet<Vec<u8>>, String> {
    use core::ffi::{c_char, CStr};
    use core::ptr;

    let mut err = [0 as c_char; 512];
    let mut items: *const *const c_char = ptr::null();
    let mut count: usize = 0;
    // SAFETY: the FFI handle guarantees `ctx` is valid and the callback writes
    // only to the out pointers and error buffer provided here.
    let status = unsafe { live_loader(ctx, &mut items, &mut count, err.as_mut_ptr(), err.len()) };
    if status != m_ffi::M_OK {
        // SAFETY: `err` is a valid array of `err.len()` `c_char` values.
        let message = error_message(unsafe {
            core::slice::from_raw_parts(err.as_ptr().cast::<u8>(), err.len())
        });
        return Err(message);
    }
    if count == 0 {
        return Ok(HashSet::new());
    }
    if items.is_null() {
        return Err("live class loader returned null pointer".to_string());
    }
    // SAFETY: the callback promises `items` points to `count` NUL-terminated
    // strings valid until it returns; strings are copied immediately.
    let raw_items = unsafe { core::slice::from_raw_parts(items, count) };
    let mut live = HashSet::with_capacity(count);
    for item in raw_items {
        if item.is_null() {
            return Err("live class loader returned null item".to_string());
        }
        // SAFETY: each item is a NUL-terminated string per the callback contract.
        let bytes = unsafe { CStr::from_ptr(*item) }.to_bytes().to_vec();
        live.insert(bytes);
    }
    Ok(live)
}

/// Shared handle state: lazily initialized table data plus the callback context.
pub(crate) struct Remapper {
    pub table_loader: unsafe extern "C" fn(
        *mut core::ffi::c_void,
        *mut *const u8,
        *mut usize,
        *mut core::ffi::c_char,
        usize,
    ) -> i32,
    pub live_source: LiveSource,
    pub ctx: *mut core::ffi::c_void,
    pub cell: OnceLock<TableData>,
}

pub(crate) enum LiveSource {
    Callback(
        unsafe extern "C" fn(
            *mut core::ffi::c_void,
            *mut *const *const core::ffi::c_char,
            *mut usize,
            *mut core::ffi::c_char,
            usize,
        ) -> i32,
    ),
    SteamUi(std::path::PathBuf),
}

// SAFETY: callers share a handle across threads. `OnceLock` serializes
// initialization and invokes the callbacks at most once; the callback context
// is guaranteed by the C++ shim to stay alive for the handle's lifetime and
// only the thread performing initialization mutates it. After initialization,
// `TableData` is immutable and contains only Send + Sync owned values.
unsafe impl Send for Remapper {}
unsafe impl Sync for Remapper {}

impl Remapper {
    pub(crate) fn data(&self) -> &TableData {
        self.cell.get_or_init(||
        {
            let raw = {
                let mut err = [0 as core::ffi::c_char; 512];
                let mut ptr: *const u8 = core::ptr::null();
                let mut len: usize = 0;
                // SAFETY: `ctx` is owned by the C++ shim and valid for the handle lifetime.
                let status = unsafe { (self.table_loader)(self.ctx, &mut ptr, &mut len, err.as_mut_ptr(), err.len()) };
                if status != m_ffi::M_OK
                {
                    // SAFETY: `err` is a valid array of `err.len()` `c_char` values.
                    let message = error_message(unsafe { core::slice::from_raw_parts(err.as_ptr().cast::<u8>(), err.len()) });
                    return TableData::inactive(format!("inactive, failed to load the class table: {message}"));
                }
                if len == 0
                {
                    Vec::new()
                }
                else if ptr.is_null()
                {
                    return TableData::inactive("inactive, failed to load the class table: table loader returned null pointer".to_string());
                }
                else
                {
                    // SAFETY: bytes are valid for `len` bytes until callback returns; copied now.
                    unsafe { core::slice::from_raw_parts(ptr, len) }.to_vec()
                }
            };
            if raw.is_empty()
            {
                return TableData::inactive("inactive, no class table is bundled".to_string());
            }
            let parsed = match parse_table(&raw)
            {
                Ok(parsed) => parsed,
                Err(message) => return TableData::inactive(format!("inactive, failed to load the class table: {message}")),
            };
            match &self.live_source {
                LiveSource::Callback(loader) => {
                    let live = match unsafe { read_live_classes(*loader, self.ctx) } {
                        Ok(live) => live,
                        Err(message) => return TableData::inactive(format!("inactive, failed to load the class table: {message}")),
                    };
                    TableData::from_parsed(parsed, live)
                }
                LiveSource::SteamUi(root) => {
                    let targets: HashSet<&[u8]> = parsed.map.values().map(Vec::as_slice).collect();
                    let mut present = HashSet::new();
                    let mut has_live = false;
                    crate::scan::visit_steam_ui(root, |token| {
                        has_live = true;
                        if let Some(target) = targets.get(token) { present.insert(*target); }
                    });
                    let target_count = targets.len();
                    let count = present.len();
                    TableData::from_coverage(parsed, has_live, count, target_count)
                }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STABLE_A: &str = "_3gY0aBuNR8_NPTpXIYfkby";
    const STABLE_B: &str = "_1IigUZ3GHaZS2Y-3V3T2rT";
    const STABLE_TIED: &str = "_4TiedHashAbcdefghijKLm";
    const STABLE_UNMAPPED: &str = "_2KhPXikozxMpbIRo_6jPxW";

    fn table_json() -> String {
        format!(
            r#"{{"build":1,"map":{{"{STABLE_A}":"cGtmpwuGgRg-","{STABLE_B}":"_9wgVBRkm6zw-"}},"multi":{{"{STABLE_TIED}":["TTTTTTTTTTT-","UUUUUUUUUUU-"],"_2SingleMultiAbcdefghiK":["WWWWWWWWWWW-"],"_3AllInvalidAbcdefghiKL":["1bad","-"],"_5MixedMultiAbcdefghijK":["1bad","ValidOne-","ValidTwo-"]}},"names":{{"Title":["AAAAAAAAAAA-","BBBBBBBBBBB-"],"Solo":["SSSSSSSSSSS-"],"DialogButton":["DDDDDDDDDDD-"],"TitleLive":["AAAAAAAAAAA-"],"gpfocus":["GGGGGGGGGGG-"],"gpfocuswithin":["HHHHHHHHHHH-"],"Focusable":["IIIIIIIIIII-"],"Panel":["JJJJJJJJJJJ-"],"Filtered":["1Invalid","-","--ok","_ok2"],"OnlyInvalid":["1bad"]}}}}"#
        )
    }

    fn beta_live() -> Vec<&'static str> {
        vec![
            "cGtmpwuGgRg-",
            "_9wgVBRkm6zw-",
            "AAAAAAAAAAA-",
            "BBBBBBBBBBB-",
            "SSSSSSSSSSS-",
            "DDDDDDDDDDD-",
            "DialogButton",
            "TitleLive",
        ]
    }

    fn make_table(json: &str, live: &[&str]) -> TableData {
        let parsed = parse_table(json.as_bytes()).expect("valid table");
        let live = live.iter().map(|item| item.as_bytes().to_vec()).collect();
        TableData::from_parsed(parsed, live)
    }

    fn sample_table() -> TableData {
        make_table(&table_json(), &beta_live())
    }

    fn rewrite(data: &TableData, input: &str) -> (String, Stats) {
        let (out, stats) = data.rewrite(input.as_bytes());
        (String::from_utf8(out).unwrap(), stats)
    }

    fn rewrite_script(data: &TableData, input: &str, expand_names: bool) -> (String, Stats) {
        let (out, stats) = data.rewrite_script(input.as_bytes(), expand_names);
        (String::from_utf8(out).unwrap(), stats)
    }

    #[test]
    fn class_character_helpers() {
        for c in b"-_abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
            .iter()
            .copied()
        {
            if c.is_ascii_digit() {
                assert!(!is_class_start(c));
                assert!(is_class_char(c));
            } else {
                assert!(is_class_start(c));
                assert!(is_class_char(c));
            }
        }
        assert!(!is_class_start(b'1'));
        assert!(!is_class_start(b'.'));
        assert!(!is_class_char(b'.'));
        assert!(!is_class_char(0xff));
    }

    #[test]
    fn stable_hash_shape_rules() {
        assert!(is_stable_hash_shape(STABLE_A.as_bytes()));
        assert!(is_stable_hash_shape(STABLE_B.as_bytes()));
        assert!(is_stable_hash_shape(b"NEMXhMlqXOCJwfgWlHXhT"));
        assert!(!is_stable_hash_shape(b"_"));
        assert!(!is_stable_hash_shape(b"BroadcastDetailsSection"));
        assert!(!is_stable_hash_shape(b"abcdefghijklmnopqrstu"));
        assert!(!is_stable_hash_shape(b"abcdefghijklmnopqrstuvwx"));
        assert!(is_stable_hash_shape(b"ABCDEFGabcdefghijklmno"));
        assert!(!is_stable_hash_shape(b"ABCDEFabcdefghijklmnopq"));
        assert!(is_stable_hash_shape(b"ABCDEFGHIJKLMNOPQRSTU"));
        assert!(is_stable_hash_shape(b"NEMXhMlqXOCJwfgWlHXh_"));
        assert!(!is_stable_hash_shape(b"CustomCSSABCDEFGHIJKLM"));
        assert!(is_stable_hash_shape(b"abcdefghijklmnopqrst1"));
        assert!(!is_stable_hash_shape(b"_3gY0aBuNR8_NPTpXIYfkby!"));
    }

    #[test]
    fn valid_identifier_rules() {
        assert!(!is_valid_identifier(b""));
        assert!(!is_valid_identifier(b"-"));
        assert!(is_valid_identifier(b"-a"));
        assert!(is_valid_identifier(b"--"));
        assert!(is_valid_identifier(b"-_"));
        assert!(!is_valid_identifier(b"-1"));
        assert!(is_valid_identifier(b"_"));
        assert!(is_valid_identifier(b"A"));
        assert!(!is_valid_identifier(b"1a"));
        assert!(is_valid_identifier(b"a b"));
        assert!(!is_valid_identifier(&[0xff, b'a']));
    }

    #[test]
    fn skipping_helpers_match_original() {
        let text = b"\"a\\\"b\" tail 'it\\'s'";
        assert_eq!(skip_string(text, 0), 6);
        assert_eq!(skip_string(b"'it\\'s' rest", 0), 7);
        assert_eq!(skip_string(b"\"unterminated", 0), 13);
        assert_eq!(skip_string(b"\"trailing\\", 0), 10);

        let comment = b"/* a */ x /* unterminated";
        assert_eq!(skip_comment(comment, 0), 7);
        assert_eq!(skip_comment(comment, 8), comment.len());

        let url = b"url( a.png ) tail";
        assert_eq!(skip_url(url, 0), 12);
        assert_eq!(skip_url(b"url(\"quoted.png\")", 0), 4);
        assert_eq!(skip_url(b"url(unclosed", 0), 12);
        assert_eq!(skip_url(b"url(a\\)b)", 0), 9);

        assert!(starts_with_url(b"url(x)", 0));
        assert!(starts_with_url(b"URL(x)", 0));
        assert!(starts_with_url(b"a url(x)", 2));
        assert!(!starts_with_url(b"myurl(x)", 2));
        assert!(!starts_with_url(b"-url(x)", 1));
        assert!(!starts_with_url(b"_url(x)", 1));
        assert!(!starts_with_url(b"urls(x)", 0));
        assert!(!starts_with_url(b"url", 0));
    }

    #[test]
    fn trim_at_rules_and_properties() {
        assert_eq!(trim(b" \t\r\n\x0b\x0cvalue \t\n"), b"value");
        assert_eq!(trim(b"\x20\x20"), b"");
        assert_eq!(at_rule_name(b"  @MEDIA (x) "), b"media");
        assert_eq!(
            at_rule_name(b"@-WebKit-KeyFrames foo"),
            b"-webkit-keyframes"
        );
        assert_eq!(at_rule_name(b"not-an-at-rule"), b"");
        assert_eq!(at_rule_name(b"@"), b"");
        assert_eq!(at_rule_name(b"@media2"), b"media2");

        assert!(is_animation_property(b"animation"));
        assert!(is_animation_property(b"animation-name"));
        assert!(is_animation_property(b"-webkit-animation"));
        assert!(is_animation_property(b"-webkit-animation-name"));
        assert!(!is_animation_property(b"transition"));
        assert!(!is_animation_property(b"animation-duration"));

        assert!(is_keyframes_at_rule(b"keyframes"));
        assert!(is_keyframes_at_rule(b"-webkit-keyframes"));
        assert!(is_keyframes_at_rule(b"xxkeyframes"));
        assert!(!is_keyframes_at_rule(b"keyframe"));
        assert!(!is_keyframes_at_rule(b"mykeyframesx"));

        assert!(is_custom_property_opening(b" --foo: "));
        assert!(is_custom_property_opening(b"--:"));
        assert!(!is_custom_property_opening(b"--foo: red"));
        assert!(!is_custom_property_opening(b"--foo"));
        assert!(!is_custom_property_opening(b"-x:"));
        assert!(!is_custom_property_opening(b"--"));

        assert!(is_class_chain(b".a.b", 2));
        assert!(is_class_chain(b"x.a.b", 3));
        assert!(!is_class_chain(b"a/b.Title", 3));
        assert!(!is_class_chain(b"file.Solo", 4));
        assert!(is_class_chain(b"..a.b", 3));
    }

    #[test]
    fn table_parsing_matches_nlohmann_shape_quirks() {
        let parsed = parse_table(table_json().as_bytes()).unwrap();
        assert_eq!(parsed.build, 1);
        assert_eq!(parsed.map.len(), 2);
        assert_eq!(parsed.multi.len(), 4);
        assert_eq!(parsed.names.len(), 10);

        let parsed = parse_table(br#"{"map":{},"names":{}}"#).unwrap();
        assert_eq!(parsed.build, 0);

        let parsed = parse_table(br#"{"build":1.5,"map":{},"names":{}}"#).unwrap();
        assert_eq!(parsed.build, 1);

        let parsed = parse_table(br#"{"build":18446744073709551615,"map":{},"names":{}}"#).unwrap();
        assert_eq!(parsed.build, -1);

        let parsed = parse_table(br#"{"build":1,"map":["a","b"],"names":{}}"#).unwrap();
        assert_eq!(parsed.map.get(b"0".as_slice()).unwrap(), b"a");
        assert_eq!(parsed.map.get(b"1".as_slice()).unwrap(), b"b");

        let parsed = parse_table(br#"{"build":1,"map":"foo","names":{}}"#).unwrap();
        assert_eq!(parsed.map.get(b"".as_slice()).unwrap(), b"foo");

        let parsed = parse_table(br#"{"build":1,"map":null,"names":{}}"#).unwrap();
        assert!(parsed.map.is_empty());

        let parsed = parse_table(br#"{"build":1,"map":{},"multi":null,"names":null}"#).unwrap();
        assert!(parsed.multi.is_empty());
        assert!(parsed.names.is_empty());

        let parsed =
            parse_table(br#"{"build":1,"map":{},"multi":[["a","b"],["c"]],"names":[["n"]]}"#)
                .unwrap();
        assert_eq!(
            parsed.multi.get(b"0".as_slice()).unwrap(),
            &vec![b"a".to_vec(), b"b".to_vec()]
        );
        assert_eq!(
            parsed.multi.get(b"1".as_slice()).unwrap(),
            &vec![b"c".to_vec()]
        );
        assert_eq!(
            parsed.names.get(b"0".as_slice()).unwrap(),
            &vec![b"n".to_vec()]
        );

        assert!(parse_table(b"{not json").unwrap_err().contains("json:"));
        assert!(parse_table(br#"{"build":1,"names":{}}"#)
            .unwrap_err()
            .contains("'map'"));
        assert!(parse_table(br#"{"build":1,"map":{}}"#)
            .unwrap_err()
            .contains("'names'"));
        assert!(parse_table(br#"{"build":"1","map":{},"names":{}}"#)
            .unwrap_err()
            .contains("number"));
        assert!(parse_table(br#"{"build":true,"map":{},"names":{}}"#)
            .unwrap_err()
            .contains("number"));
        assert!(parse_table(br#"{"build":1,"map":123,"names":{}}"#)
            .unwrap_err()
            .contains("string"));
        assert!(parse_table(br#"{"build":1,"map":{"a":123},"names":{}}"#)
            .unwrap_err()
            .contains("string"));
        assert!(
            parse_table(br#"{"build":1,"map":{},"multi":"x","names":{}}"#)
                .unwrap_err()
                .contains("array")
        );
        assert!(
            parse_table(br#"{"build":1,"map":{},"multi":[null],"names":{}}"#)
                .unwrap_err()
                .contains("array")
        );
        assert!(parse_table(br#"{"build":1,"map":{},"names":"x"}"#)
            .unwrap_err()
            .contains("array"));
        assert!(parse_table(br#"[]"#).unwrap_err().contains("array"));
        assert!(parse_table(br#"{"build":1,"map":{},"names":{}}"#).is_ok());

        let parsed = parse_table(br#"{"build":1,"map":{"a":123},"names":{}}"#).unwrap_err();
        assert!(parsed.contains("type must be string, but is number"));
        let parsed = parse_table(br#"{"build":"1","map":{},"names":{}}"#).unwrap_err();
        assert!(parsed.contains("type must be number, but is string"));
    }

    #[test]
    fn status_and_active_shapes() {
        let data = sample_table();
        assert!(data.active);
        assert_eq!(
            data.status,
            "active for table build 1 (2/2 mapped classes present)"
        );

        let parsed = parse_table(br#"{"build":7,"map":{"a":"b"},"names":{}}"#).unwrap();
        let data =
            TableData::from_parsed(parsed, [b"somethingelse".to_vec()].into_iter().collect());
        assert!(data.active);
        assert_eq!(data.status, "active for table build 7 (0/1 mapped classes present, the table is out of date for this Steam UI)");

        let parsed = parse_table(br#"{"build":7,"map":{"a":"b"},"names":{}}"#).unwrap();
        let data = TableData::from_parsed(parsed, [b"b".to_vec()].into_iter().collect());
        assert_eq!(
            data.status,
            "active for table build 7 (1/1 mapped classes present)"
        );

        let parsed = parse_table(br#"{"build":7,"map":{},"names":{}}"#).unwrap();
        let data = TableData::from_parsed(parsed, [b"x".to_vec()].into_iter().collect());
        assert!(!data.active);
        assert_eq!(data.status, "inactive, the class table is empty");

        let parsed = parse_table(br#"{"map":{"a":"b"},"names":{}}"#).unwrap();
        let data = TableData::from_parsed(parsed, HashSet::new());
        assert!(!data.active);
        assert_eq!(
            data.status,
            "inactive, this Steam UI does not use the module build"
        );

        let data = TableData::inactive("inactive, no class table is bundled".to_string());
        assert!(!data.active);
    }

    #[test]
    fn expansions_match_original() {
        let data = sample_table();
        assert_eq!(
            data.expand_multi(STABLE_TIED.as_bytes()),
            b":is(.TTTTTTTTTTT-,.UUUUUUUUUUU-)"
        );
        assert_eq!(
            data.expand_multi(b"_2SingleMultiAbcdefghiK"),
            b".WWWWWWWWWWW-"
        );
        assert_eq!(data.expand_multi(b"_3AllInvalidAbcdefghiKL"), b"");
        assert_eq!(
            data.expand_multi(b"_5MixedMultiAbcdefghijK"),
            b":is(.ValidOne-,.ValidTwo-)"
        );
        assert_eq!(data.expand_multi(b"nope"), b"");

        assert_eq!(
            data.expand_name(b"Title"),
            b":is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-)"
        );
        assert_eq!(data.expand_name(b"Solo"), b":is(.Solo,.SSSSSSSSSSS-)");
        assert_eq!(
            data.expand_name(b"DialogButton"),
            b":is(.DialogButton,.DDDDDDDDDDD-)"
        );
        assert_eq!(
            data.expand_name(b"TitleLive"),
            b":is(.TitleLive,.AAAAAAAAAAA-)"
        );
        assert_eq!(data.expand_name(b"gpfocus"), b"");
        assert_eq!(data.expand_name(b"gpfocuswithin"), b"");
        assert_eq!(data.expand_name(b"Focusable"), b"");
        assert_eq!(data.expand_name(b"Panel"), b"");
        assert_eq!(data.expand_name(b"Filtered"), b":is(.Filtered,.--ok,._ok2)");
        assert_eq!(data.expand_name(b"OnlyInvalid"), b".OnlyInvalid");
        assert_eq!(data.expand_name(b"Missing"), b"");
    }

    #[test]
    fn css_rewrites_selectors_and_declarations() {
        let data = sample_table();
        let (out, stats) = rewrite(&data, &format!(".{STABLE_A} {{ color: red; }}"));
        assert_eq!(out, ".cGtmpwuGgRg- { color: red; }");
        assert_eq!(
            stats,
            Stats {
                remapped: 1,
                expanded: 0,
                unmapped: 0
            }
        );

        let (out, _) = rewrite(
            &data,
            &format!(".{STABLE_A}.{STABLE_B}:not(.{STABLE_A}) .{STABLE_B}:hover{{margin:0}}"),
        );
        assert_eq!(
            out,
            ".cGtmpwuGgRg-._9wgVBRkm6zw-:not(.cGtmpwuGgRg-) ._9wgVBRkm6zw-:hover{margin:0}"
        );

        assert_eq!(
            rewrite(&data, ".Title{a:b}").0,
            ":is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-){a:b}"
        );
        assert_eq!(
            rewrite(&data, ".Solo{a:b}").0,
            ":is(.Solo,.SSSSSSSSSSS-){a:b}"
        );
        assert_eq!(
            rewrite(&data, ".DialogButton{a:b}").0,
            ":is(.DialogButton,.DDDDDDDDDDD-){a:b}"
        );
        assert_eq!(
            rewrite(&data, ".TitleLive{a:b}").0,
            ":is(.TitleLive,.AAAAAAAAAAA-){a:b}"
        );
        assert_eq!(rewrite(&data, ".gpfocus{a:b}").0, ".gpfocus{a:b}");
        assert_eq!(
            rewrite(&data, ".BroadcastDetailsSection { a: b }")
                .1
                .unmapped,
            0
        );

        let css = format!(".{STABLE_UNMAPPED}{{a:b}}");
        let (out, stats) = rewrite(&data, &css);
        assert_eq!(out, css);
        assert_eq!(
            stats,
            Stats {
                remapped: 0,
                expanded: 0,
                unmapped: 1
            }
        );

        let css = "/* header */\n:root {\n\t--a: 1px !important;\n}\n\n.plain > .other  ,  .more {\n  color:  red ;\n}\n";
        assert_eq!(rewrite(&data, css).0, css);

        let css = format!(".x{{content:\".{STABLE_A}\";background:url(.{STABLE_A}.png);background:url('.{STABLE_A}');--v:.{STABLE_A}}}");
        assert_eq!(rewrite(&data, &css).0, css);

        let css = format!("[class*=\".{STABLE_A}\"], /* .{STABLE_A} */ [class^='x']{{a:b}}");
        assert_eq!(rewrite(&data, &css).0, css);

        let out = rewrite(
            &data,
            &format!("@media (min-width: 1.5em) {{ .{STABLE_A} {{ a: b }} }}"),
        )
        .0;
        assert_eq!(out, "@media (min-width: 1.5em) { .cGtmpwuGgRg- { a: b } }");

        let css = "@keyframes spin { from { transform: rotate(0deg) } 50% { opacity: .5 } to { transform: rotate(360deg) } }@font-face { font-family: x; src: url(a.woff2) }";
        assert_eq!(rewrite(&data, css).0, css);

        let (out, stats) = rewrite(
            &data,
            &format!(".x {{ animation: {STABLE_A} 0.75s ease-in !important; animation-name: {STABLE_B}; color: red }}"),
        );
        assert_eq!(out, ".x { animation: cGtmpwuGgRg- 0.75s ease-in !important; animation-name: _9wgVBRkm6zw-; color: red }");
        assert_eq!(stats.remapped, 2);

        assert_eq!(
            rewrite(
                &data,
                &format!("@keyframes {STABLE_A} {{ from {{ opacity: 0 }} to {{ opacity: 1 }} }}")
            )
            .0,
            "@keyframes cGtmpwuGgRg- { from { opacity: 0 } to { opacity: 1 } }"
        );
        assert_eq!(
            rewrite(
                &data,
                &format!("@-webkit-keyframes {STABLE_A}{{from{{opacity:0}}}}")
            )
            .0,
            "@-webkit-keyframes cGtmpwuGgRg-{from{opacity:0}}"
        );

        let css = format!(
            ".x {{ content: \"{STABLE_A}\"; font-family: {STABLE_A}; --name: {STABLE_A} }}"
        );
        assert_eq!(rewrite(&data, &css).0, css);

        assert_eq!(
            rewrite(&data, &format!(".x{{animation:{STABLE_A} 1s}}")).0,
            ".x{animation:cGtmpwuGgRg- 1s}"
        );
        let out = rewrite(
            &data,
            &format!(".{STABLE_A} {{ color: red; .{STABLE_B} {{ color: blue }} &:hover {{ color: green }} }}"),
        )
        .0;
        assert_eq!(
            out,
            ".cGtmpwuGgRg- { color: red; ._9wgVBRkm6zw- { color: blue } &:hover { color: green } }"
        );

        let css = format!(".x {{ --blob: {{ .{STABLE_A} }}; color: red }}");
        assert_eq!(rewrite(&data, &css).0, css);

        let once = rewrite(
            &data,
            &format!(".{STABLE_A} .{STABLE_B}, .Title {{ a: b }}"),
        )
        .0;
        assert_eq!(rewrite(&data, &once).0, once);

        let _ = rewrite(&data, &format!(".{STABLE_A} {{ color: red"));
        let _ = rewrite(&data, &format!("}}}}}} .{STABLE_A} {{{{{{\" unterminated"));
        let _ = rewrite(&data, ".x {\" unterminated");
        assert_eq!(rewrite(&data, "").0, "");

        let (out, stats) = rewrite(&data, &format!(".{STABLE_TIED} .x {{ a: b }}"));
        assert_eq!(out, ":is(.TTTTTTTTTTT-,.UUUUUUUUUUU-) .x { a: b }");
        assert_eq!(stats.remapped, 1);
        assert_eq!(stats.unmapped, 0);

        let css = format!(".{STABLE_A} .x {{ color: red }}");
        let (out, stats) = rewrite(&data, &css);
        assert_eq!(out, ".cGtmpwuGgRg- .x { color: red }");
        assert_eq!(stats.remapped, 1);
    }

    #[test]
    fn css_escapes_opaque_blocks_and_at_rules() {
        let data = sample_table();
        let css = format!(r".\{STABLE_A} .a\ b {{ color: red }}");
        let (out, stats) = rewrite(&data, &css);
        assert_eq!(out, css);
        assert_eq!(stats, Stats::default());

        let css = format!(r#"[data-x=".{{}}"] .{STABLE_A} {{ color: red }}"#);
        let (out, stats) = rewrite(&data, &css);
        assert_eq!(out, r#"[data-x=".{}"] .cGtmpwuGgRg- { color: red }"#);
        assert_eq!(stats.remapped, 1);

        let css = format!("@supports (display: grid) {{ .{STABLE_A} {{ display: grid }} }}");
        assert_eq!(
            rewrite(&data, &css).0,
            "@supports (display: grid) { .cGtmpwuGgRg- { display: grid } }"
        );

        let css = format!("@font-face {{ src: url(.{STABLE_A}); }}");
        assert_eq!(rewrite(&data, &css).0, css);

        let css = format!("@layer x {{ @media screen {{ .{STABLE_A} {{ a: b }} }} }}");
        assert_eq!(
            rewrite(&data, &css).0,
            "@layer x { @media screen { .cGtmpwuGgRg- { a: b } } }"
        );

        let css = format!("@scope (.x) {{ .{STABLE_B} {{ a: b }} }}");
        assert_eq!(
            rewrite(&data, &css).0,
            "@scope (.x) { ._9wgVBRkm6zw- { a: b } }"
        );

        let css = format!("@starting-style {{ .{STABLE_B} {{ a: b }} }}");
        assert_eq!(
            rewrite(&data, &css).0,
            "@starting-style { ._9wgVBRkm6zw- { a: b } }"
        );

        let css = format!("@keyframes {STABLE_A} {{ from {{ animation-name: {STABLE_B} }} }}");
        assert_eq!(
            rewrite(&data, &css).0,
            format!("@keyframes cGtmpwuGgRg- {{ from {{ animation-name: {STABLE_B} }} }}")
        );

        let css = format!(
            ".x {{ animation: {STABLE_A} 1s }}@keyframes {STABLE_B} {{ from {{ opacity: 0 }} }}"
        );
        let (out, stats) = rewrite(&data, &css);
        assert_eq!(
            out,
            ".x { animation: cGtmpwuGgRg- 1s }@keyframes _9wgVBRkm6zw- { from { opacity: 0 } }"
        );
        assert_eq!(stats.remapped, 2);

        let css =
            ".x { --blob: { .a { .b { color: red } } }; animation: _3gY0aBuNR8_NPTpXIYfkby 1s }";
        let (out, stats) = rewrite(&data, css);
        assert_eq!(
            out,
            ".x { --blob: { .a { .b { color: red } } }; animation: cGtmpwuGgRg- 1s }"
        );
        assert_eq!(stats.remapped, 1);

        let css = format!("@unknown {{ .{STABLE_A} {{ animation: {STABLE_A} 1s }} }}");
        let (out, stats) = rewrite(&data, &css);
        assert_eq!(out, css);
        assert_eq!(stats, Stats::default());

        let css = format!(".{STABLE_A} {{ background: url( .{STABLE_B} ); color: red }}");
        let (out, stats) = rewrite(&data, &css);
        assert_eq!(
            out,
            format!(".cGtmpwuGgRg- {{ background: url( .{STABLE_B} ); color: red }}")
        );
        assert_eq!(stats.remapped, 1);
    }

    #[test]
    fn css_invalid_mapped_identifier_falls_through() {
        let json = r#"{"build":1,"map":{"_5InvalidMapAbcdefghijK":"1notvalid"},"names":{}}"#;
        let data = make_table(json, &["1notvalid"]);
        let css = "._5InvalidMapAbcdefghijK { a: b }";
        let (out, stats) = rewrite(&data, css);
        assert_eq!(out, css);
        assert_eq!(
            stats,
            Stats {
                remapped: 0,
                expanded: 0,
                unmapped: 1
            }
        );
        let (out, stats) = rewrite(&data, "a { animation: _5InvalidMapAbcdefghijK 1s }");
        assert_eq!(out, "a { animation: 1notvalid 1s }");
        assert_eq!(
            stats,
            Stats {
                remapped: 1,
                expanded: 0,
                unmapped: 0
            }
        );
    }

    #[test]
    fn css_inactive_returns_input_and_zero_stats() {
        let data = TableData::inactive("inactive".to_string());
        let input = format!(".{STABLE_A}{{a:b}}");
        let (out, stats) = rewrite(&data, &input);
        assert_eq!(out, input);
        assert_eq!(stats, Stats::default());
    }

    #[test]
    fn script_rewrites_match_original() {
        let data = sample_table();
        let script =
            format!("document.querySelector('.{STABLE_A}.{STABLE_B} .{STABLE_UNMAPPED}');");
        let (out, stats) = rewrite_script(&data, &script, true);
        assert_eq!(
            out,
            format!("document.querySelector('.cGtmpwuGgRg-._9wgVBRkm6zw- .{STABLE_UNMAPPED}');")
        );
        assert_eq!(
            stats,
            Stats {
                remapped: 2,
                expanded: 0,
                unmapped: 1
            }
        );

        let script =
            format!("const x = 'prefix{STABLE_A}'; el.classList.add('plain-name'); // done");
        assert_eq!(rewrite_script(&data, &script, true).0, script);

        let inactive = TableData::inactive("inactive".to_string());
        let script = format!("'.{STABLE_A}'");
        assert_eq!(rewrite_script(&inactive, &script, true).1, Stats::default());

        let (out, stats) = rewrite_script(
            &data,
            "el.querySelector('.Solo .DialogButton'); a.querySelector(\".Title\");",
            true,
        );
        assert_eq!(out, "el.querySelector(':is(.Solo,.SSSSSSSSSSS-) :is(.DialogButton,.DDDDDDDDDDD-)'); a.querySelector(\":is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-)\");");
        assert_eq!(stats.expanded, 3);

        let source = format!("includes(\"().Title\");q(\".{STABLE_A}\");q(\".Title\")");
        assert_eq!(
            rewrite_script(&data, &source, false).0,
            "includes(\"().Title\");q(\".cGtmpwuGgRg-\");q(\".Title\")"
        );
        assert_eq!(
            rewrite_script(&data, &source, true).0,
            "includes(\"():is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-)\");q(\".cGtmpwuGgRg-\");q(\":is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-)\")"
        );

        assert_eq!(
            rewrite_script(&data, &format!("q('.{STABLE_A}.Solo')"), true).0,
            "q('.cGtmpwuGgRg-:is(.Solo,.SSSSSSSSSSS-)')"
        );

        let script = "const v = obj.Solo; const f = 'file.Solo'; const g = 'a/b.Title';";
        assert_eq!(rewrite_script(&data, script, true).0, script);

        let script = "// find '.Solo' here\n/* '.Title' */ run();";
        assert_eq!(rewrite_script(&data, script, true).0, script);

        assert_eq!(
            rewrite_script(&data, &format!("q('.{STABLE_TIED}')"), true).0,
            "q(':is(.TTTTTTTTTTT-,.UUUUUUUUUUU-)')"
        );
        let bare = format!("el.classList.add('{STABLE_TIED}')");
        assert_eq!(rewrite_script(&data, &bare, true).0, bare);

        let script = "const s = `div${CssClassNames.UserPanel.Solo} > div`; run(`${a.Solo}`);";
        assert_eq!(rewrite_script(&data, script, true).0, script);
        assert_eq!(
            rewrite_script(&data, "q(`.Solo ${x.Title} .Solo`)", true).0,
            "q(`:is(.Solo,.SSSSSSSSSSS-) ${x.Title} :is(.Solo,.SSSSSSSSSSS-)`)"
        );
        let script = "const s = `a ${ f(`b ${ g('.Solo') } c`, {k: 1}) } .Solo`;";
        assert_eq!(
            rewrite_script(&data, script, true).0,
            "const s = `a ${ f(`b ${ g(':is(.Solo,.SSSSSSSSSSS-)') } c`, {k: 1}) } :is(.Solo,.SSSSSSSSSSS-)`;"
        );
        assert_eq!(
            rewrite_script(&data, &format!("const s = `${{'.{STABLE_A}'}}`;"), true).0,
            "const s = `${'.cGtmpwuGgRg-'}`;"
        );

        let script =
            format!("const a = '.{STABLE_A}\nconst b = `.{STABLE_B} ${{ q('.Solo')\n/* .Title");
        let (_, stats) = rewrite_script(&data, &script, true);
        assert_eq!(stats.remapped, 2);
        assert_eq!(stats.expanded, 1);
    }

    #[test]
    fn script_template_and_comment_edges() {
        let data = sample_table();
        let script = "const f = 'escaped \\' .Solo'; const g = \"double \\\" .Title\";";
        let (out, stats) = rewrite_script(&data, script, true);
        assert_eq!(out, "const f = 'escaped \\' :is(.Solo,.SSSSSSSSSSS-)'; const g = \"double \\\" :is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-)\";");
        assert_eq!(stats.expanded, 2);

        let script = "// line comment .Solo\n/* block .Title */\nconst x = '.Solo';";
        let (out, stats) = rewrite_script(&data, script, true);
        assert_eq!(
            out,
            "// line comment .Solo\n/* block .Title */\nconst x = ':is(.Solo,.SSSSSSSSSSS-)';"
        );
        assert_eq!(stats.expanded, 1);

        let script = "const s = `${ {a: {b: '.Solo'}}.a.b } .Title`;";
        let (out, stats) = rewrite_script(&data, script, true);
        assert_eq!(
            out,
            "const s = `${ {a: {b: ':is(.Solo,.SSSSSSSSSSS-)'}}.a.b } :is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-)`;"
        );
        assert_eq!(stats.expanded, 2);

        let script = "const s = `a ${ x } // .Solo`;";
        let (out, stats) = rewrite_script(&data, script, true);
        assert_eq!(out, "const s = `a ${ x } // :is(.Solo,.SSSSSSSSSSS-)`;");
        assert_eq!(stats.expanded, 1);

        let script = format!("const a = '.{STABLE_A}\n");
        let (out, stats) = rewrite_script(&data, &script, true);
        assert_eq!(out, "const a = '.cGtmpwuGgRg-\n");
        assert_eq!(stats.remapped, 1);
        let script = format!("const b = `.{STABLE_B} ${{ q('.Solo')\n");
        let (out, stats) = rewrite_script(&data, &script, true);
        assert_eq!(
            out,
            "const b = `._9wgVBRkm6zw- ${ q(':is(.Solo,.SSSSSSSSSSS-)')\n"
        );
        assert_eq!(stats.remapped, 1);
        assert_eq!(stats.expanded, 1);
        let script = "/* .Title";
        assert_eq!(rewrite_script(&data, script, true).0, script);

        let script = format!("q('.{STABLE_A}");
        let (out, stats) = rewrite_script(&data, &script, true);
        assert_eq!(out, "q('.cGtmpwuGgRg-");
        assert_eq!(stats.remapped, 1);
    }

    #[test]
    fn script_letter_only_hash_and_chained_names() {
        let letters = "NEMXhMlqXOCJwfgWlHXhT";
        let json = format!(r#"{{"build":1,"map":{{"{letters}":"jxUdB556VLE-"}},"names":{{}}}}"#);
        let data = make_table(&json, &["jxUdB556VLE-"]);
        assert!(data.active);
        assert_eq!(
            rewrite(&data, &format!(".{letters} {{ a: b }}")).0,
            ".jxUdB556VLE- { a: b }"
        );
        assert_eq!(
            rewrite_script(&data, &format!("q('.{letters}')"), true).0,
            "q('.jxUdB556VLE-')"
        );
        assert_eq!(
            rewrite_script(&data, &format!("const {letters} = 1;"), true).0,
            "const jxUdB556VLE- = 1;"
        );

        let data = sample_table();
        let (out, stats) = rewrite_script(&data, ".BroadcastDetailsSection", true);
        assert_eq!(out, ".BroadcastDetailsSection");
        assert_eq!(stats, Stats::default());

        let script = format!("q('.{STABLE_A}.Title'); q('.Title:is(.Solo)');");
        let (out, stats) = rewrite_script(&data, &script, true);
        assert_eq!(out, "q('.cGtmpwuGgRg-:is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-)'); q(':is(.Title,.AAAAAAAAAAA-,.BBBBBBBBBBB-):is(:is(.Solo,.SSSSSSSSSSS-))');");
        assert_eq!(stats.remapped, 1);
        assert_eq!(stats.expanded, 3);
    }

    #[test]
    fn scan_class_tokens_matches_original() {
        let found = scan_class_tokens(b".a .b-c{content:\".hidden\"} /* .commented */ .d_e:hover");
        let found: Vec<String> = found
            .into_iter()
            .map(|t| String::from_utf8(t).unwrap())
            .collect();
        assert_eq!(found, vec!["a", "b-c", "d_e"]);

        let found = scan_class_tokens(b".a.b.c .x-y ._z .-w .9digits .0");
        let found: Vec<String> = found
            .into_iter()
            .map(|t| String::from_utf8(t).unwrap())
            .collect();
        assert_eq!(found, vec!["-w", "_z", "a", "b", "c", "x-y"]);

        let found = scan_class_tokens(b".\\31 23-escaped, .escaped\\.dot { a: b }");
        let found: Vec<String> = found
            .into_iter()
            .map(|t| String::from_utf8(t).unwrap())
            .collect();
        assert_eq!(found, vec!["escaped"]);

        assert!(scan_class_tokens(b"").is_empty());
        assert!(scan_class_tokens(b"\".a unterminated").is_empty());
        assert!(scan_class_tokens(b"/* .a unterminated").is_empty());
    }

    #[test]
    fn utf8_and_crlf_bytes_roundtrip() {
        let data = sample_table();
        let input = format!("/* \u{4e2d}\u{6587} */\r\n.{STABLE_A} {{\r\n  content: \"\u{4e2d}\u{6587}\";\r\n}}\r\n");
        let expected = "/* \u{4e2d}\u{6587} */\r\n.cGtmpwuGgRg- {\r\n  content: \"\u{4e2d}\u{6587}\";\r\n}\r\n".to_string();
        let (out, stats) = rewrite(&data, &input);
        assert_eq!(out, expected);
        assert_eq!(stats.remapped, 1);

        let bytes: &[u8] = b".\xff\xfe { color: red }";
        let (out, stats) = data.rewrite(bytes);
        assert_eq!(out, bytes);
        assert_eq!(stats, Stats::default());
    }
}
