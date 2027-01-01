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

#include "millennium/plugin_ipc.h"
#include "rpc.h"

#include <atomic>
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

#ifndef _WIN32
#include <arpa/inet.h>
#include <netinet/in.h>
#include <sys/socket.h>
#include <unistd.h>
#endif

void log_runtime_error(const std::string&)
{
}
void log_lua_error(const char*, const char*)
{
}

namespace
{
void ensure_networking()
{
#ifdef _WIN32
    static const bool initialized = []
    {
        WSADATA data;
        return WSAStartup(MAKEWORD(2, 2), &data) == 0;
    }();
    REQUIRE(initialized);
#endif
}

class socket_guard
{
  public:
    explicit socket_guard(plugin_ipc::socket_fd fd = plugin_ipc::INVALID_FD) : m_fd(fd)
    {
    }
    ~socket_guard()
    {
        close_now();
    }
    socket_guard(const socket_guard&) = delete;
    socket_guard& operator=(const socket_guard&) = delete;
    socket_guard(socket_guard&& other) noexcept : m_fd(other.m_fd)
    {
        other.m_fd = plugin_ipc::INVALID_FD;
    }
    socket_guard& operator=(socket_guard&& other) noexcept
    {
        if (this != &other) {
            close_now();
            m_fd = other.m_fd;
            other.m_fd = plugin_ipc::INVALID_FD;
        }
        return *this;
    }

    plugin_ipc::socket_fd get() const
    {
        return m_fd;
    }

    void close_now()
    {
        if (m_fd != plugin_ipc::INVALID_FD) {
            plugin_ipc::close_fd(m_fd);
            m_fd = plugin_ipc::INVALID_FD;
        }
    }

  private:
    plugin_ipc::socket_fd m_fd;
};

bool make_socket_pair(socket_guard& client, socket_guard& server)
{
    ensure_networking();

    plugin_ipc::socket_fd listener = ::socket(AF_INET, SOCK_STREAM, 0);
    if (listener == plugin_ipc::INVALID_FD) return false;
    socket_guard listener_guard(listener);

    sockaddr_in address{};
    address.sin_family = AF_INET;
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    address.sin_port = 0;

    if (::bind(listener, reinterpret_cast<sockaddr*>(&address), sizeof(address)) != 0) return false;
    if (::listen(listener, 1) != 0) return false;

#ifdef _WIN32
    int address_length = sizeof(address);
#else
    socklen_t address_length = sizeof(address);
#endif
    if (::getsockname(listener, reinterpret_cast<sockaddr*>(&address), &address_length) != 0) return false;

    plugin_ipc::socket_fd client_fd = ::socket(AF_INET, SOCK_STREAM, 0);
    if (client_fd == plugin_ipc::INVALID_FD) return false;
    socket_guard client_guard(client_fd);

    if (::connect(client_fd, reinterpret_cast<sockaddr*>(&address), sizeof(address)) != 0) return false;

    plugin_ipc::socket_fd server_fd = ::accept(listener, nullptr, nullptr);
    if (server_fd == plugin_ipc::INVALID_FD) return false;

    client = std::move(client_guard);
    server = socket_guard(server_fd);
    return true;
}

bool send_response(plugin_ipc::socket_fd fd, int id, const nlohmann::json& result, const std::string* error = nullptr)
{
    nlohmann::json response = {
        { "type", plugin_ipc::TYPE_RESPONSE },
        { "id",   id                        },
    };
    if (error != nullptr) {
        response["error"] = *error;
    } else {
        response["result"] = result;
    }
    return plugin_ipc::write_msg(fd, response);
}

std::string call_error_message(rpc_client& client, const std::string& method)
{
    try {
        (void)client.call(method, nullptr);
    } catch (const std::exception& ex) {
        return ex.what();
    }
    return {};
}
} // namespace

TEST_CASE("rpc: call sends a request and returns the matching response", "[rpc]")
{
    socket_guard client_fd;
    socket_guard server_fd;
    REQUIRE(make_socket_pair(client_fd, server_fd));

    std::atomic<bool> request_ok{ false };
    std::thread server([&]
    {
        nlohmann::json request;
        if (!plugin_ipc::read_msg(server_fd.get(), request)) return;
        request_ok = request.value("type", "") == plugin_ipc::TYPE_REQUEST && request.value("id", -1) == 1 && request.value("method", "") == "ping" &&
                     request.value("params", nlohmann::json()).value("x", 0) == 7;
        send_response(server_fd.get(), request.value("id", -1),
                      {
                          { "pong", true }
        });
    });

    rpc_client client(client_fd.get());
    auto result = client.call("ping", {
                                          { "x", 7 }
    });
    server.join();

    CHECK(request_ok.load());
    CHECK(result.value("pong", false));
    CHECK(client.connected());
    client_fd.close_now();
}

TEST_CASE("rpc: error responses throw with the server error message", "[rpc]")
{
    socket_guard client_fd;
    socket_guard server_fd;
    REQUIRE(make_socket_pair(client_fd, server_fd));

    std::thread server([&]
    {
        nlohmann::json request;
        if (!plugin_ipc::read_msg(server_fd.get(), request)) return;
        const std::string error = "permission denied";
        send_response(server_fd.get(), request.value("id", -1), nullptr, &error);
    });

    rpc_client client(client_fd.get());
    CHECK(call_error_message(client, "fail") == "permission denied");
    server.join();
    client_fd.close_now();
}

TEST_CASE("rpc: notifications received while waiting are deferred and handled by run()", "[rpc]")
{
    socket_guard client_fd;
    socket_guard server_fd;
    REQUIRE(make_socket_pair(client_fd, server_fd));

    std::thread server([&]
    {
        nlohmann::json request;
        if (!plugin_ipc::read_msg(server_fd.get(), request)) return;
        nlohmann::json notify = {
            { "type",   plugin_ipc::TYPE_NOTIFY },
            { "method", "event"                 },
            { "params", { { "value", 5 } }      },
        };
        plugin_ipc::write_msg(server_fd.get(), notify);
        send_response(server_fd.get(), request.value("id", -1), 42);
    });

    rpc_client client(client_fd.get());
    auto result = client.call("wait", nullptr);
    server.join();
    CHECK(result == 42);

    /* Now drive run(): the server sends a notification and a request; the client
       handler answers both and the loop exits once the server closes the link. */
    socket_guard client2_fd;
    socket_guard server2_fd;
    REQUIRE(make_socket_pair(client2_fd, server2_fd));

    std::mutex mutex;
    std::vector<std::string> notifications;
    std::vector<std::string> requests;
    std::atomic<bool> response_seen{ false };

    rpc_client client2(client2_fd.get());
    std::thread client_thread([&]
    {
        client2.run([&](const std::string& method, const nlohmann::json& params) -> nlohmann::json
        {
            std::lock_guard<std::mutex> lock(mutex);
            if (method == "notify") {
                notifications.push_back(method);
                return nullptr;
            }
            requests.push_back(method + ":" + params.dump());
            return {
                { "echo", method }
            };
        });
    });

    {
        nlohmann::json notify = {
            { "type",   plugin_ipc::TYPE_NOTIFY },
            { "method", "notify"                },
            { "params", nullptr                 },
        };
        REQUIRE(plugin_ipc::write_msg(server2_fd.get(), notify));

        nlohmann::json request = {
            { "type",   plugin_ipc::TYPE_REQUEST },
            { "id",     7                        },
            { "method", "hello"                  },
            { "params", { { "a", 1 } }           },
        };
        REQUIRE(plugin_ipc::write_msg(server2_fd.get(), request));

        nlohmann::json response;
        REQUIRE(plugin_ipc::read_msg(server2_fd.get(), response));
        response_seen =
            response.value("type", "") == plugin_ipc::TYPE_RESPONSE && response.value("id", -1) == 7 && response.value("result", nlohmann::json()).value("echo", "") == "hello";
    }
    server2_fd.close_now();
    client_thread.join();
    client2_fd.close_now();

    CHECK(response_seen.load());
    std::lock_guard<std::mutex> lock(mutex);
    REQUIRE(notifications.size() == 1);
    REQUIRE(requests.size() == 1);
    CHECK(requests[0] == "hello:{\"a\":1}");
}

TEST_CASE("rpc: out-of-order responses are stashed for the outer call", "[rpc]")
{
    socket_guard client_fd;
    socket_guard server_fd;
    REQUIRE(make_socket_pair(client_fd, server_fd));

    std::thread server([&]
    {
        nlohmann::json request;
        if (!plugin_ipc::read_msg(server_fd.get(), request)) return;
        /* Respond to the *next* call id before the current one. */
        send_response(server_fd.get(), 2, "stashed");
        send_response(server_fd.get(), 1, "first");
    });

    rpc_client client(client_fd.get());
    auto first = client.call("outer", nullptr);
    auto second = client.call("second", nullptr);
    server.join();

    CHECK(first == "first");
    CHECK(second == "stashed");
    client_fd.close_now();
}

TEST_CASE("rpc: nested call from a request handler during run()", "[rpc]")
{
    socket_guard client_fd;
    socket_guard server_fd;
    REQUIRE(make_socket_pair(client_fd, server_fd));

    rpc_client client(client_fd.get());
    std::atomic<bool> nested_value_ok{ false };
    std::atomic<bool> outer_value_ok{ false };
    std::atomic<bool> outer_params_ok{ false };
    const std::string outer_text(64 * 1024, 'o');
    const std::string inner_text(128 * 1024, 'i');

    std::thread client_thread([&]
    {
        client.run([&](const std::string& method, const nlohmann::json& params) -> nlohmann::json
        {
            if (method == "outer") {
                auto result = client.call("nested", {
                                                        { "arg", 3 }
                });
                // The nested response grows/reuses the Rust receive buffer.
                // The outer request must already own its decoded parameters.
                outer_params_ok = params.value("text", "") == outer_text;
                return result;
            }
            return {
                { "handled", method }
            };
        });
    });

    std::thread server([&]
    {
        nlohmann::json outer_request = {
            { "type",   plugin_ipc::TYPE_REQUEST   },
            { "id",     10                         },
            { "method", "outer"                    },
            { "params", { { "text", outer_text } } },
        };
        if (!plugin_ipc::write_msg(server_fd.get(), outer_request)) return;

        nlohmann::json nested_request;
        if (!plugin_ipc::read_msg(server_fd.get(), nested_request)) return;
        nested_value_ok = nested_request.value("type", "") == plugin_ipc::TYPE_REQUEST && nested_request.value("method", "") == "nested" &&
                          nested_request.value("params", nlohmann::json()).value("arg", 0) == 3;
        if (!send_response(server_fd.get(), nested_request.value("id", -1), inner_text)) return;

        nlohmann::json outer_response;
        if (!plugin_ipc::read_msg(server_fd.get(), outer_response)) return;
        outer_value_ok =
            outer_response.value("type", "") == plugin_ipc::TYPE_RESPONSE && outer_response.value("id", -1) == 10 && outer_response.value("result", nlohmann::json()) == inner_text;
    });

    server.join();
    /* Only close after the server side observed the complete nested handshake. */
    server_fd.close_now();
    client_thread.join();
    client_fd.close_now();

    CHECK(nested_value_ok.load());
    CHECK(outer_value_ok.load());
    CHECK(outer_params_ok.load());
}

TEST_CASE("rpc: persistent frame buffers accept split input and reject invalid payloads", "[rpc][ipc_framing]")
{
    socket_guard client_fd;
    socket_guard server_fd;
    REQUIRE(make_socket_pair(client_fd, server_fd));
    const nlohmann::json first = {
        { "message", std::string(8192, 'a') }
    };
    const nlohmann::json second = {
        { "message", std::string(16384, 'b') }
    };
    std::thread sender([&]
    {
        [&]
        {
            const auto payload = nlohmann::json::to_msgpack(first);
            const uint32_t length = static_cast<uint32_t>(payload.size());
            for (unsigned shift = 0; shift < 32; shift += 8) {
                const auto byte = static_cast<uint8_t>(length >> shift);
                if (!plugin_ipc::send_all(server_fd.get(), &byte, 1)) return;
            }
            if (!plugin_ipc::send_all(server_fd.get(), payload.data(), 3)) return;
            if (!plugin_ipc::send_all(server_fd.get(), payload.data() + 3, payload.size() - 3)) return;
            if (!plugin_ipc::write_msg(server_fd.get(), second)) return;
            plugin_ipc::write_frame(server_fd.get(), { 0xC1 });
        }();
        server_fd.close_now();
    });
    plugin_ipc::frame_buffer buffer;
    nlohmann::json decoded_first, decoded_second, invalid;
    const bool first_ok = plugin_ipc::read_msg(client_fd.get(), decoded_first, buffer);
    const bool second_ok = plugin_ipc::read_msg(client_fd.get(), decoded_second, buffer);
    const bool invalid_ok = plugin_ipc::read_msg(client_fd.get(), invalid, buffer);
    sender.join();
    CHECK(first_ok);
    CHECK(second_ok);
    CHECK_FALSE(invalid_ok);
    CHECK(decoded_first == first);
    CHECK(decoded_second == second);
}

TEST_CASE("rpc: persistent frame buffers reject invalid lengths and truncated reads", "[rpc][ipc_framing]")
{
    for (const auto& wire : {
             std::vector<uint8_t>{ 0, 0, 0, 0 },
             std::vector<uint8_t>{ 1, 0, 0, 1 },
             std::vector<uint8_t>{ 1, 0 },
             std::vector<uint8_t>{ 4, 0, 0, 0, 0xC0, 0xC0 }
    }) {
        CAPTURE(wire);
        socket_guard client_fd;
        socket_guard server_fd;
        REQUIRE(make_socket_pair(client_fd, server_fd));
        REQUIRE(plugin_ipc::send_all(server_fd.get(), wire.data(), wire.size()));
        server_fd.close_now();
        plugin_ipc::frame_buffer buffer;
        nlohmann::json message;
        CHECK_FALSE(plugin_ipc::read_msg(client_fd.get(), message, buffer));
    }
}

TEST_CASE("rpc: disconnect fails pending and subsequent calls", "[rpc]")
{
    socket_guard client_fd;
    socket_guard server_fd;
    REQUIRE(make_socket_pair(client_fd, server_fd));

    std::thread server([&]
    {
        nlohmann::json request;
        plugin_ipc::read_msg(server_fd.get(), request);
        server_fd.close_now();
    });

    rpc_client client(client_fd.get());
    CHECK(call_error_message(client, "drop").find("disconnected") != std::string::npos);
    server.join();
    CHECK_FALSE(client.connected());

    const std::string second_error = call_error_message(client, "again");
    CHECK(second_error.find("not connected") != std::string::npos);
    client_fd.close_now();
}
