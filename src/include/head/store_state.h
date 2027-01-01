#pragma once

#include <nlohmann/json.hpp>
#include <string>

namespace head::store
{
/** Build a fresh view from the scanners; a saved source never implies installation. */
nlohmann::json installed_snapshot(const nlohmann::json& plugins, const nlohmann::json& themes, const nlohmann::json& sources, const std::string& active_theme = {});
std::string repository_key(const std::string& owner, const std::string& repo);
nlohmann::json public_source(const nlohmann::json& source);
} // namespace head::store
