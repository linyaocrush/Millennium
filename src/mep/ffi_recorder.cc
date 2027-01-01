#include "mep/ffi_recorder.h"
#include "rust/mep_rs.h"
#include <algorithm>
#include <atomic>
#include <chrono>
#include <cstring>

namespace mep
{
namespace
{
struct listener_holder
{
    std::atomic<size_t> refs{ 1 };
    ffi_recorder::listener_fn fn;
};

void holder_retain(void* userdata)
{
    static_cast<listener_holder*>(userdata)->refs.fetch_add(1, std::memory_order_relaxed);
}

void holder_release(void* userdata)
{
    auto* holder = static_cast<listener_holder*>(userdata);
    if (holder->refs.fetch_sub(1, std::memory_order_acq_rel) == 1) delete holder;
}

std::string make_string(const uint8_t* data, size_t len)
{
    if (data == nullptr || len == 0) return {};
    return std::string(reinterpret_cast<const char*>(data), len);
}

const uint8_t* bytes_of(const std::string& value)
{
    return reinterpret_cast<const uint8_t*>(value.data());
}

void invoke_listener(void* userdata, const MepFfiCallEntry* entry)
{
    auto* holder = static_cast<listener_holder*>(userdata);
    try {
        ffi_call_entry out;
        out.plugin = make_string(entry->plugin, entry->plugin_len);
        out.method = make_string(entry->method, entry->method_len);
        out.direction = make_string(entry->direction, entry->direction_len);
        out.args = make_string(entry->args, entry->args_len);
        out.result = make_string(entry->result, entry->result_len);
        out.duration_ms = entry->duration_ms;
        out.timestamp = std::chrono::system_clock::time_point(
            std::chrono::duration_cast<std::chrono::system_clock::duration>(std::chrono::nanoseconds(static_cast<int64_t>(entry->timestamp_ns))));
        out.caller = make_string(entry->caller, entry->caller_len);
        holder->fn(out);
    } catch (...) {
    }
}

struct blob_reader
{
    const uint8_t* cursor = nullptr;
    const uint8_t* end = nullptr;
    bool ok = true;

    void need(size_t n)
    {
        if (!ok || static_cast<size_t>(end - cursor) < n) ok = false;
    }

    uint32_t u32()
    {
        need(4);
        if (!ok) return 0;
        uint32_t value =
            static_cast<uint32_t>(cursor[0]) | (static_cast<uint32_t>(cursor[1]) << 8) | (static_cast<uint32_t>(cursor[2]) << 16) | (static_cast<uint32_t>(cursor[3]) << 24);
        cursor += 4;
        return value;
    }

    uint64_t u64()
    {
        need(8);
        if (!ok) return 0;
        uint64_t value = 0;
        for (int i = 0; i < 8; ++i)
            value |= static_cast<uint64_t>(cursor[i]) << (8 * i);
        cursor += 8;
        return value;
    }

    double f64()
    {
        const uint64_t raw = u64();
        double value = 0.0;
        std::memcpy(&value, &raw, sizeof(value));
        return value;
    }

    std::string str()
    {
        const uint32_t len = u32();
        need(len);
        if (!ok) return {};
        std::string value(reinterpret_cast<const char*>(cursor), len);
        cursor += len;
        return value;
    }
};

std::vector<ffi_call_entry> decode_entries(const uint8_t* data, size_t len)
{
    std::vector<ffi_call_entry> entries;
    if (data == nullptr || len < 4) return entries;
    blob_reader reader{ data, data + len, true };
    const uint32_t count = reader.u32();
    for (uint32_t i = 0; i < count && reader.ok; ++i) {
        ffi_call_entry entry;
        entry.plugin = reader.str();
        entry.method = reader.str();
        entry.direction = reader.str();
        entry.args = reader.str();
        entry.result = reader.str();
        entry.duration_ms = reader.f64();
        entry.timestamp =
            std::chrono::system_clock::time_point(std::chrono::duration_cast<std::chrono::system_clock::duration>(std::chrono::nanoseconds(static_cast<int64_t>(reader.u64()))));
        entry.caller = reader.str();
        if (reader.ok) entries.push_back(std::move(entry));
    }
    return entries;
}
} // namespace

ffi_recorder& ffi_recorder::instance()
{
    // Shutdown still removes listeners after static destruction starts.
    // Intentionally retain this service for the lifetime of the process.
    static ffi_recorder* inst = new ffi_recorder();
    return *inst;
}

void ffi_recorder::record(ffi_call_entry entry)
{
    MepFfiCallEntry view{};
    view.plugin = bytes_of(entry.plugin);
    view.plugin_len = entry.plugin.size();
    view.method = bytes_of(entry.method);
    view.method_len = entry.method.size();
    view.direction = bytes_of(entry.direction);
    view.direction_len = entry.direction.size();
    view.args = bytes_of(entry.args);
    view.args_len = entry.args.size();
    view.result = bytes_of(entry.result);
    view.result_len = entry.result.size();
    view.duration_ms = entry.duration_ms;
    const auto ns = std::chrono::duration_cast<std::chrono::nanoseconds>(entry.timestamp.time_since_epoch()).count();
    view.timestamp_ns = static_cast<uint64_t>(ns);
    view.caller = bytes_of(entry.caller);
    view.caller_len = entry.caller.size();
    m_mep_ffi_recorder_record(&view);
}

bool ffi_recorder::has_listener_for(const std::string& plugin) const
{
    return m_mep_ffi_recorder_has_listener_for(bytes_of(plugin), plugin.size()) != 0;
}

std::vector<ffi_call_entry> ffi_recorder::get_recent(const std::string& plugin, std::size_t max) const
{
    uint8_t* data = nullptr;
    size_t len = 0;
    if (m_mep_ffi_recorder_get_recent(bytes_of(plugin), plugin.size(), max, &data, &len) != 0) {
        if (data != nullptr) m_mep_rs_free(data, len);
        return {};
    }
    auto entries = decode_entries(data, len);
    if (data != nullptr) m_mep_rs_free(data, len);
    return entries;
}

int ffi_recorder::add_listener(const std::string& plugin, listener_fn fn)
{
    auto* holder = new listener_holder();
    holder->fn = std::move(fn);
    const int id = m_mep_ffi_recorder_add_listener(bytes_of(plugin), plugin.size(), &invoke_listener, &holder_retain, &holder_release, holder);
    if (id < 0) delete holder;
    return id;
}

void ffi_recorder::remove_listener(int id)
{
    m_mep_ffi_recorder_remove_listener(id);
}
} // namespace mep
