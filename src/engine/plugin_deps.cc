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

#include "millennium/plugin_deps.h"
#include "rust/plugin_resolver_rs.h"
#include <nlohmann/json.hpp>
#include <stdexcept>

namespace
{
MPluginText text_view(const std::string& text)
{
    return { reinterpret_cast<const uint8_t*>(text.data()), text.size() };
}

std::vector<MPluginText> text_views(const std::vector<std::string>& texts)
{
    std::vector<MPluginText> views;
    views.reserve(texts.size());
    for (const auto& text : texts)
        views.push_back(text_view(text));
    return views;
}

nlohmann::json evaluate_runtime(const std::vector<plugin_deps::runtime_plugin>& plugins, uint32_t operation, const std::vector<std::string>& query = {})
{
    std::vector<std::vector<MPluginText>> required(plugins.size()), optional(plugins.size());
    std::vector<MPluginRuntimeEntry> entries;
    entries.reserve(plugins.size());
    for (size_t index = 0; index < plugins.size(); ++index) {
        const auto& plugin = plugins[index];
        required[index] = text_views(plugin.required);
        optional[index] = text_views(plugin.optional);
        entries.push_back({ text_view(plugin.name), text_view(plugin.version), required[index].data(), required[index].size(), optional[index].data(), optional[index].size(),
                            static_cast<uint8_t>(plugin.enabled), static_cast<uint8_t>(plugin.can_defer) });
    }
    const auto query_views = text_views(query);
    struct rust_result
    {
        uint8_t* data = nullptr;
        size_t len = 0;
        ~rust_result()
        {
            m_plugin_resolver_free(data, len);
        }
    } result;
    char error[256] = {};
    const auto status =
        m_plugin_runtime_evaluate(entries.data(), entries.size(), operation, query_views.data(), query_views.size(), &result.data, &result.len, error, sizeof(error));
    if (status != 0) throw std::runtime_error(error[0] ? error : "plugin runtime: evaluation failed");
    const auto parsed = nlohmann::json::parse(result.data, result.data + result.len, nullptr, false);
    if (!parsed.is_array()) throw std::runtime_error("plugin runtime: invalid result");
    return parsed;
}
} // namespace

std::vector<std::string> plugin_deps::unmet_specs(const std::vector<runtime_plugin>& plugins, const std::vector<std::string>& specs)
{
    return evaluate_runtime(plugins, M_PLUGIN_RUNTIME_UNMET, specs).get<std::vector<std::string>>();
}

std::vector<size_t> plugin_deps::enabled_dependents(const std::vector<runtime_plugin>& plugins, const std::string& name)
{
    return evaluate_runtime(plugins, M_PLUGIN_RUNTIME_DEPENDENTS, { name }).get<std::vector<size_t>>();
}

std::vector<plugin_deps::runtime_removal> plugin_deps::prune_unrunnable(const std::vector<runtime_plugin>& plugins)
{
    const auto result = evaluate_runtime(plugins, M_PLUGIN_RUNTIME_PRUNE);
    std::vector<runtime_removal> removed;
    removed.reserve(result.size());
    for (const auto& entry : result)
        removed.push_back({ entry.at("index").get<size_t>(), entry.at("unmet").get<std::vector<std::string>>() });
    return removed;
}

std::vector<size_t> plugin_deps::deferred_frontends(const std::vector<runtime_plugin>& plugins)
{
    return evaluate_runtime(plugins, M_PLUGIN_RUNTIME_DEFERRED).get<std::vector<size_t>>();
}

std::map<std::string, size_t> plugin_deps::index_by_name(const std::vector<std::pair<std::string, std::vector<std::string>>>& plugins)
{
    /** First occurrence wins when two plugins share a name. */
    std::map<std::string, size_t> indices;
    for (size_t i = 0; i < plugins.size(); ++i) {
        indices.try_emplace(plugins[i].first, i);
    }
    return indices;
}

std::vector<size_t> plugin_deps::resolve_load_order(const std::vector<std::pair<std::string, std::vector<std::string>>>& plugins, std::vector<std::string>& out_cycle)
{
    nlohmann::json input = nlohmann::json::array();
    for (const auto& [name, specs] : plugins) {
        input.push_back({
            { "name",  name  },
            { "specs", specs }
        });
    }

    const std::string payload = input.dump();
    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    char err_buf[256] = {};
    const int32_t status = m_plugin_deps_resolve(payload.data(), payload.size(), &out_data, &out_len, err_buf, sizeof(err_buf));
    if (status != 0) {
        throw std::runtime_error(err_buf[0] != '\0' ? std::string(err_buf) : std::string("plugin_deps: failed to resolve load order"));
    }

    std::string result;
    if (out_data != nullptr && out_len > 0) {
        result.assign(reinterpret_cast<const char*>(out_data), out_len);
    }
    m_plugin_resolver_free(out_data, out_len);

    const auto parsed = nlohmann::json::parse(result, nullptr, false);
    if (parsed.is_discarded() || !parsed.is_object() || !parsed.contains("order") || !parsed.contains("cycle") || !parsed["order"].is_array() || !parsed["cycle"].is_array()) {
        throw std::runtime_error("plugin_deps: invalid resolver response");
    }

    std::vector<size_t> order;
    for (const auto& entry : parsed["order"]) {
        if (!entry.is_number_unsigned()) {
            throw std::runtime_error("plugin_deps: invalid load order entry");
        }
        order.push_back(entry.get<size_t>());
    }
    for (const auto& entry : parsed["cycle"]) {
        if (!entry.is_string()) {
            throw std::runtime_error("plugin_deps: invalid cycle entry");
        }
        out_cycle.push_back(entry.get<std::string>());
    }
    return order;
}
