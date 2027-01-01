#include "millennium/ffi_access.h"
#include "millennium/ipc_method.h"
#include "millennium/encoding.h"
#include "rust/url_policy_rs.h"

#include <algorithm>
#include <string_view>

namespace
{
constexpr std::string_view core_plugin = "core";
constexpr std::string_view backend_config_method = "Core_GetBackendConfig";

static_assert(CALL_SERVER_METHOD == 0 && FRONT_END_LOADED == 1 && CALL_FRONTEND_METHOD == 2 && PLUGIN_CONFIG == 3);

const std::string& world_prefix()
{
    static const std::string prefix = "millennium-webkit-" + GenerateUUID() + "-";
    return prefix;
}

std::string string_field(const nlohmann::json& object, const char* key)
{
    if (!object.is_object()) return {};
    const auto it = object.find(key);
    return it != object.end() && it->is_string() ? it->get<std::string>() : std::string{};
}

} // namespace

ffi_access::caller ffi_access::classify(const nlohmann::json& context)
{
    const auto origin = string_field(context, "origin");
    const auto aux = context.find("auxData");
    const bool is_isolated = aux != context.end() && string_field(*aux, "type") == "isolated";
    const bool trusted = is_isolated && string_field(context, "name").starts_with(world_prefix());
    switch (m_url_caller(origin.data(), origin.size(), trusted)) {
        case 1:
            return caller::web;
        case 2:
            return caller::client;
        default:
            return caller::none;
    }
}

std::string ffi_access::world_name(const std::string& plugin_name)
{
    return world_prefix() + plugin_name;
}

bool ffi_access::allows_message(caller who, const nlohmann::json& payload, const std::function<std::vector<std::string>()>& enabled_plugins)
{
    if (who == caller::client) return true;
    if (who == caller::none || !payload.is_object()) return false;

    const auto id = payload.find("id");
    const auto data = payload.find("data");
    if (id == payload.end() || !id->is_number_integer() || data == payload.end()) return false;

    const std::string plugin = string_field(*data, "pluginName");
    const std::string method = string_field(*data, "methodName");
    if (*id < 0 || *id > static_cast<int>(PLUGIN_CONFIG)) return false;
    switch (m_url_web_message(id->get<int>(), plugin == core_plugin, method.data(), method.size())) {
        case 1:
            return true;
        case 2:
        {
            const auto names = enabled_plugins();
            return std::find(names.begin(), names.end(), plugin) != names.end();
        }
        default:
            return false;
    }
}

void ffi_access::redact_response(caller who, const nlohmann::json& payload, nlohmann::ordered_json& response)
{
    if (who == caller::client) return;

    const auto data = payload.find("data");
    if (data == payload.end() || string_field(*data, "pluginName") != core_plugin || string_field(*data, "methodName") != backend_config_method) return;

    const auto result = response.find("returnJson");
    if (result == response.end() || !result->is_object()) return;

    nlohmann::ordered_json visible = nlohmann::ordered_json::object();
    if (const auto themes = result->find("themes"); themes != result->end()) visible["themes"] = *themes;
    *result = std::move(visible);
}
