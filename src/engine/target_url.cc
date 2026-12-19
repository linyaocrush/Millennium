#include "millennium/target_url.h"
#include <algorithm>
#include <cctype>

bool target_url::is_domain_match(std::string_view host, std::string_view domain) {
    if (host == domain) return true;
    if (host.length() > domain.length() && 
        host[host.length() - domain.length() - 1] == '.' &&
        host.ends_with(domain)) {
        return true;
    }
    return false;
}

target_url::target_url(const std::string& url) : m_raw_url(url) {
    /* Lightweight parser for scheme://[userinfo@]host[:port][/...]: avoids creating a
       libcurl URL handle for every intercepted request. */
    const std::size_t scheme_end = url.find("://");
    if (scheme_end == std::string::npos || scheme_end == 0) return;

    std::string scheme = url.substr(0, scheme_end);
    for (std::size_t i = 0; i < scheme.size(); ++i) {
        const unsigned char c = static_cast<unsigned char>(scheme[i]);
        if (!(std::isalnum(c) || c == '+' || c == '-' || c == '.')) return;
    }
    if (!std::isalpha(static_cast<unsigned char>(scheme[0]))) return;

    const std::size_t authority_start = scheme_end + 3;
    std::size_t authority_end = url.find_first_of("/?#", authority_start);
    if (authority_end == std::string::npos) authority_end = url.size();

    std::size_t host_start = authority_start;
    const std::size_t at = url.rfind('@', authority_end == 0 ? 0 : authority_end - 1);
    if (at != std::string::npos && at >= authority_start && at < authority_end) host_start = at + 1;

    std::size_t host_end = authority_end;
    if (host_start < authority_end && url[host_start] == '[') {
        const std::size_t close = url.find(']', host_start);
        if (close == std::string::npos || close >= authority_end) return;
        host_end = close + 1;
    } else {
        const std::size_t colon = url.find(':', host_start);
        if (colon != std::string::npos && colon < authority_end) host_end = colon;
    }
    if (host_end <= host_start) return;

    std::string host = url.substr(host_start, host_end - host_start);
    std::transform(host.begin(), host.end(), host.begin(),
                   [](unsigned char c){ return static_cast<char>(std::tolower(c)); });
    while (!host.empty() && host.back() == '.') host.pop_back();
    if (host.empty()) return;

    std::transform(scheme.begin(), scheme.end(), scheme.begin(),
                   [](unsigned char c){ return static_cast<char>(std::tolower(c)); });

    m_host = std::move(host);
    m_scheme = std::move(scheme);
    m_valid = true;
}

target_url::~target_url() = default;

bool target_url::is_valid() const {
    return m_valid;
}

bool target_url::is_safe_for_network_hooks() const {
    if (!m_valid) return false;
    if (m_scheme != "http" && m_scheme != "https") return false;

    static constexpr std::string_view forbidden_domains[] = {
        "paypal.com", "paypalobjects.com", "recaptcha.net",
        "youtube.com", "youtube-nocookie.com", "youtu.be", "ytimg.com", 
        "googlevideo.com", "googleusercontent.com", "studioyoutube.com",
        "chromewebstore.google.com"
    };

    for (const auto& domain : forbidden_domains) {
        if (is_domain_match(m_host, domain)) return false;
    }
    return true;
}

bool target_url::is_safe_for_js() const {
    if (!m_valid) return false;

    if (is_domain_match(m_host, "checkout.steampowered.com")) {
        return false;
    }

    return is_safe_for_network_hooks();
}

bool target_url::is_steam_owned() const {
    if (!m_valid) return false;

    if (m_host == k_steam_loopback) return true;

    for (const auto* domain : k_steam_tlds) {
        if (is_domain_match(m_host, domain)) {
            return true;
        }
    }
    return false;
}

bool target_url::allows_webkit_injection(const std::vector<network_hook_ctl::hook_item>& hooks) const {
    if (!m_valid) return false;
    if (!is_safe_for_js()) return false;
    if (m_host == k_steam_loopback) return false;
    if (is_steam_owned()) return true;

    return std::any_of(hooks.begin(), hooks.end(), [this](const auto& hook_item) {
        return std::regex_match(m_raw_url, hook_item.hook.url_pattern);
    });
}

bool target_url::allows_webkit_injection(const std::shared_ptr<const std::vector<network_hook_ctl::hook_item>>& hooks) const {
    if (!m_valid) return false;
    if (!is_safe_for_js()) return false;
    if (m_host == k_steam_loopback) return false;
    if (is_steam_owned()) return true;
    if (!hooks) return false;

    return std::any_of(hooks->begin(), hooks->end(), [this](const auto& hook_item) {
        return std::regex_match(m_raw_url, hook_item.hook.url_pattern);
    });
}
