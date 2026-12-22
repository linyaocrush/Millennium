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

#include "millennium/semver.h"
#include "rust/plugin_resolver_rs.h"
#include <stdexcept>

namespace
{
std::string take_string(uint8_t* data, size_t len)
{
    std::string result;
    if (data != nullptr && len > 0) {
        result.assign(reinterpret_cast<const char*>(data), len);
    }
    return result;
}
} // namespace

semver::semver_version::semver_version(int maj, int min, int pat, const std::string& pre, const std::string& bld) : major(maj), minor(min), patch(pat), prerelease(pre), build(bld)
{
}

semver::semver_version semver::parse(const std::string& version)
{
    MSemverVersion parsed{};
    char err_buf[256] = {};
    const int32_t status = m_semver_parse(version.data(), version.size(), &parsed, err_buf, sizeof(err_buf));
    if (status != 0) {
        throw std::invalid_argument(err_buf[0] != '\0' ? std::string(err_buf) : std::string("Invalid semver format"));
    }

    semver_version result(parsed.major, parsed.minor, parsed.patch, take_string(parsed.prerelease, parsed.prerelease_len), take_string(parsed.build, parsed.build_len));
    m_semver_free_version(&parsed);
    return result;
}

int semver::cmp_pre_release(const std::string& pre1, const std::string& pre2)
{
    int32_t result = 0;
    char err_buf[256] = {};
    const int32_t status = m_semver_cmp_pre_release(pre1.data(), pre1.size(), pre2.data(), pre2.size(), &result, err_buf, sizeof(err_buf));
    if (status != 0) {
        throw std::invalid_argument(err_buf[0] != '\0' ? std::string(err_buf) : std::string("Invalid prerelease identifier"));
    }
    return result;
}

int semver::cmp(const std::string& v1, const std::string& v2)
{
    int32_t result = 0;
    char err_buf[256] = {};
    const int32_t status = m_semver_cmp(v1.data(), v1.size(), v2.data(), v2.size(), &result, err_buf, sizeof(err_buf));
    if (status != 0) {
        throw std::invalid_argument("Invalid semver format");
    }
    return result;
}

bool semver::satisfies(const std::string& version, const std::string& range)
{
    uint8_t satisfied = 0;
    char err_buf[256] = {};
    const int32_t status = m_semver_satisfies(version.data(), version.size(), range.data(), range.size(), &satisfied, err_buf, sizeof(err_buf));
    /** Unparseable versions never reject a plugin. */
    return status != 0 || satisfied != 0;
}
