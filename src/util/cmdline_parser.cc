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
#include "millennium/cmdline_parser.h"
#include "rust/cmdline_parser_rs.h"
#include <algorithm>
#include <cstring>

namespace
{
uint32_t read_u32_le(const uint8_t*& cursor, const uint8_t* end)
{
    if (static_cast<size_t>(end - cursor) < 4) return 0;
    const uint32_t value =
        static_cast<uint32_t>(cursor[0]) | (static_cast<uint32_t>(cursor[1]) << 8) | (static_cast<uint32_t>(cursor[2]) << 16) | (static_cast<uint32_t>(cursor[3]) << 24);
    cursor += 4;
    return value;
}

bool read_string(const uint8_t*& cursor, const uint8_t* end, std::string& out)
{
    const uint32_t len = read_u32_le(cursor, end);
    if (static_cast<size_t>(end - cursor) < len) return false;
    out.assign(reinterpret_cast<const char*>(cursor), len);
    cursor += len;
    return true;
}
} // namespace

command::command(const char* full_cmd)
{
    parse(full_cmd);
}

std::string_view command::executable() const
{
    auto slash = exec.rfind('/');
    auto backslash = exec.rfind('\\');
    size_t sep = std::string::npos;

    if (slash != std::string::npos && backslash != std::string::npos)
        sep = std::max(slash, backslash);
    else if (slash != std::string::npos)
        sep = slash;
    else if (backslash != std::string::npos)
        sep = backslash;

    return sep != std::string::npos ? std::string_view(exec).substr(sep + 1) : std::string_view(exec);
}

void command::ensure_param(std::string_view key, const char* value)
{
    std::string entry = value ? std::string(key) + "=" + value : std::string(key);

    for (auto& p : params) {
        if (p == key || (p.size() > key.size() && p.compare(0, key.size(), key) == 0 && p[key.size()] == '=')) {
            p = entry;
            return;
        }
    }

    params.insert(params.begin(), std::move(entry));
}

void command::remove_param(std::string_view key)
{
    params.erase(std::remove_if(params.begin(), params.end(),
                                [&](const std::string& p)
    {
        return p == key || (p.size() > key.size() && p.compare(0, key.size(), key) == 0 && p[key.size()] == '=');
    }),
                 params.end());
}

std::string command::build() const
{
    std::string result;
    result += quote_token(exec);
    for (const auto& p : params) {
        result += ' ';
        result += quote_token(p);
    }
    return result;
}

bool command::is_quote_char(char c)
{
#ifdef _WIN32
    return c == '"';
#else
    return c == '"' || c == '\'';
#endif
}

std::string command::quote_token(const std::string& s)
{
    uint8_t* out = nullptr;
    size_t out_len = 0;
    char err_buf[64] = {};
    const int32_t status = m_cmdline_quote_token(s.data(), s.size(), &out, &out_len, err_buf, sizeof(err_buf));
    std::string result = s;
    if (status == 0 && out != nullptr) {
        result.assign(reinterpret_cast<const char*>(out), out_len);
    }
    m_cmdline_parser_free(out, out_len);
    return result;
}

void command::parse(const char* full_cmd)
{
    if (!full_cmd) return;

    uint8_t* out = nullptr;
    size_t out_len = 0;
    char err_buf[64] = {};
    const size_t input_len = std::strlen(full_cmd);
    const int32_t status = m_cmdline_parse(full_cmd, input_len, &out, &out_len, err_buf, sizeof(err_buf));
    if (status != 0 || out == nullptr) {
        m_cmdline_parser_free(out, out_len);
        return;
    }

    const uint8_t* cursor = out;
    const uint8_t* end = out + out_len;
    if (!read_string(cursor, end, exec)) {
        m_cmdline_parser_free(out, out_len);
        return;
    }
    const uint32_t count = read_u32_le(cursor, end);
    for (uint32_t i = 0; i < count; ++i) {
        std::string param;
        if (!read_string(cursor, end, param)) break;
        params.push_back(std::move(param));
    }
    m_cmdline_parser_free(out, out_len);
}

void command::flush(std::string& token, bool& first)
{
    if (first) {
        exec = std::move(token);
        first = false;
    } else {
        params.push_back(std::move(token));
    }
    token.clear();
}
