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

#include <mz.h>
#include <mz_zip.h>
#include <mz_strm.h>
#include <mz_strm_buf.h>
#include <mz_strm_mem.h>
#include <mz_strm_os.h>
#include <mz_zip_rw.h>

#include "millennium/zip.h"
#include "millennium/logger.h"
#include "rust/zip_path_rs.h"

#include <algorithm>
#include <cctype>
#include <filesystem>
#include <fstream>
#include <functional>
#include <string>
#include <string_view>
#include <unordered_set>
#include <vector>

namespace
{
struct ZipReaderGuard
{
    void* handle{ mz_zip_reader_create() };

    ~ZipReaderGuard()
    {
        if (handle) {
            mz_zip_reader_close(handle);
            mz_zip_reader_delete(&handle);
        }
    }

    ZipReaderGuard() = default;
    ZipReaderGuard(const ZipReaderGuard&) = delete;
    ZipReaderGuard& operator=(const ZipReaderGuard&) = delete;
};

bool normalize_entry_path(std::string_view filename, std::filesystem::path& relative)
{
    uint8_t* normalized = nullptr;
    size_t normalized_len = 0;
    uint8_t valid = 0;
    char err_buf[64] = {};
    const int32_t status = m_zip_normalize_entry_path(filename.data(), filename.size(), &normalized, &normalized_len, &valid, err_buf, sizeof(err_buf));
    if (status != 0 || valid == 0 || normalized == nullptr) {
        m_zip_path_free(normalized, normalized_len);
        return false;
    }

    relative = std::filesystem::u8path(std::string(reinterpret_cast<const char*>(normalized), normalized_len));
    m_zip_path_free(normalized, normalized_len);
    if (relative.empty() || relative.is_absolute() || relative.has_root_path()) return false;
    for (const auto& part : relative) {
        if (part == "..") return false;
        const auto native = part.u8string();
        std::string name(reinterpret_cast<const char*>(native.data()), native.size());
        std::transform(name.begin(), name.end(), name.begin(), [](unsigned char c)
        {
            return static_cast<char>(std::tolower(c));
        });
        name.resize(name.find('.') == std::string::npos ? name.size() : name.find('.'));
        if (name == "con" || name == "prn" || name == "aux" || name == "nul" || name == "clock$" || name == "conin$" || name == "conout$") return false;
        if (name.size() == 4 && (name.starts_with("com") || name.starts_with("lpt")) && name[3] >= '0' && name[3] <= '9') return false;
    }
    return true;
}

bool path_is_within(const std::filesystem::path& base, const std::filesystem::path& candidate)
{
    auto base_it = base.begin();
    auto candidate_it = candidate.begin();
    for (; base_it != base.end(); ++base_it, ++candidate_it) {
        if (candidate_it == candidate.end() || *base_it != *candidate_it) return false;
    }
    return true;
}

bool read_entry_path(void* zip_reader, mz_zip_file*& info, std::filesystem::path& relative)
{
    if (mz_zip_reader_entry_get_info(zip_reader, &info) != MZ_OK || info == nullptr || info->filename == nullptr) return false;
    return normalize_entry_path(info->filename, relative);
}

struct ExtractStream
{
    std::ofstream output;
    std::uint64_t expected;
    std::uint64_t written = 0;
};

int32_t write_extracted(void* opaque, const void* data, int32_t size) noexcept
{
    try {
        auto& stream = *static_cast<ExtractStream*>(opaque);
        if (size < 0) return MZ_PARAM_ERROR;
        const auto bytes = static_cast<std::uint64_t>(size);
        if (bytes > stream.expected || stream.written > stream.expected - bytes) return MZ_WRITE_ERROR;
        stream.output.write(static_cast<const char*>(data), size);
        if (!stream.output) return MZ_WRITE_ERROR;
        stream.written += bytes;
        return size;
    } catch (...) {
        return MZ_WRITE_ERROR;
    }
}

int32_t extract_bounded(void* reader, const std::filesystem::path& path, const mz_zip_file& info)
{
    ExtractStream stream{ std::ofstream(path, std::ios::binary | std::ios::trunc), static_cast<std::uint64_t>(info.uncompressed_size) };
    if (!stream.output) return MZ_OPEN_ERROR;
    const auto result = mz_zip_reader_entry_save(reader, &stream, write_extracted);
    stream.output.close();
    if (result != MZ_OK) return result;
    if (!stream.output || stream.written != stream.expected) return MZ_DATA_ERROR;
    if ((info.version_madeby >> 8) == 3) {
        // Keep ordinary permissions and executable bits, never setuid/setgid/sticky bits.
        const auto mode = static_cast<std::filesystem::perms>((info.external_fa >> 16) & 0777u);
        std::error_code error;
        std::filesystem::permissions(path, mode, std::filesystem::perm_options::replace, error);
        if (error) return MZ_WRITE_ERROR;
    }
    return MZ_OK;
}
} // namespace

bool Util::ExtractZipArchive(const std::string& zip_path, const std::string& dest_dir, ProgressCallback progress_cb, const ZipLimits& limits)
{
    try {
        ZipReaderGuard reader;
        if (!reader.handle) return false;

        int32_t err = mz_zip_reader_open_file(reader.handle, zip_path.c_str());
        if (err != MZ_OK) {
            logger.log("Failed to open zip file: {} (error: {})", zip_path, err);
            return false;
        }

        /** Validate every entry before creating or overwriting any files. */
        int32_t file_count = 0;
        std::uint64_t total_bytes = 0;
        std::unordered_set<std::string> entry_paths;
        mz_zip_file* file_info = nullptr;
        std::filesystem::path relative;
        err = mz_zip_reader_goto_first_entry(reader.handle);
        while (err == MZ_OK) {
            if (!read_entry_path(reader.handle, file_info, relative)) {
                logger.warn("Refusing archive '{}' with invalid or unsafe entry path", zip_path);
                return false;
            }
            const auto mode = (file_info->external_fa >> 16) & 0170000u;
            const bool unix_special = (file_info->version_madeby >> 8) == 3 && mode != 0 && mode != 0100000u && mode != 0040000u;
            if (mz_zip_attrib_is_symlink(file_info->external_fa, file_info->version_madeby) == MZ_OK || unix_special || (file_info->flag & 1) != 0 ||
                file_info->uncompressed_size < 0 || file_info->compressed_size < 0) {
                logger.warn("Refusing archive '{}' with symbolic links, special files, encryption or invalid sizes", zip_path);
                return false;
            }
            const auto bytes = static_cast<std::uint64_t>(file_info->uncompressed_size);
            const auto compressed = static_cast<std::uint64_t>(file_info->compressed_size);
            if (bytes > limits.max_file_bytes || bytes > limits.max_total_bytes || total_bytes > limits.max_total_bytes - bytes ||
                static_cast<std::uint32_t>(file_count) >= limits.max_entries ||
                (bytes > 1024 * 1024 && bytes / std::max<std::uint64_t>(compressed, 1) > limits.max_compression_ratio)) {
                logger.warn("Refusing archive '{}' exceeding ZIP extraction limits", zip_path);
                return false;
            }
            auto key = relative.generic_string();
            std::transform(key.begin(), key.end(), key.begin(), [](unsigned char c)
            {
                return static_cast<char>(std::tolower(c));
            });
            if (!entry_paths.insert(key).second) {
                logger.warn("Refusing archive '{}' with duplicate or case-colliding paths", zip_path);
                return false;
            }
            total_bytes += bytes;
            file_count++;
            err = mz_zip_reader_goto_next_entry(reader.handle);
        }
        if (err != MZ_END_OF_LIST || file_count == 0) {
            logger.warn("Failed to enumerate zip file: {} (error: {})", zip_path, err);
            return false;
        }

        std::error_code ec;
        std::filesystem::create_directories(dest_dir, ec);
        if (ec) {
            logger.warn("Failed to create extraction directory {}: {}", dest_dir, ec.message());
            return false;
        }
        const auto canonical_dest = std::filesystem::weakly_canonical(std::filesystem::absolute(dest_dir, ec), ec);
        if (ec) {
            logger.warn("Failed to resolve extraction directory {}: {}", dest_dir, ec.message());
            return false;
        }

        /** Pre-allocate containers for better performance */
        std::unordered_set<std::string> created_dirs;
        created_dirs.reserve(static_cast<size_t>(file_count) / 4 + 1);

        int32_t file_index = 0;
        int32_t failed_count = 0;
        err = mz_zip_reader_goto_first_entry(reader.handle);
        while (err == MZ_OK) {
            if (!read_entry_path(reader.handle, file_info, relative)) {
                logger.warn("Refusing archive '{}' with invalid or unsafe entry path", zip_path);
                return false;
            }

            const std::string_view filename(file_info->filename);
            const bool is_directory = filename.back() == '/' || filename.back() == '\\';
            const auto output_path = canonical_dest / relative;
            if (!path_is_within(canonical_dest, output_path)) {
                logger.warn("Refusing archive entry outside destination: {}", filename);
                return false;
            }
            if (std::filesystem::is_symlink(output_path, ec)) {
                logger.warn("Refusing to overwrite symbolic link: {}", filename);
                return false;
            }
            ec.clear();

            if (mz_zip_attrib_is_symlink(file_info->external_fa, file_info->version_madeby) == MZ_OK) {
                logger.warn("Skipping symlink in archive: {}", filename);
            } else if (is_directory) {
                const std::string directory = output_path.string();
                if (created_dirs.insert(directory).second) {
                    std::filesystem::create_directories(output_path, ec);
                    if (ec) {
                        logger.warn("Failed to create directory {}: {}", directory, ec.message());
                        failed_count++;
                    }
                }
            } else {
                const auto parent_path = output_path.parent_path();
                const std::string parent_string = parent_path.string();
                if (created_dirs.insert(parent_string).second) {
                    std::filesystem::create_directories(parent_path, ec);
                    if (ec) {
                        logger.warn("Failed to create directory {}: {}", parent_string, ec.message());
                        failed_count++;
                        err = mz_zip_reader_goto_next_entry(reader.handle);
                        continue;
                    }
                }

                const auto canonical_parent = std::filesystem::weakly_canonical(parent_path, ec);
                if (ec || !path_is_within(canonical_dest, canonical_parent)) {
                    logger.warn("Refusing archive entry escaping destination through parent path: {}", filename);
                    return false;
                }

                const auto out_path = canonical_parent / relative.filename();
                const int32_t extract_err = extract_bounded(reader.handle, out_path, *file_info);
                if (extract_err != MZ_OK) {
                    logger.warn("Failed to extract file: {} (error code: {})", out_path.string(), extract_err);
                    failed_count++;
                }
            }

            file_index++;
            if (progress_cb) progress_cb(file_index, file_count, file_info->filename);

            err = mz_zip_reader_goto_next_entry(reader.handle);
        }

        if (err != MZ_END_OF_LIST) {
            logger.warn("Extraction of '{}' stopped unexpectedly (error code: {})", zip_path, err);
            return false;
        }
        if (failed_count > 0) {
            logger.warn("Extraction completed with {} failed files", failed_count);
            return false;
        }
        return true;
    } catch (const std::exception& e) {
        logger.warn("Failed to extract zip file '{}': {}", zip_path, e.what());
        return false;
    }
}

std::vector<std::string> Util::GetLockedFiles(const std::string& zip_path, const std::string& dest_dir)
{
    std::vector<std::string> locked_files;

    try {
        ZipReaderGuard reader;
        if (!reader.handle) return locked_files;

        const int32_t err = mz_zip_reader_open_file(reader.handle, zip_path.c_str());
        if (err != MZ_OK) {
            logger.log("Failed to open zip file: {} (error: {})", zip_path, err);
            return locked_files;
        }

        mz_zip_file* file_info = nullptr;
        std::filesystem::path relative;
        int32_t next_err = mz_zip_reader_goto_first_entry(reader.handle);
        while (next_err == MZ_OK) {
            if (read_entry_path(reader.handle, file_info, relative) && mz_zip_attrib_is_symlink(file_info->external_fa, file_info->version_madeby) != MZ_OK) {
                const std::string_view filename(file_info->filename);
                const bool is_directory = filename.back() == '/' || filename.back() == '\\';
                if (!is_directory) {
                    const auto out_path = std::filesystem::path(dest_dir) / relative;

                    /** Check if file exists at destination */
                    if (std::filesystem::exists(out_path)) {
                        /** Try to open the file with exclusive write access */
                        std::ofstream file(out_path, std::ios::binary | std::ios::in | std::ios::out);
                        if (!file.is_open()) {
                            locked_files.push_back(out_path.string());
                        }
                    }
                }
            } else {
                logger.warn("Skipping invalid or unsafe zip entry while checking locked files: {}", zip_path);
            }

            next_err = mz_zip_reader_goto_next_entry(reader.handle);
        }
    } catch (const std::exception& e) {
        logger.warn("Failed to inspect locked files in '{}': {}", zip_path, e.what());
    }

    return locked_files;
}
