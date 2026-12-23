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

#include "millennium/auth.h"
#include "rust/engine_rs.h"

#include <cstdint>
#include <stdexcept>

namespace
{
std::string take_rust_string(uint8_t* data, size_t len)
{
    std::string result;
    if (data != nullptr && len > 0) {
        result.assign(reinterpret_cast<const char*>(data), len);
    }
    m_auth_free(data, len);
    return result;
}
} // namespace

/**
 * @brief Build a random string of given length.
 * The CSPRNG and rejection sampling live in the Rust `engine-rs` crate.
 */
const std::string build_random_string(size_t length)
{
    uint8_t* data = nullptr;
    size_t len = 0;
    char err[256] = {};
    if (m_auth_build_random_string(length, &data, &len, err, sizeof(err)) != 0) {
        throw std::runtime_error(err[0] != '\0' ? err : "failed to generate random string");
    }
    return take_rust_string(data, len);
}

/**
 * Constant-time comparison for tokens and other secrets.
 */
bool ConstantTimeEquals(std::string_view lhs, std::string_view rhs)
{
    return m_auth_constant_time_equals(reinterpret_cast<const uint8_t*>(lhs.data()), lhs.size(), reinterpret_cast<const uint8_t*>(rhs.data()), rhs.size()) != 0;
}

const std::string GetScrambledApiPathToken()
{
    uint8_t* data = nullptr;
    size_t len = 0;
    char err[256] = {};
    if (m_auth_get_token(1, &data, &len, err, sizeof(err)) != 0) {
        throw std::runtime_error(err[0] != '\0' ? err : "failed to generate scrambled API path token");
    }
    return take_rust_string(data, len);
}

const std::string GetAuthToken()
{
    uint8_t* data = nullptr;
    size_t len = 0;
    char err[256] = {};
    if (m_auth_get_token(0, &data, &len, err, sizeof(err)) != 0) {
        throw std::runtime_error(err[0] != '\0' ? err : "failed to generate authentication token");
    }
    return take_rust_string(data, len);
}
