#pragma once

#include "head/installer_progress.h"
#include <filesystem>
#include <nlohmann/json.hpp>
#include <mutex>
#include <optional>
#include <string>
#include <utility>

namespace head::store
{
using json = nlohmann::json;
std::recursive_mutex& installer_mutex();
std::optional<std::pair<std::string, std::string>> parse_github_repository(const std::string& input);
std::optional<json> select_github_release(const json& releases, bool include_prerelease);
bool github_update_available(const json& installed, const json& candidate);
bool valid_package_name(const std::string& name, const std::string& kind);
std::string decode_github_content(const std::string& encoded);
json resolve_github(const std::string& input, bool include_prerelease);
json check_github_update(const json& source, bool include_prerelease);
json official_plugin_update_source(const std::string& id, const std::string& name, const std::string& commit, bool star);
/** Read both source trees without changing them; the caller owns cleanup of the exclusive merged directory. */
void prepare_package_update(const std::filesystem::path& installed, const std::filesystem::path& incoming, const std::filesystem::path& merged);

/** Called only with server-resolved metadata by the internal plugin/theme installers. */
json install_github_package(const json& resolved, const std::filesystem::path& root, installer_progress report, bool update);
json install_official_plugin_package(const std::string& download_url, std::size_t size, const std::filesystem::path& root, installer_progress report);
} // namespace head::store
