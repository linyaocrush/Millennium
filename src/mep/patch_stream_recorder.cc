#include "mep/patch_stream_recorder.h"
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
    patch_stream_recorder::listener_fn fn;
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

void invoke_listener(void* userdata, const MepPatchEvent* event)
{
    auto* holder = static_cast<listener_holder*>(userdata);
    try
    {
        patch_event out;
        out.event_type = make_string(event->event_type, event->event_type_len);
        out.plugin_name = make_string(event->plugin_name, event->plugin_name_len);
        out.other_plugin = make_string(event->other_plugin, event->other_plugin_len);
        out.filename = make_string(event->filename, event->filename_len);
        out.detail = make_string(event->detail, event->detail_len);
        out.find_pattern = make_string(event->find_pattern, event->find_pattern_len);
        out.transform_patterns = make_string(event->transform_patterns, event->transform_patterns_len);
        out.before_text = make_string(event->before_text, event->before_text_len);
        out.after_text = make_string(event->after_text, event->after_text_len);
        out.timestamp_ms = event->timestamp_ms;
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

std::vector<patch_event> decode_events(const uint8_t* data, size_t len)
{
    std::vector<patch_event> events;
    if (data == nullptr || len < 4) return events;
    blob_reader reader{ data, data + len, true };
    const uint32_t count = reader.u32();
    for (uint32_t i = 0; i < count && reader.ok; ++i)
    {
        patch_event event;
        event.event_type = reader.str();
        event.plugin_name = reader.str();
        event.other_plugin = reader.str();
        event.filename = reader.str();
        event.detail = reader.str();
        event.find_pattern = reader.str();
        event.transform_patterns = reader.str();
        event.before_text = reader.str();
        event.after_text = reader.str();
        event.timestamp_ms = reader.u64();
        if (reader.ok) events.push_back(std::move(event));
    }
    return events;
}
} // namespace

patch_stream_recorder& patch_stream_recorder::instance()
{
    // Shutdown still removes listeners after static destruction starts.
    // Intentionally retain this service for the lifetime of the process.
    static patch_stream_recorder* inst = new patch_stream_recorder();
    return *inst;
}

void patch_stream_recorder::notify(const patch_event& ev)
{
    MepPatchEvent view{};
    view.event_type = bytes_of(ev.event_type);
    view.event_type_len = ev.event_type.size();
    view.plugin_name = bytes_of(ev.plugin_name);
    view.plugin_name_len = ev.plugin_name.size();
    view.other_plugin = bytes_of(ev.other_plugin);
    view.other_plugin_len = ev.other_plugin.size();
    view.filename = bytes_of(ev.filename);
    view.filename_len = ev.filename.size();
    view.detail = bytes_of(ev.detail);
    view.detail_len = ev.detail.size();
    view.find_pattern = bytes_of(ev.find_pattern);
    view.find_pattern_len = ev.find_pattern.size();
    view.transform_patterns = bytes_of(ev.transform_patterns);
    view.transform_patterns_len = ev.transform_patterns.size();
    view.before_text = bytes_of(ev.before_text);
    view.before_text_len = ev.before_text.size();
    view.after_text = bytes_of(ev.after_text);
    view.after_text_len = ev.after_text.size();
    view.timestamp_ms = ev.timestamp_ms;
    m_mep_patch_recorder_notify(&view);
}

std::vector<patch_event> patch_stream_recorder::get_recent(const std::string& plugin, std::size_t max) const
{
    uint8_t* data = nullptr;
    size_t len = 0;
    if (m_mep_patch_recorder_get_recent(bytes_of(plugin), plugin.size(), max, &data, &len) != 0)
    {
        if (data != nullptr) m_mep_rs_free(data, len);
        return {};
    }
    auto events = decode_events(data, len);
    if (data != nullptr) m_mep_rs_free(data, len);
    return events;
}

int patch_stream_recorder::add_listener(const std::string& plugin, listener_fn fn)
{
    auto* holder = new listener_holder();
    holder->fn = std::move(fn);
    const int id = m_mep_patch_recorder_add_listener(bytes_of(plugin), plugin.size(), &invoke_listener, &holder_retain, &holder_release, holder);
    if (id < 0) delete holder;
    return id;
}

void patch_stream_recorder::remove_listener(int id)
{
    m_mep_patch_recorder_remove_listener(id);
}
} // namespace mep
