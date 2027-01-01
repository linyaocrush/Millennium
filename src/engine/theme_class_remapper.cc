#include "millennium/theme_class_remapper.h"

#include "rust/class_remapper_rs.h"
#include "millennium/filesystem.h"

#include <algorithm>
#include <cstdint>
#include <cstring>
#include <fstream>
#include <mutex>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace
{
constexpr int32_t k_m_ok = 0;
constexpr int32_t k_m_err_internal = -4;

struct loader_context
{
    std::function<std::string()> table_loader;
    std::function<std::unordered_set<std::string>()> live_loader;
    std::string table_storage;
    std::vector<std::string> live_storage;
    std::vector<const char*> live_ptrs;
};

void write_error(char* err_buf, size_t err_cap, const char* message) noexcept
{
    if (err_buf == nullptr || err_cap == 0) return;
    if (message == nullptr) message = "unknown error";
    const size_t message_len = std::strlen(message);
    const size_t copy_len = std::min(message_len, err_cap - 1);
    if (copy_len > 0) std::memcpy(err_buf, message, copy_len);
    err_buf[copy_len] = '\0';
}

extern "C" int32_t table_loader_callback(void* ctx, const uint8_t** out_data, size_t* out_len, char* err_buf, size_t err_cap) noexcept
{
    loader_context* context = static_cast<loader_context*>(ctx);
    try
    {
        context->table_storage = context->table_loader ? context->table_loader() : std::string{};
        if (out_data != nullptr) *out_data = reinterpret_cast<const uint8_t*>(context->table_storage.data());
        if (out_len != nullptr) *out_len = context->table_storage.size();
        return k_m_ok;
    }
    catch (const std::exception& error)
    {
        write_error(err_buf, err_cap, error.what());
        return k_m_err_internal;
    }
    catch (...)
    {
        write_error(err_buf, err_cap, "unknown exception in table loader");
        return k_m_err_internal;
    }
}

extern "C" int32_t live_loader_callback(void* ctx, const char* const** out_items, size_t* out_count, char* err_buf, size_t err_cap) noexcept
{
    loader_context* context = static_cast<loader_context*>(ctx);
    try
    {
        context->live_storage.clear();
        context->live_ptrs.clear();
        if (context->live_loader)
        {
            const std::unordered_set<std::string> live = context->live_loader();
            context->live_storage.reserve(live.size());
            for (const auto& item : live) context->live_storage.push_back(item);
        }
        context->live_ptrs.reserve(context->live_storage.size());
        for (const auto& item : context->live_storage) context->live_ptrs.push_back(item.c_str());
        if (out_items != nullptr) *out_items = context->live_ptrs.empty() ? nullptr : context->live_ptrs.data();
        if (out_count != nullptr) *out_count = context->live_ptrs.size();
        return k_m_ok;
    }
    catch (const std::exception& error)
    {
        write_error(err_buf, err_cap, error.what());
        return k_m_err_internal;
    }
    catch (...)
    {
        write_error(err_buf, err_cap, "unknown exception in live class loader");
        return k_m_err_internal;
    }
}

std::string take_output(uint8_t* data, size_t len)
{
    std::string result;
    if (len > 0 && data != nullptr) result.assign(reinterpret_cast<const char*>(data), len);
    m_remapper_free(data, len);
    return result;
}

void copy_stats(const MRemapperStats& source, theme_class_remapper::stats* destination) noexcept
{
    if (destination == nullptr) return;
    destination->remapped = source.remapped;
    destination->expanded = source.expanded;
    destination->unmapped = source.unmapped;
}
} // namespace

struct theme_class_remapper::impl
{
    loader_context context;
    void* handle = nullptr;
    mutable std::once_flag status_flag;
    mutable std::string status_cache;
    std::string status_fallback;
};

theme_class_remapper::theme_class_remapper(std::function<std::string()> table_loader, std::function<std::unordered_set<std::string>()> live_class_loader)
    : m_impl(std::make_unique<impl>())
{
    m_impl->context.table_loader = std::move(table_loader);
    m_impl->context.live_loader = std::move(live_class_loader);

    MRemapperCallbacks callbacks{};
    callbacks.table_loader = &table_loader_callback;
    callbacks.live_loader = &live_loader_callback;
    callbacks.ctx = &m_impl->context;

    char err[256] = {};
    const int32_t status = m_remapper_create(&callbacks, &m_impl->handle, err, sizeof(err));
    if (status != k_m_ok || m_impl->handle == nullptr)
    {
        m_impl->handle = nullptr;
        m_impl->status_fallback = std::string("inactive, failed to load the class table: ") + (err[0] != '\0' ? err : "remapper initialization failed");
    }
}

theme_class_remapper::theme_class_remapper(std::function<std::string()> table_loader, const std::filesystem::path& steam_ui)
    : m_impl(std::make_unique<impl>())
{
    m_impl->context.table_loader = std::move(table_loader);
    const auto root = platform::path_to_utf8(steam_ui);
    char err[256]{};
    const int32_t status = m_remapper_create_for_steam_ui(&table_loader_callback, &m_impl->context, reinterpret_cast<const uint8_t*>(root.data()), root.size(),
                                                       &m_impl->handle, err, sizeof(err));
    if (status != k_m_ok || m_impl->handle == nullptr) {
        m_impl->handle = nullptr;
        m_impl->status_fallback = std::string("inactive, failed to load the class table: ") + (err[0] != '\0' ? err : "remapper initialization failed");
    }
}

theme_class_remapper::~theme_class_remapper()
{
    if (m_impl && m_impl->handle != nullptr)
    {
        m_remapper_destroy(m_impl->handle);
        m_impl->handle = nullptr;
    }
}

bool theme_class_remapper::active() const
{
    if (!m_impl || m_impl->handle == nullptr) return false;

    bool result = false;
    char err[256] = {};
    const int32_t status = m_remapper_active(m_impl->handle, &result, err, sizeof(err));
    if (status != k_m_ok) return false;
    return result;
}

const std::string& theme_class_remapper::status() const
{
    active();
    std::call_once(m_impl->status_flag, [this]()
    {
        if (m_impl->handle == nullptr)
        {
            m_impl->status_cache = m_impl->status_fallback.empty() ? std::string("inactive, failed to load the class table: remapper handle is unavailable")
                                                                    : m_impl->status_fallback;
            return;
        }
        uint8_t* data = nullptr;
        size_t len = 0;
        char err[256] = {};
        const int32_t status = m_remapper_status(m_impl->handle, &data, &len, err, sizeof(err));
        if (status != k_m_ok)
        {
            m_remapper_free(data, len);
            m_impl->status_cache = "inactive, failed to load the class table: status is unavailable";
            return;
        }
        if (len > 0 && data != nullptr) m_impl->status_cache.assign(reinterpret_cast<const char*>(data), len);
        m_remapper_free(data, len);
    });
    return m_impl->status_cache;
}

std::string theme_class_remapper::rewrite(std::string_view css, stats* out_stats) const
{
    if (out_stats != nullptr) *out_stats = stats{};
    if (!m_impl || m_impl->handle == nullptr) return std::string(css);

    uint8_t* data = nullptr;
    size_t out_len = 0;
    MRemapperStats rust_stats{};
    char err[256] = {};
    const int32_t status = m_remapper_rewrite(m_impl->handle, reinterpret_cast<const uint8_t*>(css.data()), css.size(), &data, &out_len, &rust_stats, err, sizeof(err));
    if (status != k_m_ok)
    {
        m_remapper_free(data, out_len);
        throw std::runtime_error(err[0] != '\0' ? std::string(err) : std::string("theme_class_remapper::rewrite failed"));
    }
    copy_stats(rust_stats, out_stats);
    return take_output(data, out_len);
}

std::string theme_class_remapper::rewrite_script(std::string_view script, stats* out_stats, bool expand_names) const
{
    if (out_stats != nullptr) *out_stats = stats{};
    if (!m_impl || m_impl->handle == nullptr) return std::string(script);

    uint8_t* data = nullptr;
    size_t out_len = 0;
    MRemapperStats rust_stats{};
    char err[256] = {};
    const int32_t status = m_remapper_rewrite_script(m_impl->handle, reinterpret_cast<const uint8_t*>(script.data()), script.size(), expand_names, &data, &out_len,
                                                     &rust_stats, err, sizeof(err));
    if (status != k_m_ok)
    {
        m_remapper_free(data, out_len);
        throw std::runtime_error(err[0] != '\0' ? std::string(err) : std::string("theme_class_remapper::rewrite_script failed"));
    }
    copy_stats(rust_stats, out_stats);
    return take_output(data, out_len);
}

namespace
{
std::unordered_set<std::string> take_tokens(uint8_t* data, size_t len)
{
    std::unordered_set<std::string> found;
    if (data == nullptr || len < 4)
    {
        m_remapper_free(data, len);
        return found;
    }

    const auto read_u32 = [data](size_t offset) -> uint32_t
    {
        return static_cast<uint32_t>(data[offset]) | (static_cast<uint32_t>(data[offset + 1]) << 8) | (static_cast<uint32_t>(data[offset + 2]) << 16) |
               (static_cast<uint32_t>(data[offset + 3]) << 24);
    };

    const size_t count = read_u32(0);
    size_t offset = 4;
    for (size_t i = 0; i < count; ++i)
    {
        if (offset > len || len - offset < 4) break;
        const size_t token_len = read_u32(offset);
        offset += 4;
        if (token_len > len - offset) break;
        found.emplace(reinterpret_cast<const char*>(data + offset), token_len);
        offset += token_len;
    }
    m_remapper_free(data, len);
    return found;
}

std::unordered_set<std::string> scan_path(const std::filesystem::path& directory, bool module_only)
{
    const auto path = platform::path_to_utf8(directory);
    uint8_t* data = nullptr;
    size_t len = 0;
    char err[256]{};
    m_remapper_scan_directory(reinterpret_cast<const uint8_t*>(path.data()), path.size(), module_only, &data, &len, err, sizeof(err));
    return take_tokens(data, len);
}
} // namespace

std::unordered_set<std::string> theme_class_remapper::scan_class_tokens(std::string_view css)
{
    uint8_t* data = nullptr;
    size_t len = 0;
    char err[256]{};
    m_remapper_scan_class_tokens(reinterpret_cast<const uint8_t*>(css.data()), css.size(), &data, &len, err, sizeof(err));
    return take_tokens(data, len);
}

std::unordered_set<std::string> theme_class_remapper::scan_directory(const std::filesystem::path& directory)
{
    return scan_path(directory, false);
}

std::unordered_set<std::string> theme_class_remapper::scan_steam_ui(const std::filesystem::path& directory)
{
    return scan_path(directory, true);
}
