#include "millennium/target_url.h"
#include "rust/url_policy_rs.h"
#include <algorithm>

bool target_url::is_domain_match(std::string_view host, std::string_view domain)
{
    return m_url_policy_is_domain_match(host.data(), host.size(), domain.data(), domain.size()) != 0;
}

target_url::target_url(const std::string& url) : m_raw_url(url)
{
    uint8_t* scheme = nullptr;
    size_t scheme_len = 0;
    uint8_t* host = nullptr;
    size_t host_len = 0;
    uint8_t valid = 0;
    char err_buf[64] = {};
    const int32_t status = m_url_policy_parse(url.data(), url.size(), &scheme, &scheme_len, &host, &host_len, &valid, err_buf, sizeof(err_buf));
    if (status != 0) {
        m_url_policy_free(scheme, scheme_len);
        m_url_policy_free(host, host_len);
        return;
    }
    if (valid != 0) {
        m_scheme.assign(reinterpret_cast<const char*>(scheme), scheme_len);
        m_host.assign(reinterpret_cast<const char*>(host), host_len);
        m_valid = true;
    }
    m_url_policy_free(scheme, scheme_len);
    m_url_policy_free(host, host_len);
}

target_url::~target_url() = default;

bool target_url::is_valid() const
{
    return m_valid;
}

bool target_url::is_safe_for_network_hooks() const
{
    return m_url_policy_is_safe_for_network_hooks(reinterpret_cast<const uint8_t*>(m_scheme.data()), m_scheme.size(), reinterpret_cast<const uint8_t*>(m_host.data()), m_host.size(), m_valid ? 1 : 0) != 0;
}

bool target_url::is_safe_for_js() const
{
    return m_url_policy_is_safe_for_js(reinterpret_cast<const uint8_t*>(m_scheme.data()), m_scheme.size(), reinterpret_cast<const uint8_t*>(m_host.data()), m_host.size(), m_valid ? 1 : 0) != 0;
}

bool target_url::is_steam_owned() const
{
    return m_url_policy_is_steam_owned(reinterpret_cast<const uint8_t*>(m_host.data()), m_host.size(), m_valid ? 1 : 0) != 0;
}

bool target_url::allows_webkit_injection(const std::vector<network_hook_ctl::hook_item>& hooks) const
{
    const uint8_t gate = m_url_policy_webkit_gate(reinterpret_cast<const uint8_t*>(m_scheme.data()), m_scheme.size(), reinterpret_cast<const uint8_t*>(m_host.data()), m_host.size(), m_valid ? 1 : 0);
    if (gate == M_URL_POLICY_GATE_ALLOW) return true;
    if (gate != M_URL_POLICY_GATE_CHECK_HOOKS) return false;

    return std::any_of(hooks.begin(), hooks.end(), [this](const auto& hook_item) {
        return std::regex_match(m_raw_url, hook_item.hook.url_pattern);
    });
}

bool target_url::allows_webkit_injection(const std::shared_ptr<const std::vector<network_hook_ctl::hook_item>>& hooks) const
{
    const uint8_t gate = m_url_policy_webkit_gate(reinterpret_cast<const uint8_t*>(m_scheme.data()), m_scheme.size(), reinterpret_cast<const uint8_t*>(m_host.data()), m_host.size(), m_valid ? 1 : 0);
    if (gate == M_URL_POLICY_GATE_ALLOW) return true;
    if (gate != M_URL_POLICY_GATE_CHECK_HOOKS) return false;
    if (!hooks) return false;

    return std::any_of(hooks->begin(), hooks->end(), [this](const auto& hook_item) {
        return std::regex_match(m_raw_url, hook_item.hook.url_pattern);
    });
}
