#include "head/store_github.h"
#include "millennium/crypto.h"
#include "millennium/encoding.h"
#include "millennium/http.h"
#include "millennium/semver.h"
#include "millennium/star_parser.h"
#include "millennium/target_url.h"
#include "millennium/url_parser.h"
#include "millennium/vfs_access.h"
#include "millennium/zip.h"
#include <algorithm>
#include <array>
#include <chrono>
#include <cctype>
#include <cstdio>
#include <fstream>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string_view>
#include <thread>

namespace head::store
{
std::recursive_mutex& installer_mutex()
{
    static std::recursive_mutex mutex;
    return mutex;
}

namespace
{
constexpr std::size_t kMetadataLimit = 2 * 1024 * 1024;
constexpr std::size_t kDownloadLimit = 256 * 1024 * 1024;

std::string lower(std::string value)
{
    std::transform(value.begin(), value.end(), value.begin(), [](unsigned char c)
    {
        return static_cast<char>(std::tolower(c));
    });
    return value;
}

bool valid_component(std::string_view value, bool owner)
{
    if (value.empty() || value.size() > (owner ? 39u : 100u) || value == "." || value == "..") return false;
    if (owner && (value.front() == '-' || value.back() == '-')) return false;
    for (unsigned char c : value) {
        if (!(std::isalnum(c) && c < 128) && c != '-' && (owner || (c != '_' && c != '.'))) return false;
    }
    return true;
}

std::optional<std::string> github_text(const std::string& url, bool optional = false)
{
    try {
        return Http::Get(url.c_str(), true, 12L, nullptr, kMetadataLimit);
    } catch (const HttpError& error) {
        if (optional && std::string_view(error.what()).find("HTTP 404") != std::string_view::npos) return std::nullopt;
        throw;
    }
}

std::optional<json> github_json(const std::string& url, bool optional = false)
{
    const auto text = github_text(url, optional);
    if (!text) return std::nullopt;
    return json::parse(*text);
}

std::optional<json> plugin_asset(const json& release)
{
    if (!release.is_object() || !release.contains("assets") || !release["assets"].is_array()) return std::nullopt;
    for (const auto* extension : { ".star", ".zip" }) {
        for (const auto& asset : release["assets"]) {
            if (!asset.is_object() || !asset.contains("name") || !asset["name"].is_string()) continue;
            const auto name = lower(asset["name"].get<std::string>());
            if (name.ends_with(extension) && asset.value("state", "uploaded") == "uploaded" && asset.value("size", 0LL) > 0 &&
                asset.value("size", 0LL) <= static_cast<long long>(kDownloadLimit))
                return asset;
        }
    }
    return std::nullopt;
}

bool valid_sha(std::string_view value)
{
    return (value.size() == 40 || value.size() == 64) && std::all_of(value.begin(), value.end(), [](unsigned char c)
    {
        return (c >= '0' && c <= '9') || (c >= 'a' && c <= 'f');
    });
}

void add_readme(json& item, const std::string& api, const std::string& ref)
{
    item["readme"] = "";
    item["readmeBaseUrl"] = "https://raw.githubusercontent.com/" + item.at("owner").get<std::string>() + "/" + item.at("repo").get<std::string>() + "/" + ref + "/";
    try {
        const auto response = github_json(api + "/readme?ref=" + ref, true);
        if (response && response->is_object() && response->value("encoding", "") == "base64" && response->contains("content") && (*response)["content"].is_string()) {
            const auto readme = decode_github_content((*response)["content"].get<std::string>());
            if (readme.size() <= 1024 * 1024) item["readme"] = readme;
            const auto path = response->value("path", std::string{});
            const auto slash = path.find_last_of('/');
            if (slash != std::string::npos && path.find("..") == std::string::npos) item["readmeBaseUrl"] = item["readmeBaseUrl"].get<std::string>() + path.substr(0, slash + 1);
        }
    } catch (const std::exception&) {
        // Repository installation remains possible when its README is unavailable.
    }
}

struct TempDirectory
{
    std::filesystem::path path;
    bool preserve = true;
    ~TempDirectory()
    {
        std::error_code ignored;
        if (!preserve) std::filesystem::remove_all(path, ignored);
    }
};

void download_package(const json& item, const std::filesystem::path& path, installer_progress report)
{
    const auto url = item.at("downloadUrl").get<std::string>();
    const auto owner = item.value("owner", std::string{});
    const auto repo = item.value("repo", std::string{});
    const auto parsed = parse_github_repository(owner + "/" + repo);
    const target_url source(url);
    const bool official_url = item.value("official", false) && source.is_valid() && source.scheme() == "https" && source.host() == "steambrew.app";
    if (!official_url && (!parsed || (!url.starts_with("https://github.com/" + owner + "/" + repo + "/releases/download/") &&
                                      !url.starts_with("https://codeload.github.com/" + owner + "/" + repo + "/zip/"))))
        throw std::runtime_error("Untrusted GitHub package URL");
    const auto expected = item.value("size", 0ULL);
    if (expected > kDownloadLimit) throw std::runtime_error("Package exceeds download size limit");
    Http::DownloadWithProgress({ url, static_cast<std::size_t>(expected) }, path, [&](std::size_t received, std::size_t total)
    {
        if (report) report("##strDownloadingPluginArchive", total ? 5.0 + 40.0 * received / total : 5, false);
    }, nullptr, kDownloadLimit);
    if (std::filesystem::file_size(path) == 0) throw std::runtime_error("Downloaded package is empty");
    const auto digest = item.value("digest", std::string{});
    if (!digest.empty()) {
        if (!digest.starts_with("sha256:") || !valid_sha(digest.substr(7)) || digest.size() != 71 || Crypto::sha256_file(path) != digest.substr(7))
            throw std::runtime_error("GitHub package SHA-256 mismatch");
    }
}

json read_manifest(const std::filesystem::path& path)
{
    if (!std::filesystem::is_regular_file(path) || std::filesystem::file_size(path) > 1024 * 1024) throw std::runtime_error("Package manifest missing or too large");
    std::ifstream stream(path, std::ios::binary);
    auto manifest = json::parse(stream);
    if (!manifest.is_object()) throw std::runtime_error("Invalid package manifest");
    return manifest;
}

void write_json(const std::filesystem::path& path, const json& value)
{
    std::ofstream stream(path, std::ios::binary | std::ios::trunc);
    stream << value.dump(2);
    stream.close();
    if (!stream) throw std::runtime_error("Unable to write package metadata");
}

void replace_package(const std::filesystem::path& source, const std::filesystem::path& target, const std::filesystem::path& backup, bool update, bool& preserve_backup)
{
    const bool exists = std::filesystem::exists(target);
    if (exists && !update) throw std::runtime_error("A package already exists at the installation path");
    if (update && !exists) throw std::runtime_error("The associated installed package no longer exists");
    if (std::filesystem::is_symlink(target)) throw std::runtime_error("Refusing symbolic link installation target");
    if (exists) std::filesystem::rename(target, backup);
    try {
        std::filesystem::rename(source, target);
    } catch (...) {
        if (exists) {
            std::error_code restore_error;
            std::filesystem::rename(backup, target, restore_error);
            if (restore_error) {
                preserve_backup = true;
                throw std::runtime_error("Failed to restore previous package; backup preserved at " + backup.string());
            }
        }
        throw;
    }
}
} // namespace

std::optional<std::pair<std::string, std::string>> parse_github_repository(const std::string& input)
{
    if (input.size() > 2048) return std::nullopt;
    std::string value = input;
    const auto first = value.find_first_not_of(" \t\r\n");
    if (first == std::string::npos) return std::nullopt;
    value = value.substr(first, value.find_last_not_of(" \t\r\n") - first + 1);
    const bool url = value.starts_with("https://github.com/");
    if (url)
        value.erase(0, 19);
    else if (value.find("://") != std::string::npos)
        return std::nullopt;
    const auto slash = value.find('/');
    if (slash == std::string::npos) return std::nullopt;
    const auto owner = value.substr(0, slash);
    auto repo = value.substr(slash + 1);
    const auto end = repo.find_first_of("/?#");
    if (end != std::string::npos) {
        if (!url) return std::nullopt;
        repo.resize(end);
    }
    if (repo.ends_with(".git")) repo.resize(repo.size() - 4);
    if (!valid_component(owner, true) || !valid_component(repo, false)) return std::nullopt;
    return std::pair{ owner, repo };
}

std::optional<json> select_github_release(const json& releases, bool include_prerelease)
{
    if (!releases.is_array()) return std::nullopt;
    std::optional<json> selected;
    for (const auto& release : releases) {
        if (!release.is_object() || release.value("draft", true) || (!include_prerelease && release.value("prerelease", false)) || !plugin_asset(release)) continue;
        if (!selected || release.value("published_at", "") > selected->value("published_at", "")) selected = release;
    }
    return selected;
}

bool github_update_available(const json& installed, const json& candidate)
{
    if (!installed.is_object() || !candidate.is_object() || candidate.value("revision", "").empty() || installed.value("revision", "") == candidate.value("revision", ""))
        return false;
    if (lower(installed.value("owner", "")) != lower(candidate.value("owner", "")) || lower(installed.value("repo", "")) != lower(candidate.value("repo", "")) ||
        installed.value("kind", "") != candidate.value("kind", ""))
        return false;
    if (installed.value("revision", "").empty()) return true;
    if (candidate.value("kind", "") == "plugin") {
        try {
            const auto comparison = semver::cmp(candidate.at("version").get<std::string>(), installed.at("version").get<std::string>());
            if (comparison != 0) return comparison > 0;
        } catch (const std::exception&) {
            // Non-semantic release tags use publication metadata below.
        }
        const auto previous = installed.value("publishedAt", "");
        const auto current = candidate.value("publishedAt", "");
        const auto old_id = installed.value("releaseId", 0ULL);
        const auto new_id = candidate.value("releaseId", 0ULL);
        if (old_id && new_id && new_id < old_id) return false;
        if (!previous.empty() && !current.empty()) return current >= previous;
        return new_id > 0 && new_id >= old_id;
    }
    // A theme tracks the current branch head, including an intentional revert or force push.
    return candidate.value("kind", "") == "theme";
}

bool valid_package_name(const std::string& name, const std::string& kind)
{
    const auto normalized = lower(name);
    if (!vfs_access::is_single_name(name) || normalized.starts_with("__tmp_") || (kind != "plugin" && kind != "theme")) return false;
    if (kind == "plugin" && (normalized == "core" || normalized == "__internal__")) return false;
    const auto base = normalized.substr(0, normalized.find('.'));
    if (base == "con" || base == "prn" || base == "aux" || base == "nul" || base == "clock$" || base == "conin$" || base == "conout$") return false;
    if (base.size() == 4 && (base.starts_with("com") || base.starts_with("lpt")) && base[3] >= '0' && base[3] <= '9') return false;
    return true;
}

std::string decode_github_content(const std::string& encoded)
{
    if (encoded.size() > kMetadataLimit) throw std::runtime_error("GitHub content exceeds size limit");
    constexpr std::string_view alphabet = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    std::string decoded;
    std::uint32_t accumulator = 0;
    unsigned bits = 0;
    std::size_t symbols = 0;
    unsigned padding = 0;
    for (unsigned char byte : encoded) {
        if (byte == ' ' || byte == '\t' || byte == '\r' || byte == '\n') continue;
        if (byte == '=') {
            if (++padding > 2) throw std::runtime_error("Invalid GitHub base64 padding");
            continue;
        }
        const auto value = alphabet.find(static_cast<char>(byte));
        if (padding || value == std::string_view::npos) throw std::runtime_error("Invalid GitHub base64 content");
        accumulator = (accumulator << 6) | static_cast<std::uint32_t>(value);
        bits += 6;
        ++symbols;
        if (bits >= 8) {
            bits -= 8;
            decoded.push_back(static_cast<char>((accumulator >> bits) & 255));
            if (decoded.size() > 1024 * 1024) throw std::runtime_error("Decoded GitHub content exceeds size limit");
        }
    }
    if (symbols % 4 == 1 || (padding && (symbols + padding) % 4 != 0) || (bits && (accumulator & ((1u << bits) - 1)) != 0))
        throw std::runtime_error("Invalid GitHub base64 length");
    return decoded;
}

json resolve_github(const std::string& input, bool include_prerelease)
{
    const auto parsed = parse_github_repository(input);
    if (!parsed) throw std::runtime_error("Invalid GitHub repository; use owner/repo or an HTTPS github.com URL");
    const auto api = "https://api.github.com/repos/" + parsed->first + "/" + parsed->second;
    const auto repository = *github_json(api);
    if (!repository.is_object() || repository.value("private", true)) throw std::runtime_error("A public GitHub repository is required");
    const auto owner = repository.at("owner").at("login").get<std::string>();
    const auto repo = repository.at("name").get<std::string>();
    if (!parse_github_repository(owner + "/" + repo)) throw std::runtime_error("Invalid canonical GitHub repository");
    const auto canonical_api = "https://api.github.com/repos/" + owner + "/" + repo;
    const auto commit = github_json(canonical_api + "/commits?per_page=1");
    if (!commit || !commit->is_array() || commit->empty()) throw std::runtime_error("Repository has no commits");
    const auto sha = commit->at(0).at("sha").get<std::string>();
    if (!valid_sha(sha)) throw std::runtime_error("Invalid GitHub commit identifier");
    json item = {
        { "id", "github:" + lower(owner + "/" + repo) },
        { "name", repo },
        { "author", owner },
        { "description", repository.value("description", json()).is_string() ? repository.at("description").get<std::string>() : "" },
        { "downloads", 0 },
        { "tags", json::array() },
        { "image", "" },
        { "owner", owner },
        { "repo", repo },
        { "pluginName", "" },
        { "official", false },
        { "webUrl", "https://github.com/" + owner + "/" + repo },
        { "githubUrl", "https://github.com/" + owner + "/" + repo },
        { "size", 0 },
        { "digest", "" }
    };
    const auto skin = github_json(canonical_api + "/contents/skin.json?ref=" + sha, true);
    if (skin) {
        if (!skin->is_object() || skin->value("type", "") != "file" || skin->value("encoding", "") != "base64") throw std::runtime_error("Theme must contain a regular skin.json");
        const auto manifest = json::parse(decode_github_content(skin->at("content").get<std::string>()));
        if (!manifest.is_object()) throw std::runtime_error("Invalid skin.json");
        item["kind"] = "theme";
        item["name"] = manifest.value("name", repo);
        item["revision"] = sha;
        item["publishedAt"] = commit->at(0).at("commit").at("committer").value("date", "");
        item["downloadUrl"] = "https://codeload.github.com/" + owner + "/" + repo + "/zip/" + sha;
    } else {
        const auto release = select_github_release(*github_json(canonical_api + "/releases?per_page=100"), include_prerelease);
        if (!release) throw std::runtime_error("No eligible release containing a .zip or .star plugin package, and no skin.json theme found");
        const auto asset = *plugin_asset(*release);
        item["kind"] = "plugin";
        item["revision"] = "release:" + std::to_string(release->at("id").get<unsigned long long>()) + ":" + std::to_string(asset.at("id").get<unsigned long long>());
        item["releaseId"] = release->at("id");
        item["version"] = release->value("tag_name", "");
        item["publishedAt"] = release->value("published_at", "");
        item["downloadUrl"] = asset.at("browser_download_url");
        item["size"] = asset.at("size");
        item["digest"] = asset.value("digest", json()).is_string() ? asset.at("digest").get<std::string>() : "";
        item["downloads"] = asset.value("download_count", 0);
    }
    item["updatedAt"] = item["publishedAt"];
    add_readme(item, canonical_api, sha);
    return item;
}

json check_github_update(const json& source, bool include_prerelease)
{
    auto candidate = resolve_github(source.at("owner").get<std::string>() + "/" + source.at("repo").get<std::string>(), include_prerelease);
    candidate["hasUpdate"] = github_update_available(source, candidate);
    return candidate;
}

json official_plugin_update_source(const std::string& id, const std::string& name, const std::string& commit, bool star)
{
    if (id.empty() || id.size() > 2048 || !valid_package_name(name, "plugin")) throw std::runtime_error("Invalid official plugin identity");
    const auto url =
        "https://steambrew.app/api/v1/plugins/download?id=" + utils::url::encode_query_value(id) + "&n=" + utils::url::encode_query_value(name + (star ? ".star" : ".zip"));
    return {
        { "official",      true                  },
        { "kind",          "plugin"              },
        { "localName",     name                  },
        { "pluginName",    name                  },
        { "officialId",    id                    },
        { "revision",      commit                },
        { "preserveLocal", true                  },
        { "format",        star ? "star" : "zip" },
        { "downloadUrl",   url                   }
    };
}

void prepare_package_update(const std::filesystem::path& installed, const std::filesystem::path& incoming, const std::filesystem::path& merged)
{
    const auto staging = std::filesystem::weakly_canonical(merged);
    for (const auto& source : { installed, incoming }) {
        const auto relative = staging.lexically_relative(std::filesystem::canonical(source));
        if (relative.empty() || (!relative.is_absolute() && *relative.begin() != "..")) throw std::runtime_error("Update staging overlaps a source directory");
    }
    if (!std::filesystem::create_directory(merged)) throw std::runtime_error("Update staging directory already exists");
    const Util::ZipLimits limits;
    std::uint64_t total = 0;
    std::uint32_t entries = 0;
    const auto copy_tree = [&](const std::filesystem::path& source)
    {
        const auto root_status = std::filesystem::symlink_status(source);
        if (!std::filesystem::is_directory(root_status)) throw std::runtime_error("Update source is not a regular directory");
        for (const auto& entry : std::filesystem::recursive_directory_iterator(source)) {
            if (++entries > limits.max_entries) throw std::runtime_error("Update exceeds entry count limit");
            const auto status = entry.symlink_status();
            if (!std::filesystem::is_directory(status) && !std::filesystem::is_regular_file(status))
                throw std::runtime_error("Update source contains a symbolic link or special file");
            const auto destination = merged / entry.path().lexically_relative(source);
            const auto existing = std::filesystem::symlink_status(destination);
            if (std::filesystem::exists(existing) && ((!std::filesystem::is_directory(existing) && !std::filesystem::is_regular_file(existing)) ||
                                                      std::filesystem::is_directory(existing) != std::filesystem::is_directory(status)))
                throw std::runtime_error("Update changes a file into a directory or a directory into a file");
            if (std::filesystem::is_directory(status)) {
                std::filesystem::create_directory(destination);
                continue;
            }
            const auto expected = entry.file_size();
            if (expected > limits.max_file_bytes || expected > limits.max_total_bytes - total) throw std::runtime_error("Update exceeds file size limit");
            if (std::filesystem::exists(existing)) std::filesystem::permissions(destination, std::filesystem::perms::owner_write, std::filesystem::perm_options::add);
            std::ifstream input(entry.path(), std::ios::binary);
            std::ofstream output(destination, std::ios::binary | std::ios::trunc);
            if (!input || !output) throw std::runtime_error("Unable to copy update staging file");
            std::array<char, 64 * 1024> buffer{};
            std::uint64_t copied = 0;
            while (input) {
                input.read(buffer.data(), buffer.size());
                const auto count = static_cast<std::uint64_t>(input.gcount());
                if (count > expected - copied) throw std::runtime_error("Update source file grew during staging");
                copied += count;
                output.write(buffer.data(), static_cast<std::streamsize>(count));
                if (!output) throw std::runtime_error("Unable to write update staging file");
            }
            output.close();
            if (!input.eof() || !output || copied != expected) throw std::runtime_error("Incomplete update staging file");
            total += copied;
            std::filesystem::permissions(destination, status.permissions() & std::filesystem::perms::mask &
                                                          (std::filesystem::perms::owner_all | std::filesystem::perms::group_all | std::filesystem::perms::others_all));
        }
    };
    copy_tree(installed);
    copy_tree(incoming);
}

json install_github_package(const json& resolved, const std::filesystem::path& root, installer_progress report, bool update)
{
    std::lock_guard lock(installer_mutex());
    try {
        const auto owner = resolved.value("owner", std::string{});
        const auto repo = resolved.value("repo", std::string{});
        const auto kind = resolved.at("kind").get<std::string>();
        if ((!resolved.value("official", false) && !parse_github_repository(owner + "/" + repo)) || (kind != "theme" && kind != "plugin"))
            throw std::runtime_error("Invalid package source");
        if (update && kind == "theme" && !valid_sha(resolved.value("revision", std::string{}))) throw std::runtime_error("Theme update has no valid commit identifier");
        std::filesystem::create_directories(root);
        if (std::filesystem::is_symlink(root)) throw std::runtime_error("Refusing symbolic link package root");
        TempDirectory temp{ root / ("__tmp_" + GenerateUUID()) };
        if (!std::filesystem::create_directory(temp.path)) throw std::runtime_error("Package staging directory already exists");
        temp.preserve = false;
        const auto archive = temp.path / "download";
        download_package(resolved, archive, report);
        if (report) report("##strSettingUpPlugin", 50, false);
        std::ifstream magic(archive, std::ios::binary);
        char signature[2]{};
        magic.read(signature, 2);
        magic.close();
        const bool zip = signature[0] == 'P' && signature[1] == 'K';
        const auto format = resolved.value("format", std::string{});
        if ((!format.empty() && format != "zip" && format != "star") || (format == "zip" && !zip) || (format == "star" && zip))
            throw std::runtime_error("Package format changed during update");
        std::filesystem::path package;
        json manifest;
        std::string name;
        if (!zip && kind == "plugin") {
            const auto plugin = parse_star_file(archive);
            if (!plugin) throw std::runtime_error("Invalid .star package");
            manifest = plugin->plugin_json;
            name = manifest.value("name", std::string{});
            package = archive;
        } else {
            const auto unpacked = temp.path / "unpacked";
            if (!zip || !Util::ExtractZipArchive(archive.string(), unpacked.string(), [&](int current, int total, const char*)
            {
                if (report) report("##strExtractingPluginArchive", 50 + (total ? 35.0 * current / total : 0), false);
            }))
                throw std::runtime_error("Package ZIP failed safety or integrity checks");
            const auto filename = kind == "theme" ? "skin.json" : "plugin.json";
            if (std::filesystem::is_regular_file(unpacked / filename))
                package = unpacked;
            else {
                std::vector<std::filesystem::path> entries;
                for (const auto& entry : std::filesystem::directory_iterator(unpacked))
                    entries.push_back(entry.path());
                if (entries.size() != 1 || !std::filesystem::is_directory(entries.front())) throw std::runtime_error("Package must contain one manifest root");
                package = entries.front();
            }
            manifest = read_manifest(package / filename);
            name = kind == "theme" ? resolved.value("localName", resolved.value("native", repo)) : manifest.value("name", std::string{});
        }
        if (!valid_package_name(name, kind)) throw std::runtime_error("Invalid or reserved package installation name");
        const auto expected_name = resolved.value("localName", resolved.value(kind == "theme" ? "native" : "pluginName", std::string{}));
        if (!expected_name.empty() && expected_name != name) throw std::runtime_error("Package identity changed during update");
        const bool star = !zip;
        const auto target = root / (name + (star ? ".star" : ""));
        if (std::filesystem::exists(root / (name + (star ? "" : ".star")))) throw std::runtime_error("Package conflicts with another installed format");
        if (update && std::filesystem::exists(target) && expected_name.empty()) throw std::runtime_error("Updates require an associated installed package name");
        if (update && zip && resolved.value("official", false) && resolved.value("preserveLocal", false)) {
            const auto merged = temp.path / "merged";
            prepare_package_update(target, package, merged);
            package = merged;
        }
        if (update && zip && kind == "plugin" && resolved.value("official", false)) {
            auto metadata = std::filesystem::exists(package / "metadata.json") ? read_manifest(package / "metadata.json") : json::object();
            metadata["id"] = resolved.at("officialId");
            const auto revision = resolved.value("revision", std::string{});
            if (!revision.empty()) metadata["commit"] = revision;
            write_json(package / "metadata.json", metadata);
        }
        if (kind == "theme") {
            manifest["github"] = {
                { "owner",     owner },
                { "repo_name", repo  }
            };
            write_json(package / "skin.json", manifest);
            write_json(package / "metadata.json", {
                                                      { "owner", owner },
                                                      { "repo", repo },
                                                      { "commit", resolved.value("revision", std::string{}) }
            });
        }
        if (report) report("##strInstallingTheme", 90, false);
        replace_package(package, target, temp.path / "previous", update, temp.preserve);
        if (report) report("##strDone", 100, true);
        return {
            { "success", true },
            { kind == "theme" ? "native" : "pluginName", name },
            { "revision", resolved.value("revision", std::string{}) },
            { "owner", owner },
            { "repo", repo }
        };
    } catch (const std::exception& error) {
        return {
            { "success", false        },
            { "error",   error.what() }
        };
    }
}
json install_official_plugin_package(const std::string& download_url, std::size_t size, const std::filesystem::path& root, installer_progress report)
{
    return install_github_package(
        {
            { "official",    true         },
            { "kind",        "plugin"     },
            { "downloadUrl", download_url },
            { "size",        size         }
    },
        root, std::move(report), false);
}
} // namespace head::store
