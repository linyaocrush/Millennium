#pragma once
#include <cstdint>
#include <nlohmann/json.hpp>
#include <string>
namespace head::Themes
{
struct ThemePlan
{
    std::string active_name;
    nlohmann::ordered_json active_theme;
    nlohmann::json config;
};
ThemePlan BuildThemePlan(const nlohmann::json&, const std::string&, uint64_t);
nlohmann::ordered_json GetThemeFromName(const std::string&);
bool IsValid(const std::string&);
} // namespace head::Themes
