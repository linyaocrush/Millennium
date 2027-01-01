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

#include "mep/exception_capture.h"
#include <algorithm>
#include <memory>

namespace mep
{

exception_capture& exception_capture::instance()
{
    // Shutdown still removes listeners after static destruction starts.
    // Intentionally retain this service for the lifetime of the process.
    static exception_capture* inst = new exception_capture();
    return *inst;
}

void exception_capture::start(std::shared_ptr<cdp_client> cdp, std::shared_ptr<plugin_manager> pm)
{
    if (m_started.exchange(true)) return;
    m_pm = std::move(pm);
    cdp->on("Runtime.exceptionThrown", [this](const nlohmann::json& params)
    {
        on_exception_event(params);
    });
}

void exception_capture::on_exception_event(const nlohmann::json& params)
{
    exception_entry entry;
    entry.plugin = attribute_plugin(params);
    entry.raw = params;

    {
        std::lock_guard<std::mutex> lock(m_ring_mutex);
        if (m_ring.size() < RING_SIZE) {
            m_ring.push_back(entry);
        } else {
            m_ring[m_write_pos % RING_SIZE] = entry;
        }
        ++m_write_pos;
    }

    std::vector<listener_fn> targets;
    {
        std::lock_guard<std::mutex> lock(m_listener_mutex);
        for (const auto& [id, pair] : m_listeners) {
            if (pair.first.empty() || pair.first == entry.plugin) {
                targets.push_back(pair.second);
            }
        }
    }

    for (const auto& fn : targets) {
        try {
            fn(entry);
        } catch (...) {
        }
    }
}

std::shared_ptr<const std::vector<exception_capture::plugin_path_entry>> exception_capture::get_plugin_index() const
{
    if (!m_pm) return {};

    const std::uint64_t revision = m_pm->plugins_revision();
    {
        std::lock_guard<std::mutex> lock(m_index_mutex);
        if (m_index_initialized && m_index_revision == revision) {
            return m_plugin_index;
        }
    }

    auto index = std::make_shared<std::vector<plugin_path_entry>>();
    const auto snapshot = m_pm->get_plugin_snapshot();
    for (const auto& p : *snapshot) {
        if (p.is_internal) continue;
        std::string base = p.plugin_base_dir.generic_string();
        if (!base.empty()) {
            index->push_back({ std::move(base), p.plugin_name });
        }
    }
    std::sort(index->begin(), index->end(), [](const plugin_path_entry& a, const plugin_path_entry& b)
    {
        return a.base.size() > b.base.size();
    });

    std::shared_ptr<const std::vector<plugin_path_entry>> result = std::move(index);
    {
        std::lock_guard<std::mutex> lock(m_index_mutex);
        m_plugin_index = result;
        m_index_revision = revision;
        m_index_initialized = true;
    }
    return result;
}

std::string exception_capture::attribute_plugin(const nlohmann::json& params) const
{
    if (!m_pm) return "millennium";

    const nlohmann::json* details = nullptr;
    if (params.contains("exceptionDetails")) {
        details = &params["exceptionDetails"];
    }
    if (!details) return "millennium";

    auto plugins = get_plugin_index();
    if (!plugins || plugins->empty()) return "millennium";

    auto check_url = [&](const std::string& url) -> std::string
    {
        for (const auto& p : *plugins) {
            if (url.find(p.base) != std::string::npos) {
                return p.name;
            }
        }
        return {};
    };

    /* check the direct exception url first */
    if (details->contains("url") && (*details)["url"].is_string()) {
        auto result = check_url((*details)["url"].get_ref<const std::string&>());
        if (!result.empty()) return result;
    }

    /* then walk the stack trace */
    if (details->contains("stackTrace") && (*details)["stackTrace"].contains("callFrames")) {
        for (const auto& frame : (*details)["stackTrace"]["callFrames"]) {
            if (!frame.contains("url") || !frame["url"].is_string()) continue;
            auto result = check_url(frame["url"].get_ref<const std::string&>());
            if (!result.empty()) return result;
        }
    }

    return "millennium";
}

std::vector<exception_entry> exception_capture::get_recent(const std::string& plugin, std::size_t max) const
{
    std::lock_guard<std::mutex> lock(m_ring_mutex);

    std::vector<exception_entry> out;
    out.reserve((std::min)(max, m_ring.size()));

    const std::size_t total = m_ring.size();
    const std::size_t start = (m_write_pos > 0) ? m_write_pos - 1 : 0;

    for (std::size_t i = 0; i < total && out.size() < max; ++i) {
        std::size_t idx = (total < RING_SIZE) ? (total - 1 - i) : ((start - i + RING_SIZE) % RING_SIZE);
        const auto& e = m_ring[idx];
        if (plugin.empty() || e.plugin == plugin) {
            out.push_back(e);
        }
    }

    std::reverse(out.begin(), out.end());
    return out;
}

int exception_capture::add_listener(const std::string& plugin, listener_fn fn)
{
    int id = ++m_id_counter;
    std::lock_guard<std::mutex> lock(m_listener_mutex);
    m_listeners[id] = { plugin, std::move(fn) };
    return id;
}

void exception_capture::remove_listener(int id)
{
    std::lock_guard<std::mutex> lock(m_listener_mutex);
    m_listeners.erase(id);
}

} // namespace mep
