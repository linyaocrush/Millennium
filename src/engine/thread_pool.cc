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

#include "millennium/thread_pool.h"
#include "millennium/logger.h"
#include "rust/engine_rs.h"

#include <new>
#include <stdexcept>
#include <system_error>

namespace
{
struct task_holder
{
    std::function<void()> fn;
};

void task_invoke(void* userdata)
{
    auto* holder = static_cast<task_holder*>(userdata);
    try
    {
        if (holder->fn) holder->fn();
    }
    catch (const std::exception& ex)
    {
        logger.log(std::string("ThreadPool worker exception: ") + ex.what());
    }
    catch (...)
    {
        logger.log("ThreadPool worker exception: unknown");
    }
}

void task_release(void* userdata)
{
    delete static_cast<task_holder*>(userdata);
}
} // namespace

struct thread_pool::impl
{
    void* handle = nullptr;
};

thread_pool::thread_pool(size_t numThreads) : m_impl(std::make_unique<impl>())
{
    m_impl->handle = m_thread_pool_create(numThreads);
    if (m_impl->handle == nullptr)
    {
        throw std::system_error(std::make_error_code(std::errc::resource_unavailable_try_again), "thread_pool: failed to start worker threads");
    }
}

thread_pool::~thread_pool()
{
    if (m_impl && m_impl->handle != nullptr)
    {
        m_thread_pool_destroy(m_impl->handle);
        m_impl->handle = nullptr;
    }
}

void thread_pool::shutdown()
{
    if (m_impl && m_impl->handle != nullptr)
    {
        m_thread_pool_shutdown(m_impl->handle);
    }
}

void thread_pool::enqueue(std::function<void()> f)
{
    if (!m_impl || m_impl->handle == nullptr)
    {
        return;
    }
    auto* holder = new task_holder();
    holder->fn = std::move(f);
    m_thread_pool_enqueue(m_impl->handle, &task_invoke, &task_release, holder);
}
