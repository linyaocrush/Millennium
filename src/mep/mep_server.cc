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
#include "millennium/ipc_security.h"

#include <stdexcept>

#ifdef _WIN32
#include <winsock2.h>
#include <afunix.h>
#pragma comment(lib, "ws2_32.lib")
#else
#if defined(__APPLE__)
#include <sys/endian.h>
#else
#include <endian.h>
#endif
#include <fcntl.h>
#include <sys/socket.h>
#include <sys/un.h>
#include <unistd.h>
#endif

#include <atomic>
#include <cerrno>
#include <cstring>
#include <memory>
#include <mutex>
#include <string>
#include <system_error>
#include <thread>
#include <unordered_map>

#ifdef _WIN32

static inline uint32_t le32toh_compat(uint32_t x)
{
    return x; /* x86 is LE */
}
static inline uint32_t htole32_compat(uint32_t x)
{
    return x;
}

#else

static inline uint32_t le32toh_compat(uint32_t x)
{
    return le32toh(x);
}
static inline uint32_t htole32_compat(uint32_t x)
{
    return htole32(x);
}

#endif

namespace mep
{

namespace
{

using socket_t = server::socket_t;

bool recv_all(socket_t fd, void* buf, std::size_t n)
{
    std::size_t total = 0;
    while (total < n) {
#ifdef _WIN32
        int r = ::recv(fd, static_cast<char*>(buf) + total, static_cast<int>(n - total), 0);
#else
        ssize_t r = ::recv(fd, static_cast<char*>(buf) + total, n - total, 0);
#endif
        if (r <= 0) return false;
        total += static_cast<std::size_t>(r);
    }
    return true;
}

bool send_all(socket_t fd, const void* buf, std::size_t n)
{
    std::size_t total = 0;
    while (total < n) {
#ifdef _WIN32
        int s = ::send(fd, static_cast<const char*>(buf) + total, static_cast<int>(n - total), 0);
#else
        ssize_t s = ::send(fd, static_cast<const char*>(buf) + total, n - total, MSG_NOSIGNAL);
#endif
        if (s <= 0) return false;
        total += static_cast<std::size_t>(s);
    }
    return true;
}

void set_noinherit([[maybe_unused]] socket_t fd)
{
#ifdef _WIN32
#else
    ::fcntl(fd, F_SETFD, FD_CLOEXEC);
#endif
}

void close_socket(socket_t fd)
{
#ifdef _WIN32
    ::closesocket(fd);
#else
    ::close(fd);
#endif
}

struct client_subscriptions
{
    std::mutex mutex;
    std::unordered_map<std::string, std::function<void()>> cancel_map;
    std::atomic<int> id_counter{ 0 };

    std::string subscribe(std::function<void()> cancel_fn, socket_t client_fd)
    {
        std::string id = "sub-" + std::to_string(client_fd) + "-" + std::to_string(++id_counter);
        std::lock_guard<std::mutex> lock(mutex);
        cancel_map[id] = std::move(cancel_fn);
        return id;
    }

    bool unsubscribe(const std::string& id)
    {
        std::lock_guard<std::mutex> lock(mutex);
        auto it = cancel_map.find(id);
        if (it == cancel_map.end()) return false;
        it->second();
        cancel_map.erase(it);
        return true;
    }

    void cancel_all()
    {
        std::lock_guard<std::mutex> lock(mutex);
        for (auto& [id, fn] : cancel_map)
            fn();
        cancel_map.clear();
    }
};

} // namespace

server::server(router& r, std::string socket_path) : m_router(r), m_socket_path(std::move(socket_path))
{
}

server::~server()
{
    stop();

    if (m_accept_thread.joinable()) m_accept_thread.detach();
}

void server::start()
{
    if (m_running.exchange(true)) return;

#ifdef _WIN32
    WSADATA wsa;
    if (WSAStartup(MAKEWORD(2, 2), &wsa) != 0) {
        m_running = false;
        throw std::system_error(WSAGetLastError(), std::system_category(), "mep: WSAStartup()");
    }

    ::DeleteFileA(m_socket_path.c_str());

    m_server_fd = static_cast<socket_t>(::WSASocketW(AF_UNIX, SOCK_STREAM, 0, nullptr, 0, WSA_FLAG_NO_HANDLE_INHERIT));
    if (m_server_fd == INVALID_SOCKET) {
        const int error = WSAGetLastError();
        m_server_fd = -1;
        m_running = false;
        WSACleanup();
        throw std::system_error(error, std::system_category(), "mep: WSASocket()");
    }
#else
    ::unlink(m_socket_path.c_str());

    m_server_fd = ::socket(AF_UNIX, SOCK_STREAM, 0);
    if (m_server_fd < 0) {
        m_running = false;
        throw std::system_error(errno, std::generic_category(), "mep: socket()");
    }

    set_noinherit(m_server_fd);
#endif

    sockaddr_un addr{};
    addr.sun_family = AF_UNIX;
    ::strncpy(addr.sun_path, m_socket_path.c_str(), sizeof(addr.sun_path) - 1);

#ifdef _WIN32
    if (::bind(m_server_fd, reinterpret_cast<sockaddr*>(&addr), sizeof(addr)) == SOCKET_ERROR) {
        const int error = WSAGetLastError();
        close_socket(m_server_fd);
        m_server_fd = -1;
        m_running = false;
        WSACleanup();
        throw std::system_error(error, std::system_category(), "mep: bind()");
    }

    if (!plugin_ipc::restrict_endpoint_to_owner(m_socket_path)) {
        close_socket(m_server_fd);
        m_server_fd = -1;
        m_running = false;
        ::DeleteFileA(m_socket_path.c_str());
        WSACleanup();
        throw std::runtime_error("mep: failed to restrict socket permissions");
    }

    if (::listen(m_server_fd, 16) == SOCKET_ERROR) {
        const int error = WSAGetLastError();
        close_socket(m_server_fd);
        m_server_fd = -1;
        m_running = false;
        WSACleanup();
        throw std::system_error(error, std::system_category(), "mep: listen()");
    }
#else
    if (::bind(m_server_fd, reinterpret_cast<sockaddr*>(&addr), sizeof(addr)) < 0) {
        close_socket(m_server_fd);
        m_server_fd = -1;
        m_running = false;
        throw std::system_error(errno, std::generic_category(), "mep: bind()");
    }

    if (!plugin_ipc::restrict_endpoint_to_owner(m_socket_path)) {
        close_socket(m_server_fd);
        m_server_fd = -1;
        m_running = false;
        ::unlink(m_socket_path.c_str());
        throw std::runtime_error("mep: failed to restrict socket permissions");
    }

    if (::listen(m_server_fd, 16) < 0) {
        close_socket(m_server_fd);
        m_server_fd = -1;
        m_running = false;
        throw std::system_error(errno, std::generic_category(), "mep: listen()");
    }
#endif

    {
        std::lock_guard<std::mutex> lock(m_workers_mutex);
        m_workers_stop = false;
        m_idle_workers = 0;
        m_client_queue.clear();
        m_client_fds.clear();
    }

    m_accept_thread = std::thread(&server::accept_loop, this);
}

void server::dispatch_client(socket_t client_fd)
{
    bool spawn_worker = false;
    {
        std::lock_guard<std::mutex> lock(m_workers_mutex);
        m_client_fds.insert(client_fd);
        m_client_queue.push_back(client_fd);
        if (m_idle_workers == 0) {
            spawn_worker = true;
        }
    }
    if (spawn_worker) {
        std::lock_guard<std::mutex> lock(m_workers_mutex);
        if (m_idle_workers == 0 && !m_workers_stop) {
            m_workers.emplace_back(&server::worker_loop, this);
        }
    }
    m_workers_cv.notify_one();
}

void server::worker_loop()
{
    while (true) {
        socket_t client_fd = static_cast<socket_t>(-1);
        {
            std::unique_lock<std::mutex> lock(m_workers_mutex);
            ++m_idle_workers;
            m_workers_cv.wait(lock, [this]
            {
                return m_workers_stop || !m_client_queue.empty();
            });
            --m_idle_workers;
            if (m_client_queue.empty()) {
                if (m_workers_stop) return;
                continue;
            }
            client_fd = m_client_queue.front();
            m_client_queue.pop_front();
        }

        handle_client(client_fd);
        {
            std::lock_guard<std::mutex> lock(m_workers_mutex);
            m_client_fds.erase(client_fd);
        }
        close_socket(client_fd);
    }
}

void server::stop()
{
    if (!m_running.exchange(false)) return;

    /* Wake a thread blocked in accept() with a throwaway connection so shutdown
       does not depend on platform-specific close-while-accepting behavior. */
    if (m_accept_thread.joinable()) {
        socket_t wake_fd = static_cast<socket_t>(::socket(AF_UNIX, SOCK_STREAM, 0));
        if (wake_fd >= 0) {
            sockaddr_un addr{};
            addr.sun_family = AF_UNIX;
            ::strncpy(addr.sun_path, m_socket_path.c_str(), sizeof(addr.sun_path) - 1);
            ::connect(wake_fd, reinterpret_cast<sockaddr*>(&addr), sizeof(addr));
            close_socket(wake_fd);
        }
    }

    if (m_server_fd >= 0) {
#ifdef _WIN32
        ::shutdown(m_server_fd, SD_BOTH);
        close_socket(m_server_fd);
        ::DeleteFileA(m_socket_path.c_str());
#else
        ::shutdown(m_server_fd, SHUT_RDWR);
        close_socket(m_server_fd);
        ::unlink(m_socket_path.c_str());
#endif
        m_server_fd = -1;
    }

    if (m_accept_thread.joinable()) m_accept_thread.join();

    /* Close active client sockets so any worker blocked in recv() returns. */
    {
        std::lock_guard<std::mutex> lock(m_workers_mutex);
        m_workers_stop = true;
        for (socket_t fd : m_client_fds) {
#ifdef _WIN32
            ::shutdown(fd, SD_BOTH);
#else
            ::shutdown(fd, SHUT_RDWR);
#endif
        }
    }
    m_workers_cv.notify_all();

    std::vector<std::thread> workers;
    {
        std::lock_guard<std::mutex> lock(m_workers_mutex);
        workers.swap(m_workers);
    }
    for (auto& worker : workers) {
        if (worker.joinable()) worker.join();
    }

#ifdef _WIN32
    WSACleanup();
#endif
}

bool server::is_running() const noexcept
{
    return m_running.load();
}

void server::accept_loop()
{
    while (m_running) {
        socket_t client_fd = static_cast<socket_t>(::accept(m_server_fd, nullptr, nullptr));
        if (client_fd < 0) {
            if (!m_running) break;
            continue;
        }

        if (!m_running) {
            /* Wake-up connection used to unblock accept() during stop(). */
            close_socket(client_fd);
            break;
        }

        if (!plugin_ipc::peer_is_same_user(client_fd)) {
            close_socket(client_fd);
            continue;
        }

        set_noinherit(client_fd);

        dispatch_client(client_fd);
    }
}

void server::handle_client(socket_t fd)
{
    auto subs = std::make_shared<client_subscriptions>();
    auto ctx = std::make_shared<client_context>();
    auto write_mutex = std::make_shared<std::mutex>();

    ctx->push = [this, fd, write_mutex](const nlohmann::json& event) -> bool
    {
        auto payload = nlohmann::json::to_msgpack(event);
        std::lock_guard<std::mutex> lock(*write_mutex);
        return write_frame(fd, payload);
    };
    ctx->subscribe = [subs, fd](std::function<void()> cancel_fn) -> std::string
    {
        return subs->subscribe(std::move(cancel_fn), fd);
    };
    ctx->unsubscribe = [subs](const std::string& id) -> bool
    {
        return subs->unsubscribe(id);
    };

    std::vector<uint8_t> payload;
    while (m_running) {
        if (!read_frame(fd, payload)) break;

        nlohmann::json j;
        try {
            j = nlohmann::json::from_msgpack(payload);
        } catch (...) {
            auto response = nlohmann::json::to_msgpack(response_t::err("", "invalid msgpack").to_json());
            std::lock_guard<std::mutex> lock(*write_mutex);
            write_frame(fd, response);
            break;
        }

        auto maybe_req = request_t::from_json(j);
        if (!maybe_req) {
            auto response = nlohmann::json::to_msgpack(response_t::err("", "malformed request").to_json());
            std::lock_guard<std::mutex> lock(*write_mutex);
            write_frame(fd, response);
            break;
        }

        const response_t resp = m_router.dispatch(*maybe_req, ctx);
        {
            auto response = nlohmann::json::to_msgpack(resp.to_json());
            std::lock_guard<std::mutex> lock(*write_mutex);
            if (!write_frame(fd, response)) break;
        }
    }

    subs->cancel_all();
}

bool server::read_frame(socket_t fd, std::vector<uint8_t>& out) const
{
    uint32_t len_le = 0;
    if (!recv_all(fd, &len_le, sizeof(len_le))) return false;

    const uint32_t len = le32toh_compat(len_le);
    if (len == 0 || len > MAX_MESSAGE_SIZE) return false;

    out.resize(len);
    return recv_all(fd, out.data(), len);
}

bool server::write_frame(socket_t fd, const std::vector<uint8_t>& payload) const
{
    const uint32_t len_le = htole32_compat(static_cast<uint32_t>(payload.size()));
    return send_all(fd, &len_le, sizeof(len_le)) && send_all(fd, payload.data(), payload.size());
}

} // namespace mep
