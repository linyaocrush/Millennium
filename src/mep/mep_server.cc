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
#include "millennium/win32_text.h"
#include "mep/mep_message.h"
#include "millennium/ipc_security.h"
#include "rust/mep_json_rs.h"

#include <atomic>
#include <cstdint>
#include <cstring>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string>
#include <string_view>
#include <system_error>
#include <unordered_map>
#include <utility>
#include <vector>

namespace mep
{
namespace
{
struct client_subscriptions
{
    std::mutex mutex;
    std::unordered_map<std::string, std::function<void()>> cancel_map;
    std::atomic<int> id_counter{ 0 };

    std::string subscribe(std::function<void()> cancel_fn, std::uintptr_t client_key)
    {
        std::string id = "sub-" + std::to_string(client_key) + "-" + std::to_string(++id_counter);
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
        std::vector<std::function<void()>> cancel_fns;
        {
            std::lock_guard<std::mutex> lock(mutex);
            cancel_fns.reserve(cancel_map.size());
            for (auto& [id, fn] : cancel_map)
                cancel_fns.push_back(fn);
            cancel_map.clear();
        }
        for (auto& fn : cancel_fns)
        {
            try
            {
                fn();
            }
            catch (...)
            {
            }
        }
    }
};

struct conn_lifetime
{
    const void* conn = nullptr;
    std::uintptr_t key = 0;
    std::shared_ptr<client_subscriptions> subs;
    std::shared_ptr<void> conn_ref;
    std::atomic<bool> closed{ false };
};

struct rust_mep_buffer
{
    uint8_t* data = nullptr;
    size_t len = 0;

    rust_mep_buffer() = default;
    rust_mep_buffer(const rust_mep_buffer&) = delete;
    rust_mep_buffer& operator=(const rust_mep_buffer&) = delete;

    ~rust_mep_buffer()
    {
        if (data != nullptr) m_mep_free(data, len);
    }

    std::string_view view() const
    {
        if (len == 0) return {};
        return { reinterpret_cast<const char*>(data), len };
    }
};

bool encode_response_payload(const response_t& response, std::vector<uint8_t>& out)
{
    const std::vector<uint8_t> result = nlohmann::json::to_msgpack(response.result);
    rust_mep_buffer encoded;
    char err[128] = {};
    const std::string_view error_view = response.error ? std::string_view(*response.error) : std::string_view{};
    const int32_t status = m_mep_encode_response_msgpack(reinterpret_cast<const uint8_t*>(response.id.data()), response.id.size(), result.data(), result.size(),
                                                         reinterpret_cast<const uint8_t*>(error_view.data()), error_view.size(), response.error.has_value() ? 1 : 0,
                                                         &encoded.data, &encoded.len, err, sizeof(err));
    if (status != 0) return false;
    out.assign(encoded.data, encoded.data + encoded.len);
    return true;
}

std::vector<uint8_t> build_response_payload(const response_t& response)
{
    std::vector<uint8_t> out;
    if (encode_response_payload(response, out)) return out;
    /* Defensive fallback for unexpected encoder errors. */
    return nlohmann::json::to_msgpack(response.to_json());
}
} // namespace

struct server::impl
{
    impl(router& router_ref, std::string path) : router(router_ref), socket_path(std::move(path))
    {
    }

    struct conn_entry
    {
        std::shared_ptr<conn_lifetime> life;
        std::shared_ptr<client_context> ctx;
    };

    router& router;
    std::string socket_path;
    void* handle = nullptr;
    std::mutex ctx_mutex;
    std::unordered_map<const void*, conn_entry> conns;
};

bool server::restrict_endpoint(const uint8_t* path, size_t path_len) noexcept
{
    try
    {
        return plugin_ipc::restrict_endpoint_to_owner(std::string(reinterpret_cast<const char*>(path), path_len));
    }
    catch (...)
    {
        return false;
    }
}

bool server::peer_is_same_user(size_t fd) noexcept
{
    try
    {
        return plugin_ipc::peer_is_same_user(static_cast<plugin_ipc::socket_fd>(fd));
    }
    catch (...)
    {
        return false;
    }
}

int32_t server::dispatch_request(void* userdata, const void* conn, const uint8_t* id, size_t id_len, const uint8_t* method, size_t method_len,
                                 const uint8_t* params_mp, size_t params_len, MepEmitFn emit, void* emit_ctx) noexcept
{
    auto* self = static_cast<impl*>(userdata);
    try
    {
        request_t request;
        if (id != nullptr && id_len > 0) request.id.assign(reinterpret_cast<const char*>(id), id_len);
        if (method != nullptr && method_len > 0) request.method.assign(reinterpret_cast<const char*>(method), method_len);

        try
        {
            request.params = nlohmann::json::from_msgpack(params_mp, params_mp + params_len);
        }
        catch (...)
        {
            const auto payload = build_response_payload(response_t::err("", "invalid msgpack"));
            emit(emit_ctx, payload.data(), payload.size());
            return 1;
        }

        std::shared_ptr<client_context> ctx;
        {
            std::lock_guard<std::mutex> lock(self->ctx_mutex);
            auto it = self->conns.find(conn);
            if (it != self->conns.end())
            {
                ctx = it->second.ctx;
            }
            else
            {
                auto life = std::make_shared<conn_lifetime>();
                life->conn = conn;
                life->key = reinterpret_cast<std::uintptr_t>(conn);
                m_mep_conn_retain(conn);
                life->conn_ref = std::shared_ptr<void>(const_cast<void*>(conn), [](void* handle)
                {
                    m_mep_conn_release(handle);
                });
                life->subs = std::make_shared<client_subscriptions>();

                ctx = std::make_shared<client_context>();
                ctx->push = [life](const nlohmann::json& event) -> bool
                {
                    if (life->closed.load(std::memory_order_acquire)) return false;
                    try
                    {
                        const std::vector<uint8_t> payload = nlohmann::json::to_msgpack(event);
                        return m_mep_conn_send_payload(life->conn, payload.data(), payload.size()) != 0;
                    }
                    catch (...)
                    {
                        return false;
                    }
                };
                ctx->subscribe = [life](std::function<void()> cancel_fn) -> std::string
                {
                    return life->subs->subscribe(std::move(cancel_fn), life->key);
                };
                ctx->unsubscribe = [life](const std::string& subscription_id) -> bool
                {
                    return life->subs->unsubscribe(subscription_id);
                };
                self->conns.emplace(conn, impl::conn_entry{ life, ctx });
            }
        }

        const response_t response = self->router.dispatch(request, ctx);
        const auto payload = build_response_payload(response);
        emit(emit_ctx, payload.data(), payload.size());
        return 0;
    }
    catch (...)
    {
        try
        {
            const auto payload = build_response_payload(response_t::err("", "internal error"));
            emit(emit_ctx, payload.data(), payload.size());
        }
        catch (...)
        {
        }
        return 1;
    }
}

void server::connection_closed(void* userdata, const void* conn) noexcept
{
    try
    {
        auto* self = static_cast<impl*>(userdata);
        std::shared_ptr<conn_lifetime> life;
        {
            std::lock_guard<std::mutex> lock(self->ctx_mutex);
            auto it = self->conns.find(conn);
            if (it != self->conns.end())
            {
                life = it->second.life;
                self->conns.erase(it);
            }
        }
        if (life)
        {
            life->closed.store(true, std::memory_order_release);
            life->subs->cancel_all();
        }
    }
    catch (...)
    {
    }
}

std::string default_socket_path()
{
#ifdef _WIN32
    return win32_text::temp_directory() + "\\millennium-mep.sock";
#else
    return "/tmp/millennium-mep.sock";
#endif
}

server::server(router& r, std::string socket_path) : m_impl(std::make_unique<impl>(r, std::move(socket_path)))
{
    char err[256] = {};
    m_impl->handle = m_mep_server_create(&server::dispatch_request, &server::connection_closed, &server::restrict_endpoint, &server::peer_is_same_user, m_impl.get(),
                                         reinterpret_cast<const uint8_t*>(m_impl->socket_path.data()), m_impl->socket_path.size(), err, sizeof(err));
    if (m_impl->handle == nullptr)
    {
        throw std::runtime_error(err[0] != '\0' ? err : "mep: failed to create server");
    }
}

server::~server()
{
    if (m_impl && m_impl->handle != nullptr)
    {
        m_mep_server_destroy(m_impl->handle);
        m_impl->handle = nullptr;
    }
}

void server::start()
{
    if (!m_impl || m_impl->handle == nullptr)
    {
        throw std::runtime_error("mep: server is unavailable");
    }

    int32_t error_code = 0;
    char err[256] = {};
    const int32_t status = m_mep_server_start(m_impl->handle, &error_code, err, sizeof(err));
    if (status == 0) return;
    if (status == -2)
    {
        throw std::runtime_error(err[0] != '\0' ? err : "mep: failed to restrict socket permissions");
    }
#ifdef _WIN32
    throw std::system_error(error_code, std::system_category(), err[0] != '\0' ? err : "mep: start failed");
#else
    throw std::system_error(error_code, std::generic_category(), err[0] != '\0' ? err : "mep: start failed");
#endif
}

void server::stop()
{
    if (m_impl && m_impl->handle != nullptr)
    {
        m_mep_server_stop(m_impl->handle);
    }
}

bool server::is_running() const noexcept
{
    if (!m_impl || m_impl->handle == nullptr) return false;
    return m_mep_server_is_running(m_impl->handle) != 0;
}

} // namespace mep
