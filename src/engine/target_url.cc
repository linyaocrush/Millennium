#include "millennium/target_url.h"
#include "rust/url_policy_rs.h"
#include <algorithm>
#include <array>

bool target_url::is_domain_match(std::string_view host, std::string_view domain)
{
    return m_url_policy_is_domain_match(host.data(), host.size(), domain.data(), domain.size()) != 0;
}

target_url::target_url(const std::string& url) : m_raw_url(url)
{
    std::array<uint8_t, 512> local;
    std::vector<uint8_t> overflow;
    uint8_t* normalized = local.data();
    MUrlPolicyAnalysis analysis{};
    if (m_url_policy_analyze(url.data(), url.size(), normalized, local.size(), &analysis) == 0) {
        overflow.resize(analysis.scheme_len + analysis.host_len);
        normalized = overflow.data();
        if (m_url_policy_analyze(url.data(), url.size(), normalized, overflow.size(), &analysis) == 0) return;
    }
    if (analysis.valid == 0) return;
    m_scheme.assign(reinterpret_cast<const char*>(normalized), analysis.scheme_len);
    m_host.assign(reinterpret_cast<const char*>(normalized + analysis.scheme_len), analysis.host_len);
    m_valid = true;
    m_network_safe = analysis.network_safe != 0;
    m_js_safe = analysis.js_safe != 0;
    m_steam_owned = analysis.steam_owned != 0;
    m_webkit_gate = analysis.webkit_gate;
}

target_url::~target_url() = default;

bool target_url::is_valid() const
{
    return m_valid;
}

bool target_url::is_safe_for_network_hooks() const
{
    return m_network_safe;
}

bool target_url::is_safe_for_js() const
{
    return m_js_safe;
}

bool target_url::is_steam_owned() const
{
    return m_steam_owned;
}

bool target_url::allows_webkit_injection(const std::vector<network_hook_ctl::hook_item>& hooks) const
{
    const uint8_t gate = m_webkit_gate;
    if (gate == M_URL_POLICY_GATE_ALLOW) return true;
    if (gate != M_URL_POLICY_GATE_CHECK_HOOKS) return false;

    return std::any_of(hooks.begin(), hooks.end(), [this](const auto& hook_item)
    {
        return std::regex_match(m_raw_url, hook_item.hook.url_pattern);
    });
}

bool target_url::allows_webkit_injection(const std::shared_ptr<const std::vector<network_hook_ctl::hook_item>>& hooks) const
{
    const uint8_t gate = m_webkit_gate;
    if (gate == M_URL_POLICY_GATE_ALLOW) return true;
    if (gate != M_URL_POLICY_GATE_CHECK_HOOKS) return false;
    if (!hooks) return false;

    return std::any_of(hooks->begin(), hooks->end(), [this](const auto& hook_item)
    {
        return std::regex_match(m_raw_url, hook_item.hook.url_pattern);
    });
}
