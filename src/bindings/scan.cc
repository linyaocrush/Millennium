/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
 *
 * ==================================================
 *
 * Copyright (c) 2026 Project Millennium
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

#include <memory>
#include <mutex>
#include <unordered_map>
#include <utility>
#include <vector>
#include <stdexcept>
#include "head/scan.h"
#include "mep/crash_event_bus.h"
#include "rust/engine_rs.h"

#include "millennium/logger.h"
#include "millennium/filesystem.h"

nlohmann::json head::Plugins::FindAllPlugins(std::shared_ptr<plugin_manager> plugin_manager)
{
    nlohmann::json result = nlohmann::json::array();
    const auto foundPlugins = plugin_manager->get_plugin_snapshot();
    const auto pending_crashes = mep::crash_event_bus::instance().get_pending_crashes();

    for (const auto& plugin : *foundPlugins) {
        const bool enabled = plugin_manager->is_enabled(plugin.plugin_name);

        /* Determine runtime status: disabled / running / crashed */
        std::string status = enabled ? "running" : "disabled";
        nlohmann::json crash_info = nullptr;

        for (const auto& crash : pending_crashes) {
            if (crash.plugin_name == plugin.plugin_name) {
                status = "crashed";

                std::string display = crash.display_name;
                if (display.empty()) display = plugin.plugin_json.value("common_name", plugin.plugin_name);

                crash_info = {
                    { "plugin",       crash.plugin_name         },
                    { "displayName",  display                   },
                    { "exitCode",     (uint32_t)crash.exit_code },
                    { "crashDumpDir", crash.crash_dump_dir      }
                };
                break;
            }
        }

        result.push_back({
            { "path",    plugin.plugin_base_dir.generic_string() },
            { "enabled", enabled                                 },
            { "status",  status                                  },
            { "crash",   crash_info                              },
            { "data",    plugin.plugin_json                      }
        });
    }

    return result;
}

std::optional<nlohmann::json> head::Plugins::GetPluginFromName(const std::string& plugin_name, std::shared_ptr<plugin_manager> plugin_manager)
{
    for (const auto& plugin : FindAllPlugins(plugin_manager)) {
        if (plugin.contains("data") && plugin["data"].contains("name") && plugin["data"]["name"] == plugin_name) {
            return plugin;
        }
    }
    return std::nullopt;
}

/**
 * Check if a theme is valid by verifying the existence and validity of skin.json
 * @param theme_native_name The native name of the theme (folder name).
 */
bool head::Themes::IsValid(const std::string& theme_native_name)
{
    const auto path = platform::get_millennium_path() / "themes" / platform::path_from_utf8(theme_native_name) / "skin.json";
    const auto utf8 = platform::path_to_utf8(path);
    return m_theme_file_is_valid(reinterpret_cast<const uint8_t*>(utf8.data()), utf8.size()) != 0;
}

/**
 * Find all themes in the skins directory.
 * @return A JSON array of themes, each containing "native" (the theme folder name) and "data" (and skin data) fields.
 */
namespace
{
struct theme_scan_cache
{
    std::mutex mutex;
    std::unique_ptr<void, decltype(&m_theme_scan_destroy)> scanner{ m_theme_scan_create(), &m_theme_scan_destroy };
    std::string root;
    nlohmann::ordered_json themes = nlohmann::ordered_json::array();
    bool force_colors = true;
};

theme_scan_cache& theme_cache()
{
    static theme_scan_cache cache;
    return cache;
}

bool refresh_themes(theme_scan_cache& cache)
{
    auto root = platform::path_to_utf8(platform::get_millennium_path() / "themes");

    const MThemeScanEntry* entries = nullptr;
    size_t count = 0;
    char error[512]{};
    const int status = m_theme_scan_refresh(cache.scanner.get(), reinterpret_cast<const uint8_t*>(root.data()), root.size(), &entries, &count, error, sizeof(error));
    if (status < 0) {
        logger.log("Filesystem error scanning themes: {}", error);
        return cache.root == root;
    }
    if (status == 0) return true;

    // Rust owns discovery and raw bytes. Keep the ordered_json cache here:
    // unchanged scans do not cross the ABI with JSON, and changed snapshots
    // move existing parsed themes instead of parsing their skin.json again.
    try {
        std::unordered_map<std::string, size_t> previous;
        if (cache.root == root) {
            previous.reserve(cache.themes.size());
            for (size_t index = 0; index < cache.themes.size(); ++index) {
                previous.emplace(cache.themes[index]["native"].get<std::string>(), index);
            }
        }
        nlohmann::ordered_json themes = nlohmann::ordered_json::array();
        themes.get_ref<nlohmann::ordered_json::array_t&>().reserve(count);
        std::vector<std::pair<size_t, size_t>> reused;
        reused.reserve(count);
        for (size_t index = 0; index < count; ++index) {
            const auto& entry = entries[index];
            std::string name(reinterpret_cast<const char*>(entry.native_data), entry.native_len);
            if (entry.changed == 0) {
                const auto found = previous.find(name);
                if (found != previous.end()) {
                    reused.emplace_back(themes.size(), found->second);
                    themes.push_back(nullptr);
                }
                continue;
            }
            auto data = nlohmann::ordered_json::parse(entry.json_data, entry.json_data + entry.json_len, nullptr, false);
            if (data.is_discarded()) {
                logger.log("Skipping invalid skin.json for theme '{}'", name);
                continue;
            }
            themes.push_back({
                { "native", std::move(name) },
                { "data",   std::move(data) }
            });
        }
        // Stage all throwing work before moving entries out of the old cache.
        for (const auto& [destination, source] : reused)
            themes[destination] = std::move(cache.themes[source]);
        cache.root = std::move(root);
        cache.themes = std::move(themes);
    } catch (...) {
        // Rust has advanced its snapshot. Force a complete refresh after a
        // failed C++ parse/allocation rather than retaining mismatched caches.
        cache.scanner.reset(m_theme_scan_create());
        cache.force_colors = true;
        throw;
    }
    return true;
}

nlohmann::ordered_json cached_theme(const theme_scan_cache& cache, const std::string& name)
{
    for (const auto& theme : cache.themes) {
        if (theme["native"] == name) return theme;
    }
    return {
        { "failed", true }
    };
}
} // namespace

nlohmann::ordered_json head::Themes::FindAllThemes()
{
    auto& cache = theme_cache();
    std::lock_guard lock(cache.mutex);
    if (!refresh_themes(cache)) return nlohmann::ordered_json::array();
    return cache.themes;
}

nlohmann::ordered_json head::Themes::GetThemeFromName(const std::string& name)
{
    auto& cache = theme_cache();
    std::lock_guard lock(cache.mutex);
    if (!refresh_themes(cache))
        return {
            { "failed", true }
        };
    return cached_theme(cache, name);
}

head::Themes::ThemePlan head::Themes::BuildThemePlan(const nlohmann::json& settings, const std::string& active, uint64_t known_colors)
{
    auto& cache = theme_cache();
    std::lock_guard lock(cache.mutex);
    if (!refresh_themes(cache)) throw std::runtime_error("Theme directory snapshot unavailable");
    ThemePlan result{ active, cached_theme(cache, active), {} };
    if (active != "default" && result.active_theme.contains("failed")) {
        result.active_name = "default";
        result.active_theme = cached_theme(cache, result.active_name);
    }
    const auto input = settings.dump();
    uint8_t* output = nullptr;
    size_t length = 0;
    char error[512]{};
    const int status =
        m_theme_scan_plan(cache.scanner.get(), reinterpret_cast<const uint8_t*>(input.data()), input.size(), reinterpret_cast<const uint8_t*>(result.active_name.data()),
                          result.active_name.size(), cache.force_colors ? 0 : known_colors, &output, &length, error, sizeof(error));
    const auto free_output = [length](uint8_t* ptr)
    {
        m_engine_free(ptr, length);
    };
    std::unique_ptr<uint8_t, decltype(free_output)> owned(output, free_output);
    if (status < 0) throw std::runtime_error(error);
    result.config = nlohmann::json::parse(output, output + length);
    cache.force_colors = false;
    return result;
}
