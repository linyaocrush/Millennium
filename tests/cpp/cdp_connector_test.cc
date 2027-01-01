#ifdef _WIN32
#include "millennium/cdp_connector.h"
#include "millennium/millennium_lifecycle.h"
#include <catch2/catch_test_macros.hpp>
#include <windows.h>
#include <chrono>
#include <cstdio>
#include <cstdlib>
#include <future>
#include <thread>

HANDLE g_cdp_pipe_read = INVALID_HANDLE_VALUE;
HANDLE g_cdp_pipe_write = INVALID_HANDLE_VALUE;
std::mutex g_cdp_pipe_mutex;
std::condition_variable g_cdp_pipe_cv;
std::atomic<bool> g_cdp_pipes_ready{ false };

// The real hook hands the pipes off from its startup drain thread here.
void stop_pipe_drain()
{
}

namespace
{
using namespace std::chrono_literals;

struct pipe_handle
{
    HANDLE value = INVALID_HANDLE_VALUE;

    ~pipe_handle()
    {
        close();
    }

    void close()
    {
        if (value != INVALID_HANDLE_VALUE) {
            CloseHandle(value);
            value = INVALID_HANDLE_VALUE;
        }
    }
};

struct connector_fixture
{
    pipe_handle read;
    pipe_handle peer_write;
    pipe_handle peer_read;
    pipe_handle write;
    std::promise<std::shared_ptr<cdp_client>> connected;
    std::future<std::shared_ptr<cdp_client>> connection = connected.get_future();
    std::promise<void> returned;
    std::future<void> completion = returned.get_future();
    std::thread connector;

    connector_fixture()
    {
        REQUIRE(CreatePipe(&read.value, &peer_write.value, nullptr, 0));
        REQUIRE(CreatePipe(&peer_read.value, &write.value, nullptr, 0));
        auto& terminate = millennium_lifecycle::get().terminate;
        {
            std::lock_guard<std::mutex> lock(terminate.mtx);
            terminate.flag.store(false);
        }
        {
            std::lock_guard<std::mutex> lock(g_cdp_pipe_mutex);
            g_cdp_pipe_read = read.value;
            g_cdp_pipe_write = write.value;
            g_cdp_pipes_ready.store(true);
        }
    }

    ~connector_fixture()
    {
        if (connector.joinable()) {
            // Also bound failures against the old connector that waits for Steam
            // termination forever after its read thread has already exited.
            if (completion.wait_for(0ms) != std::future_status::ready) {
                millennium_lifecycle::get().terminate.notify();
                peer_write.close();
                if (completion.wait_for(5s) != std::future_status::ready) {
                    std::fputs("Windows CDP connector failed to stop during test cleanup\n", stderr);
                    std::_Exit(EXIT_FAILURE);
                }
            }
            connector.join();
        }
        {
            std::lock_guard<std::mutex> lock(g_cdp_pipe_mutex);
            g_cdp_pipes_ready.store(false);
            g_cdp_pipe_read = INVALID_HANDLE_VALUE;
            g_cdp_pipe_write = INVALID_HANDLE_VALUE;
        }
        auto& terminate = millennium_lifecycle::get().terminate;
        std::lock_guard<std::mutex> lock(terminate.mtx);
        terminate.flag.store(false);
    }

    std::shared_ptr<cdp_client> start()
    {
        auto props = std::make_shared<socket_utils::socket_t>();
        props->name = "Windows connector test";
        props->on_connect = [this](std::shared_ptr<cdp_client> cdp)
        {
            connected.set_value(std::move(cdp));
        };
        connector = std::thread([this, props]
        {
            socket_utils{}.connect_socket(props);
            returned.set_value();
        });
        REQUIRE(connection.wait_for(2s) == std::future_status::ready);
        return connection.get();
    }
};
} // namespace

TEST_CASE("Windows CDP connector returns when the pipe closes", "[cdp_connector][windows]")
{
    for (int attempt = 0; attempt < 16; ++attempt) {
        CAPTURE(attempt);
        connector_fixture fixture;
        auto client = fixture.start();
        REQUIRE(client->is_active());
        fixture.peer_write.close();
        REQUIRE(fixture.completion.wait_for(2s) == std::future_status::ready);
        CHECK_FALSE(client->is_active());
        CHECK_FALSE(millennium_lifecycle::get().terminate.flag.load());
        CHECK_FALSE(millennium_lifecycle::get().disconnect_frontend.load());
    }
}

TEST_CASE("Windows CDP connector accepts a pipe closed before connecting", "[cdp_connector][windows]")
{
    connector_fixture fixture;
    fixture.peer_write.close();
    auto client = fixture.start();
    REQUIRE(fixture.completion.wait_for(2s) == std::future_status::ready);
    CHECK_FALSE(client->is_active());
    CHECK_FALSE(millennium_lifecycle::get().terminate.flag.load());
}

TEST_CASE("Windows CDP termination cancels a blocked pipe reader", "[cdp_connector][windows]")
{
    connector_fixture fixture;
    auto client = fixture.start();
    auto received = std::make_shared<std::promise<void>>();
    auto message = received->get_future();
    client->on("Test.read", [received](const json&)
    {
        received->set_value();
    });
    const char frame[] = R"({"method":"Test.read","params":{}})";
    DWORD written = 0;
    REQUIRE(WriteFile(fixture.peer_write.value, frame, sizeof(frame), &written, nullptr));
    REQUIRE(written == sizeof(frame));
    REQUIRE(message.wait_for(2s) == std::future_status::ready);
    REQUIRE(fixture.completion.wait_for(50ms) == std::future_status::timeout);

    millennium_lifecycle::get().terminate.notify();
    // Keep the peer's writer open: only I/O cancellation can release ReadFile.
    REQUIRE(fixture.completion.wait_for(2s) == std::future_status::ready);
    CHECK_FALSE(client->is_active());
    CHECK(fixture.peer_write.value != INVALID_HANDLE_VALUE);
}
#endif
