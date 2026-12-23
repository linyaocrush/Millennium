//! One page in, one decision out. Transport and cache ownership stay with the host.
use crate::logic::{find_platform_asset, select_latest};
use m_ffi::MError;
use serde_json::{json, Value};

fn platform_suffix() -> Option<&'static str> {
    if cfg!(windows) {
        Some("windows-x86_64.zip")
    } else if cfg!(target_os = "linux") {
        Some("linux-x86_64.tar.gz")
    } else {
        None
    }
}

fn version(tag: &str) -> &str {
    tag.strip_prefix('v').unwrap_or(tag)
}

pub fn evaluate(
    page: &str,
    per_page: usize,
    channel: &str,
    current: &str,
) -> Result<Value, MError> {
    let releases: Value = serde_json::from_str(page.trim_start_matches('\u{feff}'))
        .map_err(|err| MError::invalid_input(format!("Invalid release page: {err}")))?;
    // A valid non-array response leaves the previous snapshot intact.
    let Some(items) = releases.as_array() else {
        return Ok(json!({"action": "invalid"}));
    };
    let Some(release) = select_latest(&releases, channel) else {
        return Ok(if !items.is_empty() && items.len() >= per_page {
            json!({"action": "next"})
        } else {
            json!({"action": "empty"})
        });
    };
    let latest = version(release["tag_name"].as_str().unwrap_or_default());
    let current = version(current);
    let order = m_semver::cmp(current, latest)?;
    let asset = platform_suffix().and_then(|suffix| find_platform_asset(&release, suffix));
    Ok(json!({
        "action": "selected", "current": current, "latest": latest, "ahead": order == 1,
        "snapshot": {"hasUpdate": order == -1, "newVersion": release, "platformRelease": asset}
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pagination_distinguishes_exhaustion_from_failure() {
        let page = r#"[{"draft":true}]"#;
        for (input, size, action) in [
            (page, 1, "next"),
            (page, 2, "empty"),
            ("[]", 1, "empty"),
            ("{}", 1, "invalid"),
        ] {
            assert_eq!(
                evaluate(input, size, "stable", "1.0.0").unwrap()["action"],
                action
            );
        }
        assert!(evaluate("[", 1, "stable", "1.0.0").is_err());
    }

    #[test]
    fn preserves_release_even_when_current_or_ahead() {
        let page = r#"[{"tag_name":"v2.0.0","prerelease":false,"body":"notes"}]"#;
        for (current, available, ahead) in [
            ("v2.0.0-beta.1", true, false),
            ("2.0.0", false, false),
            ("3.0.0", false, true),
        ] {
            let result = evaluate(page, 1, "stable", current).unwrap();
            assert_eq!(result["ahead"], ahead);
            assert_eq!(result["snapshot"]["hasUpdate"], available);
            assert_eq!(result["snapshot"]["newVersion"]["body"], "notes");
            assert!(result["snapshot"]["platformRelease"].is_null());
        }
        assert!(evaluate(page, 1, "stable", "broken").is_err());
    }
}
