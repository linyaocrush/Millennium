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

#include "mep_router.h"
#include "rust/mep_rs.h"

#include <cstddef>
#include <cstdint>
#include <cstdlib>
#include <memory>
#include <string>

namespace mep
{

#ifdef _WIN32
/* window AF_UNIX sockets use regular filesystem paths.
   %TEMP% is per-user so multiple Steam instances won't collide. */
inline const std::string DEFAULT_SOCKET_PATH = []() -> std::string
{
    const char* tmp = std::getenv("TEMP");
    return std::string(tmp ? tmp : "C:\\Windows\\Temp") + "\\millennium-mep.sock";
}();
#else
static constexpr const char* DEFAULT_SOCKET_PATH = "/tmp/millennium-mep.sock";
#endif

static constexpr std::size_t MAX_MESSAGE_SIZE = 4u * 1024u * 1024u;

/**
 * MEP socket server.
 *
 * The listener, connection workers, frame codec and MessagePack request
 * decoding/response encoding live in the Rust `mep-rs` crate; this class is a
 * thin C++ facade that owns the router and per-connection subscriptions.
 */
class server
{
  public:
    explicit server(router& router, std::string socket_path = DEFAULT_SOCKET_PATH);
    ~server();

    void start();
    void stop();

    bool is_running() const noexcept;

    using socket_t = int;

  private:
    struct impl;
    std::unique_ptr<impl> m_impl;

    static bool restrict_endpoint(const uint8_t* path, size_t path_len) noexcept;
    static bool peer_is_same_user(size_t fd) noexcept;
    static int32_t dispatch_request(void* userdata, const void* conn, const uint8_t* id, size_t id_len, const uint8_t* method, size_t method_len,
                                    const uint8_t* params_mp, size_t params_len, MepEmitFn emit, void* emit_ctx) noexcept;
    static void connection_closed(void* userdata, const void* conn) noexcept;
};

} // namespace mep
