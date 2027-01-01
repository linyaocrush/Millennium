#include "head/store_catalog.h"
#include "millennium/http.h"

#include <algorithm>
#include <cctype>
#include <stdexcept>
#include <utility>

namespace head::store
{
namespace
{
constexpr std::size_t kMaxResponse = 8 * 1024 * 1024;
constexpr std::size_t kMaxReadme = 2 * 1024 * 1024;
constexpr auto kCacheLifetime = std::chrono::minutes(5);
const std::string kOrigin = "https://steambrew.app";

void check_kind(const std::string& kind)
{
    if (kind != "theme" && kind != "plugin") throw std::invalid_argument("Invalid store section");
}

std::string text(const json& object, std::initializer_list<const char*> keys, std::size_t limit = 16384)
{
    if (!object.is_object()) return {};
    for (const auto* key : keys) {
        const auto it = object.find(key);
        if (it != object.end() && it->is_string()) {
            const auto value = it->get<std::string>();
            if (value.size() > limit) throw std::runtime_error("Store text exceeds size limit");
            if (!value.empty()) return value;
        }
    }
    return {};
}

const json& object_field(const json& object, const char* key)
{
    static const json empty = json::object();
    if (!object.is_object()) return empty;
    const auto it = object.find(key);
    return it != object.end() && it->is_object() ? *it : empty;
}

void check_error(const json& response)
{
    if (!response.is_object()) return;
    const auto error = response.find("error");
    if ((error != response.end() && !error->is_null() && *error != false && *error != "") || (response.contains("success") && response["success"] == false)) {
        throw std::runtime_error("The store returned an error");
    }
}

bool safe_git_component(const std::string& value)
{
    return !value.empty() && value.size() <= 100 && value != "." && value != ".." &&
           std::all_of(value.begin(), value.end(), [](unsigned char c)
    {
        return std::isalnum(c) || c == '-' || c == '_' || c == '.';
    });
}

bool safe_plugin_name(const std::string& value)
{
    return safe_git_component(value) && value.find("..") == std::string::npos;
}

std::uint64_t positive_number(const json& object, std::initializer_list<const char*> keys)
{
    for (const auto* key : keys) {
        const auto it = object.find(key);
        if (it == object.end()) continue;
        if (it->is_number_unsigned()) return it->get<std::uint64_t>();
        if (it->is_number_integer()) {
            const auto value = it->get<std::int64_t>();
            return value > 0 ? static_cast<std::uint64_t>(value) : 0;
        }
    }
    return 0;
}

json normalize(const std::string& kind, const json& raw, const std::string& supplied_id = {})
{
    if (!raw.is_object()) throw std::runtime_error("Invalid store entry");
    check_error(raw);
    const auto& skin = object_field(raw, "skin_data");
    const auto& plugin = object_field(raw, "pluginJson");
    const auto& statistics = object_field(raw, "data");
    const auto& commit_data = object_field(raw, "commit_data");
    const auto& metadata = kind == "plugin" ? plugin : skin;
    auto id = text(raw, { "id", "_id", "uuid", "themeId", "pluginId" }, 128);
    if (id.empty()) id = text(statistics, { "id" }, 128);
    if (id.empty()) id = supplied_id;
    if (!valid_catalog_id(id) || (!supplied_id.empty() && id != supplied_id)) throw std::runtime_error("Invalid store identifier");
    auto name = text(raw, { "name", "common_name", "title" });
    if (name.empty()) name = text(metadata, { "common_name", "name" });
    if (name.empty()) throw std::runtime_error("Store entry has no name");
    auto author = text(raw, { "author", "developer", "owner" });
    if (author.empty()) author = text(metadata, { "author" });
    if (author.empty()) author = text(object_field(raw, "author"), { "name", "username", "login" });
    auto description = text(raw, { "description", "short_description", "shortDescription" });
    if (description.empty()) description = text(metadata, { "description" });
    const auto& github = metadata.contains("github") ? object_field(metadata, "github") : raw.contains("github") ? object_field(raw, "github") : object_field(statistics, "github");
    auto owner = text(github, { "owner" }, 100);
    auto repo = text(github, { "repo_name", "repo", "name" }, 100);
    if (owner.empty()) owner = text(raw, { "repoOwner", "github_owner", "githubOwner" }, 100);
    if (repo.empty()) repo = text(raw, { "repoName", "github_repo", "githubRepo" }, 100);
    if ((!owner.empty() || !repo.empty()) && (!safe_git_component(owner) || !safe_git_component(repo))) {
        owner.clear();
        repo.clear();
    }
    json tags = json::array();
    const auto& tag_source = raw.contains("tags") ? raw : metadata;
    const auto raw_tags = tag_source.find("tags");
    if (raw_tags != tag_source.end() && raw_tags->is_array()) {
        if (raw_tags->size() > 100) throw std::runtime_error("Too many store tags");
        for (const auto& tag : *raw_tags) {
            const auto label = tag.is_string() ? tag.get<std::string>() : text(tag, { "name", "label" }, 256);
            if (!label.empty() && label.size() <= 256) tags.push_back(label);
        }
    }
    auto plugin_name = text(plugin, { "name" }, 100);
    if (plugin_name.empty() && kind == "plugin") plugin_name = text(raw, { "pluginName", "plugin_name" }, 100);
    if (!plugin_name.empty() && !safe_plugin_name(plugin_name)) throw std::runtime_error("Invalid plugin name in store entry");
    auto image = text(raw, { "header_image", "splash_image", "image", "image_url", "thumbnail", "cover", "cover_image" });
    if (image.empty()) image = text(metadata, { "header_image", "splash_image" });
    auto updated_at = text(raw, { "commitDate", "updatedAt", "updated_at", "date", "created_at" });
    if (updated_at.empty()) updated_at = text(commit_data, { "committedDate" });
    auto downloads = positive_number(raw, { "downloads", "download_count", "downloadCount" });
    if (downloads == 0) downloads = positive_number(statistics, { "download" });
    return {
        { "id", id },
        { "kind", kind },
        { "name", name },
        { "author", author },
        { "description", description },
        { "downloads", downloads },
        { "tags", tags },
        { "image", image },
        { "owner", owner },
        { "repo", repo },
        { "pluginName", plugin_name },
        { "updatedAt", updated_at },
        { "initCommitId", text(raw, { "initCommitId" }, 128) },
        { "official", true },
        { "webUrl", kOrigin + (kind == "theme" ? "/theme?id=" : "/plugin?id=") + id },
        { "githubUrl", owner.empty() ? "" : "https://github.com/" + owner + "/" + repo }
    };
}

json read_json(const catalog::transport& get, const std::string& url)
{
    const auto body = get(url);
    if (body.size() > kMaxResponse) throw std::runtime_error("Store response exceeds size limit");
    return json::parse(body, [](int depth, json::parse_event_t, json&)
    {
        if (depth > 64) throw std::runtime_error("Store response nesting exceeds limit");
        return true;
    });
}

std::string decode_base64(const std::string& value)
{
    constexpr const char* alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    std::string result;
    unsigned int bits = 0;
    int count = 0;
    bool padding = false;
    std::size_t encoded_size = 0;
    std::size_t padding_size = 0;
    for (const unsigned char c : value) {
        if (std::isspace(c)) continue;
        ++encoded_size;
        if (c == '=') {
            padding = true;
            if (++padding_size > 2) throw std::runtime_error("Invalid README encoding");
            continue;
        }
        const auto* at = std::find(alphabet, alphabet + 64, static_cast<char>(c));
        if (padding || at == alphabet + 64) throw std::runtime_error("Invalid README encoding");
        bits = (bits << 6) | static_cast<unsigned int>(at - alphabet);
        count += 6;
        if (count >= 8) {
            count -= 8;
            result.push_back(static_cast<char>((bits >> count) & 255));
            if (result.size() > kMaxReadme) throw std::runtime_error("README exceeds size limit");
        }
    }
    if (encoded_size % 4 != 0 || count != static_cast<int>(padding_size * 2) || (count != 0 && (bits & ((1U << count) - 1)) != 0)) {
        throw std::runtime_error("Invalid README encoding");
    }
    return result;
}
} // namespace

bool valid_catalog_id(const std::string& id)
{
    return !id.empty() && id.size() <= 128 &&
           std::all_of(id.begin(), id.end(), [](unsigned char c)
    {
        return std::isalnum(c) || c == '-' || c == '_';
    });
}

json parse_catalog(const std::string& kind, const json& response)
{
    check_kind(kind);
    check_error(response);
    const json* entries = &response;
    if (response.is_object()) {
        for (const auto* key : { "items", "data", kind == "theme" ? "themes" : "plugins" }) {
            const auto it = response.find(key);
            if (it != response.end()) {
                entries = &*it;
                break;
            }
        }
        if (entries->is_object()) {
            for (const auto* key : { "items", kind == "theme" ? "themes" : "plugins" }) {
                const auto it = entries->find(key);
                if (it != entries->end() && it->is_array()) {
                    entries = &*it;
                    break;
                }
            }
        }
    }
    if (!entries->is_array() || entries->size() > 10000) throw std::runtime_error("Invalid store catalog response");
    json items = json::array();
    for (const auto& entry : *entries)
        items.push_back(normalize(kind, entry));
    return items;
}

json parse_detail(const std::string& kind, const std::string& id, const json& response)
{
    check_kind(kind);
    if (!valid_catalog_id(id)) throw std::invalid_argument("Invalid store identifier");
    check_error(response);
    const auto& body = object_field(response, "data");
    const bool wrapped = !body.empty() && (body.contains("name") || body.contains("pluginJson") || body.contains("skin_data"));
    const auto& entry = wrapped ? body : response;
    auto result = normalize(kind, entry, id);
    result["readme"] = text(entry, { "readme", "read_me", "readme_content", "readmeContent", "README" }, kMaxReadme);
    result["readmeBaseUrl"] = result["owner"].get<std::string>().empty()
                                  ? ""
                                  : "https://raw.githubusercontent.com/" + result["owner"].get<std::string>() + "/" + result["repo"].get<std::string>() + "/HEAD/";
    result["downloadUrl"] = text(entry, { "downloadUrl", "download_url" });
    result["size"] = positive_number(entry, { "fileSize", "size" });
    result["hasValidBuild"] = entry.value("hasValidBuild", false);
    result["commit"] = text(entry, { "commitId", "commit", "sourceCommit", "latestHash" });
    if (result["commit"] == "") result["commit"] = text(object_field(entry, "commit_data"), { "oid" });
    return result;
}

catalog::catalog(transport get) : m_get(std::move(get))
{
    if (!m_get)
        m_get = [](const std::string& url)
        {
            return Http::Get(url.c_str(), true, 8, nullptr, kMaxResponse);
        };
}

json catalog::list(const std::string& kind, bool force)
{
    check_kind(kind);
    std::lock_guard lock(m_mutex);
    const auto key = "list/" + kind;
    const auto cached = m_cache.find(key);
    if (!force && cached != m_cache.end() && std::chrono::steady_clock::now() - cached->second.fetched < kCacheLifetime) {
        return {
            { "items", cached->second.value },
            { "stale", false                }
        };
    }
    try {
        const auto url = kOrigin + (kind == "theme" ? "/api/v2" : "/api/v1/plugins");
        auto items = parse_catalog(kind, read_json(m_get, url));
        m_cache[key] = { items, std::chrono::steady_clock::now() };
        return {
            { "items", items },
            { "stale", false }
        };
    } catch (const std::exception& error) {
        return {
            { "items", cached == m_cache.end() ? json::array() : cached->second.value },
            { "stale", true                                                           },
            { "error", error.what()                                                   }
        };
    }
}

json catalog::detail(const std::string& kind, const std::string& id, bool force)
{
    check_kind(kind);
    if (!valid_catalog_id(id)) throw std::invalid_argument("Invalid store identifier");
    std::lock_guard lock(m_mutex);
    const auto key = kind + "/" + id;
    const auto cached = m_cache.find(key);
    if (!force && cached != m_cache.end() && std::chrono::steady_clock::now() - cached->second.fetched < kCacheLifetime) return cached->second.value;
    const auto url = kOrigin + (kind == "theme" ? "/api/v2/details/" : "/api/v1/plugin/") + id;
    auto result = parse_detail(kind, id, read_json(m_get, url));
    const auto owner = result["owner"].get<std::string>();
    const auto repo = result["repo"].get<std::string>();
    if (result["readme"] == "" && !owner.empty()) {
        try {
            const auto readme = read_json(m_get, "https://api.github.com/repos/" + owner + "/" + repo + "/readme");
            if (readme.value("encoding", "") == "base64") result["readme"] = decode_base64(text(readme, { "content" }, kMaxResponse));
            const auto path = text(readme, { "path" });
            const auto slash = path.rfind('/');
            if (slash != std::string::npos && path.find("..") == std::string::npos && path.find_first_of("?#\\") == std::string::npos) {
                result["readmeBaseUrl"] = result["readmeBaseUrl"].get<std::string>() + path.substr(0, slash + 1);
            }
        } catch (const std::exception& error) {
            result["readmeError"] = error.what();
        }
    }
    if (m_cache.size() >= 34 && cached == m_cache.end()) {
        const auto oldest = std::min_element(m_cache.begin(), m_cache.end(), [](const auto& left, const auto& right)
        {
            return left.second.fetched < right.second.fetched;
        });
        m_cache.erase(oldest);
    }
    m_cache[key] = { result, std::chrono::steady_clock::now() };
    return result;
}

json catalog::resolve_install(const std::string& kind, const std::string& id)
{
    auto result = detail(kind, id, true);
    if (kind == "theme") {
        if (result["owner"] == "" || result["repo"] == "") throw std::runtime_error("Theme has no valid GitHub source");
        return result;
    }
    if (result["hasValidBuild"] != true || result["pluginName"] == "") throw std::runtime_error("Plugin has no valid build");
    auto url = result["downloadUrl"].get<std::string>();
    if (url.starts_with("/api/v1/plugins/download?") || url.starts_with("/api/v1/plugins/download/?")) url = kOrigin + url;
    if ((!url.starts_with(kOrigin + "/api/v1/plugins/download?") && !url.starts_with(kOrigin + "/api/v1/plugins/download/?")) ||
        url.find_first_of("#\\\r\n") != std::string::npos) {
        throw std::runtime_error("Plugin download is outside the official source");
    }
    if (result["size"].get<std::uint64_t>() > 512ULL * 1024 * 1024 || result["size"] == 0) throw std::runtime_error("Invalid plugin download size");
    result["downloadUrl"] = url;
    return result;
}

void catalog::count_download(const std::string& kind, const std::string& id)
{
    check_kind(kind);
    if (!valid_catalog_id(id)) throw std::invalid_argument("Invalid store identifier");
    const auto result = read_json(m_get, kOrigin + "/api/bump/" + kind + "/" + id);
    if (!result.is_object() || result.value("success", false) != true) throw std::runtime_error("Failed to count store download");
}
} // namespace head::store
