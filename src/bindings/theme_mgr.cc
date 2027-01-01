/*
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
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

#include "head/theme_mgr.h"
#include "head/scan.h"

#include "millennium/logger.h"
#include "millennium/filesystem.h"
#include "millennium/http.h"
#include "head/store_github.h"
#include "millennium/update_release.h"

#include <fstream>

head::theme_installer::theme_installer(installer_progress report) : m_report(std::move(report))
{
    migrate_legacy_themes();
}

std::filesystem::path head::theme_installer::get_themes_folder()
{
    return platform::get_millennium_path() / "themes";
}

nlohmann::json head::theme_installer::create_error_response(const std::string& message)
{
    return nlohmann::json({
        { "success", false   },
        { "message", message }
    });
}

nlohmann::json head::theme_installer::create_successful_response()
{
    return nlohmann::json({
        { "success", true }
    });
}

std::optional<nlohmann::json> head::theme_installer::get_theme_from_github(const std::string& repo, const std::string& owner, [[maybe_unused]] bool asString)
{
    nlohmann::json themes = head::Themes::FindAllThemes();
    for (auto& theme : themes) {
        auto github = theme.value("data", nlohmann::json::object()).value("github", nlohmann::json::object());
        if (github.value("owner", "") == owner && github.value("repo_name", "") == repo) return theme;
    }
    return std::nullopt;
}

bool head::theme_installer::is_theme_installed(const std::string& repo, const std::string& owner)
{
    auto theme = get_theme_from_github(repo, owner);
    if (!theme.has_value()) {
        logger.log("is_theme_installed: {}/{} -> false (not found)", owner, repo);
        return false;
    }

    std::filesystem::path path = get_themes_folder() / platform::path_from_utf8(theme->value("native", std::string()));
    bool installed = std::filesystem::exists(path);
    logger.log("is_theme_installed: {}/{} -> {} (path: {})", owner, repo, installed, platform::path_to_utf8(path));
    return installed;
}

nlohmann::json head::theme_installer::uninstall_theme(std::shared_ptr<theme_config_store> themeConfig, const std::string& repo, const std::string& owner)
{
    std::lock_guard lock(head::store::installer_mutex());
    logger.log("uninstall_theme: {}/{}", owner, repo);

    auto themeOpt = get_theme_from_github(repo, owner);
    if (!themeOpt) return create_error_response("Couldn't locate theme on disk!");

    if (!themeOpt->contains("native")) return create_error_response("Theme does not have a native path!");

    std::filesystem::path path = get_themes_folder() / platform::path_from_utf8(themeOpt->value("native", std::string()));
    if (!std::filesystem::exists(path)) return create_error_response("Theme path does not exist!");

    if (!platform::remove_directory(path)) return create_error_response("Failed to delete theme folder");

    /** trigger config update to regenerate config */
    themeConfig->on_config_change_hdlr();
    return create_successful_response();
}

bool head::theme_installer::write_metadata(const std::filesystem::path& themePath, const std::string& owner, const std::string& repo, const std::string& commit)
{
    nlohmann::json metadata = {
        { "owner",  owner  },
        { "repo",   repo   },
        { "commit", commit }
    };

    std::ofstream out(themePath / "metadata.json");
    if (!out) {
        LOG_ERROR("Failed to open metadata.json for writing in '{}'", platform::path_to_utf8(themePath));
        return false;
    }

    out << metadata.dump(4);
    out.flush();

    if (!out.good()) {
        LOG_ERROR("Failed to write metadata.json in '{}'", platform::path_to_utf8(themePath));
        return false;
    }

    return true;
}

std::optional<nlohmann::json> head::theme_installer::read_metadata(const std::filesystem::path& themePath)
{
    std::filesystem::path metadataPath = themePath / "metadata.json";
    if (!std::filesystem::exists(metadataPath)) return std::nullopt;

    try {
        std::ifstream in(metadataPath);
        nlohmann::json metadata;
        in >> metadata;

        if (metadata.contains("owner") && metadata.contains("repo") && metadata.contains("commit")) {
            return metadata;
        }
    } catch (const std::exception& e) {
        LOG_ERROR("Failed to read metadata.json for theme {}: {}", platform::path_to_utf8(themePath.filename()), e.what());
    }
    return std::nullopt;
}

std::string head::theme_installer::get_commit_hash(const std::filesystem::path& repoPath)
{
    auto metadata = read_metadata(repoPath);
    if (metadata) {
        return metadata->value("commit", "");
    }

    /*
     * migrate legacy git themes by parsing the .git files
     * this only runs once per theme — after migration, metadata.json is used instead.
     */
    std::filesystem::path gitDir = repoPath / ".git";
    if (!std::filesystem::exists(gitDir) || !std::filesystem::is_directory(gitDir)) return "";

    try {
        std::ifstream headFile(gitDir / "HEAD");
        std::string headContent;
        std::getline(headFile, headContent);

        /* strip trailing \r CRLF on windows */
        if (!headContent.empty() && headContent.back() == '\r') {
            headContent.pop_back();
        }

        /* HEAD is either "ref: refs/heads/main" (symbolic) or a raw 40-char hex hash (detached) */
        std::string ref;
        if (headContent.size() > 5 && headContent.substr(0, 5) == "ref: ") {
            ref = headContent.substr(5);
        } else {
            return headContent;
        }

        /* try the loose ref file first: .git/refs/heads/main */
        std::filesystem::path looseRefPath = gitDir / ref;
        if (std::filesystem::exists(looseRefPath)) {
            std::ifstream refFile(looseRefPath);
            std::string commitHash;
            std::getline(refFile, commitHash);
            if (!commitHash.empty() && commitHash.back() == '\r') {
                commitHash.pop_back();
            }
            return commitHash;
        }

        /* loose ref missing, with git gc or git pack-refs */
        std::filesystem::path packedRefsPath = gitDir / "packed-refs";
        if (std::filesystem::exists(packedRefsPath)) {
            std::ifstream packedFile(packedRefsPath);
            std::string line;
            while (std::getline(packedFile, line)) {
                if (line.empty() || line[0] == '#' || line[0] == '^') continue;
                if (!line.empty() && line.back() == '\r') line.pop_back();

                /* fmt -> <40-char hash> <ref path> */
                auto spacePos = line.find(' ');
                if (spacePos != std::string::npos && line.substr(spacePos + 1) == ref) {
                    return line.substr(0, spacePos);
                }
            }
        }
    } catch (const std::exception& e) {
        LOG_ERROR("Failed to read git HEAD for {}: {}", platform::path_to_utf8(repoPath.filename()), e.what());
    }
    return "";
}

void head::theme_installer::migrate_legacy_themes()
{
    try {
        std::filesystem::path themesDir = get_themes_folder();
        if (!std::filesystem::exists(themesDir)) {
            return;
        }

        for (const auto& entry : std::filesystem::directory_iterator(themesDir)) {
            if (!entry.is_directory()) {
                continue;
            }

            std::filesystem::path themePath = entry.path();

            /* skip if already has metadata.json */
            if (std::filesystem::exists(themePath / "metadata.json")) {
                continue;
            }

            /* only migrate if it has .git (was installed via old system) */
            if (!std::filesystem::exists(themePath / ".git")) {
                continue;
            }

            /* read owner/repo from skin.json's github field */
            std::filesystem::path skinPath = themePath / "skin.json";
            if (!std::filesystem::exists(skinPath)) {
                continue;
            }

            try {
                std::ifstream skinFile(skinPath);
                nlohmann::json skinData;
                skinFile >> skinData;

                if (!skinData.contains("github")) continue;

                std::string owner = skinData["github"].value("owner", "");
                std::string repo = skinData["github"].value("repo_name", "");
                if (owner.empty() || repo.empty()) continue;

                std::string commit = get_commit_hash(themePath);
                if (commit.empty()) continue;

                if (!write_metadata(themePath, owner, repo, commit)) {
                    LOG_ERROR("Failed to write metadata during migration of '{}'", platform::path_to_utf8(themePath.filename()));
                    continue;
                }
                logger.log("Migrated legacy theme '{}' ({}/{}) with commit {}", platform::path_to_utf8(themePath.filename()), owner, repo, commit);
            } catch (const std::exception& e) {
                LOG_ERROR("Failed to migrate legacy theme '{}': {}", platform::path_to_utf8(themePath.filename()), e.what());
            }
        }
    } catch (const std::exception& e) {
        LOG_ERROR("Failed to migrate legacy themes: {}", e.what());
    }
}

nlohmann::json head::theme_installer::install_theme(std::shared_ptr<theme_config_store> themeConfig, const std::string& repo, const std::string& owner)
{
    std::lock_guard lock(head::store::installer_mutex());
    try {
        if (!head::store::parse_github_repository(owner + "/" + repo)) throw std::runtime_error("Invalid theme repository");
        const auto response = nlohmann::json::parse(Http::Post("https://steambrew.app/api/v2/update",
                                                               nlohmann::json{
                                                                   { "owner", owner },
                                                                   { "repo",  repo  }
        }
                                                                   .dump(),
                                                               false));
        const auto data = response.at("data");
        const nlohmann::json resolved = {
            { "kind", "theme" },
            { "owner", owner },
            { "repo", repo },
            { "official", true },
            { "downloadUrl", data.at("download") },
            { "revision", data.value("latestHash", "") }
        };
        auto result = head::store::install_github_package(resolved, get_themes_folder(), m_report, false);
        if (result.value("success", false)) themeConfig->on_config_change_hdlr();
        return result;
    } catch (const std::exception& error) {
        return create_error_response(error.what());
    }
}

nlohmann::json head::theme_installer::install_github_theme(std::shared_ptr<theme_config_store> themeConfig, const nlohmann::json& resolved, bool update)
{
    std::lock_guard lock(head::store::installer_mutex());
    if (resolved.value("kind", "") != "theme" || resolved.value("official", false)) return create_error_response("Invalid GitHub theme source");
    auto result = head::store::install_github_package(resolved, get_themes_folder(), m_report, update);
    if (result.value("success", false)) themeConfig->on_config_change_hdlr();
    return result;
}

bool head::theme_installer::update_theme(std::shared_ptr<theme_config_store> themeConfig, const std::string& native)
{
    std::lock_guard lock(head::store::installer_mutex());
    try {
        if (!head::store::valid_package_name(native, "theme")) throw std::runtime_error("Invalid theme installation name");
        const auto metadata = read_metadata(get_themes_folder() / platform::path_from_utf8(native));
        if (!metadata) throw std::runtime_error("Installed theme metadata is missing");
        const auto owner = metadata->value("owner", std::string{});
        const auto repo = metadata->value("repo", std::string{});
        if (!head::store::parse_github_repository(owner + "/" + repo)) throw std::runtime_error("Invalid theme repository");
        const auto response = nlohmann::json::parse(Http::Post("https://steambrew.app/api/v2/update",
                                                               nlohmann::json{
                                                                   { "owner", owner },
                                                                   { "repo",  repo  }
        }
                                                                   .dump(),
                                                               false));
        const auto data = response.at("data");
        const nlohmann::json resolved = {
            { "kind", "theme" },
            { "owner", owner },
            { "repo", repo },
            { "official", true },
            { "localName", native },
            { "preserveLocal", true },
            { "format", "zip" },
            { "downloadUrl", data.at("download") },
            { "revision", data.value("latestHash", "") }
        };
        const auto result = head::store::install_github_package(resolved, get_themes_folder(), m_report, true);
        if (!result.value("success", false)) {
            LOG_ERROR("Failed to update theme '{}': {}", native, result.value("error", "Unknown installer error"));
            return false;
        }
        themeConfig->on_config_change_hdlr();
        logger.log("Theme '{}' updated successfully.", native);
        return true;
    } catch (const std::exception& error) {
        LOG_ERROR("Failed to update theme '{}': {}", native, error.what());
        return false;
    }
}

std::vector<std::pair<nlohmann::json, std::string>> head::theme_installer::query_themes_for_updates()
{
    std::vector<std::pair<nlohmann::json, std::string>> updateQuery;
    nlohmann::json themes = head::Themes::FindAllThemes();

    for (auto& theme : themes) {
        if (!theme["data"].contains("github")) continue;

        std::filesystem::path path = get_themes_folder() / platform::path_from_utf8(theme.value("native", ""));
        if (!std::filesystem::exists(path)) continue;

        bool hasMetadata = std::filesystem::exists(path / "metadata.json");
        bool hasGit = std::filesystem::exists(path / ".git");

        if (hasMetadata || hasGit) {
            updateQuery.push_back({ theme, platform::path_to_utf8(path) });
        }
    }

    return updateQuery;
}

nlohmann::json head::theme_installer::get_request_body(void)
{
    nlohmann::json result;

    try {
        nlohmann::json update_query = query_themes_for_updates();
        if (update_query.empty()) {
            logger.log("No themes to update!");
            return {
                { "update_query", nullptr },
                { "post_body",    nullptr }
            };
        }

        result["post_body"] = update_release::theme_request(update_query);
        result["update_query"] = std::move(update_query);
    } catch (const std::exception& e) {
        logger.log(std::string("Exception in GetRequestBody: ") + e.what());
        result["update_query"] = nullptr;
        result["post_body"] = nullptr;
    }

    return result;
}

nlohmann::json head::theme_installer::process_update(const nlohmann::json& updateQuery, const nlohmann::json& remote)
{
    nlohmann::json updatedThemes = nlohmann::json::array();

    for (auto& candidate : update_release::theme_candidates(updateQuery, remote)) {
        const auto index = candidate.at("index").get<size_t>();
        const std::filesystem::path path = platform::path_from_utf8(updateQuery.at(index).at(1).get<std::string>());
        if (!candidate.contains("commit")) {
            logger.log("[update-check] theme='{}' (repo='{}'): no matching entry in API response, skipping", platform::path_to_utf8(path.filename()),
                       candidate.at("repo").get<std::string>());
            continue;
        }

        const auto local = get_commit_hash(path);
        const auto commit = candidate.at("commit").get<std::string>();
        logger.log("[update-check] theme='{}' local='{}' remote='{}' has_update={}", platform::path_to_utf8(path.filename()), local, commit, local != commit);
        if (local == commit) continue;
        if (candidate.contains("error")) throw std::runtime_error(candidate.at("error").get<std::string>());
        updatedThemes.push_back(std::move(candidate.at("update")));
    }
    return updatedThemes;
}
