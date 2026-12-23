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

#pragma once

#include <nlohmann/json.hpp>
#include <optional>
#include <string>
#include <string_view>
#include <ctime>

namespace update_release
{
using json = nlohmann::json;

inline bool fresh_negative_check(std::string_view cached, std::string_view current, std::time_t checked, std::time_t now)
{
    return cached == current && checked > 0 && checked <= now && (now - checked) < 6 * 3600;
}

/** Evaluate a raw GitHub page before publishing a new update snapshot. */
json evaluate_page(std::string_view page, size_t per_page, std::string_view channel, std::string_view current);

/** Query entries are [theme, local path] pairs. Only owner/repo pairs are posted. */
json theme_request(const json& query);
json theme_candidates(const json& query, const json& remote);

/** Select the newest non-draft release for the stable or beta channel. */
std::optional<json> select_latest(const json& releases, std::string_view channel);

/** Find an asset whose name is millennium-<tag>-<platform_suffix>. */
std::optional<json> find_platform_asset(const json& release, std::string_view platform_suffix);

/** Find the SHA-256 sidecar belonging to a platform asset. */
std::optional<json> find_checksum_asset(const json& release, const json& platform_asset);

/** Parse a sha256sum-compatible sidecar and return a lowercase digest. */
std::optional<std::string> parse_sha256(std::string_view contents);
} // namespace update_release
