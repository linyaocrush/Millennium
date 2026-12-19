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

#include <algorithm>
#include <cctype>

namespace update_release
{
std::optional<json> select_latest(const json& releases, std::string_view channel)
{
    if (!releases.is_array() || (channel != "stable" && channel != "beta")) return std::nullopt;

    for (const auto& release : releases) {
        if (!release.is_object() || release.value("draft", false)) continue;
        if (channel == "stable" && release.value("prerelease", true)) continue;
        if (!release.value("tag_name", std::string{}).empty()) return release;
    }

    return std::nullopt;
}

std::optional<json> find_platform_asset(const json& release, std::string_view platform_suffix)
{
    if (!release.is_object() || !release.contains("assets") || !release["assets"].is_array()) return std::nullopt;

    const std::string target_name = "millennium-" + release.value("tag_name", std::string{}) + "-" + std::string(platform_suffix);
    for (const auto& asset : release["assets"]) {
        if (asset.is_object() && asset.value("name", std::string{}) == target_name) return asset;
    }

    return std::nullopt;
}

std::optional<json> find_checksum_asset(const json& release, const json& platform_asset)
{
    if (!release.is_object() || !release.contains("assets") || !release["assets"].is_array() || !platform_asset.is_object()) return std::nullopt;

    const std::string asset_name = platform_asset.value("name", std::string{});
    constexpr std::string_view archive_extension = ".zip";
    if (asset_name.size() < archive_extension.size() || asset_name.substr(asset_name.size() - archive_extension.size()) != archive_extension) return std::nullopt;

    const std::string checksum_name = asset_name.substr(0, asset_name.size() - archive_extension.size()) + ".sha256";
    for (const auto& asset : release["assets"]) {
        if (asset.is_object() && asset.value("name", std::string{}) == checksum_name) return asset;
    }

    return std::nullopt;
}

std::optional<std::string> parse_sha256(std::string_view contents)
{
    const auto begin = contents.find_first_not_of(" \t\r\n");
    if (begin == std::string_view::npos || contents.size() - begin < 64) return std::nullopt;

    std::string digest(contents.substr(begin, 64));
    const auto is_hex = [](unsigned char c)
    {
        return std::isxdigit(c) != 0;
    };
    if (!std::all_of(digest.begin(), digest.end(), is_hex)) return std::nullopt;

    if (contents.size() - begin > 64) {
        const char next = contents[begin + 64];
        if (next != ' ' && next != '\t' && next != '\r' && next != '\n') return std::nullopt;
    }

    std::transform(digest.begin(), digest.end(), digest.begin(), [](unsigned char c)
    {
        return static_cast<char>(std::tolower(c));
    });
    return digest;
}
} // namespace update_release
