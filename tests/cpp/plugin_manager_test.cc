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
#include <iostream>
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
    leaf.plugin_json = {
        { "startup",      { { "blocking", false } } },
        { "requires",     { "base@1.0.0" }          },
        { "dependencies", { "optional" }            }
    };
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
    for (int i = 0; i < 8; ++i)
        out[offset + i] = static_cast<uint8_t>((value >> (8 * i)) & 0xFF);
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

    write_loose_plugin(env.root(), "alpha",
                       {
                           { "name",        "alpha"        },
                           { "description", "Alpha plugin" },
                           { "common_name", "Alpha"        },
                           { "backend",     "backend"      }
    });
    write_loose_plugin(env.root(), "missing-name",
                       {
                           { "description", "Invalid" }
    });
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

TEST_CASE("plugin enabled cache keeps the latest value after a reentrant config listener", "[plugin_manager][snapshot]")
{
    temp_plugin_env env;
    reset_enabled_plugins();
    const auto reentered = std::make_shared<bool>(false);
    const std::weak_ptr<bool> weak_reentered = reentered;
    CONFIG.register_listener([weak_reentered](const std::string& key, const nlohmann::json&, const nlohmann::json& updated)
    {
        const auto state = weak_reentered.lock();
        if (!state || *state || key != "plugins.enabledPlugins" || updated != nlohmann::json::array({ "alpha" })) return;
        *state = true;
        CONFIG.set({ "plugins", "enabledPlugins" }, nlohmann::json::array({ "beta" }));
    });

    plugin_manager manager;
    const auto initial_revision = manager.enabled_revision();
    CONFIG.set({ "plugins", "enabledPlugins" }, nlohmann::json::array({ "alpha" }));

    CHECK(*reentered);
    CHECK(CONFIG.get({ "plugins", "enabledPlugins" }) == nlohmann::json::array({ "beta" }));
    CHECK(manager.is_enabled("beta"));
    CHECK_FALSE(manager.is_enabled("alpha"));
    CHECK(manager.enabled_revision() == initial_revision + 1);
    const auto runtime = manager.get_runtime_snapshot();
    CHECK(*runtime->enabled_names == std::unordered_set<std::string>{ "beta" });
    CHECK(runtime->enabled_revision == manager.enabled_revision());
}

TEST_CASE("plugin_manager: resolves star plugin dependencies and reports unmet specs", "[plugin_manager]")
{
    temp_plugin_env env;
    reset_enabled_plugins();

    write_star_plugin(env.root(), "base.star",
                      {
                          { "id",      "base"     },
                          { "name",    "Base"     },
                          { "version", "1.2.0"    },
                          { "entry",   "main.lua" }
    });
    write_star_plugin(env.root(), "mid.star",
                      {
                          { "id",       "mid"              },
                          { "name",     "Mid"              },
                          { "version",  "1.0.0"            },
                          { "entry",    "main.lua"         },
                          { "requires", { "base@>=1.0.0" } }
    });
    write_star_plugin(env.root(), "top.star",
                      {
                          { "id",       "top"             },
                          { "name",     "Top"             },
                          { "version",  "1.0.0"           },
                          { "entry",    "main.lua"        },
                          { "requires", { "mid@>=1.0.0" } }
    });
    write_star_plugin(env.root(), "badver.star",
                      {
                          { "id",       "badver"           },
                          { "name",     "Bad Version"      },
                          { "version",  "1.0.0"            },
                          { "entry",    "main.lua"         },
                          { "requires", { "base@>=2.0.0" } }
    });
    write_star_plugin(env.root(), "soft.star",
                      {
                          { "id",           "soft"              },
                          { "name",         "Soft"              },
                          { "version",      "1.0.0"             },
                          { "entry",        "main.lua"          },
                          { "dependencies", { "not-installed" } }
    });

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
    for (const auto& plugin : backends)
        backend_names.push_back(plugin.plugin_name);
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

    write_star_plugin(env.root(), "base.star",
                      {
                          { "id",      "base"     },
                          { "name",    "Base"     },
                          { "version", "1.0.0"    },
                          { "entry",   "main.lua" }
    });
    write_star_plugin(env.root(), "mid.star",
                      {
                          { "id",       "mid"      },
                          { "name",     "Mid"      },
                          { "version",  "1.0.0"    },
                          { "entry",    "main.lua" },
                          { "requires", { "base" } }
    });
    write_star_plugin(env.root(), "top.star",
                      {
                          { "id",       "top"      },
                          { "name",     "Top"      },
                          { "version",  "1.0.0"    },
                          { "entry",    "main.lua" },
                          { "requires", { "mid" }  }
    });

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

TEST_CASE("plugin snapshots reuse unchanged entries while old generations remain readable", "[plugin_manager][snapshot]")
{
    temp_plugin_env env;
    reset_enabled_plugins();
    write_loose_plugin(env.root(), "alpha",
                       {
                           { "name",    "alpha" },
                           { "version", "1"     }
    });
    write_loose_plugin(env.root(), "beta",
                       {
                           { "name",    "beta" },
                           { "version", "1"    }
    });
    plugin_manager manager;
    const auto first = manager.get_plugin_snapshot();
    REQUIRE(first->size() == 2);
    CHECK(manager.get_plugin_snapshot() == first);
    const auto* old_alpha = first->find("alpha");
    const auto* old_beta = first->find("beta");
    write_loose_plugin(env.root(), "beta",
                       {
                           { "name",    "beta"               },
                           { "version", "changed-and-longer" }
    });
    const auto second = manager.get_plugin_snapshot();
    REQUIRE(second != first);
    CHECK(second->metadata_revision > first->metadata_revision);
    CHECK(second->find("alpha") == old_alpha);
    CHECK(second->find("beta") != old_beta);
    CHECK(old_beta->plugin_json["version"] == "1");
    CHECK(second->find("beta")->plugin_json["version"] == "changed-and-longer");
    auto legacy_copy = manager.get_all_plugins();
    legacy_copy.front().plugin_json["version"] = "caller mutation";
    CHECK(manager.get_plugin_snapshot() == second);
    fs::remove_all(env.root() / "alpha");
    const auto third = manager.get_plugin_snapshot();
    CHECK(third->size() == 1);
    CHECK(third->find("alpha") == nullptr);
    CHECK(third->find("beta") == second->find("beta"));
    CHECK(old_alpha->plugin_name == "alpha");
}

TEST_CASE("plugin revisions track effective external enabled changes exactly once", "[plugin_manager][snapshot]")
{
    temp_plugin_env env;
    reset_enabled_plugins();
    write_loose_plugin(env.root(), "alpha",
                       {
                           { "name",        "alpha" },
                           { "backendType", "lua"   }
    });
    plugin_manager manager;
    const auto metadata = manager.get_plugin_snapshot();
    const auto first = manager.get_runtime_snapshot(metadata);
    const auto initial_revision = manager.plugins_revision();
    CHECK(first->enabled.empty());
    CHECK(manager.get_runtime_snapshot(metadata) == first);
    CONFIG.set({ "plugins", "enabledPlugins" }, nlohmann::json::array({ "alpha" }));
    CHECK(manager.plugins_revision() == initial_revision + 1);
    const auto enabled = manager.get_runtime_snapshot(metadata);
    CHECK(enabled != first);
    CHECK(enabled->metadata == metadata);
    CHECK(enabled->enabled.size() == 1);
    CHECK(enabled->backends.size() == 1);
    CHECK(first->enabled.empty());
    const auto revision = manager.plugins_revision();
    const auto enabled_revision = manager.enabled_revision();
    manager.set_plugin_enabled("alpha", true);
    CHECK(manager.plugins_revision() == revision);
    CHECK(manager.enabled_revision() == enabled_revision);
    CHECK(manager.get_runtime_snapshot(metadata) == enabled);
    CONFIG.set(
        {
            "plugins"
    },
        { { "enabledPlugins", nlohmann::json::array() } });
    CHECK_FALSE(manager.is_enabled("alpha"));
    CHECK(manager.plugins_revision() == revision + 1);
    CHECK(manager.get_plugin_snapshot() == metadata);
}

TEST_CASE("plugin snapshot root failures preserve only the matching roots data", "[plugin_manager][snapshot]")
{
    temp_plugin_env env;
    reset_enabled_plugins();
    write_loose_plugin(env.root(), "alpha",
                       {
                           { "name", "alpha" }
    });
    plugin_manager manager;
    const auto first = manager.get_plugin_snapshot();
    const auto bad_root = env.root() / "a-file";
    {
        std::ofstream file(bad_root);
        file << "not a directory";
    }
    temp_plugin_env::set_env("MILLENNIUM__PLUGINS_PATH", bad_root.string());
    CHECK(manager.get_plugin_snapshot()->empty());
    temp_plugin_env::set_env("MILLENNIUM__PLUGINS_PATH", env.root().string());
    CHECK(manager.get_plugin_snapshot() == first);
    const auto moved = env.root().parent_path() / (env.root().filename().string() + "-moved");
    fs::rename(env.root(), moved);
    {
        std::ofstream file(env.root());
        file << "temporarily inaccessible root";
    }
    CHECK(manager.get_plugin_snapshot() == first);
    fs::remove(env.root());
    fs::rename(moved, env.root());
    CHECK(manager.get_plugin_snapshot() == first);
}

TEST_CASE("runtime snapshot caches preserve subset ordering and invalid backend behavior", "[plugin_manager][snapshot]")
{
    temp_plugin_env env;
    reset_enabled_plugins();
    write_star_plugin(env.root(), "base.star",
                      {
                          { "id",      "base"     },
                          { "name",    "Base"     },
                          { "version", "1.0.0"    },
                          { "entry",   "main.lua" }
    });
    write_star_plugin(env.root(), "leaf.star",
                      {
                          { "id",       "leaf"     },
                          { "name",     "Leaf"     },
                          { "entry",    "main.lua" },
                          { "requires", { "base" } }
    });
    plugin_manager manager;
    manager.set_plugin_enabled("leaf", true);
    const auto metadata = manager.get_plugin_snapshot();
    const auto first = manager.get_runtime_snapshot(metadata);
    CHECK(manager.get_unmet_requirements("leaf", metadata) == std::vector<std::string>{ "base" });
    CHECK(manager.get_unmet_requirements("leaf", metadata) == std::vector<std::string>{ "base" });
    CHECK(first->unmet_cache.size() == 1);
    manager.set_plugin_enabled("base", true);
    const auto second = manager.get_runtime_snapshot(metadata);
    REQUIRE(second->backends.size() == 2);
    CHECK(second->backends[0].plugin_name == "base");
    CHECK(second->backends[1].plugin_name == "leaf");
    CHECK(manager.get_unmet_requirements("leaf", metadata).empty());
    std::vector<plugin_manager::plugin_t> subset{ *metadata->find("leaf") };
    manager.sort_by_dependencies(subset);
    REQUIRE(subset.size() == 1);
    CHECK(subset.front().plugin_name == "leaf");
    manager.remove_unrunnable(subset);
    CHECK(subset.empty());
    write_loose_plugin(env.root(), "broken",
                       {
                           { "name",       "broken"       },
                           { "useBackend", "invalid bool" }
    });
    manager.set_plugin_enabled("broken", true);
    CHECK_NOTHROW(manager.get_enabled_plugin_names());
    CHECK_THROWS(manager.get_enabled_backends());
}

TEST_CASE("offline plugin snapshot and dependency benchmark", "[.benchmark][plugin_benchmark]")
{
    constexpr size_t samples = 31;
    const auto report = [](const char* label, std::vector<double> values)
    {
        std::sort(values.begin(), values.end());
        std::cout << label << " median_us=" << values[values.size() / 2] << " p95_us=" << values[(values.size() * 95 + 99) / 100 - 1] << "\n";
    };
    for (const size_t count : { 10u, 100u, 1000u }) {
        temp_plugin_env env;
        reset_enabled_plugins();
        std::vector<std::string> enabled;
        for (size_t index = 0; index < count; ++index) {
            const auto name = "plugin-" + std::to_string(index);
            enabled.push_back(name);
            if (index % 2 == 0)
                write_loose_plugin(env.root(), name,
                                   {
                                       { "name", name },
                                       { "backendType", "lua" },
                                       { "description", std::string(1024, 'x') }
                });
            else
                write_star_plugin(env.root(), name + ".star",
                                  {
                                      { "id",       name                   },
                                      { "name",     name                   },
                                      { "entry",    "main.lua"             },
                                      { "requires", { enabled[index - 1] } }
                });
        }
        CONFIG.set({ "plugins", "enabledPlugins" }, enabled);
        plugin_manager manager;
        const auto initial = manager.get_plugin_snapshot();
        manager.get_runtime_snapshot(initial);
        size_t reused = 0, entry_reused = 0;
        std::vector<double> warm, legacy, runtime, changed, enabled_changes;
        for (size_t sample = 0; sample < samples; ++sample) {
            auto start = std::chrono::steady_clock::now();
            reused += manager.get_plugin_snapshot() == initial;
            warm.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - start).count());
            start = std::chrono::steady_clock::now();
            const auto copy = manager.get_all_plugins();
            legacy.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - start).count());
            REQUIRE(copy.size() == count);
            start = std::chrono::steady_clock::now();
            manager.get_runtime_snapshot(initial);
            runtime.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - start).count());
        }
        auto previous = initial;
        for (size_t sample = 0; sample < samples; ++sample) {
            write_loose_plugin(env.root(), "plugin-0",
                               {
                                   { "name", "plugin-0" },
                                   { "backendType", "lua" },
                                   { "version", std::string(sample + 2, 'v') }
            });
            auto start = std::chrono::steady_clock::now();
            const auto next = manager.get_plugin_snapshot();
            changed.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - start).count());
            for (const auto& plugin : *previous)
                if (next->find(plugin.plugin_name) == &plugin) ++entry_reused;
            previous = next;
            manager.set_plugin_enabled("plugin-0", sample % 2 == 0);
            start = std::chrono::steady_clock::now();
            manager.get_runtime_snapshot(next);
            enabled_changes.push_back(std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - start).count());
        }
        std::cout << "layer=C++ plugin snapshots, 50% loose/STAR, plugins=" << count << " samples=" << samples << " no Steam\n";
        report("snapshot_warm", warm);
        report("vector_compat_copy", legacy);
        report("derived_cache_hit", runtime);
        report("single_manifest_change", changed);
        report("enabled_derived_rebuild", enabled_changes);
        std::cout << "snapshot_reuse=" << reused << "/" << samples << " unchanged_entry_reuse=" << entry_reused << "/" << samples * (count - 1) << "\n";
        CHECK(reused == samples);
        CHECK(entry_reused == samples * (count - 1));
    }
}
