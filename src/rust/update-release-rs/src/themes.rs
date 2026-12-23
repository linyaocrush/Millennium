//! Theme queries retain local order. Only owner and repository leave the host.
use m_ffi::MError;
use serde_json::{json, Value};

fn text<'a>(obj: &'a Value, key: &str, default: &'a str) -> Result<&'a str, MError> {
    if !obj.is_object() {
        return Err(MError::invalid_input("Expected a theme object"));
    }
    match obj.get(key) {
        None => Ok(default),
        Some(value) => value
            .as_str()
            .ok_or_else(|| MError::invalid_input(format!("Invalid theme field: {key}"))),
    }
}

pub fn request(query: &[Value]) -> Result<Value, MError> {
    let mut body = Vec::new();
    for entry in query {
        let Some(github) = entry[0]["data"].get("github") else {
            continue;
        };
        let owner = text(github, "owner", "")?;
        let repo = text(github, "repo_name", "")?;
        if !owner.is_empty() && !repo.is_empty() {
            body.push(json!({"owner": owner, "repo": repo}));
        }
    }
    Ok(Value::Array(body))
}

fn update_info(theme: &Value, item: &Value) -> Result<Value, MError> {
    Ok(json!({
        "message": text(item, "message", "No commit message.")?,
        "date": text(item, "date", "unknown")?,
        "commit": text(item, "url", "")?,
        "native": theme["native"],
        "name": theme["data"].get("name").unwrap_or(&theme["native"])
    }))
}

pub fn candidates(query: &[Value], remote: &[Value]) -> Result<Value, MError> {
    let mut result = Vec::new();
    for (index, entry) in query.iter().enumerate() {
        let theme = &entry[0];
        let Some(github) = theme["data"].get("github") else {
            continue;
        };
        let repo = text(github, "repo_name", "")?;
        let mut candidate = json!({"index": index, "repo": repo});
        // Preserve the first match even when multiple owners use the same name.
        for item in remote {
            if text(item, "name", "")? != repo {
                continue;
            }
            candidate["commit"] = json!(text(item, "commit", "")?);
            // The host only consumes display metadata when the local commit differs.
            match update_info(theme, item) {
                Ok(update) => candidate["update"] = update,
                Err(error) => candidate["error"] = Value::String(error.message),
            }
            break;
        }
        result.push(candidate);
    }
    Ok(Value::Array(result))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn never_posts_paths_or_incomplete_repositories() {
        let query = [
            json!([{"data":{"github":{"owner":"o","repo_name":"r"}}},"private"]),
            json!([{"data":{"github":{"repo_name":"x"}}},"other"]),
        ];
        assert_eq!(request(&query).unwrap(), json!([{"owner":"o","repo":"r"}]));
    }

    #[test]
    fn preserves_local_order_first_match_and_display_defaults() {
        let query = [
            json!([{"data":{"github":{"repo_name":"missing"}}}]),
            json!([{"native":"folder","data":{"github":{"repo_name":"r"}}}]),
        ];
        let remote = [
            json!({"name":"r","commit":"one"}),
            json!({"name":"r","commit":"two"}),
        ];
        let matches = candidates(&query, &remote).unwrap();
        assert_eq!(matches[0], json!({"index":0,"repo":"missing"}));
        assert_eq!(matches[1]["commit"], "one");
        assert_eq!(
            matches[1]["update"],
            json!({"name":"folder","native":"folder","commit":"","message":"No commit message.","date":"unknown"})
        );
    }
}
