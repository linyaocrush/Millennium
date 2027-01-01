#include "rust/ipc_framing_rs.h"
#include <catch2/catch_test_macros.hpp>
#include <cstdint>
#include <memory>
#include <string>
#include <utility>
#include <vector>

namespace
{
using nul_handle = std::unique_ptr<void, decltype(&m_ipc_nul_destroy)>;
using frame_handle = std::unique_ptr<void, decltype(&m_ipc_frame_buffer_destroy)>;

std::vector<std::string> drain(void* handle)
{
    std::vector<std::string> frames;
    for (;;) {
        const uint8_t* data = nullptr;
        size_t size = 0;
        const auto status = m_ipc_nul_next(handle, &data, &size);
        REQUIRE(status >= 0);
        if (status == 0) {
            CHECK(data == nullptr);
            CHECK(size == 0);
            return frames;
        }
        frames.emplace_back(reinterpret_cast<const char*>(data), size);
    }
}
} // namespace

TEST_CASE("IPC NUL framing preserves partitions, raw bytes and incomplete suffixes", "[ipc_framing]")
{
    const std::vector<uint8_t> input{ 0, 'a', 'b', 0, 0, 0xFF, 'c', 0, 'd' };
    for (size_t split = 0; split <= input.size(); ++split) {
        CAPTURE(split);
        nul_handle handle(m_ipc_nul_create(), m_ipc_nul_destroy);
        REQUIRE(handle != nullptr);
        std::vector<std::string> actual;
        for (const auto [offset, count] : {
                 std::pair{ size_t{ 0 }, split                },
                 std::pair{ split,       input.size() - split }
        }) {
            REQUIRE(m_ipc_nul_push(handle.get(), input.data() + offset, count) == 0);
            const auto frames = drain(handle.get());
            actual.insert(actual.end(), frames.begin(), frames.end());
        }
        CHECK(actual == std::vector<std::string>{ "ab", std::string("\xff") + "c" });
        const uint8_t suffix[] = { 'e', 0 };
        REQUIRE(m_ipc_nul_push(handle.get(), suffix, sizeof(suffix)) == 0);
        CHECK(drain(handle.get()) == std::vector<std::string>{ "de" });
    }
}

TEST_CASE("IPC RPC frame storage reuses capacity and validates little-endian headers", "[ipc_framing]")
{
    frame_handle handle(m_ipc_frame_buffer_create(1024), m_ipc_frame_buffer_destroy);
    REQUIRE(handle != nullptr);
    const uint8_t header[] = { 0, 1, 0, 0 };
    uint8_t* data = nullptr;
    size_t size = 0;
    REQUIRE(m_ipc_frame_buffer_prepare(handle.get(), header, sizeof(header), &data, &size) == 0);
    REQUIRE(size == 256);
    data[0] = 42;
    const auto first = data;
    const uint8_t smaller[] = { 128, 0, 0, 0 };
    REQUIRE(m_ipc_frame_buffer_prepare(handle.get(), smaller, sizeof(smaller), &data, &size) == 0);
    CHECK(size == 128);
    CHECK(data == first);
    CHECK(data[0] == 42);
    for (const auto& invalid : {
             std::vector<uint8_t>{ 0, 0, 0, 0 },
             std::vector<uint8_t>{ 1, 4, 0, 0 },
             std::vector<uint8_t>{ 1, 0, 0 }
    }) {
        CAPTURE(invalid.size());
        REQUIRE(m_ipc_frame_buffer_prepare(handle.get(), invalid.data(), invalid.size(), &data, &size) < 0);
        CHECK(data == nullptr);
        CHECK(size == 0);
    }
}

TEST_CASE("IPC framing rejects invalid FFI arguments and clears outputs", "[ipc_framing]")
{
    const uint8_t* data = reinterpret_cast<const uint8_t*>(1);
    size_t size = 99;
    CHECK(m_ipc_nul_next(nullptr, &data, &size) < 0);
    CHECK(data == nullptr);
    CHECK(size == 0);
    nul_handle handle(m_ipc_nul_create(), m_ipc_nul_destroy);
    CHECK(m_ipc_nul_push(handle.get(), nullptr, 0) == 0);
    CHECK(m_ipc_nul_push(handle.get(), nullptr, 1) < 0);
    CHECK(m_ipc_nul_next(handle.get(), nullptr, &size) < 0);
    CHECK(m_ipc_frame_buffer_create(0) == nullptr);
    m_ipc_nul_destroy(nullptr);
    m_ipc_frame_buffer_destroy(nullptr);
}
