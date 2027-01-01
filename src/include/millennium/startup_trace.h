#pragma once

#include <chrono>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <mutex>
#include <string>
#include <string_view>
#include <nlohmann/json.hpp>
#ifdef _WIN32
#include <process.h>
#else
#include <unistd.h>
#endif

// Opt-in, process-local diagnostics. Disabled runs never open a trace file.
// Each benchmark launch must use a fresh absolute MILLENNIUM_STARTUP_TRACE path.
namespace startup_trace
{
namespace detail
{
struct trace_state
{
    std::mutex mutex;
    std::ofstream file;

    trace_state()
    {
        try {
            std::filesystem::path target;
#ifdef _WIN32
            wchar_t* value = nullptr;
            size_t size = 0;
            if (_wdupenv_s(&value, &size, L"MILLENNIUM_STARTUP_TRACE") == 0 && value != nullptr) target = value;
            std::free(value);
#else
            if (const char* value = std::getenv("MILLENNIUM_STARTUP_TRACE")) target = value;
#endif
            if (!target.empty() && target.is_absolute()) file.open(target, std::ios::app | std::ios::binary);
        } catch (...) {
            // Diagnostics must not affect startup or exception propagation.
        }
    }
};

inline trace_state& state()
{
    // CDP worker callbacks may still finish during static teardown.
    static auto* instance = new trace_state();
    return *instance;
}
} // namespace detail

inline bool enabled() noexcept
{
    try {
        return detail::state().file.is_open();
    } catch (...) {
        return false;
    }
}

inline void mark(std::string_view event, const nlohmann::json& data = nullptr) noexcept
{
    try {
        auto& current = detail::state();
        if (!current.file.is_open()) return;
        const auto monotonic = std::chrono::steady_clock::now();
        const auto wall = std::chrono::system_clock::now();
        const nlohmann::json row = {
            { "schema", 1 },
#ifdef _WIN32
            { "pid", _getpid() },
#else
            { "pid", getpid() },
#endif
            { "event", event },
            { "epoch_ms", std::chrono::duration<double, std::milli>(wall.time_since_epoch()).count() },
            { "monotonic_ms", std::chrono::duration<double, std::milli>(monotonic.time_since_epoch()).count() },
            { "data", data }
        };
        const auto line = row.dump();
        std::lock_guard lock(current.mutex);
        current.file << line << '\n';
        current.file.flush();
    } catch (...) {
        // File/JSON/allocation failures are intentionally invisible to callers.
    }
}
} // namespace startup_trace
