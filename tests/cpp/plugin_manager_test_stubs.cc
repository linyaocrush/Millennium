/**
 * Test-only implementations for the platform/config dependencies used by
 * plugin_manager.cc. Keeps the dependency and scanning tests hermetic.
 */

#include "millennium/config.h"
#include "millennium/environment.h"
#include "millennium/filesystem.h"

#include <cstdlib>
#include <fstream>
#include <iterator>

config_manager::config_manager()
{
    _data = nlohmann::json::object();
}

config_manager::~config_manager() = default;

void config_manager::register_listener(config_manager::listener listener)
{
    std::lock_guard<std::recursive_mutex> lock(_mutex);
    _listeners.push_back(std::move(listener));
}
void config_manager::unregister_listener(config_manager::listener)
{
}

nlohmann::json config_manager::get(std::initializer_list<std::string> segments, const nlohmann::json& def)
{
    std::lock_guard<std::recursive_mutex> lock(_mutex);
    const nlohmann::json* current = &_data;

    auto it = segments.begin();
    for (; it != segments.end(); ++it) {
        if (!current->is_object() || !current->contains(*it)) return def;
        if (std::next(it) == segments.end()) return (*current)[*it];
        current = &(*current)[*it];
    }
    return def;
}

void config_manager::set(std::initializer_list<std::string> segments, const nlohmann::json& value, bool skip_propagation)
{
    std::lock_guard<std::recursive_mutex> lock(_mutex);
    nlohmann::json* current = &_data;

    auto it = segments.begin();
    auto last = std::prev(segments.end());
    for (; it != last; ++it) {
        if (!current->is_object()) *current = nlohmann::json::object();
        if (!current->contains(*it) || !(*current)[*it].is_object()) (*current)[*it] = nlohmann::json::object();
        current = &(*current)[*it];
    }
    if (!current->is_object()) *current = nlohmann::json::object();
    const auto old_value = current->contains(*last) ? (*current)[*last] : nlohmann::json(nullptr);
    (*current)[*last] = value;
    if (!skip_propagation && old_value != value) {
        std::string key;
        for (const auto& segment : segments) {
            if (!key.empty()) key += ".";
            key += segment;
        }
        for (const auto& callback : _listeners)
            callback(key, old_value, value);
    }
}

namespace platform
{
std::filesystem::path path_from_utf8(const std::string& text)
{
    return std::filesystem::path(std::u8string(reinterpret_cast<const char8_t*>(text.data()), text.size()));
}

std::string path_to_utf8(const std::filesystem::path& path)
{
    const auto text = path.generic_u8string();
    return { reinterpret_cast<const char*>(text.data()), text.size() };
}

std::string environment::get(std::string key)
{
    const char* value = std::getenv(key.c_str());
    return value ? std::string(value) : std::string();
}

std::string environment::get(std::string key, std::string fallback)
{
    const char* value = std::getenv(key.c_str());
    return value ? std::string(value) : fallback;
}

nlohmann::json read_file_json(const std::string& filename, bool* success)
{
    try {
        std::ifstream file(filename);
        if (!file) throw file_exception("unable to open " + filename);
        nlohmann::json result;
        file >> result;
        if (success) *success = true;
        return result;
    } catch (const file_exception&) {
        if (success) *success = false;
        throw;
    } catch (const std::exception& exception) {
        if (success) *success = false;
        throw file_exception(exception.what());
    }
}
} // namespace platform
