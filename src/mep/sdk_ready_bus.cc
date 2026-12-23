#include "mep/sdk_ready_bus.h"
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
    sdk_ready_bus::listener_fn fn;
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

void invoke_listener(void* userdata, const MepSdkReadyEvent* event)
{
    auto* holder = static_cast<listener_holder*>(userdata);
    try
    {
        sdk_ready_event out;
        out.sdk_version = make_string(event->sdk_version, event->sdk_version_len);
        out.millennium_version = make_string(event->millennium_version, event->millennium_version_len);
        out.api_total = event->api_total;
        if (event->api_missing != nullptr && event->api_missing_count > 0)
        {
            out.api_missing.reserve(event->api_missing_count);
            for (size_t i = 0; i < event->api_missing_count; ++i)
            {
                const auto& view = event->api_missing[i];
                out.api_missing.push_back(make_string(view.data, view.len));
            }
        }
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

    int32_t i32()
    {
        return static_cast<int32_t>(u32());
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

sdk_ready_bus& sdk_ready_bus::instance()
{
    // Shutdown still removes listeners after static destruction starts.
    // Intentionally retain this service for the lifetime of the process.
    static sdk_ready_bus* inst = new sdk_ready_bus();
    return *inst;
}

void sdk_ready_bus::notify(const sdk_ready_event& ev)
{
    std::vector<MepStringView> missing_views;
    missing_views.reserve(ev.api_missing.size());
    for (const auto& missing : ev.api_missing)
    {
        missing_views.push_back(MepStringView{ bytes_of(missing), missing.size() });
    }

    MepSdkReadyEvent view{};
    view.sdk_version = bytes_of(ev.sdk_version);
    view.sdk_version_len = ev.sdk_version.size();
    view.millennium_version = bytes_of(ev.millennium_version);
    view.millennium_version_len = ev.millennium_version.size();
    view.api_total = ev.api_total;
    view.api_missing = missing_views.empty() ? nullptr : missing_views.data();
    view.api_missing_count = missing_views.size();
    m_mep_sdk_ready_notify(&view);
}

int sdk_ready_bus::add_listener(listener_fn fn, bool replay_last)
{
    auto* holder = new listener_holder();
    holder->fn = std::move(fn);
    const int id = m_mep_sdk_ready_add_listener(&invoke_listener, &holder_retain, &holder_release, holder, replay_last ? 1 : 0);
    if (id < 0) delete holder;
    return id;
}

void sdk_ready_bus::remove_listener(int id)
{
    m_mep_sdk_ready_remove_listener(id);
}

std::optional<sdk_ready_event> sdk_ready_bus::get_last() const
{
    uint8_t* data = nullptr;
    size_t len = 0;
    if (m_mep_sdk_ready_get_last(&data, &len) == 0)
    {
        if (data != nullptr) m_mep_rs_free(data, len);
        return std::nullopt;
    }
    blob_reader reader{ data, data + len, true };
    sdk_ready_event event;
    event.sdk_version = reader.str();
    event.millennium_version = reader.str();
    event.api_total = reader.i32();
    const uint32_t count = reader.u32();
    for (uint32_t i = 0; i < count && reader.ok; ++i)
    {
        event.api_missing.push_back(reader.str());
    }
    if (data != nullptr) m_mep_rs_free(data, len);
    if (!reader.ok) return std::nullopt;
    return event;
}
} // namespace mep
