/**
 *  ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
 *
 *  ==================================================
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

#include "mep/log_normalize.h"
#include "rust/mep_rs.h"

#include <algorithm>
#include <cstring>

using json = nlohmann::json;

namespace mep
{
namespace
{
const uint8_t* bytes_of(const std::string& value)
{
    return reinterpret_cast<const uint8_t*>(value.data());
}

json take_json(uint8_t* data, size_t len)
{
    json parsed;
    if (data != nullptr && len > 0)
    {
        parsed = json::parse(data, data + len, nullptr, false);
    }
    if (data != nullptr) m_mep_rs_free(data, len);
    if (parsed.is_discarded()) return json();
    return parsed;
}
} // namespace

json normalize_log_entry(const logger_base::log_entry& e)
{
    uint8_t* data = nullptr;
    size_t len = 0;
    const int status = m_mep_normalize_log_entry(static_cast<int>(e.level), bytes_of(e.message), e.message.size(), bytes_of(e.file), e.file.size(), e.line, e.timestamp_us,
                                                 &data, &len);
    if (status != 0)
    {
        if (data != nullptr) m_mep_rs_free(data, len);
        return json();
    }
    return take_json(data, len);
}

json normalize_console_entry(const console_entry& e)
{
    try
    {
        const std::string raw = e.raw.dump();
        uint8_t* data = nullptr;
        size_t len = 0;
        const int status = m_mep_normalize_console_entry(bytes_of(raw), raw.size(), &data, &len);
        if (status != 0)
        {
            if (data != nullptr) m_mep_rs_free(data, len);
            return json();
        }
        return take_json(data, len);
    }
    catch (...)
    {
        return json();
    }
}

json normalize_patch_entry(const patch_event& e)
{
    MepPatchEvent view{};
    view.event_type = bytes_of(e.event_type);
    view.event_type_len = e.event_type.size();
    view.plugin_name = bytes_of(e.plugin_name);
    view.plugin_name_len = e.plugin_name.size();
    view.other_plugin = bytes_of(e.other_plugin);
    view.other_plugin_len = e.other_plugin.size();
    view.filename = bytes_of(e.filename);
    view.filename_len = e.filename.size();
    view.detail = bytes_of(e.detail);
    view.detail_len = e.detail.size();
    view.find_pattern = bytes_of(e.find_pattern);
    view.find_pattern_len = e.find_pattern.size();
    view.transform_patterns = bytes_of(e.transform_patterns);
    view.transform_patterns_len = e.transform_patterns.size();
    view.before_text = bytes_of(e.before_text);
    view.before_text_len = e.before_text.size();
    view.after_text = bytes_of(e.after_text);
    view.after_text_len = e.after_text.size();
    view.timestamp_ms = e.timestamp_ms;
    uint8_t* data = nullptr;
    size_t len = 0;
    const int status = m_mep_normalize_patch_entry(&view, &data, &len);
    if (status != 0)
    {
        if (data != nullptr) m_mep_rs_free(data, len);
        return json();
    }
    return take_json(data, len);
}

json collect_log_snapshot(plugin_logger& backend_logger, std::size_t max_per_source)
{
    const std::string plugin_name = backend_logger.get_plugin_name(false);

    std::vector<json> entries;

    for (const auto& e : backend_logger.collect_logs())
    {
        entries.push_back(normalize_log_entry(e));
    }
    for (const auto& e : console_capture::instance().get_recent(plugin_name, max_per_source))
    {
        entries.push_back(normalize_console_entry(e));
    }
    for (const auto& e : patch_stream_recorder::instance().get_recent(plugin_name, max_per_source))
    {
        entries.push_back(normalize_patch_entry(e));
    }

    std::sort(entries.begin(), entries.end(), [](const json& a, const json& b)
    {
        return a.value("timestamp_us", uint64_t(0)) < b.value("timestamp_us", uint64_t(0));
    });

    json snapshot = json::array();
    for (auto& e : entries)
    {
        snapshot.push_back(std::move(e));
    }
    return snapshot;
}
} // namespace mep
