//! Release selection and checksum-sidecar parsing.
//!
//! Behavior-preserving port of `src/engine/update_release.cc`. JSON inputs are
//! passed through as text so nlohmann::json remains the C++ representation.

use m_ffi::MError;
use serde_json::Value;

pub(crate) fn parse_json(input: &str) -> Result<Value, MError> {
    serde_json::from_str(input)
        .map_err(|err| MError::invalid_input(format!("update_release: invalid JSON: {err}")))
}

pub fn select_latest(releases: &Value, channel: &str) -> Option<Value> {
    if !releases.is_array() || (channel != "stable" && channel != "beta") {
        return None;
    }
    let array = releases.as_array()?;
    for release in array {
        let Some(object) = release.as_object() else {
            continue;
        };
        if object
            .get("draft")
            .and_then(Value::as_bool)
            .unwrap_or(false)
        {
            continue;
        }
        if channel == "stable"
            && object
                .get("prerelease")
                .and_then(Value::as_bool)
                .unwrap_or(true)
        {
            continue;
        }
        let tag = object.get("tag_name").and_then(Value::as_str).unwrap_or("");
        if !tag.is_empty() {
            return Some(release.clone());
        }
    }
    None
}

pub fn find_platform_asset(release: &Value, platform_suffix: &str) -> Option<Value> {
    let object = release.as_object()?;
    let assets = object.get("assets")?.as_array()?;
    let tag = object.get("tag_name").and_then(Value::as_str).unwrap_or("");
    let target_name = format!("millennium-{tag}-{platform_suffix}");
    for asset in assets {
        let Some(asset_object) = asset.as_object() else {
            continue;
        };
        if asset_object.get("name").and_then(Value::as_str) == Some(target_name.as_str()) {
            return Some(asset.clone());
        }
    }
    None
}

pub fn find_checksum_asset(release: &Value, platform_asset: &Value) -> Option<Value> {
    let release_object = release.as_object()?;
    let assets = release_object.get("assets")?.as_array()?;
    let platform_object = platform_asset.as_object()?;
    let asset_name = platform_object
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or("");
    let stem = asset_name.strip_suffix(".zip")?;
    let checksum_name = format!("{stem}.sha256");
    for asset in assets {
        let Some(asset_object) = asset.as_object() else {
            continue;
        };
        if asset_object.get("name").and_then(Value::as_str) == Some(checksum_name.as_str()) {
            return Some(asset.clone());
        }
    }
    None
}

pub fn parse_sha256(contents: &[u8]) -> Option<String> {
    let begin = contents
        .iter()
        .position(|&b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))?;
    if contents.len() - begin < 64 {
        return None;
    }
    let digest = &contents[begin..begin + 64];
    if !digest.iter().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    if contents.len() - begin > 64 {
        let next = contents[begin + 64];
        if !matches!(next, b' ' | b'\t' | b'\r' | b'\n') {
            return None;
        }
    }
    let lower: Vec<u8> = digest.iter().map(|b| b.to_ascii_lowercase()).collect();
    String::from_utf8(lower).ok()
}

pub fn select_latest_json(input: &str, channel: &str) -> Result<Option<String>, MError> {
    let releases = parse_json(input)?;
    match select_latest(&releases, channel) {
        Some(value) => serde_json::to_string(&value)
            .map(Some)
            .map_err(|err| MError::internal(format!("update_release: serialize result: {err}"))),
        None => Ok(None),
    }
}

pub fn find_platform_asset_json(input: &str, suffix: &str) -> Result<Option<String>, MError> {
    let release = parse_json(input)?;
    match find_platform_asset(&release, suffix) {
        Some(value) => serde_json::to_string(&value)
            .map(Some)
            .map_err(|err| MError::internal(format!("update_release: serialize result: {err}"))),
        None => Ok(None),
    }
}

pub fn find_checksum_asset_json(
    release_input: &str,
    asset_input: &str,
) -> Result<Option<String>, MError> {
    let release = parse_json(release_input)?;
    let asset = parse_json(asset_input)?;
    match find_checksum_asset(&release, &asset) {
        Some(value) => serde_json::to_string(&value)
            .map(Some)
            .map_err(|err| MError::internal(format!("update_release: serialize result: {err}"))),
        None => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn selects_stable_and_beta() {
        let releases = json!([
            { "tag_name": "v2.0.0-beta.1", "prerelease": true, "draft": false },
            { "tag_name": "v2.0.0-beta.2", "prerelease": true, "draft": true },
            { "tag_name": "v1.2.0", "prerelease": false, "draft": false },
            { "tag_name": "v1.1.0", "prerelease": false, "draft": false }
        ]);
        assert_eq!(
            select_latest(&releases, "stable").unwrap()["tag_name"],
            "v1.2.0"
        );
        assert_eq!(
            select_latest(&releases, "beta").unwrap()["tag_name"],
            "v2.0.0-beta.1"
        );
        assert!(select_latest(&json!([]), "stable").is_none());
        assert!(select_latest(&releases, "nightly").is_none());
        // Missing prerelease defaults to true, so only beta accepts it.
        let missing = json!([{ "tag_name": "v3.0.0" }]);
        assert!(select_latest(&missing, "stable").is_none());
        assert_eq!(
            select_latest(&missing, "beta").unwrap()["tag_name"],
            "v3.0.0"
        );
    }

    #[test]
    fn finds_platform_and_checksum_assets() {
        let release = json!({
            "tag_name": "v1.2.0",
            "assets": [
                { "name": "millennium-v1.2.0-linux-x86_64.tar.gz", "browser_download_url": "linux" },
                { "name": "millennium-v1.2.0-windows-x86_64.zip", "browser_download_url": "windows" },
                { "name": "millennium-v1.2.0-windows-x86_64.sha256", "browser_download_url": "checksum" }
            ]
        });
        let asset = find_platform_asset(&release, "windows-x86_64.zip").unwrap();
        assert_eq!(asset["browser_download_url"], "windows");
        let checksum = find_checksum_asset(&release, &asset).unwrap();
        assert_eq!(checksum["browser_download_url"], "checksum");
        assert!(find_platform_asset(&release, "macos-x86_64.zip").is_none());
        assert!(find_platform_asset(&json!({}), "windows-x86_64.zip").is_none());
        assert!(
            find_checksum_asset(&release, &json!({ "name": "not-an-archive.tar.gz" })).is_none()
        );
    }

    #[test]
    fn parses_sha256_strictly() {
        let upper = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
        let contents = format!("  {upper}  millennium-v1.0.0-windows-x86_64.zip\r\n");
        assert_eq!(
            parse_sha256(contents.as_bytes()).as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert!(parse_sha256(b"").is_none());
        assert!(parse_sha256(b"abc").is_none());
        let mut bad = vec![b'g'; 64];
        assert!(parse_sha256(&bad).is_none());
        bad = vec![b'a'; 64];
        bad.extend_from_slice(b"not-a-space");
        assert!(parse_sha256(&bad).is_none());
    }
}
