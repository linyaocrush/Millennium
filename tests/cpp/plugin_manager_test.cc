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

#include "millennium/config.h"
#include "millennium/plugin_manager.h"
#include <algorithm>
#include <atomic>
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <nlohmann/json.hpp>
#include <string>
#include <vector>

#ifdef _WIN32
#include <stdlib.h>
#else
#include <cstdlib>
#endif

TEST_CASE("Only opt-in leaf frontends may skip the startup gate", "[plugins][startup]")
{
    plugin_manager::plugin_t leaf{};
    leaf.plugin_name = "leaf";
    leaf.format = plugin_manager::plugin_format::star;
    leaf.plugin_json = { { "startup", { { "blocking", false } } }, { "requires", { "base@1.0.0" } }, { "dependencies", { "optional" } } };
    auto base = leaf;
    base.plugin_name = "base";
    auto optional = leaf;
    optional.plugin_name = "optional";
    auto core = leaf;
    core.plugin_name = "core";
    plugin_manager::plugin_t legacy{};
    legacy.plugin_name = "legacy";
    const auto deferred = plugin_manager::deferred_frontends({ base, optional, core, leaf, legacy });
    REQUIRE(deferred == std::set<std::string>{ "leaf" });
}

namespace
{
namespace fs = std::filesystem;

class temp_plugin_env
{
  public:
    temp_plugin_env()
    {
        static std::atomic<uint64_t> counter{ 0 };
        const auto unique = std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()) + "-" + std::to_string(counter.fetch_add(1));
        root_ = fs::temp_directory_path() / ("millennium-plugin-manager-test-" + unique);
        fs::create_directories(root_);
        set_env("MILLENNIUM__PLUGINS_PATH", root_.string());
    }

    ~temp_plugin_env()
    {
        set_env("MILLENNIUM__PLUGINS_PATH", "");
        std::error_code ec;
        fs::remove_all(root_, ec);
    }

    const fs::path& root() const
    {
        return root_;
    }

    static void set_env(const char* key, const std::string& value)
    {
#ifdef _WIN32
        _putenv_s(key, value.c_str());
#else
        if (value.empty()) {
            ::unsetenv(key);
        } else {
            ::setenv(key, value.c_str(), 1);
        }
#endif
    }

  private:
    fs::path root_;
};

void write_loose_plugin(const fs::path& root, const std::string& directory, const nlohmann::json& plugin_json)
{
    const fs::path path = root / directory;
    fs::create_directories(path);
    std::ofstream file(path / "plugin.json");
    file << plugin_json.dump(2);
}

void append_u64_offset(std::vector<uint8_t>& out, size_t offset, uint64_t value)
{
    for (int i = 0; i < 8; ++i) out[offset + i] = static_cast<uint8_t>((value >> (8 * i)) & 0xFF);
}

std::vector<uint8_t> build_plugin_star(const nlohmann::json& metadata, bool with_backend = true)
{
    struct section_data
    {
        uint8_t id;
        std::vector<uint8_t> bytes;
    };

    const auto packed = nlohmann::json::to_msgpack(metadata);
    std::vector<section_data> sections;
    sections.push_back({ 0x01, std::vector<uint8_t>(packed.begin(), packed.end()) });
    if (with_backend) {
        sections.push_back({ 0x02, {} });
    }

    const size_t header_size = 12;
    const size_t entry_size = 256;
    const size_t data_start = header_size + sections.size() * entry_size;
    std::vector<uint8_t> out(data_start, 0);
    out[0] = 'S';
    out[1] = 'T';
    out[2] = 'A';
    out[3] = 'R';
    out[4] = 2;
    out[6] = static_cast<uint8_t>(sections.size());

    size_t offset = data_start;
    for (size_t i = 0; i < sections.size(); ++i) {
        const size_t entry = header_size + i * entry_size;
        out[entry] = sections[i].id;
        append_u64_offset(out, entry + 8, offset);
        append_u64_offset(out, entry + 16, sections[i].bytes.size());
        out.insert(out.end(), sections[i].bytes.begin(), sections[i].bytes.end());
        offset += sections[i].bytes.size();
    }
    return out;
}

void write_star_plugin(const fs::path& root, const std::string& file_name, const nlohmann::json& metadata)
{
    const auto bytes = build_plugin_star(metadata);
    std::ofstream file(root / file_name, std::ios::binary);
    file.write(reinterpret_cast<const char*>(bytes.data()), static_cast<std::streamsize>(bytes.size()));
}

void reset_enabled_plugins()
{
    CONFIG.set({ "plugins", "enabledPlugins" }, nlohmann::json::array());
}
} // namespace

TEST_CASE("plugin_manager: scans loose plugins and ignores invalid directories", "[plugin_manager]")
{
    temp_plugin_env env;
    reset_enabled_plugins();

    write_loose_plugin(env.root(), "alpha", { { "name", "alpha" }, { "description", "Alpha plugin" }, { "common_name", "Alpha" }, { "backend", "backend" } });
    write_loose_plugin(env.root(), "missing-name", { { "description", "Invalid" } });
    fs::create_directories(env.root() / "not-a-plugin");
    {
        std::ofstream stray(env.root() / "not-a-plugin" / "readme.txt");
        stray << "hello";
    }

    plugin_manager manager;
    auto plugins = manager.get_all_plugins();
    REQUIRE(plugins.size() == 1);
    CHECK(plugins[0].plugin_name == "alpha");
    CHECK(plugins[0].format == plugin_manager::plugin_format::loose_files);
    CHECK(plugins[0].plugin_base_dir == env.root() / "alpha");
    CHECK(plugins[0].plugin_backend_dir == env.root() / "alpha" / "backend" / "main.lua");
    CHECK(plugins[0].plugin_frontend_dir == env.root() / "alpha" / ".millennium" / "Dist" / "index.js");
    CHECK(plugins[0].plugin_webkit_path == env.root() / "alpha" / ".millennium" / "Dist" / "webkit.js");
}

TEST_CASE("plugin_manager: enable/disable persists and init repairs bad config", "[plugin_manager]")
{
    temp_plugin_env env;
    reset_enabled_plugins();

    plugin_manager manager;
    CHECK_FALSE(manager.is_enabled("alpha"));

    CHECK(manager.set_plugin_enabled("alpha", true));
    CHECK(manager.is_enabled("alpha"));
    CHECK(CONFIG.get({ "plugins", "enabledPlugins" }, nlohmann::json()).get<std::vector<std::string>>() == std::vector<std::string>{ "alpha" });

    /* Enabling twice does not duplicate entries. */
    CHECK(manager.set_plugin_enabled("alpha", true));
    CHECK(CONFIG.get({ "plugins", "enabledPlugins" }, nlohmann::json()).size() == 1);

    CHECK(manager.set_plugin_enabled("beta", true));
    CHECK(manager.is_enabled("beta"));
    CHECK(manager.set_plugin_enabled("alpha", false));
    CHECK_FALSE(manager.is_enabled("alpha"));
    CHECK(manager.is_enabled("beta"));

    CONFIG.set({ "plugins", "enabledPlugins" }, "not-an-array");
    manager.init();
    CHECK(CONFIG.get({ "plugins", "enabledPlugins" }, nlohmann::json()).is_array());

    CONFIG.set({ "plugins", "enabledPlugins" }, nlohmann::json::array({ 42, "alpha" }));
    manager.init();
    CHECK(CONFIG.get({ "plugins", "enabledPlugins" }, nlohmann::json()).empty());
}

TEST_CASE("plugin_manager: resolves star plugin dependencies and reports unmet specs", "[plugin_manager]")
{
    temp_plugin_env env;
    reset_enabled_plugins();

    write_star_plugin(env.root(), "base.star", { { "id", "base" }, { "name", "Base" }, { "version", "1.2.0" }, { "entry", "main.lua" } });
    write_star_plugin(env.root(), "mid.star", { { "id", "mid" }, { "name", "Mid" }, { "version", "1.0.0" }, { "entry", "main.lua" }, { "requires", { "base@>=1.0.0" } } });
    write_star_plugin(env.root(), "top.star", { { "id", "top" }, { "name", "Top" }, { "version", "1.0.0" }, { "entry", "main.lua" }, { "requires", { "mid@>=1.0.0" } } });
    write_star_plugin(env.root(), "badver.star",
                      { { "id", "badver" }, { "name", "Bad Version" }, { "version", "1.0.0" }, { "entry", "main.lua" }, { "requires", { "base@>=2.0.0" } } });
    write_star_plugin(env.root(), "soft.star",
                      { { "id", "soft" }, { "name", "Soft" }, { "version", "1.0.0" }, { "entry", "main.lua" }, { "dependencies", { "not-installed" } } });

    plugin_manager manager;
    auto all = manager.get_all_plugins();
    REQUIRE(all.size() == 5);

    for (const auto& plugin : all) {
        manager.set_plugin_enabled(plugin.plugin_name, true);
    }

    CHECK(manager.get_unmet_requirements("base").empty());
    CHECK(manager.get_unmet_requirements("mid").empty());
    CHECK(manager.get_unmet_requirements("badver") == std::vector<std::string>{ "base" });
    CHECK(manager.get_unmet_requirements("soft").empty());
    CHECK(manager.get_unmet_requirements("does-not-exist").empty());

    const auto unmet = manager.get_unmet_specs({ "base@>=2.0.0", "mid", "top@>=2.0.0" });
    CHECK(unmet == std::vector<std::string>{ "base", "top" });

    /* Hard dependencies are transitive; soft dependencies are not considered here. */
    auto dependents = manager.get_enabled_dependents("base");
    std::sort(dependents.begin(), dependents.end());
    CHECK(dependents == std::vector<std::string>{ "badver", "mid", "top" });
    CHECK(manager.get_enabled_dependents("soft").empty());

    auto sorted = all;
    manager.sort_by_dependencies(sorted);
    auto index_of = [&](const std::string& name)
    {
        for (size_t i = 0; i < sorted.size(); ++i) {
            if (sorted[i].plugin_name == name) return i;
        }
        return sorted.size();
    };
    CHECK(index_of("base") < index_of("mid"));
    CHECK(index_of("mid") < index_of("top"));
    CHECK(sorted.size() == 5);

    /* Backends are ordered dependency-first and unrunnable plugins are dropped. */
    auto backends = manager.get_enabled_backends();
    std::vector<std::string> backend_names;
    for (const auto& plugin : backends) backend_names.push_back(plugin.plugin_name);
    CHECK(std::find(backend_names.begin(), backend_names.end(), "badver") == backend_names.end());
    CHECK(std::find(backend_names.begin(), backend_names.end(), "base") != backend_names.end());
    CHECK(std::find(backend_names.begin(), backend_names.end(), "mid") != backend_names.end());
    CHECK(std::find(backend_names.begin(), backend_names.end(), "top") != backend_names.end());
    CHECK(std::find(backend_names.begin(), backend_names.end(), "soft") != backend_names.end());
    CHECK(std::find(backend_names.begin(), backend_names.end(), "base") < std::find(backend_names.begin(), backend_names.end(), "mid"));
    CHECK(std::find(backend_names.begin(), backend_names.end(), "mid") < std::find(backend_names.begin(), backend_names.end(), "top"));
}

TEST_CASE("plugin_manager: remove_unrunnable cascades when a dependency is unavailable", "[plugin_manager]")
{
    temp_plugin_env env;
    reset_enabled_plugins();

    write_star_plugin(env.root(), "base.star", { { "id", "base" }, { "name", "Base" }, { "version", "1.0.0" }, { "entry", "main.lua" } });
    write_star_plugin(env.root(), "mid.star", { { "id", "mid" }, { "name", "Mid" }, { "version", "1.0.0" }, { "entry", "main.lua" }, { "requires", { "base" } } });
    write_star_plugin(env.root(), "top.star", { { "id", "top" }, { "name", "Top" }, { "version", "1.0.0" }, { "entry", "main.lua" }, { "requires", { "mid" } } });

    plugin_manager manager;
    auto all = manager.get_all_plugins();
    REQUIRE(all.size() == 3);

    /* Enable mid and top, but leave base disabled. */
    manager.set_plugin_enabled("mid", true);
    manager.set_plugin_enabled("top", true);

    manager.remove_unrunnable(all);
    /* Disabled plugins stay in the list (they are not run), but every enabled
       dependent that transitively lost its requirement is dropped. */
    REQUIRE(all.size() == 1);
    CHECK(all[0].plugin_name == "base");
    CHECK(manager.get_enabled_backends().empty());
}
