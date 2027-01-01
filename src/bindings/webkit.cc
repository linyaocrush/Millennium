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

#include "head/webkit.h"
#include "rust/engine_rs.h"
#include <stdexcept>
#include "millennium/config.h"
#include "millennium/filesystem.h"
#include "millennium/http_hooks.h"
#include "millennium/logger.h"
#include "nlohmann/json_fwd.hpp"

#include <unordered_set>

head::theme_webkit_mgr::theme_webkit_mgr(std::shared_ptr<plugin_manager> plugin_manager, std::shared_ptr<network_hook_ctl> network_hook_ctl)
    : m_plugin_manager(std::move(plugin_manager)), m_network_hook_ctl(std::move(network_hook_ctl))
{
}

void head::theme_webkit_mgr::unregister_plugin_hooks()
{
    std::lock_guard<std::mutex> lock(m_hooks_mutex);
    m_plugin_hooks = m_network_hook_ctl->replace_hooks(m_plugin_hooks, {});
}

void head::theme_webkit_mgr::set_theme_hooks(std::vector<network_hook_ctl::hook_t> hooks)
{
    std::lock_guard<std::mutex> lock(m_hooks_mutex);
    m_theme_hooks = m_network_hook_ctl->replace_hooks(m_theme_hooks, std::move(hooks));
}

std::vector<head::theme_webkit_mgr::webkit_item> head::theme_webkit_mgr::parse_conditional_data(const nlohmann::json& conditional_patches, const std::string& theme_name)
{
    const auto definition = conditional_patches.dump();
    const auto saved = CONFIG.get({ "themes", "conditions", theme_name }, nlohmann::json::object()).dump();
    uint8_t* output = nullptr;
    size_t length = 0;
    char error[512]{};
    const int status = m_theme_select_patches(reinterpret_cast<const uint8_t*>(definition.data()), definition.size(), reinterpret_cast<const uint8_t*>(saved.data()), saved.size(),
                                              &output, &length, error, sizeof(error));
    const auto free_output = [length](uint8_t* ptr)
    {
        m_engine_free(ptr, length);
    };
    std::unique_ptr<uint8_t, decltype(free_output)> owned(output, free_output);
    if (status < 0) throw std::runtime_error(error);
    const auto patches = nlohmann::json::parse(output, output + length);
    std::vector<webkit_item> result;
    result.reserve(patches.size());
    for (const auto& patch : patches)
        result.push_back({ patch["match_pattern"], patch["path"], patch["fileType"] });
    return result;
}

unsigned long long head::theme_webkit_mgr::add_browser_hook(const std::string& path, const std::string& regex, network_hook_ctl::TagTypes type)
{
    const network_hook_ctl::hook_t hook{ path, std::regex(regex), type };

    std::lock_guard<std::mutex> lock(m_hooks_mutex);
    unsigned long long hook_id = m_network_hook_ctl->add_hook(hook);
    m_plugin_hooks.push_back(hook_id);
    return hook_id;
}

bool head::theme_webkit_mgr::remove_browser_hook(unsigned long long hookId)
{
    std::lock_guard<std::mutex> lock(m_hooks_mutex);
    auto it = std::find(m_plugin_hooks.begin(), m_plugin_hooks.end(), hookId);
    if (it != m_plugin_hooks.end()) {
        m_plugin_hooks.erase(it);
        return m_network_hook_ctl->remove_hook(hookId);
    }
    return false;
}

void head::theme_webkit_mgr::add_conditional_data(const nlohmann::json& data, const std::string& theme_name, std::vector<network_hook_ctl::hook_t>& hooks)
{
    try {
        const auto patches = parse_conditional_data(data, theme_name);
        nlohmann::json selected = nlohmann::json::array();
        for (const auto& patch : patches)
            selected.push_back({
                { "path",          patch.path          },
                { "match_pattern", patch.match_pattern },
                { "fileType",      patch.fileType      }
            });
        add_selected_patches(selected, theme_name, hooks);
    } catch (const std::exception& e) {
        LOG_ERROR("Error adding conditional data: {}", e.what());
    }
}

void head::theme_webkit_mgr::add_selected_patches(const nlohmann::json& patches, const std::string& theme_name, std::vector<network_hook_ctl::hook_t>& hooks)
{
    try {
        for (const auto& patch : patches) {
            const auto path = patch["path"].get<std::string>();
            const auto pattern = patch["match_pattern"].get<std::string>();
            const auto kind = patch["fileType"].get<std::string>();
            if (path.empty() || pattern.empty()) continue;
            const auto full_path = platform::path_to_utf8(platform::path_from_utf8(theme_name) / platform::path_from_utf8(path));
            if (kind == "TargetCss")
                hooks.push_back({ full_path, std::regex(pattern), network_hook_ctl::TagTypes::STYLESHEET });
            else if (kind == "TargetJs")
                hooks.push_back({ full_path, std::regex(pattern), network_hook_ctl::TagTypes::JAVASCRIPT });
        }
    } catch (const std::exception& e) {
        LOG_ERROR("Error adding conditional data: {}", e.what());
    }
}
