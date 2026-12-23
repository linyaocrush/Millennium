#include "mep/crash_event_bus.h"
#include "rust/mep_rs.h"
#include <atomic>
#include <cstring>
#include <vector>

namespace mep
{
namespace
{
struct listener_holder
{
    std::atomic<size_t> refs{ 1 };
    crash_event_bus::listener_fn fn;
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

void invoke_listener(void* userdata, const MepCrashEvent* event)
{
    auto* holder = static_cast<listener_holder*>(userdata);
    try
    {
        crash_event out;
        out.plugin_name = make_string(event->plugin_name, event->plugin_name_len);
        out.exit_code = static_cast<unsigned long>(event->exit_code);
        out.crash_dump_dir = make_string(event->crash_dump_dir, event->crash_dump_dir_len);
        out.display_name = make_string(event->display_name, event->display_name_len);
        holder->fn(out);
    }
    catch (...)
    {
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
        uint32_t value = static_cast<uint32_t>(cursor[0]) | (static_cast<uint32_t>(cursor[1]) << 8) | (static_cast<uint32_t>(cursor[2]) << 16) |
                         (static_cast<uint32_t>(cursor[3]) << 24);
        cursor += 4;
        return value;
    }

    uint64_t u64()
    {
        need(8);
        if (!ok) return 0;
        uint64_t value = 0;
        for (int i = 0; i < 8; ++i) value |= static_cast<uint64_t>(cursor[i]) << (8 * i);
        cursor += 8;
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
} // namespace

crash_event_bus& crash_event_bus::instance()
{
    // Shutdown still removes listeners after static destruction starts.
    // Intentionally retain this service for the lifetime of the process.
    static crash_event_bus* inst = new crash_event_bus();
    return *inst;
}

void crash_event_bus::notify(const crash_event& ev)
{
    MepCrashEvent view{};
    view.plugin_name = bytes_of(ev.plugin_name);
    view.plugin_name_len = ev.plugin_name.size();
    view.exit_code = static_cast<uint64_t>(ev.exit_code);
    view.crash_dump_dir = bytes_of(ev.crash_dump_dir);
    view.crash_dump_dir_len = ev.crash_dump_dir.size();
    view.display_name = bytes_of(ev.display_name);
    view.display_name_len = ev.display_name.size();
    m_mep_crash_bus_notify(&view);
}

int crash_event_bus::add_listener(listener_fn fn)
{
    auto* holder = new listener_holder();
    holder->fn = std::move(fn);
    const int id = m_mep_crash_bus_add_listener(&invoke_listener, &holder_retain, &holder_release, holder);
    if (id < 0) delete holder;
    return id;
}

void crash_event_bus::remove_listener(int id)
{
    m_mep_crash_bus_remove_listener(id);
}

std::vector<crash_event> crash_event_bus::get_pending_crashes() const
{
    std::vector<crash_event> events;
    uint8_t* data = nullptr;
    size_t len = 0;
    if (m_mep_crash_bus_get_pending(&data, &len) != 0)
    {
        if (data != nullptr) m_mep_rs_free(data, len);
        return events;
    }
    if (data == nullptr || len < 4)
    {
        if (data != nullptr) m_mep_rs_free(data, len);
        return events;
    }
    blob_reader reader{ data, data + len, true };
    const uint32_t count = reader.u32();
    for (uint32_t i = 0; i < count && reader.ok; ++i)
    {
        crash_event event;
        event.plugin_name = reader.str();
        event.exit_code = static_cast<unsigned long>(reader.u64());
        event.crash_dump_dir = reader.str();
        event.display_name = reader.str();
        if (reader.ok) events.push_back(std::move(event));
    }
    if (data != nullptr) m_mep_rs_free(data, len);
    return events;
}

void crash_event_bus::acknowledge_crash(const std::string& plugin_name)
{
    m_mep_crash_bus_acknowledge(bytes_of(plugin_name), plugin_name.size());
}
} // namespace mep
