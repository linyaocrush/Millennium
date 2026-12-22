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
        input.push_back({ { "name", name }, { "specs", specs } });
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
