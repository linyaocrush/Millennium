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

#include "millennium/star_parser.h"
#include "millennium/logger.h"
#include <nlohmann/json.hpp>

namespace
{
uint32_t read_u32_le(const uint8_t* p)
{
    return static_cast<uint32_t>(p[0]) | (static_cast<uint32_t>(p[1]) << 8) | (static_cast<uint32_t>(p[2]) << 16) | (static_cast<uint32_t>(p[3]) << 24);
}

uint64_t read_u64_le(const uint8_t* p)
{
    return static_cast<uint64_t>(p[0]) | (static_cast<uint64_t>(p[1]) << 8) | (static_cast<uint64_t>(p[2]) << 16) | (static_cast<uint64_t>(p[3]) << 24) |
           (static_cast<uint64_t>(p[4]) << 32) | (static_cast<uint64_t>(p[5]) << 40) | (static_cast<uint64_t>(p[6]) << 48) | (static_cast<uint64_t>(p[7]) << 56);
}
} // namespace

std::optional<plugin_manager::plugin_t> parse_star_file(const std::filesystem::path& star_path)
{
    const std::u8string u8_path = star_path.u8string();
    const std::string path_utf8(reinterpret_cast<const char*>(u8_path.data()), u8_path.size());

    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    char err_buf[512] = {};
    const int32_t status = m_star_parse_plugin(path_utf8.data(), path_utf8.size(), &out_data, &out_len, err_buf, sizeof(err_buf));
    if (status != 0) {
        LOG_ERROR("star: {} failed to parse: {}", star_path.string(), err_buf[0] != '\0' ? err_buf : "unknown error");
        if (out_data != nullptr) m_star_free(out_data, out_len);
        return std::nullopt;
    }

    const auto parsed = nlohmann::json::parse(out_data, out_data + out_len, nullptr, false);
    if (out_data != nullptr) m_star_free(out_data, out_len);
    if (parsed.is_discarded() || !parsed.is_object() || !parsed.contains("plugin_json") || !parsed["plugin_json"].is_object() || !parsed.contains("plugin_name") ||
        !parsed["plugin_name"].is_string() || !parsed.contains("is_trusted") || !parsed["is_trusted"].is_boolean() || !parsed.contains("has_frontend_js") ||
        !parsed["has_frontend_js"].is_boolean() || !parsed.contains("has_webkit_js") || !parsed["has_webkit_js"].is_boolean() || !parsed.contains("backend_entry") ||
        !parsed["backend_entry"].is_string()) {
        LOG_ERROR("star: {} produced an invalid plugin metadata response", star_path.string());
        return std::nullopt;
    }

    plugin_manager::plugin_t plugin;
    plugin.plugin_name = parsed["plugin_name"].get<std::string>();
    plugin.plugin_json = parsed["plugin_json"];
    plugin.plugin_base_dir = star_path;
    plugin.format = plugin_manager::plugin_format::star;
    plugin.is_trusted = parsed["is_trusted"].get<bool>();
    plugin.has_frontend_js = parsed["has_frontend_js"].get<bool>();
    plugin.has_webkit_js = parsed["has_webkit_js"].get<bool>();
    plugin.backend_entry = parsed["backend_entry"].get<std::string>();
    return plugin;
}

std::string star_read_javascript(const std::filesystem::path& star_path, star_js_section section)
{
    const std::u8string u8_path = star_path.u8string();
    const std::string path_utf8(reinterpret_cast<const char*>(u8_path.data()), u8_path.size());
    const uint32_t section_id = (section == star_js_section::frontend) ? 0u : 1u;

    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    char err_buf[512] = {};
    const int32_t status = m_star_read_javascript(path_utf8.data(), path_utf8.size(), section_id, &out_data, &out_len, err_buf, sizeof(err_buf));
    if (status != 0) {
        LOG_ERROR("star: {} js extract failed: {}", star_path.string(), err_buf[0] != '\0' ? err_buf : "unknown error");
        if (out_data != nullptr) m_star_free(out_data, out_len);
        return {};
    }

    std::string result;
    if (out_data != nullptr) {
        if (out_len > 0) result.assign(reinterpret_cast<const char*>(out_data), out_len);
        m_star_free(out_data, out_len);
    }
    return result;
}

std::unordered_map<std::string, AssetEntry> star_read_asset_index(const std::filesystem::path& star_path)
{
    std::unordered_map<std::string, AssetEntry> result;

    const std::u8string u8_path = star_path.u8string();
    const std::string path_utf8(reinterpret_cast<const char*>(u8_path.data()), u8_path.size());

    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    char err_buf[512] = {};
    const int32_t status = m_star_read_asset_index(path_utf8.data(), path_utf8.size(), &out_data, &out_len, err_buf, sizeof(err_buf));
    if (status != 0) {
        LOG_ERROR("star: {} asset index read failed: {}", star_path.string(), err_buf[0] != '\0' ? err_buf : "unknown error");
        if (out_data != nullptr) m_star_free(out_data, out_len);
        return result;
    }

    if (out_data == nullptr || out_len < 4) {
        if (out_data != nullptr) m_star_free(out_data, out_len);
        return result;
    }

    const uint8_t* p = out_data;
    const uint8_t* const end = out_data + out_len;
    const uint32_t count = read_u32_le(p);
    p += 4;

    for (uint32_t i = 0; i < count; ++i) {
        if (static_cast<size_t>(end - p) < 4) break;
        const uint32_t name_len = read_u32_le(p);
        p += 4;
        if (static_cast<size_t>(end - p) < static_cast<size_t>(name_len)) break;
        std::string name(reinterpret_cast<const char*>(p), name_len);
        p += name_len;

        if (static_cast<size_t>(end - p) < 24) break;
        const uint64_t file_offset = read_u64_le(p);
        const uint64_t compressed_length = read_u64_le(p + 8);
        const uint64_t uncompressed_length = read_u64_le(p + 16);
        p += 24;

        result[name] = AssetEntry{ static_cast<size_t>(file_offset), static_cast<size_t>(compressed_length), static_cast<size_t>(uncompressed_length) };
    }

    m_star_free(out_data, out_len);
    return result;
}
