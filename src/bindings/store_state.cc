#include "head/store_state.h"

#include <algorithm>
#include <cctype>

namespace head::store
{
namespace
{
std::string string_field(const nlohmann::json& value, const char* key, const std::string& fallback = {})
{
    const auto at = value.find(key);
    return at != value.end() && at->is_string() ? at->get<std::string>() : fallback;
}
} // namespace

std::string repository_key(const std::string& owner, const std::string& repo)
{
    if (owner.empty() || repo.empty()) return {};
    auto key = owner + "/" + repo;
    std::transform(key.begin(), key.end(), key.begin(), [](unsigned char c)
    {
        return static_cast<char>(std::tolower(c));
    });
    return key;
}

nlohmann::json public_source(const nlohmann::json& source)
{
    auto result = nlohmann::json::object();
    if (!source.is_object()) return result;
    for (const auto* key : { "id", "kind", "localName", "pluginName", "name", "owner", "repo", "revision", "publishedAt", "version", "updatedAt" }) {
        if (source.contains(key) && source[key].is_string() && source[key].get_ref<const std::string&>().size() <= 1024) result[key] = source[key];
    }
    if (source.contains("releaseId") && source["releaseId"].is_number_unsigned()) result["releaseId"] = source["releaseId"];
    if (source.contains("official") && source["official"].is_boolean()) result["official"] = source["official"];
    return result;
}

nlohmann::json installed_snapshot(const nlohmann::json& plugins, const nlohmann::json& themes, const nlohmann::json& sources, const std::string& active_theme)
{
    auto result = nlohmann::json::array();
    const auto append = [&](const std::string& kind, const std::string& local, const nlohmann::json& manifest, bool enabled)
    {
        if (local.empty()) return;
        nlohmann::json item{
            { "kind", kind },
            { "localName", local },
            { "name", string_field(manifest, "common_name", string_field(manifest, "name", local)) },
            { "pluginName", kind == "plugin" ? local : "" },
            { "enabled", enabled },
            { "owner", "" },
            { "repo", "" }
        };
        if (manifest.contains("github") && manifest["github"].is_object()) {
            const auto& github = manifest["github"];
            if (github.contains("owner") && github["owner"].is_string()) item["owner"] = github["owner"];
            if (github.contains("repo") && github["repo"].is_string())
                item["repo"] = github["repo"];
            else if (github.contains("repo_name") && github["repo_name"].is_string())
                item["repo"] = github["repo_name"];
        }
        if (sources.is_array())
            for (const auto& source : sources) {
                if (!source.is_object() || string_field(source, "kind") != kind || string_field(source, "localName") != local) continue;
                auto safe = public_source(source);
                if (safe.contains("id")) item["sourceId"] = safe["id"];
                for (const auto* key : { "owner", "repo", "revision", "releaseId", "publishedAt", "official" })
                    if (safe.contains(key)) item[key] = safe[key];
                break;
            }
        result.push_back(std::move(item));
    };
    if (plugins.is_array())
        for (const auto& plugin : plugins) {
            if (!plugin.is_object() || !plugin.contains("data") || !plugin["data"].is_object()) continue;
            const auto& data = plugin["data"];
            if (!data.contains("name") || !data["name"].is_string()) continue;
            if (data["name"] == "__internal__" || data["name"] == "core") continue;
            append("plugin", data["name"], data, plugin.contains("enabled") && plugin["enabled"] == true);
        }
    if (themes.is_array())
        for (const auto& theme : themes) {
            if (!theme.is_object() || !theme.contains("data") || !theme["data"].is_object() || !theme.contains("native") || !theme["native"].is_string()) continue;
            append("theme", theme["native"], theme["data"], active_theme != "default" && theme["native"] == active_theme);
        }
    return result;
}
} // namespace head::store
