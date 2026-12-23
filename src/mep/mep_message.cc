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

#include "mep/mep_message.h"
#include "rust/mep_json_rs.h"

#include <cstdint>
#include <cstring>

namespace mep
{
namespace
{
struct rust_buffer
{
    uint8_t* data = nullptr;
    size_t len = 0;

    rust_buffer() = default;
    rust_buffer(const rust_buffer&) = delete;
    rust_buffer& operator=(const rust_buffer&) = delete;

    ~rust_buffer()
    {
        if (data != nullptr) m_mep_free(data, len);
    }

    std::string str() const
    {
        if (data == nullptr || len == 0) return {};
        return std::string(reinterpret_cast<const char*>(data), len);
    }
};

bool parse_output_json(const rust_buffer& buffer, nlohmann::json& out)
{
    if (buffer.data == nullptr || buffer.len == 0) return false;
    out = nlohmann::json::parse(buffer.data, buffer.data + buffer.len, nullptr, false);
    return !out.is_discarded();
}
} // namespace

std::optional<request_t> request_t::from_json(const nlohmann::json& j) noexcept
{
    try
    {
        const std::string input = j.dump();
        rust_buffer id;
        rust_buffer method;
        rust_buffer params;
        char err[128] = {};
        const int32_t status = m_mep_request_from_json_text(reinterpret_cast<const uint8_t*>(input.data()), input.size(), &id.data, &id.len, &method.data, &method.len,
                                                            &params.data, &params.len, err, sizeof(err));
        if (status != 0) return std::nullopt;

        request_t request;
        request.id = id.str();
        request.method = method.str();
        if (!parse_output_json(params, request.params)) return std::nullopt;
        return request;
    }
    catch (...)
    {
        return std::nullopt;
    }
}

nlohmann::json request_t::to_json() const
{
    try
    {
        const std::string params = this->params.dump();
        rust_buffer out;
        char err[128] = {};
        const int32_t status = m_mep_request_to_json_text(reinterpret_cast<const uint8_t*>(id.data()), id.size(), reinterpret_cast<const uint8_t*>(method.data()),
                                                          method.size(), reinterpret_cast<const uint8_t*>(params.data()), params.size(), &out.data, &out.len, err,
                                                          sizeof(err));
        nlohmann::json parsed;
        if (status != 0 || !parse_output_json(out, parsed)) return nlohmann::json::object();
        return parsed;
    }
    catch (...)
    {
        return nlohmann::json::object();
    }
}

response_t response_t::ok(const std::string& id, nlohmann::json result)
{
    return { id, std::move(result), std::nullopt };
}

response_t response_t::err(const std::string& id, const std::string& message)
{
    return { id, nullptr, message };
}

nlohmann::json response_t::to_json() const
{
    try
    {
        const std::string result_text = result.dump();
        const std::string error_text = error ? *error : std::string();
        rust_buffer out;
        char err[128] = {};
        const int32_t status =
            m_mep_response_to_json_text(reinterpret_cast<const uint8_t*>(id.data()), id.size(), reinterpret_cast<const uint8_t*>(result_text.data()), result_text.size(),
                                        reinterpret_cast<const uint8_t*>(error_text.data()), error_text.size(), error.has_value() ? 1 : 0, &out.data, &out.len, err,
                                        sizeof(err));
        nlohmann::json parsed;
        if (status != 0 || !parse_output_json(out, parsed)) return nlohmann::json::object();
        return parsed;
    }
    catch (...)
    {
        return nlohmann::json::object();
    }
}
} // namespace mep
