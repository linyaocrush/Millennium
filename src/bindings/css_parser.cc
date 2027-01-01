/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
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

#include "head/css_parser.h"

#include "rust/css_parser_rs.h"
#include "rust/engine_rs.h"

#include <cstdint>
#include <memory>
#include <stdexcept>
#include <utility>
#include <vector>

namespace
{
constexpr size_t CSS_ERR_BUF_SIZE = 512;
constexpr int32_t CSS_STATUS_INVALID_INPUT = -1; /** M_ERR_INVALID_INPUT from m-ffi */

/** RAII wrapper for Rust-owned output buffers; always freed through m_css_free. */
struct css_rust_buffer
{
    uint8_t* data = nullptr;
    size_t len = 0;

    css_rust_buffer() = default;
    css_rust_buffer(const css_rust_buffer&) = delete;
    css_rust_buffer& operator=(const css_rust_buffer&) = delete;

    ~css_rust_buffer()
    {
        if (data != nullptr) m_css_free(data, len);
    }

    std::string copy_string() const
    {
        if (data == nullptr || len == 0) return {};
        return std::string(reinterpret_cast<const char*>(data), len);
    }
};

std::string css_error_message(const char* err_buf, const char* fallback)
{
    return err_buf[0] != '\0' ? std::string(err_buf) : std::string(fallback);
}

[[noreturn]] void throw_css_ffi_error(int32_t status, uint8_t error_kind, const char* err_buf, const char* fallback)
{
    const std::string message = css_error_message(err_buf, fallback);
    if (status == CSS_STATUS_INVALID_INPUT) {
        if (error_kind == M_CSS_ERROR_KIND_OUT_OF_RANGE) throw std::out_of_range(message);
        throw std::invalid_argument(message);
    }
    throw std::runtime_error(message);
}

[[noreturn]] void throw_css_internal_error(int32_t status, const char* err_buf, const char* fallback)
{
    (void)status;
    throw std::runtime_error(css_error_message(err_buf, fallback));
}

void append_u64_le(std::vector<uint8_t>& out, uint64_t value)
{
    for (int i = 0; i < 8; ++i)
        out.push_back(static_cast<uint8_t>((value >> (8 * i)) & 0xFF));
}

void append_blob(std::vector<uint8_t>& out, const std::string& value)
{
    append_u64_le(out, static_cast<uint64_t>(value.size()));
    out.insert(out.end(), value.begin(), value.end());
}

/** Encode properties the same way as Rust `util::encode_properties`. */
std::vector<uint8_t> encode_properties(const std::map<std::string, std::string>& properties)
{
    std::vector<uint8_t> out;
    append_u64_le(out, static_cast<uint64_t>(properties.size()));
    for (const auto& [key, value] : properties) {
        append_blob(out, key);
        append_blob(out, value);
    }
    return out;
}

/** Encode property metadata the same way as Rust `util::encode_property_map`. */
std::vector<uint8_t> encode_property_map(const std::map<std::string, std::pair<std::string, std::string>>& propertyMap)
{
    std::vector<uint8_t> out;
    append_u64_le(out, static_cast<uint64_t>(propertyMap.size()));
    for (const auto& [key, meta] : propertyMap) {
        append_blob(out, key);
        append_blob(out, meta.first);
        append_blob(out, meta.second);
    }
    return out;
}

bool read_u64_le(const uint8_t* data, size_t len, size_t& pos, uint64_t& value)
{
    if (len - pos < 8) return false;
    uint64_t result = 0;
    for (int i = 0; i < 8; ++i)
        result |= static_cast<uint64_t>(data[pos + i]) << (8 * i);
    pos += 8;
    value = result;
    return true;
}

bool read_blob(const uint8_t* data, size_t len, size_t& pos, std::string& value)
{
    uint64_t size = 0;
    if (!read_u64_le(data, len, pos, size)) return false;
    if (size > static_cast<uint64_t>(len - pos)) return false;
    const size_t count = static_cast<size_t>(size);
    value.assign(reinterpret_cast<const char*>(data + pos), count);
    pos += count;
    return true;
}

std::map<std::string, std::string> decode_properties(const css_rust_buffer& buffer)
{
    std::map<std::string, std::string> properties;
    const uint8_t* data = buffer.data;
    const size_t len = buffer.len;
    size_t pos = 0;
    uint64_t count = 0;
    if (!read_u64_le(data, len, pos, count)) throw std::runtime_error("css parse_properties: malformed property output");
    for (uint64_t i = 0; i < count; ++i) {
        std::string key, value;
        if (!read_blob(data, len, pos, key) || !read_blob(data, len, pos, value)) {
            throw std::runtime_error("css parse_properties: malformed property output");
        }
        properties[std::move(key)] = std::move(value);
    }
    if (pos != len) throw std::runtime_error("css parse_properties: trailing property output bytes");
    return properties;
}

std::map<std::string, std::pair<std::string, std::string>> decode_property_map(const css_rust_buffer& buffer)
{
    std::map<std::string, std::pair<std::string, std::string>> propertyMap;
    const uint8_t* data = buffer.data;
    const size_t len = buffer.len;
    size_t pos = 0;
    uint64_t count = 0;
    if (!read_u64_le(data, len, pos, count)) throw std::runtime_error("css parse_properties: malformed metadata output");
    for (uint64_t i = 0; i < count; ++i) {
        std::string key, name, description;
        if (!read_blob(data, len, pos, key) || !read_blob(data, len, pos, name) || !read_blob(data, len, pos, description)) {
            throw std::runtime_error("css parse_properties: malformed metadata output");
        }
        propertyMap[std::move(key)] = { std::move(name), std::move(description) };
    }
    if (pos != len) throw std::runtime_error("css parse_properties: trailing metadata output bytes");
    return propertyMap;
}

/** JSON produced by Rust is only parsed here at the C++/Rust shim boundary. */
nlohmann::json parse_json_output(const css_rust_buffer& buffer)
{
    return nlohmann::json::parse(buffer.copy_string());
}
} // namespace

std::string head::css_parser::generate_theme_colors_css(const nlohmann::json& saved_colors)
{
    if (!saved_colors.is_object()) return ":root {}";

    std::vector<MThemeColorEntry> entries;
    entries.reserve(saved_colors.size());
    for (const auto& [name, value] : saved_colors.items()) {
        if (!value.is_string()) continue;
        const auto& text = value.get_ref<const std::string&>();
        if (text.empty()) continue;
        entries.push_back({ reinterpret_cast<const uint8_t*>(name.data()), name.size(), reinterpret_cast<const uint8_t*>(text.data()), text.size() });
    }

    uint8_t* output = nullptr;
    size_t length = 0;
    char error[CSS_ERR_BUF_SIZE]{};
    const auto status = m_theme_colors_css(entries.data(), entries.size(), &output, &length, error, sizeof(error));
    const auto free_output = [length](uint8_t* data)
    {
        m_engine_free(data, length);
    };
    const std::unique_ptr<uint8_t, decltype(free_output)> owned(output, free_output);
    if (status != 0) throw_css_internal_error(status, error, "theme color rendering failed");
    return std::string(reinterpret_cast<const char*>(output), length);
}

std::string head::css_parser::trim(const std::string& str)
{
    css_rust_buffer out;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    const int32_t status = m_css_trim(reinterpret_cast<const uint8_t*>(str.data()), str.size(), &out.data, &out.len, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_internal_error(status, err_buf, "css trim failed");
    return out.copy_string();
}

std::optional<std::string> head::css_parser::convert_from_hex(const std::string& color, color_type type)
{
    css_rust_buffer out;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    uint8_t has_value = 0;
    uint8_t error_kind = 0;
    const int32_t status = m_css_convert_from_hex(reinterpret_cast<const uint8_t*>(color.data()), color.size(), static_cast<int32_t>(type), &has_value, &out.data, &out.len,
                                                  &error_kind, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_ffi_error(status, error_kind, err_buf, "css convert_from_hex failed");
    if (has_value == 0) return std::nullopt;
    return out.copy_string();
}

std::optional<std::string> head::css_parser::convert_to_hex(const std::string& color, color_type type)
{
    css_rust_buffer out;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    uint8_t has_value = 0;
    uint8_t error_kind = 0;
    const int32_t status = m_css_convert_to_hex(reinterpret_cast<const uint8_t*>(color.data()), color.size(), static_cast<int32_t>(type), &has_value, &out.data, &out.len,
                                                &error_kind, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_ffi_error(status, error_kind, err_buf, "css convert_to_hex failed");
    if (has_value == 0) return std::nullopt;
    return out.copy_string();
}

std::string head::css_parser::expand_shorthand_hex(const std::string& shortHex)
{
    css_rust_buffer out;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    const int32_t status = m_css_expand_shorthand_hex(reinterpret_cast<const uint8_t*>(shortHex.data()), shortHex.size(), &out.data, &out.len, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_internal_error(status, err_buf, "css expand_shorthand_hex failed");
    return out.copy_string();
}

head::color_type head::css_parser::try_raw_parse(const std::string& color)
{
    int32_t out_type = 0;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    const int32_t status = m_css_try_raw_parse(reinterpret_cast<const uint8_t*>(color.data()), color.size(), &out_type, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_internal_error(status, err_buf, "css try_raw_parse failed");
    return static_cast<color_type>(out_type);
}

head::color_type head::css_parser::parse_color(const std::string& color)
{
    int32_t out_type = 0;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    const int32_t status = m_css_parse_color(reinterpret_cast<const uint8_t*>(color.data()), color.size(), &out_type, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_internal_error(status, err_buf, "css parse_color failed");
    return static_cast<color_type>(out_type);
}

json head::css_parser::generate_color_metadata(const std::map<std::string, std::string>& properties, const std::map<std::string, std::pair<std::string, std::string>>& propertyMap)
{
    const std::vector<uint8_t> encoded_properties = encode_properties(properties);
    const std::vector<uint8_t> encoded_property_map = encode_property_map(propertyMap);
    css_rust_buffer out;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    uint8_t error_kind = 0;
    const int32_t status = m_css_generate_color_metadata(encoded_properties.data(), encoded_properties.size(), encoded_property_map.data(), encoded_property_map.size(), &out.data,
                                                         &out.len, &error_kind, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_ffi_error(status, error_kind, err_buf, "css generate_color_metadata failed");
    return parse_json_output(out);
}

std::string head::css_parser::extract_root_block(const std::string& fileContent)
{
    css_rust_buffer out;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    const int32_t status = m_css_extract_root_block(reinterpret_cast<const uint8_t*>(fileContent.data()), fileContent.size(), &out.data, &out.len, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_internal_error(status, err_buf, "css extract_root_block failed");
    return out.copy_string();
}

void head::css_parser::parse_properties(const std::string& block, std::map<std::string, std::string>& properties,
                                        std::map<std::string, std::pair<std::string, std::string>>& propertyMap)
{
    css_rust_buffer properties_buf;
    css_rust_buffer property_map_buf;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    const int32_t status = m_css_parse_properties(reinterpret_cast<const uint8_t*>(block.data()), block.size(), &properties_buf.data, &properties_buf.len, &property_map_buf.data,
                                                  &property_map_buf.len, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_internal_error(status, err_buf, "css parse_properties failed");

    auto parsed_properties = decode_properties(properties_buf);
    auto parsed_property_map = decode_property_map(property_map_buf);
    for (auto& [key, value] : parsed_properties)
        properties[key] = std::move(value);
    for (auto& [key, meta] : parsed_property_map)
        propertyMap[key] = std::move(meta);
}

nlohmann::json head::css_parser::parse_root_colors(const std::filesystem::path& filePath)
{
    css_rust_buffer out;
    char err_buf[CSS_ERR_BUF_SIZE] = {};
    uint8_t error_kind = 0;
    const auto utf8 = filePath.u8string();
    const int32_t status = m_css_parse_root_colors(reinterpret_cast<const uint8_t*>(utf8.data()), utf8.size(), &out.data, &out.len, &error_kind, err_buf, sizeof(err_buf));
    if (status != 0) throw_css_ffi_error(status, error_kind, err_buf, "css parse_root_colors failed");
    return parse_json_output(out);
}
