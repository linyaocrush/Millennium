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

#include "mep/mep_server.h"
#include "millennium/plugin_ipc.h"

#include <atomic>
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <cstdint>
#include <cstring>
#include <condition_variable>
#include <filesystem>
#include <functional>
#include <future>
#include <mutex>
#include <string>
#include <thread>

#ifdef _WIN32
#include <winsock2.h>
#include <afunix.h>
#include <windows.h>
#include <process.h>
#else
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#endif

using namespace std::chrono_literals;

namespace
{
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

std::string make_socket_path(const char* tag)
{
    static std::atomic<uint64_t> counter{ 0 };
    const auto unique = std::to_string(counter.fetch_add(1));
#ifdef _WIN32
    const auto pid = std::to_string(static_cast<long long>(_getpid()));
    const auto path = mep::default_socket_path();
    return path.substr(0, path.find_last_of('\\') + 1) + "mep-\xE4\xB8\xAD-" + tag + "-" + pid + "-" + unique + ".sock";
#else
    return std::string("/tmp/mep-test-") + tag + "-" + std::to_string(::getpid()) + "-" + unique + ".sock";
#endif
}

socket_guard connect_unix_socket(const std::string& path)
{
    plugin_ipc::socket_fd fd = static_cast<plugin_ipc::socket_fd>(::socket(AF_UNIX, SOCK_STREAM, 0));
    if (fd == plugin_ipc::INVALID_FD) return socket_guard();

    sockaddr_un address{};
    address.sun_family = AF_UNIX;
    std::strncpy(address.sun_path, path.c_str(), sizeof(address.sun_path) - 1);

    if (::connect(fd, reinterpret_cast<sockaddr*>(&address), sizeof(address)) != 0) {
        plugin_ipc::close_fd(fd);
        return socket_guard();
    }
    return socket_guard(fd);
}

void wait_for(const std::function<bool()>& predicate, std::chrono::milliseconds timeout = 2000ms)
{
    const auto deadline = std::chrono::steady_clock::now() + timeout;
    while (!predicate()) {
        if (std::chrono::steady_clock::now() >= deadline) {
            FAIL("timed out waiting for condition");
            return;
        }
        std::this_thread::sleep_for(5ms);
    }
}

nlohmann::json send_request(plugin_ipc::socket_fd fd, const std::string& id, const std::string& method, nlohmann::json params = nullptr)
{
    nlohmann::json request = {
        { "id",     id     },
        { "method", method },
        { "params", params },
    };
    if (!plugin_ipc::write_msg(fd, request)) return nullptr;
    nlohmann::json response;
    if (!plugin_ipc::read_msg(fd, response)) return nullptr;
    return response;
}

std::vector<uint8_t> framed_payload(const std::vector<uint8_t>& payload)
{
    const uint32_t length = static_cast<uint32_t>(payload.size());
    std::vector<uint8_t> frame = {
        static_cast<uint8_t>(length & 0xFF),
        static_cast<uint8_t>((length >> 8) & 0xFF),
        static_cast<uint8_t>((length >> 16) & 0xFF),
        static_cast<uint8_t>((length >> 24) & 0xFF),
    };
    frame.insert(frame.end(), payload.begin(), payload.end());
    return frame;
}

void check_disconnect_after_frame(plugin_ipc::socket_fd fd, const std::vector<uint8_t>& frame, const nlohmann::json& expected_response = nullptr)
{
#ifdef _WIN32
    // Windows AF_UNIX can lose EOF when a peer closes before recv is pending.
    if (expected_response.is_null()) {
        // Keep our send direction open: the server must reject the length header
        // immediately, without relying on the client ending its request stream.
        WSAOVERLAPPED receive{};
        receive.hEvent = ::WSACreateEvent();
        REQUIRE(receive.hEvent != WSA_INVALID_EVENT);
        char byte = 0;
        WSABUF buffer{ 1, &byte };
        DWORD received = 0;
        DWORD flags = 0;
        const int started = ::WSARecv(fd, &buffer, 1, &received, &flags, &receive, nullptr);
        const int start_error = started == SOCKET_ERROR ? ::WSAGetLastError() : 0;
        if (started != SOCKET_ERROR || start_error != WSA_IO_PENDING) {
            ::WSACloseEvent(receive.hEvent);
            CAPTURE(started, start_error);
            FAIL("EOF receive was not pending before the rejected frame");
            return;
        }
        const bool sent = plugin_ipc::send_all(fd, frame.data(), frame.size());
        const DWORD waited = ::WSAWaitForMultipleEvents(1, &receive.hEvent, TRUE, 2000, FALSE);
        if (waited != WSA_WAIT_EVENT_0) {
            ::CancelIoEx(reinterpret_cast<HANDLE>(fd), &receive);
        }
        // Finish cancellation before the stack-owned buffer/OVERLAPPED expire.
        const BOOL completed = ::WSAGetOverlappedResult(fd, &receive, &received, TRUE, &flags);
        const int completion_error = completed ? 0 : ::WSAGetLastError();
        ::WSACloseEvent(receive.hEvent);
        CAPTURE(waited, completion_error);
        REQUIRE(sent);
        REQUIRE(waited == WSA_WAIT_EVENT_0);
        REQUIRE(completed);
        CHECK(received == 0);
        return;
    }
    // End this terminal request's send stream before waiting for its rejection.
    // A deadline must fail the test; it must never count as an observed EOF.
    const DWORD timeout = 2000;
    REQUIRE(::setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, reinterpret_cast<const char*>(&timeout), sizeof(timeout)) == 0);
#endif
    REQUIRE(plugin_ipc::send_all(fd, frame.data(), frame.size()));
#ifdef _WIN32
    REQUIRE(::shutdown(fd, SD_SEND) == 0);
#endif
    nlohmann::json response;
    if (!expected_response.is_null()) {
        REQUIRE(plugin_ipc::read_msg(fd, response));
        CHECK(response == expected_response);
    }
    char extra = 0;
    const auto received = ::recv(fd, &extra, 1, 0);
#ifdef _WIN32
    const int receive_error = received == SOCKET_ERROR ? ::WSAGetLastError() : 0;
    CAPTURE(receive_error);
#endif
    CHECK(received == 0);
}
} // namespace

TEST_CASE("mep_server: dispatches requests, rejects malformed frames and handles oversized frames", "[mep_server]")
{
    const std::string path = make_socket_path("dispatch");
    std::error_code ec;
    std::filesystem::remove(std::filesystem::u8path(path), ec);

    mep::router router;
    router.register_handler("echo", [](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
    {
        return mep::response_t::ok(request.id, request.params);
    });
    router.register_handler("throws", [](const mep::request_t&, const std::shared_ptr<mep::client_context>&) -> mep::response_t
    {
        throw std::runtime_error("handler failure");
    });

    mep::server server(router, path);
    server.start();
    REQUIRE(server.is_running());

    {
        auto client = connect_unix_socket(path);
        REQUIRE(client.get() != plugin_ipc::INVALID_FD);

        auto echo = send_request(client.get(), "1", "echo",
                                 {
                                     { "hello", "world" }
        });
        REQUIRE(echo.is_object());
        CHECK(echo["id"] == "1");
        CHECK(echo["result"] == nlohmann::json({
                                    { "hello", "world" }
        }));
        CHECK(echo["error"].is_null());

        auto unknown = send_request(client.get(), "2", "missing");
        REQUIRE(unknown.is_object());
        CHECK(unknown["id"] == "2");
        CHECK(unknown["error"] == "unknown method: missing");

        auto thrown = send_request(client.get(), "3", "throws");
        REQUIRE(thrown.is_object());
        CHECK(thrown["error"] == "handler threw: handler failure");

        /* Valid msgpack but not a request object. */
        const auto malformed = framed_payload(nlohmann::json::to_msgpack(nlohmann::json{
            { "id", "4" }
        }));
        check_disconnect_after_frame(client.get(), malformed, mep::response_t::err("", "malformed request").to_json());
    }

    {
        auto client = connect_unix_socket(path);
        REQUIRE(client.get() != plugin_ipc::INVALID_FD);

        /* Invalid msgpack payload. */
        check_disconnect_after_frame(client.get(), framed_payload({ 0xC1, 0xC1 }), mep::response_t::err("", "invalid msgpack").to_json());
    }

    {
        auto client = connect_unix_socket(path);
        REQUIRE(client.get() != plugin_ipc::INVALID_FD);

        /* Declared frame larger than MAX_MESSAGE_SIZE must close the connection. */
        const uint32_t oversized = 0xFFFFFFFFu;
        const std::vector<uint8_t> header = {
            static_cast<uint8_t>(oversized & 0xFF),
            static_cast<uint8_t>((oversized >> 8) & 0xFF),
            static_cast<uint8_t>((oversized >> 16) & 0xFF),
            static_cast<uint8_t>((oversized >> 24) & 0xFF),
        };
        check_disconnect_after_frame(client.get(), header);
    }

    server.stop();
    CHECK_FALSE(server.is_running());
    CHECK_FALSE(std::filesystem::exists(std::filesystem::u8path(path)));
}

TEST_CASE("mep_server: subscriptions can be unsubscribed and are cancelled on disconnect", "[mep_server]")
{
    const std::string path = make_socket_path("subs");
    std::error_code ec;
    std::filesystem::remove(std::filesystem::u8path(path), ec);

    auto cancel_count = std::make_shared<std::atomic<int>>(0);
    auto next_subscription = std::make_shared<std::string>();

    mep::router router;
    router.register_handler("watch", [cancel_count, next_subscription](const mep::request_t& request, const std::shared_ptr<mep::client_context>& ctx)
    {
        const std::string id = ctx->subscribe([cancel_count]
        {
            cancel_count->fetch_add(1);
        });
        *next_subscription = id;
        return mep::response_t::ok(request.id, id);
    });
    router.register_handler("unwatch", [next_subscription](const mep::request_t& request, const std::shared_ptr<mep::client_context>& ctx)
    {
        const bool removed = ctx->unsubscribe(*next_subscription);
        return mep::response_t::ok(request.id, removed);
    });

    mep::server server(router, path);
    server.start();

    {
        auto client = connect_unix_socket(path);
        REQUIRE(client.get() != plugin_ipc::INVALID_FD);

        auto watched = send_request(client.get(), "1", "watch");
        REQUIRE(watched.is_object());
        REQUIRE(watched["result"].is_string());
        const std::string subscription_id = watched["result"];

        auto unwatched = send_request(client.get(), "2", "unwatch");
        REQUIRE(unwatched.is_object());
        CHECK(unwatched["result"] == true);
        CHECK(cancel_count->load() == 1);

        auto unwatched_again = send_request(client.get(), "3", "unwatch");
        REQUIRE(unwatched_again.is_object());
        CHECK(unwatched_again["result"] == false);
        CHECK(cancel_count->load() == 1);

        /* Subscribe again and disconnect without unsubscribing. */
        auto watched_again = send_request(client.get(), "4", "watch");
        REQUIRE(watched_again.is_object());
        CHECK(cancel_count->load() == 1);
        client.close_now();

        wait_for([&]
        {
            return cancel_count->load() == 2;
        });
    }

    server.stop();
    CHECK_FALSE(std::filesystem::exists(std::filesystem::u8path(path)));
}

TEST_CASE("mep_server: large borrowed responses and concurrent events remain complete frames", "[mep_server][ipc_framing]")
{
    const std::string path = make_socket_path("large");
    std::error_code ec;
    std::filesystem::remove(std::filesystem::u8path(path), ec);
    const nlohmann::json result = {
        { "text", std::string(1024 * 1024, 'r') },
        { "raw", nlohmann::json::binary({ 0, 0xC1, 0xFF, 0, 1 }) },
    };
    const std::string event_text(128 * 1024, 'e');
    std::promise<std::shared_ptr<mep::client_context>> context_promise;
    auto context_future = context_promise.get_future();
    std::promise<void> start_writes;
    auto started = start_writes.get_future();
    mep::router router;
    router.register_handler("bind", [&](const mep::request_t& request, const std::shared_ptr<mep::client_context>& ctx)
    {
        context_promise.set_value(ctx);
        return mep::response_t::ok(request.id, nullptr);
    });
    router.register_handler("large", [&](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
    {
        start_writes.set_value();
        return mep::response_t::ok(request.id, result);
    });
    mep::server server(router, path);
    server.start();
    REQUIRE(server.is_running());
    auto client = connect_unix_socket(path);
    REQUIRE(client.get() != plugin_ipc::INVALID_FD);
    REQUIRE(send_request(client.get(), "bind", "bind").is_object());
    const auto context = context_future.get();
    REQUIRE(plugin_ipc::write_msg(client.get(), {
                                                    { "id",     "large" },
                                                    { "method", "large" },
                                                    { "params", nullptr }
    }));
    constexpr int event_count = 8;
    std::atomic<bool> events_written{ true };
    std::atomic<int> sent_events{ 0 };
    std::atomic<bool> timed_out{ false };
    std::mutex completion_mutex;
    std::condition_variable completion;
    bool finished = false;
    const auto client_socket = client.get();
    std::jthread watchdog([&]
    {
        std::unique_lock lock(completion_mutex);
        if (completion.wait_for(lock, 5s, [&]
        {
            return finished;
        }))
            return;
        timed_out = true;
#ifdef _WIN32
        ::shutdown(client_socket, SD_BOTH);
#else
        ::shutdown(client_socket, SHUT_RDWR);
#endif
    });
    std::jthread event_writer([&]
    {
        if (started.wait_for(5s) != std::future_status::ready) {
            events_written = false;
            return;
        }
        for (int sequence = 0; sequence < event_count; ++sequence) {
            if (!context->push({
                    { "type",     "event"    },
                    { "sequence", sequence   },
                    { "text",     event_text }
            })) {
                events_written = false;
                return;
            }
            ++sent_events;
        }
    });
    int received_events = 0;
    int received_responses = 0;
    bool payloads_match = true;
    for (int frame = 0; frame < event_count + 1; ++frame) {
        nlohmann::json message;
        if (!plugin_ipc::read_msg(client.get(), message)) {
            payloads_match = false;
            break;
        }
        if (message.value("type", "") == "event") {
            payloads_match = payloads_match && message.value("sequence", -1) == received_events && message.value("text", "") == event_text;
            ++received_events;
        } else {
            payloads_match = payloads_match && message.value("id", "") == "large" && message["result"] == result && message["error"].is_null();
            ++received_responses;
        }
    }
    std::atomic<bool> idle_event_written{ false };
    bool idle_payload_matches = false;
    if (received_events == event_count && received_responses == 1) {
        // After dispatch returns the worker blocks reading the next request.
        // Windows sockets must still permit another thread to push an event.
        std::jthread idle_writer([&]
        {
            std::this_thread::sleep_for(20ms);
            idle_event_written = context->push({
                { "type",     "event"     },
                { "sequence", event_count },
                { "text",     event_text  }
            });
        });
        nlohmann::json idle_event;
        if (plugin_ipc::read_msg(client.get(), idle_event)) {
            idle_payload_matches = idle_event.value("type", "") == "event" && idle_event.value("sequence", -1) == event_count && idle_event.value("text", "") == event_text;
        }
        idle_writer.join();
    }
    // Release a blocked writer before joining if frame decoding failed.
    {
        std::lock_guard lock(completion_mutex);
        finished = true;
    }
    completion.notify_all();
    watchdog.join();
    client.close_now();
    event_writer.join();
    CAPTURE(sent_events.load());
    CHECK_FALSE(timed_out.load());
    CHECK(events_written.load());
    CHECK(payloads_match);
    CHECK(received_events == event_count);
    CHECK(received_responses == 1);
    CHECK(idle_event_written.load());
    CHECK(idle_payload_matches);
    server.stop();
}
