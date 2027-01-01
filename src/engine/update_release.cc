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

#include "millennium/update_release.h"
#include "rust/update_release_rs.h"
#include <memory>
#include <stdexcept>

namespace
{
template <typename Function, typename... Args> update_release::json call_json(Function function, Args... args)
{
    uint8_t* data = nullptr;
    size_t len = 0;
    char error[256] = {};
    const auto status = function(args..., &data, &len, error, sizeof(error));
    const auto release = [len](uint8_t* ptr)
    {
        m_update_release_free(ptr, len);
    };
    const std::unique_ptr<uint8_t, decltype(release)> buffer(data, release);
    if (status != 0 || !data) throw std::runtime_error(error[0] ? error : "Missing update result");
    return update_release::json::parse(data, data + len);
}

std::optional<update_release::json> take_optional_json(uint8_t* data, size_t len, uint8_t found)
{
    std::optional<update_release::json> result;
    if (found != 0 && data != nullptr) {
        auto parsed = update_release::json::parse(data, data + len, nullptr, false);
        if (!parsed.is_discarded()) {
            result = std::move(parsed);
        }
    }
    m_update_release_free(data, len);
    return result;
}
} // namespace

namespace update_release
{
json evaluate_page(std::string_view page, size_t per_page, std::string_view channel, std::string_view current)
{
    return call_json(m_update_release_page, page.data(), page.size(), per_page, channel.data(), channel.size(), current.data(), current.size());
}

json theme_request(const json& query)
{
    const auto input = query.dump();
    return call_json(m_theme_updates, input.data(), input.size(), nullptr, size_t{ 0 });
}

json theme_candidates(const json& query, const json& remote)
{
    const auto input = query.dump();
    const auto response = remote.dump();
    return call_json(m_theme_updates, input.data(), input.size(), response.data(), response.size());
}

std::optional<json> select_latest(const json& releases, std::string_view channel)
{
    const std::string releases_text = releases.dump();
    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    uint8_t found = 0;
    char err_buf[256] = {};
    const int32_t status =
        m_update_release_select_latest(releases_text.data(), releases_text.size(), channel.data(), channel.size(), &out_data, &out_len, &found, err_buf, sizeof(err_buf));
    if (status != 0) {
        m_update_release_free(out_data, out_len);
        return std::nullopt;
    }
    return take_optional_json(out_data, out_len, found);
}

std::optional<json> find_platform_asset(const json& release, std::string_view platform_suffix)
{
    const std::string release_text = release.dump();
    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    uint8_t found = 0;
    char err_buf[256] = {};
    const int32_t status = m_update_release_find_platform_asset(release_text.data(), release_text.size(), platform_suffix.data(), platform_suffix.size(), &out_data, &out_len,
                                                                &found, err_buf, sizeof(err_buf));
    if (status != 0) {
        m_update_release_free(out_data, out_len);
        return std::nullopt;
    }
    return take_optional_json(out_data, out_len, found);
}

std::optional<json> find_checksum_asset(const json& release, const json& platform_asset)
{
    const std::string release_text = release.dump();
    const std::string asset_text = platform_asset.dump();
    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    uint8_t found = 0;
    char err_buf[256] = {};
    const int32_t status =
        m_update_release_find_checksum_asset(release_text.data(), release_text.size(), asset_text.data(), asset_text.size(), &out_data, &out_len, &found, err_buf, sizeof(err_buf));
    if (status != 0) {
        m_update_release_free(out_data, out_len);
        return std::nullopt;
    }
    return take_optional_json(out_data, out_len, found);
}

std::optional<std::string> parse_sha256(std::string_view contents)
{
    uint8_t* out_data = nullptr;
    size_t out_len = 0;
    uint8_t found = 0;
    char err_buf[256] = {};
    const int32_t status = m_update_release_parse_sha256(contents.data(), contents.size(), &out_data, &out_len, &found, err_buf, sizeof(err_buf));
    if (status != 0) {
        m_update_release_free(out_data, out_len);
        return std::nullopt;
    }
    if (!found || out_data == nullptr || out_len == 0) {
        m_update_release_free(out_data, out_len);
        return std::nullopt;
    }
    std::string digest(reinterpret_cast<const char*>(out_data), out_len);
    m_update_release_free(out_data, out_len);
    return digest;
}
} // namespace update_release
