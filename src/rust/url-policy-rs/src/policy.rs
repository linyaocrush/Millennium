//! URL parsing and injection-policy checks.
//!
//! This module is a behavior-preserving port of `src/engine/target_url.cc`.
//! Text is handled as raw bytes so the parser matches the original C++
//! `std::string` behavior for arbitrary inputs.

/// Canonical list of Steam-owned TLDs; mirrors `k_steam_tlds` in
/// `src/include/millennium/http_hooks.h`.
pub const STEAM_TLDS: [&[u8]; 5] = [
    b"steampowered.com",
    b"steamcommunity.com",
    b"steamgames.com",
    b"steam-chat.com",
    b"steamstatic.com",
];

/// Loopback host used by the Steam client UI; mirrors `k_steam_loopback`.
pub const STEAM_LOOPBACK: &[u8] = b"steamloopback.host";

const FORBIDDEN_DOMAINS: [&[u8]; 11] = [
    b"paypal.com",
    b"paypalobjects.com",
    b"recaptcha.net",
    b"youtube.com",
    b"youtube-nocookie.com",
    b"youtu.be",
    b"ytimg.com",
    b"googlevideo.com",
    b"googleusercontent.com",
    b"studioyoutube.com",
    b"chromewebstore.google.com",
];

/// WebKit injection decision category used by the C++ hook-regex layer.
pub const M_URL_POLICY_GATE_DENY: u8 = 0;
pub const M_URL_POLICY_GATE_ALLOW: u8 = 1;
pub const M_URL_POLICY_GATE_CHECK_HOOKS: u8 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ParsedUrl {
    pub valid: bool,
    pub scheme: Vec<u8>,
    pub host: Vec<u8>,
}

pub fn is_domain_match(host: &[u8], domain: &[u8]) -> bool {
    if host == domain {
        return true;
    }
    host.len() > domain.len()
        && host[host.len() - domain.len() - 1] == b'.'
        && host.ends_with(domain)
}

fn find_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

pub fn parse(url: &[u8]) -> ParsedUrl {
    let mut parsed = ParsedUrl::default();

    let Some(scheme_end) = find_subslice(url, b"://") else {
        return parsed;
    };
    if scheme_end == 0 {
        return parsed;
    }

    let scheme_bytes = &url[..scheme_end];
    if !scheme_bytes
        .iter()
        .all(|&c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'-' | b'.'))
    {
        return parsed;
    }
    if !scheme_bytes[0].is_ascii_alphabetic() {
        return parsed;
    }

    let authority_start = scheme_end + 3;
    let authority_end = url[authority_start..]
        .iter()
        .position(|&c| matches!(c, b'/' | b'?' | b'#'))
        .map(|pos| authority_start + pos)
        .unwrap_or(url.len());

    let mut host_start = authority_start;
    if let Some(at) = url[..authority_end].iter().rposition(|&c| c == b'@') {
        if at >= authority_start {
            host_start = at + 1;
        }
    }

    let host_end;
    if host_start < authority_end && url[host_start] == b'[' {
        let Some(close_offset) = url[host_start..].iter().position(|&c| c == b']') else {
            return parsed;
        };
        let close = host_start + close_offset;
        if close >= authority_end {
            return parsed;
        }
        host_end = close + 1;
    } else {
        host_end = url[host_start..authority_end]
            .iter()
            .position(|&c| c == b':')
            .map(|pos| host_start + pos)
            .unwrap_or(authority_end);
    }
    if host_end <= host_start {
        return parsed;
    }

    let mut host: Vec<u8> = url[host_start..host_end]
        .iter()
        .map(|c| c.to_ascii_lowercase())
        .collect();
    while host.last() == Some(&b'.') {
        host.pop();
    }
    if host.is_empty() {
        return parsed;
    }

    let scheme: Vec<u8> = scheme_bytes
        .iter()
        .map(|c| c.to_ascii_lowercase())
        .collect();

    parsed.valid = true;
    parsed.scheme = scheme;
    parsed.host = host;
    parsed
}

pub fn is_safe_for_network_hooks(scheme: &[u8], host: &[u8], raw_valid: bool) -> bool {
    if !raw_valid {
        return false;
    }
    if scheme != b"http" && scheme != b"https" {
        return false;
    }
    !FORBIDDEN_DOMAINS
        .iter()
        .any(|domain| is_domain_match(host, domain))
}

pub fn is_safe_for_js(scheme: &[u8], host: &[u8], raw_valid: bool) -> bool {
    if !raw_valid {
        return false;
    }
    if is_domain_match(host, b"checkout.steampowered.com") {
        return false;
    }
    is_safe_for_network_hooks(scheme, host, raw_valid)
}

pub fn is_steam_owned(host: &[u8], raw_valid: bool) -> bool {
    if !raw_valid {
        return false;
    }
    if host == STEAM_LOOPBACK {
        return true;
    }
    STEAM_TLDS
        .iter()
        .any(|domain| is_domain_match(host, domain))
}

pub fn webkit_gate(scheme: &[u8], host: &[u8], raw_valid: bool) -> u8 {
    if !raw_valid {
        return M_URL_POLICY_GATE_DENY;
    }
    if !is_safe_for_js(scheme, host, raw_valid) {
        return M_URL_POLICY_GATE_DENY;
    }
    if host == STEAM_LOOPBACK {
        return M_URL_POLICY_GATE_DENY;
    }
    if is_steam_owned(host, raw_valid) {
        return M_URL_POLICY_GATE_ALLOW;
    }
    M_URL_POLICY_GATE_CHECK_HOOKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn domain_suffix_matching() {
        assert!(is_domain_match(b"paypal.com", b"paypal.com"));
        assert!(is_domain_match(b"www.paypal.com", b"paypal.com"));
        assert!(is_domain_match(b"a.b.c.paypal.com", b"paypal.com"));
        assert!(!is_domain_match(b"fakepaypal.com", b"paypal.com"));
        assert!(!is_domain_match(b"paypal.com.evil.com", b"paypal.com"));
        assert!(!is_domain_match(b"mypaypal.com", b"paypal.com"));
    }

    #[test]
    fn parses_scheme_host_port_userinfo_and_ipv6() {
        let parsed = parse(b"HTTPS://user:pass@STORE.STEAMPOWERED.COM.:443/path");
        assert!(parsed.valid);
        assert_eq!(parsed.scheme, b"https");
        assert_eq!(parsed.host, b"store.steampowered.com");

        let ipv6 = parse(b"https://[::1]:8080/");
        assert!(ipv6.valid);
        assert_eq!(ipv6.host, b"[::1]");

        assert!(!parse(b"").valid);
        assert!(parse(b"ftp://store.steampowered.com").valid);
        assert!(!parse(b"file:///C:/x").valid);
        assert!(!parse(b"://host").valid);
        assert!(!parse(b"https:///path").valid);
        assert!(!parse(b"https://[::1/").valid);
    }

    #[test]
    fn matches_all_existing_policy_cases() {
        let cases: &[(&str, bool, bool, bool, bool)] = &[
            ("", false, false, false, false),
            ("ftp://store.steampowered.com", true, false, false, false),
            ("file:///C:/Users/test/index.html", false, false, false, false),
            ("https://[::1]/", true, true, true, false),
            ("https://store.steampowered.com/", true, true, true, true),
            ("https://steamcommunity.com/id/someone", true, true, true, true),
            ("http://steamgames.com/some/path", true, true, true, true),
            ("https://store.steampowered.com:443/", true, true, true, true),
            ("https://STORE.STEAMPOWERED.COM/", true, true, true, true),
            ("HTTPS://STORE.STEAMPOWERED.COM/", true, true, true, true),
            ("https://store.steampowered.com./", true, true, true, true),
            ("https://user:pass@steamcommunity.com/", true, true, true, true),
            ("https://fakesteampowered.com/", true, true, true, false),
            ("https://store.steampowered.com.evil.com/", true, true, true, false),
            ("https://steamloopback.host/index.html", true, true, true, false),
            ("https://checkout.steampowered.com/pay", true, true, false, false),
            ("https://www.paypal.com/checkout", true, false, false, false),
            (
                "https://www.paypalobjects.com/webstatic/mktg/logo/pp_cc_mark_111x69.jpg",
                true,
                false,
                false,
                false,
            ),
            ("https://www.recaptcha.net/recaptcha/api.js", true, false, false, false),
            ("https://www.youtube.com/watch?v=dQw4w9WgXcQ", true, false, false, false),
            ("https://youtu.be/dQw4w9WgXcQ", true, false, false, false),
            ("https://www.youtube-nocookie.com/embed/dQw4w9WgXcQ", true, false, false, false),
            ("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg", true, false, false, false),
            ("https://r1---sn-a5mekner.googlevideo.com/videoplayback", true, false, false, false),
            ("https://yt3.googleusercontent.com/ytc/AIdro_m", true, false, false, false),
            ("https://studioyoutube.com/", true, false, false, false),
            (
                "https://chromewebstore.google.com/detail/ublock-origin",
                true,
                false,
                false,
                false,
            ),
            (
                "https://challenges.cloudflare.com/cdn-cgi/challenge-platform/h/g/turnstile/if/ov2/0/234",
                true,
                true,
                true,
                false,
            ),
            ("https://www.google.com/", true, true, true, false),
            ("https://github.com/SteamClientHomebrew/Millennium", true, true, true, false),
        ];

        for &(url, exp_valid, exp_net, exp_js, exp_allow) in cases {
            let parsed = parse(url.as_bytes());
            assert_eq!(parsed.valid, exp_valid, "valid for {url:?}");
            assert_eq!(
                is_safe_for_network_hooks(&parsed.scheme, &parsed.host, parsed.valid),
                exp_net,
                "network safety for {url:?}"
            );
            assert_eq!(
                is_safe_for_js(&parsed.scheme, &parsed.host, parsed.valid),
                exp_js,
                "js safety for {url:?}"
            );
            assert_eq!(
                webkit_gate(&parsed.scheme, &parsed.host, parsed.valid) == M_URL_POLICY_GATE_ALLOW,
                exp_allow,
                "webkit allow for {url:?}"
            );
        }
    }

    #[test]
    fn loopback_is_owned_but_never_injected() {
        let parsed = parse(b"https://steamloopback.host/index.html");
        assert!(is_steam_owned(&parsed.host, parsed.valid));
        assert_eq!(
            webkit_gate(&parsed.scheme, &parsed.host, parsed.valid),
            M_URL_POLICY_GATE_DENY
        );
    }

    #[test]
    fn third_party_domain_defers_to_hooks() {
        let parsed = parse(b"https://www.discord.com/app");
        assert_eq!(
            webkit_gate(&parsed.scheme, &parsed.host, parsed.valid),
            M_URL_POLICY_GATE_CHECK_HOOKS
        );
    }
}
