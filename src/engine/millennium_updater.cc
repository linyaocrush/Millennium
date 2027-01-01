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

#include "millennium/millennium_updater.h"
#include "millennium/core_ipc.h"
#include "millennium/http.h"
#include "millennium/filesystem.h"
#include "millennium/logger.h"
#include "millennium/encoding.h"
#include "millennium/crypto.h"
#include "millennium/update_release.h"
#include "rust/update_release_rs.h"
#include "millennium/zip.h"
#ifdef _WIN32
#include "millennium/plat_msg.h"
#endif

#include <filesystem>
#include <fstream>
#include <exception>
#include <memory>

#define SHIM_LOADER_PATH "user32.dll"
#define SHIM_LOADER_QUEUED_PATH "user32.queue.dll"

#define MILLENNIUM_UPDATER_TEMP_DIR "millennium-updater-temp-files"
#define MILLENNIUM_UPDATER_LEGACY_SHIM_TEMP_DIR "millennium-updater-legacy-shim-temp"

/**
 * Uncomment to enable dry-run mode (skips actual download/extraction).
 * This is VERY helpful when debugging this shit ass updater
 */

// #define UPDATER_DEBUG_MODE

#ifndef _DEBUG
#ifdef UPDATER_DEBUG_MODE
#error "UPDATER_DEBUG_MODE cannot be set in release mode"
#endif
#endif

#ifdef UPDATER_DEBUG_MODE
#ifndef _DEBUG
#error "UPDATER_DEBUG_MODE can only be enabled in debug builds"
#endif
#define DEBUG_LOG(...) logger.log(__VA_ARGS__)
#else
#define DEBUG_LOG(...) ((void)0)
#endif

millennium_updater::millennium_updater() : m_thread_pool(std::make_shared<thread_pool>(1))
{
}

millennium_updater::~millennium_updater()
{
    shutdown();
}

json millennium_updater::check_for_updates(const std::string& channel_override)
{
    const bool startup = channel_override.empty();
    uint64_t generation;
    {
        std::lock_guard lock(m_state_mutex);
        if (startup && m_generation != 0)
            return json{
                { "superseded", true }
            };
        generation = ++m_generation;
        m_checking = true;
        m_check_error.clear();
        m_snapshot = nullptr;
    }

    std::string channel = channel_override;
    auto finish = [&](json snapshot, std::string error = {}) -> json
    {
        std::lock_guard lock(m_state_mutex);
        if (generation != m_generation)
            return json{
                { "superseded", true }
            };
        m_channel = channel;
        m_snapshot = std::move(snapshot);
        m_check_error = std::move(error);
        m_checking = false;
        return snapshot_locked();
    };
#ifdef DISTRO_NIX
    return finish(nullptr);
#else
    try {
        if (startup) channel = CONFIG.get({ "general", "millenniumUpdateChannel" }, "stable").get<std::string>();
        if (!CONFIG.get({ "general", "checkForMillenniumUpdates" }, true).get<bool>()) return finish(nullptr);
        if (channel != "stable" && channel != "beta") return finish(nullptr, "UPDATE_INVALID_CHANNEL");

        // Only negative results survive restarts. Download metadata always comes from a live release response.
        const auto cache = platform::get_install_path() / ("update-" + channel + ".cache");
        const auto now = std::chrono::system_clock::to_time_t(std::chrono::system_clock::now());
        if (startup) {
            std::ifstream input(cache);
            std::string version;
            std::time_t checked{};
            if (input >> version >> checked && update_release::fresh_negative_check(version, MILLENNIUM_VERSION, checked, now)) return finish(nullptr);
        }

        constexpr size_t per_page = 100;
        for (size_t page = 1; !m_stopping; ++page) {
            {
                std::lock_guard lock(m_state_mutex);
                if (generation != m_generation)
                    return json{
                        { "superseded", true }
                    };
            }
            const auto url = std::format("{}?per_page={}&page={}", GITHUB_API_URL, per_page, page);
            const auto response = Http::Get(url.c_str(), startup, 5, &m_stopping);
            if (response.empty()) return finish(nullptr, "UPDATE_EMPTY_RESPONSE");
            auto decision = update_release::evaluate_page(response, per_page, channel, MILLENNIUM_VERSION);
            const auto action = decision.at("action").get<std::string>();
            if (action == "next") continue;
            if (action == "invalid") return finish(nullptr, "UPDATE_INVALID_RESPONSE");
            json snapshot = action == "empty" ? json(nullptr) : std::move(decision.at("snapshot"));
            const bool available = !snapshot.is_null() && snapshot.at("hasUpdate").get<bool>();
            auto result = finish(std::move(snapshot));
            if (!result.contains("superseded")) {
                std::ofstream output(cache, std::ios::trunc);
                if (!available) output << MILLENNIUM_VERSION << ' ' << now;
            }
            return result;
        }
        return finish(nullptr, "UPDATE_CANCELLED");
    } catch (const HttpError& e) {
        LOG_ERROR("Update check failed: {}", e.what());
        return finish(nullptr, "UPDATE_NETWORK_ERROR");
    } catch (const std::exception& e) {
        LOG_ERROR("Update check failed: {}", e.what());
        return finish(nullptr, "UPDATE_INVALID_RESPONSE");
    }
#endif
}

void millennium_updater::dispatch_progress_to_frontend(std::string status, double progress, bool is_complete, bool success)
{
    std::shared_ptr<ipc_main> ipc;
    {
        std::lock_guard lock(m_state_mutex);
        ipc = m_ipc_main;
    }
    if (!ipc || m_stopping) return;
    static thread_local auto throttle = m_installer_progress_init(0);
    const auto now = std::chrono::steady_clock::now().time_since_epoch();
    if (!m_installer_progress_accept(&throttle, std::chrono::duration_cast<std::chrono::nanoseconds>(now).count(), progress, is_complete)) return;
    if (is_complete) throttle = m_installer_progress_init(0);
    try {
        std::vector<ipc_main::javascript_parameter> params = { status, progress, is_complete, success };
        ipc->evaluate_javascript_expression(ipc->compile_javascript_expression("core", "InstallerMessageEmitter", params));
    } catch (const std::exception& e) {
        logger.warn("Could not deliver update progress: {}", e.what());
    }
}

json millennium_updater::has_any_updates()
{
    std::lock_guard<std::mutex> lock(m_state_mutex);
    return snapshot_locked();
}

json millennium_updater::snapshot_locked() const
{
    json result = m_snapshot.is_null() ? json{ { "hasUpdate", false }, { "newVersion", nullptr }, { "platformRelease", nullptr } } : m_snapshot;
    result["updateInProgress"] = m_has_updated_millennium;
    result["installing"] = m_update_in_progress;
    result["checking"] = m_checking;
    result["channel"] = m_channel;
    if (!m_check_error.empty()) result["error"] = m_check_error;

    return result;
}

void millennium_updater::cleanup()
{
#ifdef _WIN32
    std::filesystem::path steam_path = platform::get_steam_path();

    std::error_code ec;
    std::filesystem::path temp_path = steam_path / MILLENNIUM_UPDATER_TEMP_DIR;

    if (std::filesystem::exists(temp_path, ec)) {
        std::filesystem::remove_all(temp_path, ec);
        if (ec) {
            logger.warn("Failed to clean up temporary directory {}: {}", temp_path.string(), ec.message());
        } else {
            logger.log("Cleaned up temporary directory: {}", temp_path.string());
        }
    }

    try {
        // Find all temp files with uuid in filename
        for (const auto& entry : std::filesystem::directory_iterator(steam_path)) {
            if (!entry.is_regular_file()) {
                continue;
            }

            std::string filename = entry.path().filename().string();
            if (filename.size() > 8 && filename.substr(filename.size() - 4) == ".tmp" && filename.find("uuid") != std::string::npos) {
                logger.log("Removing leftover temporary file: {}", entry.path().string());
                std::filesystem::remove(entry.path(), ec);
                if (ec) {
                    logger.warn("Failed to remove temporary file {}: {}", entry.path().string(), ec.message());
                }
            }
        }
    } catch (const std::filesystem::filesystem_error& fe) {
        logger.warn("Filesystem error during directory iteration: {}", fe.what());
    } catch (const std::exception& e) {
        logger.warn("Exception during directory iteration: {}", e.what());
    }
#endif
}

std::vector<std::pair<std::filesystem::path, std::filesystem::path>> millennium_updater::win32_move_old_millennium_version([[maybe_unused]] std::vector<std::string> lockedFiles)
{
    std::vector<std::pair<std::filesystem::path, std::filesystem::path>> moved_files;
#ifdef _WIN32
    std::filesystem::path steam_path = platform::get_steam_path();

    if (steam_path.empty()) {
        logger.warn("Steam path not found, skipping old Millennium cleanup.");
        return moved_files;
    }

    std::filesystem::path temp_path = steam_path / MILLENNIUM_UPDATER_TEMP_DIR;
    logger.log("Using temporary directory for moving old Millennium files: {}", temp_path.string());

    std::error_code ec;
    std::filesystem::create_directories(temp_path, ec);
    if (ec) {
        logger.warn("Failed to create temporary directory for moving old Millennium files: {}", ec.message());
        return moved_files;
    }

    bool any_files_moved = false;

    for (const auto& filename : lockedFiles) {
        std::filesystem::path source_path = steam_path / filename;

        logger.log("Processing old file: {}", source_path.string());

        if (!std::filesystem::exists(source_path, ec)) {
            if (ec) {
                logger.warn("Error checking existence of {}: {}", source_path.string(), ec.message());
            }
            continue;
        }

        std::string base_filename = source_path.filename().string();
        std::string temp_file_name = std::format("{}.uuid{}.tmp", base_filename, GenerateUUID());

        std::filesystem::path dest_path = temp_path / temp_file_name;
        std::filesystem::path source_wide = source_path.wstring();
        std::filesystem::path dest_wide = dest_path.wstring();

        logger.log("Moving old Millennium file {} to temporary location {}", source_path.string(), dest_path.string());

        if (!MoveFileExW(source_wide.c_str(), dest_wide.c_str(), MOVEFILE_REPLACE_EXISTING)) {
            const DWORD error = GetLastError();
            logger.warn("Failed to move {} to temporary location. Error: {}", source_path.string(), error);
            continue;
        }

        logger.log("Successfully moved old file {} to {} and queued for deletion", source_path.string(), dest_path.string());
        any_files_moved = true;
        moved_files.emplace_back(source_path, dest_path);
    }

    // No files were moved, so delete the temporary directory
    if (!any_files_moved) {
        std::filesystem::remove_all(temp_path, ec);
        if (ec) {
            logger.warn("Failed to clean up empty temporary directory {}: {}", temp_path.string(), ec.message());
        }
    }

    logger.log("Old Millennium version cleanup completed. Files moved: {}", any_files_moved);
#endif
    return moved_files;
}

void millennium_updater::update_impl(const std::string& downloadUrl, const size_t downloadSize, const std::string& checksumUrl)
{
    std::filesystem::path tempFilePath;
#ifdef _WIN32
    std::vector<std::pair<std::filesystem::path, std::filesystem::path>> movedFiles;

    auto restore_moved_files = [&movedFiles]()
    {
        for (auto it = movedFiles.rbegin(); it != movedFiles.rend(); ++it) {
            if (!MoveFileExW(it->second.wstring().c_str(), it->first.wstring().c_str(), MOVEFILE_REPLACE_EXISTING)) {
                const DWORD error = GetLastError();
                logger.warn("Failed to restore {} from {} (error: {})", it->first.string(), it->second.string(), error);
            } else {
                logger.log("Restored locked file {} after failed update", it->first.string());
            }
        }
        movedFiles.clear();
    };
#else
    auto restore_moved_files = []()
    {
    };
#endif

    auto cleanup_temp_file = [&tempFilePath]()
    {
#ifndef UPDATER_DEBUG_MODE
        if (!tempFilePath.empty() && std::filesystem::exists(tempFilePath)) {
            std::error_code ec;
            std::filesystem::remove(tempFilePath, ec);
            if (ec) {
                logger.warn("Failed to clean up temp file: {}", ec.message());
            }
        }
#endif
    };

    auto update_state = [this](bool success)
    {
        std::lock_guard<std::mutex> lock(m_state_mutex);
        m_has_updated_millennium = success;
        m_update_in_progress = false;
    };

    try {
        tempFilePath = std::filesystem::temp_directory_path() / std::format("millennium-{}.zip", GenerateUUID());

#ifdef UPDATER_DEBUG_MODE
        DEBUG_LOG("[DEBUG] === DRY RUN MODE ENABLED ===");
        DEBUG_LOG("[DEBUG] Would download from: {}", downloadUrl);
        DEBUG_LOG("[DEBUG] Would download to: {}", tempFilePath.string());

        for (int i = 0; i <= 10; ++i) {
            const double progress = (i / 10.0) * 100.0;
            const char* msg = i <= 5 ? "Downloading update assets... (DRY RUN)" : "Processing update files (DRY RUN)";
            this->dispatch_progress_to_frontend(msg, progress, false);
            std::this_thread::sleep_for(std::chrono::milliseconds(100));
        }

        DEBUG_LOG("[DEBUG] Dry run completed - no files modified");
#else
        logger.log("Downloading update to: {}", tempFilePath.string());
        Http::DownloadWithProgress({ downloadUrl, downloadSize }, tempFilePath, [this](size_t downloaded, size_t total)
        {
            if (total == 0) return;
            const double progress = (static_cast<double>(downloaded) / total) * 50.0;
            this->dispatch_progress_to_frontend("Downloading update assets...", progress, false);
        }, &m_stopping);

        if (downloadSize > 0) {
            std::error_code size_ec;
            const auto actual_size = std::filesystem::file_size(tempFilePath, size_ec);
            if (size_ec || actual_size != downloadSize) {
                throw std::runtime_error(std::format("Update archive size mismatch: expected {}, got {}", downloadSize, actual_size));
            }
        }

        this->dispatch_progress_to_frontend("Verifying update checksum...", 50.0, false);
        const std::string checksum_response = Http::Get(checksumUrl.c_str(), false, 10, &m_stopping);
        auto expected_checksum = update_release::parse_sha256(checksum_response);
        if (!expected_checksum.has_value()) {
            throw std::runtime_error("Invalid or empty SHA-256 checksum for Millennium update");
        }

        const std::string actual_checksum = Crypto::sha256_file(tempFilePath);
        if (actual_checksum.empty() || actual_checksum != *expected_checksum) {
            throw std::runtime_error(std::format("Millennium update SHA-256 mismatch: expected {}, got {}", *expected_checksum, actual_checksum));
        }
        logger.log("Verified Millennium update SHA-256: {}", actual_checksum);
        if (m_stopping) throw std::runtime_error("Update cancelled before applying files");

#ifdef _WIN32
        auto lockedFiles = Util::GetLockedFiles(tempFilePath.string(), platform::get_steam_path().generic_string());
        movedFiles = win32_move_old_millennium_version(lockedFiles);
#endif
        logger.log("Extracting to {}", platform::get_steam_path().generic_string());
        bool extracted = Util::ExtractZipArchive(tempFilePath.string(), platform::get_steam_path().generic_string(), [this](int current, int total, const char*)
        {
            if (total == 0) return;
            const double progress = 50.0 + (static_cast<double>(current) / total) * 50.0;
            this->dispatch_progress_to_frontend(std::format("Processing file {}/{}", current, total), progress, false);
        });

        if (!extracted) {
            restore_moved_files();
            throw std::runtime_error("Failed to extract update archive. The download may be corrupt, unsafe, or an unsupported format.");
        }

        std::error_code ec;
        if (!std::filesystem::remove(tempFilePath, ec)) {
            logger.warn("Failed to remove temp file: {}", ec.message());
        }
#endif
        logger.log("Update completed successfully.");
        update_state(true);
        this->dispatch_progress_to_frontend("Successfully updated Millennium!", 100.0f, true);

    } catch (const std::exception& e) {
        LOG_ERROR("Update failed: {}", e.what());
        restore_moved_files();
        cleanup_temp_file();
        update_state(false);
        this->dispatch_progress_to_frontend(std::format("Update failed: {}", e.what()), 0.0f, true, false);
        throw;
    } catch (...) {
        LOG_ERROR("Update failed with unknown exception.");
        restore_moved_files();
        cleanup_temp_file();
        update_state(false);
        this->dispatch_progress_to_frontend("Update failed with unknown error", 0.0f, true, false);
        throw;
    }
}

bool millennium_updater::is_pending_restart()
{
    std::lock_guard<std::mutex> lock(m_state_mutex);
    return m_has_updated_millennium;
}

void millennium_updater::update(const std::string& downloadUrl, const size_t downloadSize, bool background)
{
    std::string checksumUrl;
    {
        std::lock_guard<std::mutex> lock(m_state_mutex);

        if (m_stopping) return;
        if (m_update_in_progress) {
            logger.warn("Update already in progress, aborting new update request.");
            return;
        }

        if (m_has_updated_millennium) {
            logger.warn("Update already completed, restart pending. Aborting new update request.");
            return;
        }

        const auto asset = m_snapshot.find("platformRelease");
        if (asset == m_snapshot.end() || asset->is_null() || asset->value("browser_download_url", std::string{}) != downloadUrl) {
            throw std::runtime_error("Refusing update: download URL does not match the latest verified platform asset");
        }

        auto checksum_asset = update_release::find_checksum_asset(m_snapshot.at("newVersion"), *asset);
        if (!checksum_asset.has_value()) {
            throw std::runtime_error("Refusing update: release does not provide a SHA-256 checksum asset");
        }
        checksumUrl = checksum_asset->value("browser_download_url", std::string{});
        if (checksumUrl.empty()) {
            throw std::runtime_error("Refusing update: checksum asset has no download URL");
        }

        m_update_in_progress = true;
    }

    const auto start_update = [this, downloadUrl, downloadSize, checksumUrl]()
    {
        try {
            update_impl(downloadUrl, downloadSize, checksumUrl);
        } catch (const std::exception& e) {
            LOG_ERROR("Background update thread caught exception: {}", e.what());
        } catch (...) {
            LOG_ERROR("Background update thread caught unknown exception");
        }
    };

    if (background) {
        logger.log("Starting Millennium update in background thread...");
        m_thread_pool->enqueue(start_update);
        return;
    }
    start_update();
}

void millennium_updater::shutdown()
{
    m_stopping = true;
    m_thread_pool->shutdown();
}

void millennium_updater::set_ipc_main(std::shared_ptr<ipc_main> ipc_main)
{
    std::lock_guard lock(m_state_mutex);
    this->m_ipc_main = std::move(ipc_main);
}

void millennium_updater::win32_update_legacy_shims()
{
#ifdef _WIN32
    try {
        if (!std::filesystem::exists(platform::get_install_path() / SHIM_LOADER_QUEUED_PATH)) {
            logger.log("No queued shim loader found...");
            return;
        }

        logger.log("Updating shim module from cache...");
        const auto oldShimPath = platform::get_install_path() / SHIM_LOADER_PATH;

        if (std::filesystem::exists(oldShimPath)) {
            const auto tempPath = platform::get_install_path() / MILLENNIUM_UPDATER_LEGACY_SHIM_TEMP_DIR;

            std::error_code ec;
            std::filesystem::create_directories(tempPath, ec);
            if (ec) {
                logger.warn("Failed to create temporary directory: {}", ec.message());
            }

            const auto destPath = tempPath / std::format("{}.uuid{}.tmp", SHIM_LOADER_PATH, GenerateUUID());

            if (!MoveFileExW(oldShimPath.wstring().c_str(), destPath.wstring().c_str(), MOVEFILE_REPLACE_EXISTING)) {
                const DWORD error = GetLastError();
                throw std::runtime_error(std::format("Failed to move old shim to temp location. Error: {}", error));
            }

            logger.log("Moved old shim to temporary location: {}", destPath.string());
        }

        std::filesystem::rename(platform::get_install_path() / SHIM_LOADER_QUEUED_PATH, platform::get_install_path() / SHIM_LOADER_PATH);
        logger.log("Successfully updated {}!", SHIM_LOADER_PATH);

    } catch (std::exception& e) {
        LOG_ERROR("Failed to update {}: {}", SHIM_LOADER_PATH, e.what());
        platform::messagebox::show("Millennium", std::format("Failed to update {}, it's recommended that you reinstall Millennium.", SHIM_LOADER_PATH),
                                   platform::messagebox::error);
    }
#endif
}
