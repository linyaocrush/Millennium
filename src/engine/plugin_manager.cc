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

#include "millennium/plugin_manager.h"
#include "millennium/filesystem.h"
#include "millennium/logger.h"
#include "millennium/config.h"
#include "millennium/environment.h"
#include "millennium/plugin_deps.h"
#include "millennium/semver.h"
#include "millennium/star_parser.h"
#include "rust/engine_rs.h"
#include <algorithm>
#include <format>
#ifdef _WIN32
#include <windows.h>
#endif

namespace
{
std::unordered_set<std::string> read_enabled_plugin_names()
{
    const nlohmann::json enabledPluginsJson = CONFIG.get({ "plugins", "enabledPlugins" }, std::vector<std::string>{});

    std::unordered_set<std::string> names;
    if (enabledPluginsJson.is_array()) {
        for (const auto& plugin : enabledPluginsJson) {
            if (plugin.is_string()) {
                names.insert(plugin.get<std::string>());
            }
        }
    }
    return names;
}

std::vector<plugin_manager::plugin_t> copy_plugins(const plugin_manager::plugin_list& plugins)
{
    return { plugins.begin(), plugins.end() };
}

} // namespace

static std::vector<plugin_deps::runtime_plugin> runtime_plugins(const std::vector<plugin_manager::plugin_t>& plugins,
                                                              const std::unordered_set<std::string>& enabled_names = {});
static plugin_deps::runtime_plugin runtime_metadata(const plugin_manager::plugin_t& plugin, bool enabled = false);

plugin_manager::plugin_manager() : m_enabled_cache(std::make_shared<enabled_plugin_cache>()), m_plugin_scanner(m_plugin_scan_create())
{
    refresh_enabled_plugins();

    std::weak_ptr<enabled_plugin_cache> weak_cache = m_enabled_cache;
    CONFIG.register_listener([weak_cache](const std::string& key, const nlohmann::json&, const nlohmann::json&)
    {
        if (key != "plugins.enabledPlugins" && key != "plugins") return;
        if (auto cache = weak_cache.lock()) {
            // An earlier listener may have synchronously published a newer value.
            // Read CONFIG before taking the enabled-cache lock so the older event
            // cannot restore stale names after a reentrant set().
            auto names = read_enabled_plugin_names();
            cache->update(std::move(names));
        }
    });
}

plugin_manager::~plugin_manager()
{
    m_plugin_scan_destroy(m_plugin_scanner);
}

void plugin_manager::enabled_plugin_cache::update(std::unordered_set<std::string> updated)
{
    std::unique_lock lock(mutex);
    if (*names == updated) return;
    names = std::make_shared<const std::unordered_set<std::string>>(std::move(updated));
    revision.fetch_add(1, std::memory_order_acq_rel);
    combined_revision.fetch_add(1, std::memory_order_acq_rel);
}

void plugin_manager::refresh_enabled_plugins()
{
    auto names = read_enabled_plugin_names();
    m_enabled_cache->update(std::move(names));
}

nlohmann::json reset_enabled_plugins()
{
    CONFIG.set({ "plugins", "enabledPlugins" }, std::vector<std::string>{});
    return {};
}

/**
 * @brief Initialize and optionally fix the settings store.
 */
int plugin_manager::init()
{
    nlohmann::json enabledPlugins = CONFIG.get({ "plugins", "enabledPlugins" }, std::vector<std::string>{});

    if (!enabledPlugins.is_array()) {
        enabledPlugins = reset_enabled_plugins();
    }

    for (const auto& plugin : enabledPlugins) {
        if (!plugin.is_string()) {
            enabledPlugins = reset_enabled_plugins();
            break;
        }
    }
    refresh_enabled_plugins();
    return 0;
}

/**
 * @brief Toggle the status of a plugin.
 *
 * @param pluginName The name of the plugin.
 * @param enabled The status of the plugin.
 */
bool plugin_manager::set_plugin_enabled(std::string pluginName, bool enabled)
{
    logger.log("Opting to {} {}", enabled ? "enable" : "disable", pluginName);
    nlohmann::json enabledPluginsJson = CONFIG.get({ "plugins", "enabledPlugins" }, std::vector<std::string>{});

    std::vector<std::string> enabledPlugins;
    if (enabledPluginsJson.is_array()) {
        for (const auto& plugin : enabledPluginsJson) {
            if (plugin.is_string()) {
                enabledPlugins.push_back(plugin.get<std::string>());
            }
        }
    }

    if (enabled) {
        if (std::find(enabledPlugins.begin(), enabledPlugins.end(), pluginName) == enabledPlugins.end()) {
            enabledPlugins.push_back(pluginName);
        }
    } else {
        auto it = std::find(enabledPlugins.begin(), enabledPlugins.end(), pluginName);
        if (it != enabledPlugins.end()) {
            enabledPlugins.erase(it);
        }
    }

    CONFIG.set({ "plugins", "enabledPlugins" }, enabledPlugins);

    // Config dispatch updates the shared enabled snapshot synchronously. Do not
    // publish this local copy again after set(): another writer may already have
    // committed a newer enabled set by then.
    return true;
}

/**
 * @brief Check if a plugin is enabled.
 * @param plugin_name The name of the plugin.
 */
bool plugin_manager::is_enabled(const std::string& plugin_name)
{
    std::shared_lock<std::shared_mutex> lock(m_enabled_cache->mutex);
    return m_enabled_cache->names->contains(plugin_name);
}

std::unordered_set<std::string> plugin_manager::enabled_names_snapshot() const
{
    std::shared_lock<std::shared_mutex> lock(m_enabled_cache->mutex);
    return *m_enabled_cache->names;
}

/**
 * @brief Lint the plugin data to ensure that it contains the required fields.
 *
 * @param json The JSON object to lint.
 * @param pluginName The name of the plugin.
 */
void plugin_manager::lint_plugin(const nlohmann::json& json, const std::string& pluginName)
{
    /** Find a total list of all plugin.json keys in `./plugin-schema.json` */
    const std::map<std::string, bool> pluginFields = {
        { "name",        true  },
        { "description", false },
        { "common_name", false },
    };

    for (const auto& field : pluginFields) {
        auto [property, required] = field;

        if (!json.contains(property)) {
            if (required) {
                throw std::runtime_error(std::format("plugin configuration must contain '{}'", property));
            } else {
                logger.warn("plugin '{}' doesn't contain a property field '{}' in '{}'", pluginName, property, plugin_manager::plugin_config_file);
            }
        }
    }
}

/**
 * @brief Get the internal data for a plugin.
 *
 * @param json The JSON object from the plugins plugin.json file.
 * @param entry The directory entry for the plugin.
 * @return SettingsStore::PluginTypeSchema The plugin data.
 */
plugin_manager::plugin_t plugin_manager::get_plugin_internal_metadata(nlohmann::json json, const std::filesystem::path& path)
{
    /** Check if the plugin json contains all the required fields */
    lint_plugin(json, platform::path_to_utf8(path.filename()));

    plugin_manager::plugin_t plugin;
    plugin.format = plugin_manager::plugin_format::loose_files;
    plugin.plugin_name = json["name"];
    plugin.plugin_base_dir = path;
    plugin.plugin_backend_dir = path / platform::path_from_utf8(json.value("backend", "backend")) / "main.lua";
    plugin.plugin_frontend_dir = path / ".millennium" / "Dist" / "index.js";
    plugin.plugin_webkit_path = path / ".millennium" / "Dist" / "webkit.js";
    plugin.plugin_json = std::move(json);
    return plugin;
}

std::vector<plugin_manager::plugin_t> plugin_manager::get_all_plugins()
{
    return copy_plugins(*get_plugin_snapshot());
}

std::shared_ptr<const plugin_manager::plugin_snapshot> plugin_manager::get_plugin_snapshot()
{
    const auto root = platform::environment::get("MILLENNIUM__PLUGINS_PATH");
    const auto plugin_path = platform::path_from_utf8(root);
    std::lock_guard lock(m_plugin_cache_mutex);
    const MPluginScanEntry* rows = nullptr;
    size_t count = 0;
    char error[512]{};
    const auto status = m_plugin_scan_refresh(m_plugin_scanner, reinterpret_cast<const uint8_t*>(root.data()), root.size(), &rows, &count, error, sizeof(error));
    if (status < 0) {
        LOG_ERROR("Plugin discovery failed: {}", error);
        return m_plugin_cache && m_plugin_root == root ? m_plugin_cache : std::make_shared<const plugin_snapshot>();
    }
    if (status == 0 && m_plugin_cache && m_plugin_root == root) return m_plugin_cache;

    try {
        auto next = std::make_shared<plugin_snapshot>();
        next->entries.reserve(count);
        for (size_t index = 0; index < count; ++index) {
            const auto& row = rows[index];
            const std::string source(reinterpret_cast<const char*>(row.native_data), row.native_len);
            if (row.error_len != 0) {
                LOG_ERROR("Failed reading plugin '{}': {}", source, std::string(reinterpret_cast<const char*>(row.error_data), row.error_len));
                continue;
            }
            std::shared_ptr<const plugin_t> plugin;
            if (!row.changed && m_plugin_cache && m_plugin_root == root) {
                const auto found = m_plugin_cache->sources.find(source);
                if (found != m_plugin_cache->sources.end()) plugin = found->second;
                // A previously invalid loose manifest remains excluded until it changes.
                else continue;
            }
            if (!plugin) {
                try {
                    auto data = nlohmann::json::parse(row.json_data, row.json_data + row.json_len);
                    const auto path = plugin_path / platform::path_from_utf8(source);
                    if (row.format == 0) {
                        plugin = std::make_shared<const plugin_t>(get_plugin_internal_metadata(std::move(data), path));
                    } else {
                        plugin_t parsed;
                        parsed.plugin_name = data.at("plugin_name").get<std::string>();
                        parsed.plugin_json = std::move(data.at("plugin_json"));
                        parsed.plugin_base_dir = path;
                        parsed.format = plugin_format::star;
                        parsed.is_trusted = data.at("is_trusted").get<bool>();
                        parsed.has_frontend_js = data.at("has_frontend_js").get<bool>();
                        parsed.has_webkit_js = data.at("has_webkit_js").get<bool>();
                        parsed.backend_entry = data.at("backend_entry").get<std::string>();
                        plugin = std::make_shared<const plugin_t>(std::move(parsed));
                    }
                } catch (const std::bad_alloc&) {
                    throw;
                } catch (const std::exception& exception) {
                    LOG_ERROR("Failed parsing plugin '{}': {}", source, exception.what());
                    continue;
                }
            }
            next->first_by_name.try_emplace(plugin->plugin_name, next->entries.size());
            next->sources.emplace(source, plugin);
            next->runtime.push_back(runtime_metadata(*plugin));
            next->entries.push_back(std::move(plugin));
        }
        if (m_plugin_cache && m_plugin_root == root && m_plugin_cache->entries == next->entries) return m_plugin_cache;
        next->load_order = dependency_order(next->runtime);
        next->metadata_revision = ++m_metadata_revision;
        m_plugin_root = root;
        m_plugin_cache = std::move(next);
        m_runtime_cache.reset();
        m_enabled_cache->combined_revision.fetch_add(1, std::memory_order_acq_rel);
        return m_plugin_cache;
    } catch (...) {
        // Rust has advanced its cache; rebuild it if C++ allocation/adaptation fails.
        m_plugin_scan_destroy(m_plugin_scanner);
        m_plugin_scanner = m_plugin_scan_create();
        throw;
    }
}

/**
 * @brief Get all the enabled plugins from the plugin list.
 */
std::vector<plugin_manager::plugin_t> plugin_manager::get_enabled_plugins()
{
    return copy_plugins(get_runtime_snapshot()->enabled);
}

/**
 * @brief Get the names of all enabled plugins.
 */
std::vector<std::string> plugin_manager::get_enabled_plugin_names()
{
    std::vector<std::string> enabledPlugins;
    const auto snapshot = get_runtime_snapshot();
    enabledPlugins.reserve(snapshot->enabled.size());
    for (const auto& plugin : snapshot->enabled) enabledPlugins.push_back(plugin.plugin_name);
    return enabledPlugins;
}

/**
 * @brief Read a plugin.json string array, ignoring anything that isn't a string.
 */
static std::vector<std::string> read_string_array(const nlohmann::json& plugin_json, const char* field)
{
    std::vector<std::string> values;

    if (plugin_json.contains(field) && plugin_json[field].is_array()) {
        for (const auto& item : plugin_json[field]) {
            if (item.is_string()) {
                values.push_back(item.get<std::string>());
            }
        }
    }
    return values;
}

/**
 * @brief Read a dependency field from a plugin.
 *
 * Dependencies are a v2 feature: only the .star manifest declares them, the fields
 * are ignored in a loose plugin.json. Any plugin can still be depended on.
 */
static std::vector<std::string> read_dependency_field(const plugin_manager::plugin_t& plugin, const char* field)
{
    if (plugin.format != plugin_manager::plugin_format::star) {
        return {};
    }
    return read_string_array(plugin.plugin_json, field);
}

/**
 * @brief Every dependency a plugin declares, required ones first.
 *
 * "requires" are hard dependencies the plugin cannot run without, "dependencies"
 * are soft ones. Both take part in load ordering.
 */
static std::string read_plugin_version(const plugin_manager::plugin_t& plugin);

static std::vector<plugin_deps::runtime_plugin> runtime_plugins(const std::vector<plugin_manager::plugin_t>& plugins,
                                                              const std::unordered_set<std::string>& enabled_names)
{
    std::vector<plugin_deps::runtime_plugin> metadata;
    metadata.reserve(plugins.size());
    for (const auto& plugin : plugins) {
        metadata.push_back(runtime_metadata(plugin, enabled_names.contains(plugin.plugin_name)));
    }
    return metadata;
}

static plugin_deps::runtime_plugin runtime_metadata(const plugin_manager::plugin_t& plugin, bool enabled)
{
    const auto startup = plugin.plugin_json.find("startup");
    const bool can_defer = startup != plugin.plugin_json.end() && startup->is_object() && startup->contains("blocking") && startup->at("blocking") == false;
    return { plugin.plugin_name, read_plugin_version(plugin), read_dependency_field(plugin, "requires"), read_dependency_field(plugin, "dependencies"), enabled, can_defer };
}

std::set<std::string> plugin_manager::deferred_frontends(const std::vector<plugin_t>& plugins)
{
    std::set<std::string> deferred;
    for (const auto index : plugin_deps::deferred_frontends(runtime_plugins(plugins))) deferred.insert(plugins.at(index).plugin_name);
    return deferred;
}

/**
 * @brief The plugin's declared version, or an empty string when it is missing or not a string.
 */
static std::string read_plugin_version(const plugin_manager::plugin_t& plugin)
{
    const auto version = plugin.plugin_json.find("version");
    return version != plugin.plugin_json.end() && version->is_string() ? version->get<std::string>() : std::string();
}

/**
 * @brief Sort a plugin list in place so dependencies come before their dependents.
 *
 * Reads the optional "dependencies" array each v2 plugin declares ("name" or "name@<range>").
 * Without the field this is a no-op and the scan order is kept as is. Cycles, unknown
 * dependency names and unsatisfied version ranges are warned about once and never
 * prevent a plugin from loading.
 */
void plugin_manager::sort_by_dependencies(std::vector<plugin_t>& plugins)
{
    const auto order = dependency_order(runtime_plugins(plugins));
    std::vector<plugin_t> sorted;
    sorted.reserve(plugins.size());
    for (const auto index : order) sorted.push_back(std::move(plugins[index]));
    plugins = std::move(sorted);
}

std::vector<size_t> plugin_manager::dependency_order(const std::vector<plugin_deps::runtime_plugin>& metadata)
{
    bool hasDependencies = false;
    std::vector<std::pair<std::string, std::vector<std::string>>> dependencyGraph;
    dependencyGraph.reserve(metadata.size());

    for (const auto& plugin : metadata) {
        auto dependencies = plugin.required;
        dependencies.insert(dependencies.end(), plugin.optional.begin(), plugin.optional.end());

        hasDependencies = hasDependencies || !dependencies.empty();
        dependencyGraph.emplace_back(plugin.name, std::move(dependencies));
    }

    if (!hasDependencies) {
        std::vector<size_t> order(metadata.size());
        for (size_t index = 0; index < order.size(); ++index) order[index] = index;
        return order;
    }

    /** The plugin list is rebuilt on every scan, so warn once per distinct problem
     *  instead of repeating it every time the list is sorted. */
    const auto warn_once = [this](const std::string& key, const auto&... args)
    {
        if (this->should_log_once(key)) {
            logger.warn(args...);
        }
    };

    const auto indices = plugin_deps::index_by_name(dependencyGraph);

    for (const auto& [pluginName, dependencies] : dependencyGraph) {
        for (const auto& spec : dependencies) {
            const auto atPos = spec.find('@');
            const auto dependencyName = spec.substr(0, atPos);
            const auto range = atPos == std::string::npos ? std::string() : spec.substr(atPos + 1);

            const auto it = indices.find(dependencyName);

            if (it == indices.end()) {
                warn_once(std::format("missing:{}:{}", pluginName, dependencyName), "plugin '{}' depends on '{}', which is not installed", pluginName, dependencyName);
                continue;
            }

            const auto& installedVersion = metadata[it->second].version;

            if (!range.empty() && !semver::satisfies(installedVersion, range)) {
                warn_once(std::format("version:{}:{}", pluginName, spec), "plugin '{}' wants '{}' version {}, but {} is installed", pluginName, dependencyName, range,
                          installedVersion.empty() ? "<unset>" : installedVersion);
            }
        }
    }

    std::vector<std::string> cycle;
    const auto order = plugin_deps::resolve_load_order(dependencyGraph, cycle);

    if (!cycle.empty()) {
        std::string cycleNames;
        for (const auto& name : cycle) {
            cycleNames += (cycleNames.empty() ? "" : ", ") + name;
        }
        warn_once(std::format("cycle:{}", cycleNames), "plugins could not be dependency-ordered because of a cycle: {}", cycleNames);
    }

    return order;
}

bool plugin_manager::should_log_once(const std::string& key)
{
    std::lock_guard<std::mutex> lock(m_warning_mutex);
    return m_logged_dependency_warnings.insert(key).second;
}

std::vector<std::string> plugin_manager::get_unmet_specs(const std::vector<std::string>& specs)
{
    if (specs.empty()) return {};
    return plugin_deps::unmet_specs(get_runtime_snapshot()->runtime, specs);
}

std::shared_ptr<const plugin_manager::runtime_snapshot> plugin_manager::get_runtime_snapshot(std::shared_ptr<const plugin_snapshot> snapshot)
{
    if (!snapshot) snapshot = get_plugin_snapshot();
    std::shared_ptr<const std::unordered_set<std::string>> enabled;
    std::uint64_t revision;
    {
        std::shared_lock lock(m_enabled_cache->mutex);
        enabled = m_enabled_cache->names;
        revision = m_enabled_cache->revision.load(std::memory_order_relaxed);
    }
    std::lock_guard lock(m_plugin_cache_mutex);
    if (m_runtime_cache && m_runtime_cache->metadata == snapshot && m_runtime_cache->enabled_revision == revision) return m_runtime_cache;
    auto result = std::make_shared<runtime_snapshot>();
    result->metadata = std::move(snapshot);
    result->enabled_names = enabled;
    result->enabled_revision = revision;
    result->runtime = result->metadata->runtime;
    for (size_t index = 0; index < result->runtime.size(); ++index) {
        auto& metadata = result->runtime[index];
        metadata.enabled = enabled->contains(metadata.name);
        if (metadata.enabled) result->enabled.entries.push_back(result->metadata->entries[index]);
    }
    std::vector<plugin_deps::runtime_plugin> sorted;
    sorted.reserve(result->runtime.size());
    for (const auto index : result->metadata->load_order) sorted.push_back(result->runtime[index]);
    std::vector<bool> removed(sorted.size(), false);
    for (const auto& removal : plugin_deps::prune_unrunnable(sorted)) {
        removed[removal.index] = true;
        const auto& plugin = sorted[removal.index];
        if (should_log_once(std::format("unrunnable:{}", plugin.name))) {
            std::string missing;
            for (const auto& name : removal.unmet) missing += (missing.empty() ? "" : ", ") + name;
            logger.warn("not loading plugin '{}': it requires {}, which is not enabled or not in the required version range", plugin.name, missing);
        }
    }
    std::vector<plugin_deps::runtime_plugin> runnable;
    for (size_t index = 0; index < sorted.size(); ++index) {
        if (removed[index]) continue;
        const auto& plugin = result->metadata->entries[result->metadata->load_order[index]];
        result->runnable.entries.push_back(plugin);
        runnable.push_back(std::move(sorted[index]));
        if (!enabled->contains(plugin->plugin_name)) continue;
        // Invalid backend settings used to fail get_enabled_backends(), but must
        // not make unrelated metadata/requirements queries fail.
        try {
            if (!plugin->plugin_json.value("useBackend", true)) continue;
            if (plugin->plugin_json.value("backendType", "") != "lua") {
                logger.warn("skipping backend for '{}': backendType is not 'lua' (got '{}'). Python backends are no longer supported.", plugin->plugin_name,
                            plugin->plugin_json.value("backendType", "<unset>"));
                continue;
            }
            result->backends.entries.push_back(plugin);
        } catch (const std::bad_alloc&) {
            throw;
        } catch (...) {
            result->backend_error = std::current_exception();
        }
    }
    for (const auto index : plugin_deps::deferred_frontends(runnable)) result->deferred.insert(result->runnable[index].plugin_name);
    m_runtime_cache = result;
    return result;
}

std::vector<std::string> plugin_manager::get_unmet_requirements(const std::string& plugin_name, std::shared_ptr<const plugin_snapshot> snapshot)
{
    const auto state = get_runtime_snapshot(std::move(snapshot));
    std::lock_guard lock(state->query_mutex);
    const auto cached = state->unmet_cache.find(plugin_name);
    if (cached != state->unmet_cache.end()) return cached->second;
    const auto found = state->metadata->first_by_name.find(plugin_name);
    if (found == state->metadata->first_by_name.end()) return {};
    const auto& required = state->runtime[found->second].required;
    auto result = required.empty() ? std::vector<std::string>{} : plugin_deps::unmet_specs(state->runtime, required);
    state->unmet_cache.emplace(plugin_name, result);
    return result;
}

std::vector<std::string> plugin_manager::get_enabled_dependents(const std::string& plugin_name, std::shared_ptr<const plugin_snapshot> snapshot)
{
    const auto state = get_runtime_snapshot(std::move(snapshot));
    std::lock_guard lock(state->query_mutex);
    const auto cached = state->dependent_cache.find(plugin_name);
    if (cached != state->dependent_cache.end()) return cached->second;
    std::vector<std::string> dependents;
    for (const auto index : plugin_deps::enabled_dependents(state->runtime, plugin_name)) dependents.push_back(state->metadata->entries.at(index)->plugin_name);
    if (!dependents.empty() || state->metadata->first_by_name.contains(plugin_name)) state->dependent_cache.emplace(plugin_name, dependents);
    return dependents;
}

void plugin_manager::remove_unrunnable(std::vector<plugin_t>& plugins)
{
    const auto removals = plugin_deps::prune_unrunnable(runtime_plugins(plugins, enabled_names_snapshot()));
    if (removals.empty()) return;
    std::vector<bool> removed(plugins.size(), false);
    for (const auto& removal : removals) {
        const auto& plugin = plugins.at(removal.index);
        removed[removal.index] = true;
        if (this->should_log_once(std::format("unrunnable:{}", plugin.plugin_name))) {
            std::string unmetNames;
            for (const auto& name : removal.unmet) unmetNames += (unmetNames.empty() ? "" : ", ") + name;
            logger.warn("not loading plugin '{}': it requires {}, which is not enabled or not in the required version range", plugin.plugin_name, unmetNames);
        }
    }
    size_t kept = 0;
    for (size_t index = 0; index < plugins.size(); ++index) {
        if (removed[index]) continue;
        if (kept != index) plugins[kept] = std::move(plugins[index]);
        ++kept;
    }
    plugins.resize(kept);
}

/**
 * @brief Get all the enabled backends from the plugin list.
 *
 * @note This function filters out the plugins that are not enabled or have the useBackend flag set to false.
 * Not all enabled plugins have backends.
 *
 * @note The full plugin list is dependency-sorted before filtering, so backends spawn
 * after the backends they depend on (even when a disabled plugin sits between them).
 */
std::vector<plugin_manager::plugin_t> plugin_manager::get_enabled_backends()
{
    const auto state = get_runtime_snapshot();
    if (state->backend_error) std::rethrow_exception(state->backend_error);
    return copy_plugins(state->backends);
}
