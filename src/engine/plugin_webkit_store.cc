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

#include "millennium/plugin_webkit_store.h"
#include "rust/engine_rs.h"

#include <cstring>
#include <new>
#include <stdexcept>
#include <utility>

namespace
{
const uint8_t* bytes_of(const std::string& value)
{
    return reinterpret_cast<const uint8_t*>(value.data());
}

std::string path_bytes(const std::filesystem::path& value)
{
    const std::u8string u8 = value.u8string();
    return std::string(reinterpret_cast<const char*>(u8.data()), u8.size());
}

std::filesystem::path path_from_bytes(const std::string& value)
{
    std::u8string u8;
    u8.resize(value.size());
    if (!value.empty()) std::memcpy(u8.data(), value.data(), value.size());
    return std::filesystem::path(u8);
}

class blob_reader
{
  public:
    blob_reader(const uint8_t* data, size_t len) : m_cursor(data), m_end(data + len)
    {
    }

    bool ok() const
    {
        return m_ok;
    }

    uint32_t u32()
    {
        need(4);
        if (!m_ok) return 0;
        const uint32_t value = static_cast<uint32_t>(m_cursor[0]) | (static_cast<uint32_t>(m_cursor[1]) << 8) | (static_cast<uint32_t>(m_cursor[2]) << 16) |
                               (static_cast<uint32_t>(m_cursor[3]) << 24);
        m_cursor += 4;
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
        if (!m_ok) return {};
        std::string value(reinterpret_cast<const char*>(m_cursor), len);
        m_cursor += len;
        return value;
    }

  private:
    void need(size_t n)
    {
        if (!m_ok || static_cast<size_t>(m_end - m_cursor) < n) m_ok = false;
    }

    const uint8_t* m_cursor;
    const uint8_t* m_end;
    bool m_ok = true;
};
} // namespace

struct plugin_webkit_store::impl
{
    void* handle = nullptr;
    std::shared_ptr<plugin_manager> setting_store;
};

plugin_webkit_store::plugin_webkit_store(std::shared_ptr<plugin_manager> plugin_manager) : m_impl(std::make_unique<impl>())
{
    m_impl->setting_store = std::move(plugin_manager);
    m_impl->handle = m_webkit_store_create();
    if (m_impl->handle == nullptr)
    {
        throw std::bad_alloc();
    }
}

plugin_webkit_store::~plugin_webkit_store()
{
    if (m_impl && m_impl->handle != nullptr)
    {
        m_webkit_store_destroy(m_impl->handle);
        m_impl->handle = nullptr;
    }
}

std::vector<plugin_webkit_store::item> plugin_webkit_store::get()
{
    std::vector<item> items;
    if (!m_impl || m_impl->handle == nullptr) return items;

    uint8_t* data = nullptr;
    size_t len = 0;
    if (m_webkit_store_get(m_impl->handle, &data, &len) != 0)
    {
        if (data != nullptr) m_engine_free(data, len);
        return items;
    }
    if (data == nullptr || len < 4)
    {
        if (data != nullptr) m_engine_free(data, len);
        return items;
    }

    blob_reader reader(data, len);
    const uint32_t count = reader.u32();
    items.reserve(count);
    for (uint32_t i = 0; i < count && reader.ok(); ++i)
    {
        item entry;
        entry.plugin_name = reader.str();
        entry.abs_webkit_path = path_from_bytes(reader.str());
        entry.format = static_cast<plugin_manager::plugin_format>(reader.i32());
        if (reader.ok()) items.push_back(std::move(entry));
    }
    m_engine_free(data, len);
    return items;
}

void plugin_webkit_store::add(const item& webkit_item)
{
    if (!m_impl || m_impl->handle == nullptr) return;
    const std::string path = path_bytes(webkit_item.abs_webkit_path);
    m_webkit_store_add(m_impl->handle, bytes_of(webkit_item.plugin_name), webkit_item.plugin_name.size(), bytes_of(path), path.size(),
                       static_cast<int32_t>(webkit_item.format));
}

bool plugin_webkit_store::remove(const item& webkit_item)
{
    if (!m_impl || m_impl->handle == nullptr) return false;
    const std::string path = path_bytes(webkit_item.abs_webkit_path);
    return m_webkit_store_remove(m_impl->handle, bytes_of(webkit_item.plugin_name), webkit_item.plugin_name.size(), bytes_of(path), path.size(),
                                 static_cast<int32_t>(webkit_item.format)) != 0;
}

void plugin_webkit_store::clear()
{
    if (m_impl && m_impl->handle != nullptr)
    {
        m_webkit_store_clear(m_impl->handle);
    }
}
