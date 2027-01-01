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

#include "mep/mep_router.h"
#include "rust/mep_rs.h"

#include <atomic>
#include <stdexcept>

namespace mep
{
namespace
{
struct handler_holder
{
    std::atomic<size_t> references{ 1 };
    handler_fn callback;

    explicit handler_holder(handler_fn fn) : callback(std::move(fn)) {}
};

void retain_handler(void* userdata) noexcept
{
    static_cast<handler_holder*>(userdata)->references.fetch_add(1, std::memory_order_relaxed);
}

void release_handler(void* userdata) noexcept
{
    auto* holder = static_cast<handler_holder*>(userdata);
    if (holder->references.fetch_sub(1, std::memory_order_acq_rel) == 1) delete holder;
}

using retained_handler = std::unique_ptr<handler_holder, decltype(&release_handler)>;
} // namespace

router::router() : m_registry(m_mep_router_create())
{
    if (m_registry == nullptr) throw std::bad_alloc();
}

router::~router()
{
    m_mep_router_destroy(m_registry);
}

void router::register_handler(const std::string& method, handler_fn handler)
{
    retained_handler holder(new handler_holder(std::move(handler)), release_handler);
    if (m_mep_router_set_handler(m_registry, reinterpret_cast<const uint8_t*>(method.data()), method.size(), holder.get(), retain_handler, release_handler) != 0) {
        throw std::runtime_error("mep: failed to register handler");
    }
}

response_t router::dispatch(const request_t& request, const std::shared_ptr<client_context>& ctx) const
{
    retained_handler handler(static_cast<handler_holder*>(m_mep_router_acquire_handler(
                                 m_registry, reinterpret_cast<const uint8_t*>(request.method.data()), request.method.size())),
                             release_handler);

    /* Invoke the handler without holding the router lock: a slow or blocking
       handler must not serialize unrelated method dispatches or registrations. */
    // Preserve value-capture semantics: each dispatch invokes its own
    // callable copy while the retained holder protects concurrent updates.
    handler_fn callback = handler ? handler->callback : handler_fn{};
    try {
        return callback ? callback(request, ctx) : response_t::err(request.id, "unknown method: " + request.method);
    } catch (const std::exception& e) {
        return response_t::err(request.id, std::string("handler threw: ") + e.what());
    } catch (...) {
        return response_t::err(request.id, "handler threw an unknown exception");
    }
}

} // namespace mep
