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

#include "rust/url_policy_rs.h"
#include <stdexcept>
#include <string>

namespace utils
{
namespace url
{
inline std::string encode_url(const std::string& value, bool path = true)
{
    std::string encoded;
    if (value.size() > encoded.max_size() / 3) throw std::length_error("URL component too long");
    encoded.resize(value.size() * 3);
    encoded.resize(m_url_encode(value.data(), value.size(), path, encoded.data()));
    return encoded;
}

inline std::string plat_encode_url(const std::string& path)
{
#if defined(__linux__) || defined(__APPLE__)
    return encode_url(!path.empty() && path[0] == '/' ? path.substr(1) : path);
#elif _WIN32
    return encode_url(path);
#endif
}

inline std::string decode_url(std::string url)
{
    url.resize(m_url_decode_path(url.data(), url.size()));
    return url;
}

inline std::string encode_query_value(const std::string& value)
{
    return encode_url(value, false);
}

inline std::string get_url_from_path(const std::string baseAddress, const std::string path)
{
    return baseAddress + plat_encode_url(path);
}

inline std::string get_path_from_url(const std::string& path)
{
    // Remove query parameters for file path
    std::string cleanPath = path;
    size_t queryPos = cleanPath.find('?');
    if (queryPos != std::string::npos) {
        cleanPath = cleanPath.substr(0, queryPos);
    }

#if defined(__linux__) || defined(__APPLE__)
    return "/" + decode_url(cleanPath);
#elif _WIN32
    return decode_url(cleanPath);
#endif
}

} // namespace url
} // namespace utils
