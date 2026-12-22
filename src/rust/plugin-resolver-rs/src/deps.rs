//! Plugin dependency load ordering.
//!
//! This module is a behavior-preserving port of `src/engine/plugin_deps.cc`.
//! Input is a JSON array of `{ "name": string, "specs": [string, ...] }`
//! objects; output is `{ "order": [index, ...], "cycle": [name, ...] }`.

use m_ffi::MError;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};

#[derive(Debug, Deserialize)]
struct PluginInput {
    name: String,
    #[serde(default)]
    specs: Vec<String>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Resolution {
    pub order: Vec<usize>,
    pub cycle: Vec<String>,
}

fn index_by_name(plugins: &[PluginInput]) -> HashMap<&str, usize> {
    let mut indices = HashMap::with_capacity(plugins.len());
    for (i, plugin) in plugins.iter().enumerate() {
        indices.entry(plugin.name.as_str()).or_insert(i);
    }
    indices
}

fn resolve(plugins: &[PluginInput]) -> Resolution {
    let count = plugins.len();
    let indices = index_by_name(plugins);

    let mut dependents: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); count];
    let mut in_degree: Vec<usize> = vec![0; count];

    for (i, plugin) in plugins.iter().enumerate() {
        for spec in &plugin.specs {
            let name = match spec.find('@') {
                Some(pos) => &spec[..pos],
                None => spec.as_str(),
            };
            let Some(&dependency) = indices.get(name) else {
                continue;
            };
            if dependents[dependency].insert(i) {
                in_degree[i] += 1;
            }
        }
    }

    let mut ready: BTreeSet<usize> = BTreeSet::new();
    for (i, &degree) in in_degree.iter().enumerate() {
        if degree == 0 {
            ready.insert(i);
        }
    }

    let mut order = Vec::with_capacity(count);
    while let Some(current) = ready.pop_first() {
        order.push(current);
        for &dependent in &dependents[current] {
            in_degree[dependent] -= 1;
            if in_degree[dependent] == 0 {
                ready.insert(dependent);
            }
        }
    }

    let mut cycle = Vec::new();
    for (i, &degree) in in_degree.iter().enumerate() {
        if degree > 0 {
            order.push(i);
            cycle.push(plugins[i].name.clone());
        }
    }

    Resolution { order, cycle }
}

pub fn resolve_from_json(input: &str) -> Result<Resolution, MError> {
    let plugins: Vec<PluginInput> = serde_json::from_str(input)
        .map_err(|err| MError::invalid_input(format!("plugin_deps: invalid input: {err}")))?;
    Ok(resolve(&plugins))
}

pub fn resolve_to_json(input: &str) -> Result<String, MError> {
    let resolution = resolve_from_json(input)?;
    serde_json::to_string(&resolution)
        .map_err(|err| MError::internal(format!("plugin_deps: serialize result: {err}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn resolve_names(plugins: &[(&str, &[&str])]) -> Resolution {
        let value: Vec<_> = plugins
            .iter()
            .map(|(name, specs)| json!({ "name": name, "specs": specs }))
            .collect();
        let input = serde_json::to_string(&value).unwrap();
        resolve_from_json(&input).unwrap()
    }

    fn ordered_names<'a>(plugins: &[(&'a str, &[&'a str])], order: &[usize]) -> Vec<&'a str> {
        order.iter().map(|&i| plugins[i].0).collect()
    }

    #[test]
    fn without_dependencies_keeps_original_order() {
        let plugins = [("charlie", &[][..]), ("alpha", &[][..]), ("bravo", &[][..])];
        let result = resolve_names(&plugins);
        assert_eq!(
            ordered_names(&plugins, &result.order),
            vec!["charlie", "alpha", "bravo"]
        );
        assert!(result.cycle.is_empty());
    }

    #[test]
    fn chain_is_ordered_dependency_first() {
        let plugins = [("c", &["b"][..]), ("b", &["a"][..]), ("a", &[][..])];
        let result = resolve_names(&plugins);
        assert_eq!(ordered_names(&plugins, &result.order), vec!["a", "b", "c"]);
        assert!(result.cycle.is_empty());
    }

    #[test]
    fn diamond_keeps_unrelated_plugins_in_scan_order() {
        let plugins = [
            ("top", &["left", "right"][..]),
            ("left", &["base"][..]),
            ("right", &["base"][..]),
            ("base", &[][..]),
            ("other", &[][..]),
        ];
        let result = resolve_names(&plugins);
        assert_eq!(
            ordered_names(&plugins, &result.order),
            vec!["base", "left", "right", "top", "other"]
        );
        assert!(result.cycle.is_empty());
    }

    #[test]
    fn version_ranges_are_ignored_for_ordering() {
        let plugins = [
            ("dependent", &["dependency@>=1.2.0"][..]),
            ("dependency", &[][..]),
        ];
        let result = resolve_names(&plugins);
        assert_eq!(
            ordered_names(&plugins, &result.order),
            vec!["dependency", "dependent"]
        );
        assert!(result.cycle.is_empty());
    }

    #[test]
    fn unknown_dependencies_do_not_affect_order() {
        let plugins = [("first", &["not-installed"][..]), ("second", &[][..])];
        let result = resolve_names(&plugins);
        assert_eq!(
            ordered_names(&plugins, &result.order),
            vec!["first", "second"]
        );
        assert!(result.cycle.is_empty());
    }

    #[test]
    fn cycle_members_are_appended_in_scan_order_and_reported() {
        let plugins = [
            ("ouroboros", &["ouroboros"][..]),
            ("ping", &["pong"][..]),
            ("pong", &["ping"][..]),
            ("normal", &[][..]),
        ];
        let result = resolve_names(&plugins);
        assert_eq!(
            ordered_names(&plugins, &result.order),
            vec!["normal", "ouroboros", "ping", "pong"]
        );
        assert_eq!(result.cycle, vec!["ouroboros", "ping", "pong"]);
    }

    #[test]
    fn duplicate_names_resolve_to_first_occurrence() {
        let plugins = [
            ("dependent", &["twin"][..]),
            ("twin", &[][..]),
            ("twin", &["dependent"][..]),
        ];
        let result = resolve_names(&plugins);
        assert_eq!(
            ordered_names(&plugins, &result.order),
            vec!["twin", "dependent", "twin"]
        );
        assert!(result.cycle.is_empty());
    }

    #[test]
    fn malformed_input_is_invalid_input() {
        let err = resolve_from_json("{not json").unwrap_err();
        assert_eq!(err.code(), m_ffi::M_ERR_INVALID_INPUT);
    }
}
