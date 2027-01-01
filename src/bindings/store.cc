#include "head/store.h"
#include "head/store_catalog.h"
#include "head/store_github.h"
#include "head/store_state.h"
#include "head/library_updater.h"
#include "head/plugin_mgr.h"
#include "head/theme_mgr.h"
#include "head/scan.h"
#include "millennium/config.h"
#include "millennium/environment.h"
#include "millennium/filesystem.h"
#include "millennium/logger.h"
#include "millennium/millennium.h"
#include "millennium/plugin_loader.h"
#include "millennium/vfs_access.h"

#include <chrono>
#include <algorithm>
#include <fstream>
#include <map>
#include <mutex>
#include <thread>
#ifdef _WIN32
#include <windows.h>
#endif

namespace head::store
{
using json = nlohmann::json;
namespace
{
void require_kind(const std::string& kind)
{
    if (kind != "theme" && kind != "plugin") throw std::invalid_argument("Invalid store section");
}

bool same_repository(const json& a, const json& b)
{
    const auto key = repository_key(a.value("owner", ""), a.value("repo", ""));
    return !key.empty() && key == repository_key(b.value("owner", ""), b.value("repo", ""));
}

bool matches(const json& item, const json& local)
{
    if (item.value("kind", "") != local.value("kind", "")) return false;
    return same_repository(item, local) || (!item.value("pluginName", "").empty() && item.value("pluginName", "") == local.value("pluginName", "")) ||
           (!local.value("sourceId", "").empty() && item.value("id", "") == local.value("sourceId", ""));
}

json decorate(json item, const json& locals)
{
    item["installed"] = false;
    for (const auto& local : locals)
        if (matches(item, local)) {
            item["installed"] = true;
            item["localName"] = local["localName"];
            item["enabled"] = local.value("enabled", false);
            break;
        }
    return item;
}
} // namespace

struct service::implementation
{
    std::shared_ptr<plugin_manager> plugins;
    std::shared_ptr<library_updater> updater;
    std::shared_ptr<theme_config_store> themes;
    catalog catalogs;
    std::recursive_mutex mutex;
    json sources = json::array();
    std::map<int, json> operations;
    struct update_cache
    {
        json items;
        std::chrono::steady_clock::time_point expires;
    };
    std::map<std::string, update_cache> updates;
    std::uint64_t revision = 0;
    json last_installed;
    std::filesystem::path source_path;
    std::string source_error;
};

service::service(std::shared_ptr<plugin_manager> plugins, std::shared_ptr<library_updater> updater, std::shared_ptr<theme_config_store> themes)
    : m(std::make_unique<implementation>())
{
    m->plugins = std::move(plugins);
    m->updater = std::move(updater);
    m->themes = std::move(themes);
    m->source_path = platform::path_from_utf8(platform::environment::get("MILLENNIUM__CONFIG_PATH")) / "store-sources.json";
    try {
        if (!std::filesystem::exists(m->source_path)) return;
        if (!std::filesystem::is_regular_file(std::filesystem::symlink_status(m->source_path)) || std::filesystem::file_size(m->source_path) > 2 * 1024 * 1024)
            throw std::runtime_error("Invalid store source registry");
        std::ifstream file(m->source_path);
        auto stored = json::parse(file);
        if (!stored.is_array() || stored.size() > 4096) throw std::runtime_error("Invalid store source registry");
        for (const auto& entry : stored) {
            auto source = public_source(entry);
            const auto kind = source.value("kind", "");
            const auto local = source.value("localName", "");
            if ((kind != "theme" && kind != "plugin") || !vfs_access::is_single_name(local)) continue;
            if (!parse_github_repository(source.value("owner", "") + "/" + source.value("repo", ""))) continue;
            m->sources.push_back(std::move(source));
        }
    } catch (const std::exception& error) {
        logger.warn("Store source registry could not be loaded: {}", error.what());
        // Preserve an unreadable registry rather than replacing it with an empty one.
        m->source_error = error.what();
    }
}

service::~service() = default;

void service::save_sources()
{
    std::lock_guard lock(m->mutex);
    if (!m->source_error.empty()) throw std::runtime_error(m->source_error);
    std::filesystem::create_directories(m->source_path.parent_path());
    auto temp = m->source_path;
    temp += ".tmp";
    if (std::filesystem::is_symlink(std::filesystem::symlink_status(temp))) throw std::runtime_error("Unsafe store registry staging path");
    try {
        {
            std::ofstream out(temp, std::ios::binary | std::ios::trunc);
            out << m->sources.dump(2);
            out.close();
            if (!out) throw std::runtime_error("Could not save store sources");
        }
#ifdef _WIN32
        if (!MoveFileExW(temp.c_str(), m->source_path.c_str(), MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH)) throw std::runtime_error("Could not replace store sources");
#else
        std::filesystem::permissions(temp, std::filesystem::perms::owner_read | std::filesystem::perms::owner_write);
        std::filesystem::rename(temp, m->source_path);
#endif
    } catch (...) {
        std::error_code ignored;
        std::filesystem::remove(temp, ignored);
        throw;
    }
}

json service::installed()
{
    json sources;
    {
        std::lock_guard lock(m->mutex);
        sources = m->sources;
    }
    auto snapshot = installed_snapshot(Plugins::FindAllPlugins(m->plugins), Themes::FindAllThemes(), sources, CONFIG.get_string({ "themes", "activeTheme" }, "default"));
    {
        std::lock_guard lock(m->mutex);
        if (snapshot != m->last_installed) {
            m->last_installed = snapshot;
            ++m->revision;
            m->updates.clear();
        }
    }
    return snapshot;
}

json service::status()
{
    auto items = installed();
    auto operations = json::array();
    {
        std::lock_guard lock(m->mutex);
        for (const auto& [id, operation] : m->operations) {
            (void)id;
            operations.push_back(operation);
        }
    }
    json result{
        { "items",      items      },
        { "operations", operations }
    };
    if (!m->source_error.empty()) result["error"] = m->source_error;
    return result;
}

json service::list(const std::string& kind, bool force)
{
    require_kind(kind);
    auto response = m->catalogs.list(kind, force);
    if (!m->source_error.empty()) response["error"] = m->source_error;
    const auto locals = installed();
    for (auto& item : response["items"])
        item = decorate(std::move(item), locals);
    return response;
}

json service::detail(const std::string& kind, const std::string& id, bool force)
{
    require_kind(kind);
    json item;
    if (id.starts_with("github:")) {
        item = resolve_github(id.substr(7), CONFIG.get_bool({ "general", "storeIncludePrereleases" }));
        if (item.value("kind", "") != kind) throw std::runtime_error("Repository type does not match store section");
        // Download metadata is private to the backend.
        for (const auto* key : { "downloadUrl", "digest", "size" })
            item.erase(key);
    } else
        item = m->catalogs.detail(kind, id, force);
    return decorate(std::move(item), installed());
}

json service::install(const std::string& kind, const std::string& id)
{
    require_kind(kind);
    return start(kind, id, {}, false);
}

json service::add_github(const std::string& input)
{
    const auto repo = parse_github_repository(input);
    if (!repo)
        return {
            { "success", false                       },
            { "error",   "Invalid GitHub repository" }
        };
    return start({}, "github:" + repository_key(repo->first, repo->second), repo->first + "/" + repo->second, false);
}

json service::associate(const std::string& kind, const std::string& local_name, const std::string& input)
{
    require_kind(kind);
    if (!vfs_access::is_single_name(local_name)) throw std::invalid_argument("Invalid installed package name");
    const auto locals = installed();
    bool found = false;
    for (const auto& local : locals)
        if (local["kind"] == kind && local["localName"] == local_name) found = true;
    if (!found) throw std::runtime_error("The package is no longer installed");
    auto source = resolve_github(input, CONFIG.get_bool({ "general", "storeIncludePrereleases" }));
    if (source.value("kind", "") != kind) throw std::runtime_error("Repository type does not match the installed package");
    source["localName"] = local_name;
    if (kind == "plugin") source["pluginName"] = local_name;
    source["revision"] = "";
    source.erase("releaseId");
    source.erase("publishedAt");
    source = public_source(source);
    std::lock_guard lock(m->mutex);
    auto previous = m->sources;
    m->sources.erase(std::remove_if(m->sources.begin(), m->sources.end(),
                                    [&](const json& entry)
    {
        return entry["kind"] == kind && entry["localName"] == local_name;
    }),
                     m->sources.end());
    m->sources.push_back(std::move(source));
    try {
        save_sources();
    } catch (...) {
        m->sources = std::move(previous);
        throw;
    }
    m->updates.clear();
    return {
        { "success", true }
    };
}

void service::forget(const std::string& kind, const std::string& local_name)
{
    std::lock_guard lock(m->mutex);
    auto previous = m->sources;
    m->sources.erase(std::remove_if(m->sources.begin(), m->sources.end(),
                                    [&](const json& entry)
    {
        return entry["kind"] == kind && entry["localName"] == local_name;
    }),
                     m->sources.end());
    if (previous != m->sources) {
        try {
            save_sources();
        } catch (...) {
            m->sources = std::move(previous);
            throw;
        }
    }
    m->updates.clear();
}

json service::check_updates(const std::string& kind, bool force)
{
    require_kind(kind);
    const bool prereleases = CONFIG.get_bool({ "general", "storeIncludePrereleases" });
    const auto cache_key = kind + (prereleases ? ":preview" : ":stable");
    const auto locals = installed();
    std::uint64_t revision;
    {
        std::lock_guard lock(m->mutex);
        revision = m->revision;
        if (auto it = m->updates.find(cache_key); !force && it != m->updates.end() && it->second.expires > std::chrono::steady_clock::now()) {
            auto items = json::array();
            for (const auto& item : it->second.items) {
                auto current = decorate(item, locals);
                if (current.value("installed", false)) items.push_back(std::move(current));
            }
            return {
                { "items", items }
            };
        }
    }
    const auto official = m->catalogs.list(kind, force);
    auto items = json::array();
    std::string errors = official.value("error", "");
    json sources;
    {
        std::lock_guard lock(m->mutex);
        sources = m->sources;
    }
    const auto remote = m->updater->check_for_updates(force).value_or(json::object());
    for (const auto* key : { "themes", "plugins", "starPlugins" }) {
        if (!remote.contains(key) || !remote[key].is_object() || !remote[key].contains("error")) continue;
        if (!errors.empty()) errors += "; ";
        errors += std::string(key) + ": " + remote[key]["error"].dump();
    }
    for (const auto& local : locals) {
        if (local["kind"] != kind) continue;
        json official_item;
        for (const auto& candidate : official["items"])
            if (matches(candidate, local)) {
                official_item = candidate;
                break;
            }
        if (!official_item.is_null()) {
            auto item = decorate(official_item, locals);
            item["updateAvailable"] = false;
            for (const auto* key : { "themes", "plugins", "starPlugins" }) {
                if (!remote.contains(key) || !remote[key].is_array()) continue;
                if ((kind == "theme") != (std::string(key) == "themes")) continue;
                for (const auto& update : remote[key]) {
                    if (!update.is_object()) continue;
                    if ((update.value("native", "") == local.value("localName", "") || update.value("pluginDirectory", "") == local.value("localName", "") ||
                         update.value("id", "") == item.value("id", "")) &&
                        update.value("hasUpdate", true))
                        item["updateAvailable"] = true;
                }
            }
            items.push_back(std::move(item));
            continue;
        }
        for (const auto& source : sources) {
            if (source["kind"] != kind || source["localName"] != local["localName"]) continue;
            try {
                auto item = check_github_update(source, prereleases);
                item["updateAvailable"] = item.value("hasUpdate", false);
                item = decorate(std::move(item), locals);
                for (const auto* key : { "downloadUrl", "digest", "size" })
                    item.erase(key);
                items.push_back(std::move(item));
            } catch (const std::exception& error) {
                if (!errors.empty()) errors += "; ";
                errors += local.value("name", "") + ": " + error.what();
            }
        }
    }
    if (errors.empty()) {
        std::lock_guard lock(m->mutex);
        if (revision == m->revision) m->updates[cache_key] = { items, std::chrono::steady_clock::now() + std::chrono::minutes(5) };
    }
    auto result = json{
        { "items", items }
    };
    if (!errors.empty()) result["error"] = errors;
    return result;
}

json service::update(const std::string& id)
{
    for (const auto& local : installed()) {
        if (local.value("sourceId", "") == id || id == "github:" + repository_key(local.value("owner", ""), local.value("repo", ""))) return start(local["kind"], id, {}, true);
    }
    for (const auto* kind : { "theme", "plugin" }) {
        auto response = list(kind, false);
        for (const auto& item : response["items"])
            if (item["id"] == id && item.value("installed", false)) return start(kind, id, {}, true);
    }
    return {
        { "success", false                                },
        { "error",   "The package is no longer installed" }
    };
}

json service::start(const std::string& kind, const std::string& id, const std::string& input, bool updating)
{
    if (id.empty() || id.size() > 512) throw std::invalid_argument("Invalid store item");
    std::lock_guard lock(m->mutex);
    if (!m->source_error.empty()) throw std::runtime_error(m->source_error);
    for (const auto& [op_id, operation] : m->operations) {
        if (!operation.value("isComplete", false) && operation["id"] == id)
            return {
                { "success", true  },
                { "started", true  },
                { "opId",    op_id }
            };
    }
    size_t active = 0;
    for (const auto& [op_id, operation] : m->operations) {
        (void)op_id;
        if (!operation.value("isComplete", false)) ++active;
    }
    if (active >= 16)
        return {
            { "success", false                       },
            { "error",   "Too many store operations" }
        };
    while (m->operations.size() >= 128) {
        auto it = std::find_if(m->operations.begin(), m->operations.end(), [](const auto& entry)
        {
            return entry.second.value("isComplete", false);
        });
        if (it == m->operations.end()) break;
        m->operations.erase(it);
    }
    const int op_id = m->updater->start_operation();
    m->operations[op_id] = {
        { "opId",       op_id                          },
        { "id",         id                             },
        { "kind",       kind.empty() ? "plugin" : kind },
        { "status",     "##strPreparing"               },
        { "progress",   0                              },
        { "isComplete", false                          },
        { "update",     updating                       }
    };
    try {
        std::thread([self = shared_from_this(), op_id, kind, id, input, updating]
        {
            self->run(op_id, kind, id, input, updating);
        }).detach();
    } catch (...) {
        m->operations.erase(op_id);
        throw;
    }
    return {
        { "success", true  },
        { "started", true  },
        { "opId",    op_id }
    };
}

void service::run(int op_id, const std::string& requested_kind, const std::string& id, const std::string& input, bool updating)
{
    m->updater->set_thread_op_id(op_id);
    std::string restore_plugin;
    const auto finish = [&](bool success, const std::string& error)
    {
        {
            std::lock_guard lock(m->mutex);
            auto& op = m->operations.at(op_id);
            op["isComplete"] = true;
            op["success"] = success;
            op["progress"] = success ? 100 : 0;
            op["status"] = success ? "##strDone" : error;
            if (!error.empty()) op["error"] = error;
            m->updates.clear();
        }
        m->updater->dispatch_progress(success ? "##strDone" : error, success ? 100 : 0, true, success);
    };
    try {
        std::lock_guard install_lock(installer_mutex());
        const bool github = id.starts_with("github:");
        json resolved = github ? resolve_github(input.empty() ? id.substr(7) : input, CONFIG.get_bool({ "general", "storeIncludePrereleases" }))
                               : m->catalogs.resolve_install(requested_kind, id);
        const std::string kind = github ? resolved.value("kind", "") : requested_kind;
        require_kind(kind);
        if (!requested_kind.empty() && kind != requested_kind) throw std::runtime_error("Repository type changed");
        resolved["kind"] = kind;
        resolved["id"] = id;
        resolved["official"] = !github;
        {
            std::lock_guard lock(m->mutex);
            m->operations.at(op_id)["kind"] = kind;
        }
        auto locals = installed();
        json local;
        for (const auto& item : locals)
            if (matches(resolved, item)) {
                local = item;
                break;
            }
        if (updating && local.is_null()) throw std::runtime_error("The package is no longer installed");
        if (!updating && !local.is_null()) throw std::runtime_error("The package is already installed");
        if (updating) {
            resolved["localName"] = local["localName"];
            if (kind == "plugin") {
                resolved["pluginName"] = local["localName"];
                if (local.value("enabled", false)) {
                    restore_plugin = local["localName"];
                    g_millennium->get_plugin_loader()->get_backend_manager()->destroy_plugin(restore_plugin);
                }
            }
        }
        const auto report = [&](const std::string& text, double progress, bool complete)
        {
            // The service publishes completion after source persistence and validation.
            if (complete) return;
            {
                std::lock_guard lock(m->mutex);
                auto& op = m->operations.at(op_id);
                op["status"] = text;
                op["progress"] = progress;
            }
            m->updater->dispatch_progress(text, progress, false);
        };
        json result;
        if (kind == "plugin") {
            plugin_installer installer(m->plugins, report);
            if (github)
                result = installer.install_github_plugin(resolved, updating);
            else if (updating) {
                auto plugin_id = resolved.value("initCommitId", "");
                if (plugin_id.empty()) plugin_id = id;
                result = {
                    { "success", installer.update_plugin(plugin_id, local["localName"], resolved.value("commit", "")) },
                    { "pluginName", local["localName"] }
                };
            } else
                result = installer.install_plugin(resolved.at("downloadUrl"), resolved.value("size", size_t{ 0 }));
        } else {
            theme_installer installer(report);
            if (github)
                result = installer.install_github_theme(m->themes, resolved, updating);
            else if (updating)
                result = {
                    { "success", installer.update_theme(m->themes, local["localName"]) },
                    { "native", local["localName"] }
                };
            else
                result = installer.install_theme(m->themes, resolved.at("repo"), resolved.at("owner"));
        }
        if (!result.value("success", false)) throw std::runtime_error(result.value("error", "Installation failed"));
        resolved["localName"] = result.value(kind == "plugin" ? "pluginName" : "native", resolved.value("localName", resolved.value("pluginName", "")));
        if (resolved.value("localName", "").empty()) {
            for (const auto& candidate : installed())
                if (matches(resolved, candidate)) {
                    resolved["localName"] = candidate["localName"];
                    break;
                }
        }
        if (!vfs_access::is_single_name(resolved.value("localName", ""))) throw std::runtime_error("Installed package identity could not be verified");
        for (const auto* key : { "revision", "owner", "repo" })
            if (result.contains(key)) resolved[key] = result[key];
        if (!resolved.contains("revision")) resolved["revision"] = resolved.value("commit", "");
        {
            std::lock_guard lock(m->mutex);
            const auto name = resolved["localName"];
            m->sources.erase(std::remove_if(m->sources.begin(), m->sources.end(),
                                            [&](const json& source)
            {
                return source["kind"] == kind && source["localName"] == name;
            }),
                             m->sources.end());
            m->sources.push_back(public_source(resolved));
            save_sources();
        }
        if (!github && !updating) {
            try {
                m->catalogs.count_download(kind, id);
            } catch (const std::exception& error) {
                logger.warn("Store download count failed: {}", error.what());
            }
        }
        if (!restore_plugin.empty()) {
            g_millennium->get_plugin_loader()->set_plugins_enabled(
                {
                    { restore_plugin, true }
            },
                false);
            restore_plugin.clear();
        }
        m->updater->invalidate_library();
        finish(true, {});
    } catch (const std::exception& error) {
        finish(false, error.what());
    } catch (...) {
        finish(false, "Installation failed");
    }
    if (!restore_plugin.empty()) {
        try {
            g_millennium->get_plugin_loader()->set_plugins_enabled(
                {
                    { restore_plugin, true }
            },
                false);
        } catch (const std::exception& error) {
            logger.warn("Store could not restore plugin {}: {}", restore_plugin, error.what());
        }
    }
}
} // namespace head::store
