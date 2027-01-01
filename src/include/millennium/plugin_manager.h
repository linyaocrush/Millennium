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

#pragma once
#include "nlohmann/json.hpp" // IWYU pragma: keep
#include "millennium/types.h"
#include "millennium/plugin_deps.h"
#include <atomic>
#include <filesystem>
#include <memory>
#include <mutex>
#include <set>
#include <shared_mutex>
#include <string>
#include <unordered_set>
#include <unordered_map>
#include <iterator>
#include <exception>
#include <vector>

class plugin_manager
{
  public:
    static constexpr const char* plugin_config_file = "plugin.json";

    enum class plugin_format
    {
        loose_files,
        star
    };

    struct plugin_t
    {
        std::string plugin_name;
        json plugin_json;
        std::filesystem::path plugin_base_dir;
        std::filesystem::path plugin_backend_dir;
        std::filesystem::path plugin_frontend_dir;
        std::filesystem::path plugin_webkit_path;
        bool is_internal = false;

        plugin_format format = plugin_format::loose_files;
        bool is_trusted = false;
        bool has_frontend_js = false;
        bool has_webkit_js = false;
        std::string backend_entry;
    };

    /** Immutable plugin entries can be shared across revisions without cloning JSON. */
    struct plugin_list
    {
        std::vector<std::shared_ptr<const plugin_t>> entries;
        struct const_iterator
        {
            using base_iterator = decltype(entries)::const_iterator;
            using iterator_category = std::forward_iterator_tag;
            using value_type = plugin_t;
            using difference_type = std::ptrdiff_t;
            using pointer = const plugin_t*;
            using reference = const plugin_t&;
            base_iterator it;
            reference operator*() const
            {
                return **it;
            }
            pointer operator->() const
            {
                return it->get();
            }
            const_iterator& operator++()
            {
                ++it;
                return *this;
            }
            const_iterator operator++(int)
            {
                auto previous = *this;
                ++it;
                return previous;
            }
            bool operator==(const const_iterator&) const = default;
        };
        const_iterator begin() const
        {
            return { entries.begin() };
        }
        const_iterator end() const
        {
            return { entries.end() };
        }
        size_t size() const
        {
            return entries.size();
        }
        bool empty() const
        {
            return entries.empty();
        }
        const plugin_t& operator[](size_t index) const
        {
            return *entries[index];
        }
    };

    struct plugin_snapshot : plugin_list
    {
        std::uint64_t metadata_revision = 0;
        std::unordered_map<std::string, size_t> first_by_name;
        std::unordered_map<std::string, std::shared_ptr<const plugin_t>> sources;
        std::vector<plugin_deps::runtime_plugin> runtime;
        std::vector<size_t> load_order;
        const plugin_t* find(const std::string& name) const
        {
            const auto found = first_by_name.find(name);
            return found == first_by_name.end() ? nullptr : entries[found->second].get();
        }
    };

    struct runtime_snapshot
    {
        std::shared_ptr<const plugin_snapshot> metadata;
        std::shared_ptr<const std::unordered_set<std::string>> enabled_names;
        std::uint64_t enabled_revision = 0;
        plugin_list enabled, runnable, backends;
        std::set<std::string> deferred;
        std::vector<plugin_deps::runtime_plugin> runtime;
        mutable std::mutex query_mutex;
        std::exception_ptr backend_error;
        mutable std::unordered_map<std::string, std::vector<std::string>> unmet_cache, dependent_cache;
    };

    /** Refreshes discovery; unchanged files and parsed plugin entries are reused. */
    std::shared_ptr<const plugin_snapshot> get_plugin_snapshot();
    std::shared_ptr<const runtime_snapshot> get_runtime_snapshot(std::shared_ptr<const plugin_snapshot> snapshot = {});

    std::vector<plugin_t> get_all_plugins();
    std::vector<plugin_t> get_enabled_backends();
    std::vector<plugin_t> get_enabled_plugins();
    std::vector<std::string> get_enabled_plugin_names();

    void sort_by_dependencies(std::vector<plugin_t>& plugins);
    static std::set<std::string> deferred_frontends(const std::vector<plugin_t>& plugins);

    /**
     * @brief Drop enabled plugins whose "requires" are not satisfied by another plugin that stays in the list.
     * Repeats until stable, so a plugin that needed a dropped plugin is dropped as well.
     */
    void remove_unrunnable(std::vector<plugin_t>& plugins);

    /**
     * @brief Names of the given dependency specs ("name" or "name@<range>") that are not installed, not enabled or outside their version range.
     */
    std::vector<std::string> get_unmet_specs(const std::vector<std::string>& specs);

    /**
     * @brief Names of the plugin's required dependencies that are not installed or not enabled.
     * Soft dependencies ("dependencies") are never reported here, only hard ones ("requires").
     */
    std::vector<std::string> get_unmet_requirements(const std::string& plugin_name, std::shared_ptr<const plugin_snapshot> snapshot = {});

    /**
     * @brief Names of the enabled plugins that require the given plugin, directly or through another dependent.
     */
    std::vector<std::string> get_enabled_dependents(const std::string& plugin_name, std::shared_ptr<const plugin_snapshot> snapshot = {});

    bool is_enabled(const std::string& pluginName);
    bool set_plugin_enabled(std::string pluginName, bool enabled);
    int init();

    /** Monotonic revision bumped whenever the cached plugin list or enabled set is refreshed. */
    std::uint64_t plugins_revision() const
    {
        return m_enabled_cache->combined_revision.load(std::memory_order_acquire);
    }
    std::uint64_t enabled_revision() const
    {
        return m_enabled_cache->revision.load(std::memory_order_acquire);
    }

    plugin_manager();
    ~plugin_manager();

  private:
    struct enabled_plugin_cache
    {
        mutable std::shared_mutex mutex;
        std::shared_ptr<const std::unordered_set<std::string>> names = std::make_shared<const std::unordered_set<std::string>>();
        std::atomic<std::uint64_t> revision{ 0 }, combined_revision{ 0 };
        void update(std::unordered_set<std::string> updated);
    };

    void lint_plugin(const json& json, const std::string& pluginName);
    plugin_t get_plugin_internal_metadata(json json, const std::filesystem::path& path);
    std::vector<size_t> dependency_order(const std::vector<plugin_deps::runtime_plugin>& metadata);

    void refresh_enabled_plugins();
    std::unordered_set<std::string> enabled_names_snapshot() const;

    bool should_log_once(const std::string& key);

    std::mutex m_warning_mutex;
    std::set<std::string> m_logged_dependency_warnings;

    /** Cached enabled plugin names, synced from config changes. */
    std::shared_ptr<enabled_plugin_cache> m_enabled_cache;

    /** Scanner and publication are serialized, including consumption of borrowed Rust rows. */
    mutable std::mutex m_plugin_cache_mutex;
    void* m_plugin_scanner = nullptr;
    std::string m_plugin_root;
    std::shared_ptr<const plugin_snapshot> m_plugin_cache;
    std::shared_ptr<const runtime_snapshot> m_runtime_cache;
    std::uint64_t m_metadata_revision = 0;
};
