//! Runtime dependency rules, evaluated from borrowed C++ metadata in one call.

use core::ffi::c_char;
use m_ffi::{guard_ffi, write_output, MError};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

pub const M_PLUGIN_RUNTIME_UNMET: u32 = 0;
pub const M_PLUGIN_RUNTIME_DEPENDENTS: u32 = 1;
pub const M_PLUGIN_RUNTIME_PRUNE: u32 = 2;
pub const M_PLUGIN_RUNTIME_DEFERRED: u32 = 3;

/// Borrowed UTF-8 text. The caller retains ownership until evaluation returns.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MPluginText {
    pub data: *const u8,
    pub len: usize,
}

/// Runtime metadata. Only STAR plugins supply dependency arrays; loose plugins
/// can still be targets. Arrays and their strings are borrowed for one call.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct MPluginRuntimeEntry {
    pub name: MPluginText,
    pub version: MPluginText,
    pub required: *const MPluginText,
    pub required_len: usize,
    pub optional: *const MPluginText,
    pub optional_len: usize,
    pub enabled: u8,
    pub can_defer: u8,
}

struct Plugin<'a> {
    name: &'a str,
    version: &'a str,
    required: Vec<&'a str>,
    optional: Vec<&'a str>,
    enabled: bool,
    can_defer: bool,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
struct Removal<'a> {
    index: usize,
    unmet: Vec<&'a str>,
}

fn name_of(spec: &str) -> &str {
    spec.split_once('@').map_or(spec, |(name, _)| name)
}

fn active_versions<'a>(plugins: &[Plugin<'a>]) -> HashMap<&'a str, &'a str> {
    let mut active = HashMap::with_capacity(plugins.len());
    for plugin in plugins.iter().filter(|plugin| plugin.enabled) {
        active.entry(plugin.name).or_insert(plugin.version);
    }
    active
}

fn unmet<'a>(specs: &[&'a str], active: &HashMap<&str, &str>) -> Vec<&'a str> {
    specs
        .iter()
        .filter_map(|&spec| {
            let (name, range) = spec.split_once('@').unwrap_or((spec, ""));
            match active.get(name) {
                Some(version) if range.is_empty() || m_semver::satisfies(version, range) => None,
                _ => Some(name),
            }
        })
        .collect()
}

fn reverse_requirements<'a>(plugins: &[Plugin<'a>]) -> HashMap<&'a str, Vec<usize>> {
    let mut reverse: HashMap<&str, Vec<usize>> = HashMap::new();
    for (index, plugin) in plugins.iter().enumerate() {
        for spec in &plugin.required {
            reverse.entry(name_of(spec)).or_default().push(index);
        }
    }
    reverse
}

// The (pass, index) queue preserves the old left-to-right scan order, including
// its diagnostics, without rescanning every unrelated plugin after each pass.
fn schedule(
    queue: &mut BTreeSet<(usize, usize)>,
    reverse: &HashMap<&str, Vec<usize>>,
    name: &str,
    pass: usize,
    after: Option<usize>,
) {
    if let Some(indices) = reverse.get(name) {
        for &index in indices {
            let next_pass = pass + usize::from(after.is_some_and(|current| index <= current));
            queue.insert((next_pass, index));
        }
    }
}

fn dependents(plugins: &[Plugin<'_>], target: &str) -> Vec<usize> {
    let reverse = reverse_requirements(plugins);
    let mut affected = HashSet::from([target]);
    let mut queue = BTreeSet::new();
    schedule(&mut queue, &reverse, target, 0, None);
    let mut result = Vec::new();
    while let Some((pass, index)) = queue.pop_first() {
        let plugin = &plugins[index];
        if !plugin.enabled || !affected.insert(plugin.name) {
            continue;
        }
        result.push(index);
        schedule(&mut queue, &reverse, plugin.name, pass, Some(index));
    }
    result
}

fn prune<'a>(plugins: &[Plugin<'a>]) -> Vec<Removal<'a>> {
    let mut active = active_versions(plugins);
    let reverse = reverse_requirements(plugins);
    let mut queue: BTreeSet<_> = (0..plugins.len()).map(|index| (0, index)).collect();
    let mut removed = vec![false; plugins.len()];
    let mut result = Vec::new();
    while let Some((pass, index)) = queue.pop_first() {
        let plugin = &plugins[index];
        if removed[index] || !active.contains_key(plugin.name) {
            continue;
        }
        let missing = unmet(&plugin.required, &active);
        if missing.is_empty() {
            continue;
        }
        result.push(Removal {
            index,
            unmet: missing,
        });
        removed[index] = true;
        active.remove(plugin.name);
        schedule(&mut queue, &reverse, plugin.name, pass, Some(index));
    }
    result
}

fn deferred(plugins: &[Plugin<'_>]) -> Vec<usize> {
    let referenced: HashSet<_> = plugins
        .iter()
        .flat_map(|plugin| plugin.required.iter().chain(&plugin.optional))
        .map(|spec| name_of(spec))
        .collect();
    plugins
        .iter()
        .enumerate()
        .filter_map(|(index, plugin)| {
            (plugin.can_defer && plugin.name != "core" && !referenced.contains(plugin.name))
                .then_some(index)
        })
        .collect()
}

unsafe fn borrow_slice<'a, T>(data: *const T, len: usize) -> Result<&'a [T], MError> {
    if len == 0 {
        return Ok(&[]);
    }
    if data.is_null() {
        return Err(MError::invalid_input("plugin runtime: null input array"));
    }
    // SAFETY: the caller keeps the array valid until this evaluation returns.
    Ok(unsafe { core::slice::from_raw_parts(data, len) })
}

unsafe fn borrow_text<'a>(text: MPluginText) -> Result<&'a str, MError> {
    let bytes = unsafe { borrow_slice(text.data, text.len)? };
    std::str::from_utf8(bytes).map_err(|_| MError::invalid_input("plugin runtime: invalid UTF-8"))
}

unsafe fn borrow_texts<'a>(data: *const MPluginText, len: usize) -> Result<Vec<&'a str>, MError> {
    unsafe { borrow_slice(data, len)? }
        .iter()
        .map(|&text| unsafe { borrow_text(text) })
        .collect()
}

/// Evaluate runtime dependency rules without serializing the input graph.
///
/// UNMET takes query specs and returns names. DEPENDENTS takes one query name
/// and returns indices. PRUNE returns objects with index/unmet fields, in removal
/// order. DEFERRED returns indices. Outputs are compact JSON and are released
/// with m_plugin_resolver_free; empty query arrays may be null.
///
/// # Safety
/// All input arrays and strings must be readable for their lengths throughout
/// the call. Output pointers must be writable, and the error buffer must be
/// writable for err_cap bytes when non-null. No input is retained.
#[no_mangle]
pub unsafe extern "C" fn m_plugin_runtime_evaluate(
    plugins: *const MPluginRuntimeEntry,
    plugins_len: usize,
    operation: u32,
    query: *const MPluginText,
    query_len: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    unsafe {
        guard_ffi(err_buf, err_cap, || {
            if out_data.is_null() || out_len.is_null() {
                return Err(MError::invalid_input("plugin runtime: null output"));
            }
            *out_data = core::ptr::null_mut();
            *out_len = 0;
            let plugins: Vec<_> = borrow_slice(plugins, plugins_len)?
                .iter()
                .map(|entry| {
                    Ok(Plugin {
                        name: borrow_text(entry.name)?,
                        version: borrow_text(entry.version)?,
                        required: borrow_texts(entry.required, entry.required_len)?,
                        optional: borrow_texts(entry.optional, entry.optional_len)?,
                        enabled: entry.enabled != 0,
                        can_defer: entry.can_defer != 0,
                    })
                })
                .collect::<Result<_, MError>>()?;
            let query = borrow_texts(query, query_len)?;
            let encoded = match operation {
                M_PLUGIN_RUNTIME_UNMET => {
                    serde_json::to_vec(&unmet(&query, &active_versions(&plugins)))
                }
                M_PLUGIN_RUNTIME_DEPENDENTS if query.len() == 1 => {
                    serde_json::to_vec(&dependents(&plugins, query[0]))
                }
                M_PLUGIN_RUNTIME_PRUNE => serde_json::to_vec(&prune(&plugins)),
                M_PLUGIN_RUNTIME_DEFERRED => serde_json::to_vec(&deferred(&plugins)),
                _ => {
                    return Err(MError::invalid_input(
                        "plugin runtime: invalid operation/query",
                    ))
                }
            }
            .map_err(|error| MError::internal(error.to_string()))?;
            write_output(encoded, out_data, out_len);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin<'a>(name: &'a str, required: &[&'a str]) -> Plugin<'a> {
        Plugin {
            name,
            version: "1.0.0",
            required: required.to_vec(),
            optional: vec![],
            enabled: true,
            can_defer: true,
        }
    }

    fn reference_prune<'a>(plugins: &[Plugin<'a>]) -> Vec<Removal<'a>> {
        let mut active = active_versions(plugins);
        let mut removed = vec![false; plugins.len()];
        let mut result = Vec::new();
        loop {
            let before = result.len();
            for (index, plugin) in plugins.iter().enumerate() {
                if removed[index] || !active.contains_key(plugin.name) {
                    continue;
                }
                let missing = unmet(&plugin.required, &active);
                if !missing.is_empty() {
                    result.push(Removal {
                        index,
                        unmet: missing,
                    });
                    removed[index] = true;
                    active.remove(plugin.name);
                }
            }
            if before == result.len() {
                return result;
            }
        }
    }

    fn reference_dependents(plugins: &[Plugin<'_>], target: &str) -> Vec<usize> {
        let mut affected = HashSet::from([target]);
        let mut result = Vec::new();
        loop {
            let before = result.len();
            for (index, plugin) in plugins.iter().enumerate() {
                if !plugin.enabled || affected.contains(plugin.name) {
                    continue;
                }
                if plugin
                    .required
                    .iter()
                    .any(|spec| affected.contains(name_of(spec)))
                {
                    affected.insert(plugin.name);
                    result.push(index);
                }
            }
            if before == result.len() {
                return result;
            }
        }
    }

    #[test]
    fn dependency_rules_preserve_order_duplicates_versions_and_disabled_plugins() {
        let mut plugins = vec![
            plugin("top", &["mid", "mid"]),
            plugin("mid", &["base@>=2.0.0"]),
            plugin("base", &[]),
            plugin("base", &["missing"]),
        ];
        plugins[2].enabled = false;
        plugins[3].enabled = false;
        assert_eq!(prune(&plugins), reference_prune(&plugins));
        assert_eq!(
            dependents(&plugins, "base"),
            reference_dependents(&plugins, "base")
        );
        plugins[2].enabled = true;
        plugins[3].enabled = true;
        assert_eq!(prune(&plugins), reference_prune(&plugins));
        assert_eq!(
            unmet(
                &["base@>=2.0.0", "missing", "missing"],
                &active_versions(&plugins)
            ),
            vec!["base", "missing", "missing"]
        );
    }

    #[test]
    fn graph_worklists_match_original_scans_for_many_graphs() {
        let names = ["a", "b", "c", "d", "e", "f"];
        let mut state = 42_u64;
        for _ in 0..1000 {
            let mut plugins = Vec::new();
            for &name in &names {
                state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
                let mut entry = plugin(name, &[]);
                entry.enabled = state & 1 != 0;
                for (index, &required) in names.iter().enumerate() {
                    if state & (2 << index) != 0 {
                        entry.required.push(required);
                    }
                }
                if state & 256 != 0 {
                    entry.required.push("missing");
                }
                plugins.push(entry);
            }
            assert_eq!(prune(&plugins), reference_prune(&plugins));
            for name in names {
                assert_eq!(
                    dependents(&plugins, name),
                    reference_dependents(&plugins, name)
                );
            }
        }
    }

    #[test]
    fn deferred_keeps_core_and_hard_and_soft_dependencies_blocking() {
        let mut plugins = vec![
            plugin("leaf", &[]),
            plugin("core", &[]),
            plugin("required", &[]),
            plugin("soft", &[]),
            plugin("consumer", &["required@>=1.0.0"]),
        ];
        plugins[4].optional.push("soft");
        plugins[4].can_defer = false;
        assert_eq!(deferred(&plugins), vec![0]);
    }

    #[test]
    fn ffi_rejects_invalid_inputs_and_initializes_outputs() {
        unsafe {
            let mut data = core::ptr::dangling_mut();
            let mut len = 99;
            let status = m_plugin_runtime_evaluate(
                core::ptr::null(),
                1,
                M_PLUGIN_RUNTIME_PRUNE,
                core::ptr::null(),
                0,
                &mut data,
                &mut len,
                core::ptr::null_mut(),
                0,
            );
            assert_eq!(status, m_ffi::M_ERR_INVALID_INPUT);
            assert!(data.is_null());
            assert_eq!(len, 0);
            let status = m_plugin_runtime_evaluate(
                core::ptr::null(),
                0,
                M_PLUGIN_RUNTIME_DEFERRED,
                core::ptr::null(),
                0,
                &mut data,
                &mut len,
                core::ptr::null_mut(),
                0,
            );
            assert_eq!(status, m_ffi::M_OK);
            assert_eq!(core::slice::from_raw_parts(data, len), b"[]");
            super::super::m_plugin_resolver_free(data.cast(), len);
        }
    }
}
