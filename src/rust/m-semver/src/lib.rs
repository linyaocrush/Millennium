//! Shared version parsing, ordering and range checks for releases and plugins.
//!
//! This module is a behavior-preserving port of `src/util/semver.cc`. It keeps
//! the exact validation rules, prerelease precedence, and lenient `satisfies`
//! semantics (unparseable input never rejects a plugin).

use m_ffi::MError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemverVersion {
    pub major: i32,
    pub minor: i32,
    pub patch: i32,
    pub prerelease: String,
    pub build: String,
}

fn is_valid_identifier(id: &str) -> bool {
    if id.is_empty() {
        return false;
    }
    id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
}

fn has_leading_zero(s: &str) -> bool {
    s.len() > 1 && s.starts_with('0')
}

fn parse_int(s: &str) -> Result<i32, MError> {
    if s.is_empty() || !s.bytes().all(|c| c.is_ascii_digit()) {
        return Err(MError::invalid_input(format!("Invalid numeric part: {s}")));
    }
    if has_leading_zero(s) {
        return Err(MError::invalid_input(format!(
            "Leading zeros not allowed in numeric parts: {s}"
        )));
    }
    let value: i64 = s
        .parse()
        .map_err(|_| MError::invalid_input(format!("Numeric part out of range or invalid: {s}")))?;
    if value < 0 || value > i32::MAX as i64 {
        return Err(MError::invalid_input(format!(
            "Numeric part out of range or invalid: {s}"
        )));
    }
    Ok(value as i32)
}

fn validate(str: &str, context: &str) -> Result<(), MError> {
    if str.is_empty() {
        return Err(MError::invalid_input(format!(
            "Empty {context} not allowed"
        )));
    }
    for part in str.split('.') {
        if part.is_empty() {
            return Err(MError::invalid_input(format!(
                "Empty identifier in {context}: {str}"
            )));
        }
        if !is_valid_identifier(part) {
            return Err(MError::invalid_input(format!(
                "Invalid characters in {context} identifier: {part}"
            )));
        }
        let is_numeric = part.bytes().all(|c| c.is_ascii_digit());
        if is_numeric && has_leading_zero(part) && context == "prerelease" {
            return Err(MError::invalid_input(format!(
                "Leading zeros not allowed in numeric prerelease identifier: {part}"
            )));
        }
    }
    Ok(())
}

struct ParsedVersion<'a> {
    major: i32,
    minor: i32,
    patch: i32,
    prerelease: &'a str,
    build: &'a str,
}

fn parse_borrowed(version: &str) -> Result<ParsedVersion<'_>, MError> {
    if version.is_empty() {
        return Err(MError::invalid_input("Empty version string"));
    }
    if version.starts_with('.') || version.ends_with('.') {
        return Err(MError::invalid_input(
            "Version cannot start or end with '.'",
        ));
    }

    let mut core = version;
    let mut build = "";
    let mut prerelease = "";

    if let Some(build_pos) = core.find('+') {
        if build_pos == core.len() - 1 {
            return Err(MError::invalid_input("Empty build metadata after '+'"));
        }
        build = &core[build_pos + 1..];
        core = &core[..build_pos];
        validate(build, "build metadata")?;
    }

    if let Some(prerelease_pos) = core.find('-') {
        if prerelease_pos == core.len() - 1 {
            return Err(MError::invalid_input("Empty prerelease after '-'"));
        }
        prerelease = &core[prerelease_pos + 1..];
        core = &core[..prerelease_pos];
        validate(prerelease, "prerelease")?;
    }

    let mut parts = core.split('.');
    let (Some(major), Some(minor), Some(patch), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(MError::invalid_input(
            "Semver requires exactly 3 numeric parts (major.minor.patch)",
        ));
    };

    let major = parse_int(major)?;
    let minor = parse_int(minor)?;
    let patch = parse_int(patch)?;

    Ok(ParsedVersion {
        major,
        minor,
        patch,
        prerelease,
        build,
    })
}

pub fn parse(version: &str) -> Result<SemverVersion, MError> {
    let parsed = parse_borrowed(version)?;
    Ok(SemverVersion {
        major: parsed.major,
        minor: parsed.minor,
        patch: parsed.patch,
        prerelease: parsed.prerelease.to_owned(),
        build: parsed.build.to_owned(),
    })
}

pub fn cmp_prerelease(pre1: &str, pre2: &str) -> Result<i32, MError> {
    if pre1.is_empty() && pre2.is_empty() {
        return Ok(0);
    }
    if pre1.is_empty() {
        return Ok(1);
    }
    if pre2.is_empty() {
        return Ok(-1);
    }

    let mut parts1 = pre1.split('.');
    let mut parts2 = pre2.split('.');
    loop {
        let (p1, p2) = match (parts1.next(), parts2.next()) {
            (Some(p1), Some(p2)) => (p1, p2),
            (None, None) => return Ok(0),
            (None, Some(_)) => return Ok(-1),
            (Some(_), None) => return Ok(1),
        };
        if p1.is_empty() || p2.is_empty() {
            return Err(MError::invalid_input(
                "Empty prerelease identifier encountered",
            ));
        }

        let p1_is_numeric = p1.bytes().all(|c| c.is_ascii_digit());
        let p2_is_numeric = p2.bytes().all(|c| c.is_ascii_digit());

        if p1_is_numeric && p2_is_numeric {
            let n1: u128 = p1
                .parse()
                .map_err(|_| MError::invalid_input("Invalid numeric prerelease identifier"))?;
            let n2: u128 = p2
                .parse()
                .map_err(|_| MError::invalid_input("Invalid numeric prerelease identifier"))?;
            if n1 > i32::MAX as u128 || n2 > i32::MAX as u128 {
                return Err(MError::invalid_input(
                    "Prerelease numeric identifier overflow",
                ));
            }
            if n1 != n2 {
                return Ok(if n1 < n2 { -1 } else { 1 });
            }
        } else if p1_is_numeric {
            return Ok(-1);
        } else if p2_is_numeric {
            return Ok(1);
        } else if p1 != p2 {
            return Ok(if p1 < p2 { -1 } else { 1 });
        }
    }
}

pub fn cmp(v1: &str, v2: &str) -> Result<i32, MError> {
    let ver1 = parse_borrowed(v1).map_err(|_| MError::invalid_input("Invalid semver format"))?;
    let ver2 = parse_borrowed(v2).map_err(|_| MError::invalid_input("Invalid semver format"))?;

    if ver1.major != ver2.major {
        return Ok(if ver1.major < ver2.major { -1 } else { 1 });
    }
    if ver1.minor != ver2.minor {
        return Ok(if ver1.minor < ver2.minor { -1 } else { 1 });
    }
    if ver1.patch != ver2.patch {
        return Ok(if ver1.patch < ver2.patch { -1 } else { 1 });
    }

    cmp_prerelease(ver1.prerelease, ver2.prerelease)
}

/// Check whether `version` satisfies a range such as `>=1.2.0` or an exact
/// version. Unparseable versions never reject a plugin, matching the original
/// C++ implementation.
pub fn satisfies(version: &str, range: &str) -> bool {
    let mut op = "=";
    let mut target = range;

    for candidate in [">=", "<=", ">", "<", "="] {
        if let Some(rest) = target.strip_prefix(candidate) {
            op = candidate;
            target = rest;
            break;
        }
    }

    if let Some(rest) = target
        .strip_prefix('v')
        .or_else(|| target.strip_prefix('V'))
    {
        target = rest;
    }
    let current = version
        .strip_prefix('v')
        .or_else(|| version.strip_prefix('V'))
        .unwrap_or(version);

    let Ok(result) = cmp(current, target) else {
        return true;
    };

    match op {
        ">=" => result >= 0,
        "<=" => result <= 0,
        ">" => result > 0,
        "<" => result < 0,
        _ => result == 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_basic_and_metadata() {
        let v = parse("1.2.3-alpha.1+build.5").unwrap();
        assert_eq!(v.major, 1);
        assert_eq!(v.minor, 2);
        assert_eq!(v.patch, 3);
        assert_eq!(v.prerelease, "alpha.1");
        assert_eq!(v.build, "build.5");
    }

    #[test]
    fn component_boundaries_and_build_metadata() {
        assert_eq!(parse("2147483647.0.0").unwrap().major, i32::MAX);
        assert!(parse("2147483648.0.0").is_err());
        assert_eq!(cmp("1.1.0+win", "1.1.0+linux").unwrap(), 0);
        assert_eq!(cmp("1.1.0-beta.10", "1.1.0-beta.9").unwrap(), 1);
    }

    #[test]
    fn streaming_prerelease_comparison_preserves_validation_and_short_circuiting() {
        assert_eq!(cmp_prerelease("alpha", "alpha.").unwrap(), -1);
        assert_eq!(cmp_prerelease("alpha.", "alpha").unwrap(), 1);
        assert_eq!(cmp_prerelease("alpha..1", "beta..2").unwrap(), -1);
        assert!(cmp_prerelease("alpha..1", "alpha..2").is_err());
        assert!(cmp_prerelease("2147483648", "2147483648").is_err());
        assert!(cmp_prerelease("9999999999999999999999999999999999999999", "1").is_err());
        assert_eq!(cmp_prerelease("0001", "1").unwrap(), 0);
        assert_eq!(
            cmp("1.2.3-alpha.1+001.02", "1.2.3-alpha.1+003.04").unwrap(),
            0
        );
    }

    #[test]
    fn parse_rejects_invalid_inputs() {
        for bad in [
            "",
            ".1.2.3",
            "1.2.3.",
            "1.2",
            "1.2.3.4",
            "01.2.3",
            "1.2.3-",
            "1.2.3+",
            "1.2.3-01",
            "1.2.3-alpha_1",
            "1.2.3+meta+data",
            "a.b.c",
        ] {
            assert!(parse(bad).is_err(), "expected parse to reject {bad:?}");
        }
    }

    #[test]
    fn prerelease_precedence_matches_semver() {
        assert_eq!(cmp("1.0.0-alpha", "1.0.0").unwrap(), -1);
        assert_eq!(cmp("1.0.0", "1.0.0-alpha").unwrap(), 1);
        assert_eq!(cmp("1.0.0-alpha", "1.0.0-alpha").unwrap(), 0);
        assert_eq!(cmp("1.0.0-alpha", "1.0.0-alpha.1").unwrap(), -1);
        assert_eq!(cmp("1.0.0-alpha.1", "1.0.0-alpha.beta").unwrap(), -1);
        assert_eq!(cmp("1.0.0-alpha.beta", "1.0.0-beta").unwrap(), -1);
        assert_eq!(cmp("1.0.0-beta", "1.0.0-beta.2").unwrap(), -1);
        assert_eq!(cmp("1.0.0-beta.2", "1.0.0-beta.11").unwrap(), -1);
        assert_eq!(cmp("1.0.0-beta.11", "1.0.0-rc.1").unwrap(), -1);
        assert_eq!(cmp("1.0.0-rc.1", "1.0.0").unwrap(), -1);
        assert_eq!(cmp("1.0.0+left", "1.0.0+right").unwrap(), 0);
        assert!(cmp("garbage", "1.0.0").is_err());
    }

    #[test]
    fn satisfies_all_operators_and_lenient_failures() {
        assert!(satisfies("1.2.3", ">=1.2.0"));
        assert!(!satisfies("1.1.0", ">=1.2.0"));
        assert!(satisfies("1.2.0", "<=1.2.0"));
        assert!(!satisfies("1.2.1", "<=1.2.0"));
        assert!(satisfies("2.0.0", ">1.9.9"));
        assert!(!satisfies("1.9.9", ">1.9.9"));
        assert!(satisfies("0.9.0", "<1.0.0"));
        assert!(!satisfies("1.0.0", "<1.0.0"));
        assert!(satisfies("1.2.3", "=1.2.3"));
        assert!(!satisfies("1.2.4", "=1.2.3"));
        assert!(satisfies("1.2.3", "1.2.3"));
        assert!(!satisfies("1.2.4", "1.2.3"));
        assert!(satisfies("v1.2.3", ">=1.2.0"));
        assert!(satisfies("1.2.3", ">=v1.2.0"));
        assert!(satisfies("", ">=1.2.0"));
        assert!(satisfies("not-a-version", ">=1.2.0"));
        assert!(satisfies("1.2.3", "garbage"));
    }
}
