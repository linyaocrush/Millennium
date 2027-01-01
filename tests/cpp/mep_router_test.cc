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
#include <atomic>
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <condition_variable>
#include <future>
#include <mutex>
#include <stdexcept>
#include <thread>

using namespace std::chrono_literals;

namespace
{
mep::request_t make_request(std::string method)
{
    mep::request_t request;
    request.id = "id-" + method;
    request.method = std::move(method);
    request.params = nullptr;
    return request;
}
} // namespace

TEST_CASE("mep_router: dispatches to a registered handler and echoes the id", "[mep_router]")
{
    mep::router router;
    router.register_handler("echo", [](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
    {
        return mep::response_t::ok(request.id, request.params);
    });

    auto response = router.dispatch(make_request("echo"), nullptr);
    CHECK(response.id == "id-echo");
    CHECK_FALSE(response.error.has_value());
}

TEST_CASE("mep_router: unknown methods and handler exceptions become errors", "[mep_router]")
{
    mep::router router;
    router.register_handler("throws", [](const mep::request_t&, const std::shared_ptr<mep::client_context>&) -> mep::response_t
    {
        throw std::runtime_error("boom");
    });
    router.register_handler("throws_unknown", [](const mep::request_t&, const std::shared_ptr<mep::client_context>&) -> mep::response_t
    {
        throw 42;
    });

    auto unknown = router.dispatch(make_request("missing"), nullptr);
    REQUIRE(unknown.error.has_value());
    CHECK(*unknown.error == "unknown method: missing");

    auto thrown = router.dispatch(make_request("throws"), nullptr);
    REQUIRE(thrown.error.has_value());
    CHECK(*thrown.error == "handler threw: boom");

    auto thrown_unknown = router.dispatch(make_request("throws_unknown"), nullptr);
    REQUIRE(thrown_unknown.error.has_value());
    CHECK(*thrown_unknown.error == "handler threw an unknown exception");
}

TEST_CASE("mep_router: a blocked handler does not block other dispatches or registrations", "[mep_router]")
{
    mep::router router;
    std::mutex mutex;
    std::condition_variable cv;
    bool entered = false;
    bool release = false;

    router.register_handler("block", [&](const mep::request_t&, const std::shared_ptr<mep::client_context>&)
    {
        std::unique_lock<std::mutex> lock(mutex);
        entered = true;
        cv.notify_all();
        cv.wait_for(lock, 2s, [&]
        {
            return release;
        });
        return mep::response_t::ok("block", "released");
    });

    router.register_handler("fast", [](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
    {
        return mep::response_t::ok(request.id, "fast");
    });

    auto blocked = std::async(std::launch::async, [&]
    {
        return router.dispatch(make_request("block"), nullptr);
    });

    {
        std::unique_lock<std::mutex> lock(mutex);
        REQUIRE(cv.wait_for(lock, 2s, [&]
        {
            return entered;
        }));
    }

    /* While "block" is still executing, dispatch and registration must proceed. */
    auto fast_future = std::async(std::launch::async, [&]
    {
        return router.dispatch(make_request("fast"), nullptr);
    });
    REQUIRE(fast_future.wait_for(2s) == std::future_status::ready);
    auto fast_response = fast_future.get();
    CHECK(fast_response.result == "fast");

    auto register_future = std::async(std::launch::async, [&]
    {
        router.register_handler("late", [](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
        {
            return mep::response_t::ok(request.id, "late");
        });
    });
    REQUIRE(register_future.wait_for(2s) == std::future_status::ready);
    register_future.get();
    CHECK(router.dispatch(make_request("late"), nullptr).result == "late");

    {
        std::lock_guard<std::mutex> lock(mutex);
        release = true;
    }
    cv.notify_all();
    REQUIRE(blocked.wait_for(2s) == std::future_status::ready);
    CHECK(blocked.get().result == "released");
}

TEST_CASE("mep_router: concurrent dispatches and registrations are safe", "[mep_router]")
{
    mep::router router;
    std::atomic<int> executions{ 0 };

    router.register_handler("work", [&](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
    {
        executions.fetch_add(1, std::memory_order_relaxed);
        return mep::response_t::ok(request.id, request.method);
    });

    constexpr int thread_count = 8;
    constexpr int iterations = 200;
    std::vector<std::thread> threads;
    threads.reserve(thread_count);

    for (int t = 0; t < thread_count; ++t) {
        threads.emplace_back([&, t]
        {
            for (int i = 0; i < iterations; ++i) {
                if (t % 2 == 0 && i % 20 == 0) {
                    const std::string method = "dynamic-" + std::to_string(t) + "-" + std::to_string(i);
                    router.register_handler(method, [](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
                    {
                        return mep::response_t::ok(request.id, "ok");
                    });
                    CHECK(router.dispatch(make_request(method), nullptr).result == "ok");
                } else {
                    auto response = router.dispatch(make_request("work"), nullptr);
                    CHECK(response.result == "work");
                }
            }
        });
    }

    for (auto& thread : threads) {
        thread.join();
    }

    CHECK(executions.load() > 0);
}

TEST_CASE("mep_router: dispatch preserves independent mutable value captures", "[mep_router]")
{
    mep::router router;
    router.register_handler("counter", [counter = 0](const mep::request_t& request, const std::shared_ptr<mep::client_context>&) mutable
    {
        return mep::response_t::ok(request.id, ++counter);
    });

    CHECK(router.dispatch(make_request("counter"), nullptr).result == 1);
    CHECK(router.dispatch(make_request("counter"), nullptr).result == 1);
}

TEST_CASE("mep_router: handlers can replace themselves during dispatch", "[mep_router]")
{
    mep::router router;
    router.register_handler("replace", [&router](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
    {
        router.register_handler("replace", [](const mep::request_t& next, const std::shared_ptr<mep::client_context>&)
        {
            return mep::response_t::ok(next.id, "replacement");
        });
        return mep::response_t::ok(request.id, "original");
    });

    CHECK(router.dispatch(make_request("replace"), nullptr).result == "original");
    CHECK(router.dispatch(make_request("replace"), nullptr).result == "replacement");
}

TEST_CASE("mep_router: replaced capture destructors can register handlers", "[mep_router]")
{
    mep::router router;
    struct register_on_destroy
    {
        mep::router* owner;

        ~register_on_destroy()
        {
            owner->register_handler("from_destructor", [](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
            {
                return mep::response_t::ok(request.id, "registered");
            });
        }
    };

    auto capture = std::make_shared<register_on_destroy>();
    capture->owner = &router;
    router.register_handler("replace", [capture = std::move(capture)](const mep::request_t& request, const std::shared_ptr<mep::client_context>&)
    {
        (void)capture;
        return mep::response_t::ok(request.id, "original");
    });
    router.register_handler("replace", {});
    CHECK(router.dispatch(make_request("from_destructor"), nullptr).result == "registered");
}
