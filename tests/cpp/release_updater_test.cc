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

#include "millennium/crypto.h"
#include "millennium/update_release.h"
#include "millennium/zip.h"

#include <mz.h>
#include <mz_strm.h>
#include <mz_zip.h>
#include <mz_zip_rw.h>

#include <catch2/catch_test_macros.hpp>

#include <chrono>
#include <ctime>
#include <filesystem>
#include <fstream>
#include <string>
#include <utility>
#include <vector>

TEST_CASE("Negative release cache expires and rejects clock rollback or a new build", "[updater]")
{
    using update_release::fresh_negative_check;
    REQUIRE(fresh_negative_check("1.1.0", "1.1.0", 100, 21699));
    REQUIRE_FALSE(fresh_negative_check("1.1.0", "1.1.0", 100, 21700));
    REQUIRE_FALSE(fresh_negative_check("1.1.0", "1.1.0", 200, 100));
    REQUIRE_FALSE(fresh_negative_check("1.0.0", "1.1.0", 100, 101));
}

namespace
{
using update_release::json;

struct TempDirectory
{
    std::filesystem::path path;

    TempDirectory()
    {
        const auto stamp = std::chrono::steady_clock::now().time_since_epoch().count();
        path = std::filesystem::temp_directory_path() / ("millennium-update-test-" + std::to_string(stamp));
        std::filesystem::create_directories(path);
    }

    ~TempDirectory()
    {
        std::error_code ec;
        std::filesystem::remove_all(path, ec);
    }
};

bool create_zip(const std::filesystem::path& path, const std::vector<std::pair<std::string, std::string>>& entries, std::uint32_t attributes = 0100644u << 16)
{
    void* writer = mz_zip_writer_create();
    if (writer == nullptr) return false;

    bool ok = mz_zip_writer_open_file(writer, path.string().c_str(), 0, 0) == MZ_OK;
    for (const auto& [name, contents] : entries) {
        if (!ok) break;

        mz_zip_file info{};
        info.version_madeby = 0x033f;
        info.compression_method = MZ_COMPRESS_METHOD_STORE;
        info.flag = MZ_ZIP_FLAG_UTF8;
        info.modified_date = static_cast<time_t>(1700000000);
        info.external_fa = attributes;
        info.filename = const_cast<char*>(name.c_str());

        std::vector<char> data(contents.begin(), contents.end());
        info.uncompressed_size = static_cast<int64_t>(data.size());
        ok = mz_zip_writer_add_buffer(writer, data.data(), static_cast<int32_t>(data.size()), &info) == MZ_OK;
    }

    if (ok) ok = mz_zip_writer_close(writer) == MZ_OK;
    mz_zip_writer_delete(&writer);
    return ok;
}

std::string read_file(const std::filesystem::path& path)
{
    std::ifstream input(path, std::ios::binary);
    return std::string(std::istreambuf_iterator<char>(input), std::istreambuf_iterator<char>());
}
} // namespace

TEST_CASE("update_release: theme requests omit paths and preserve local identity", "[updater]")
{
    const auto query = json::parse(R"([[{"native":"local","data":{"github":{"owner":"o","repo_name":"r"}}},"private"]])");
    CHECK(update_release::theme_request(query) == json::parse(R"([{"owner":"o","repo":"r"}])"));
    const auto matches = update_release::theme_candidates(query, json::parse(R"([{"name":"r","commit":"abc","url":"link"}])"));
    CHECK(matches.at(0).at("commit") == "abc");
    CHECK(matches.at(0).at("update").at("commit") == "link");
    CHECK(matches.at(0).at("update").at("name") == "local");
}

TEST_CASE("update_release: page decisions cross the Rust boundary", "[updater]")
{
    const auto page = R"([{"tag_name":"v2.0.0","prerelease":true,"assets":[{"name":"millennium-v2.0.0-windows-x86_64.zip"},{"name":"millennium-v2.0.0-linux-x86_64.tar.gz"}]}])";
    CHECK(update_release::evaluate_page(page, 1, "stable", "1.0.0").at("action") == "next");
    CHECK(update_release::evaluate_page(page, 2, "stable", "1.0.0").at("action") == "empty");
    CHECK_THROWS(update_release::evaluate_page(page, 1, "beta", "invalid"));
    const auto snapshot = update_release::evaluate_page(page, 1, "beta", "v1.0.0").at("snapshot");
    CHECK(snapshot.at("hasUpdate") == true);
    CHECK(snapshot.at("newVersion") == json::parse(page).at(0));
#ifdef _WIN32
    CHECK(snapshot.at("platformRelease") == json::parse(page).at(0).at("assets").at(0));
#elif defined(__linux__)
    CHECK(snapshot.at("platformRelease") == json::parse(page).at(0).at("assets").at(1));
#else
    CHECK(snapshot.at("platformRelease").is_null());
#endif
}

TEST_CASE("update_release: selects stable and beta channels", "[updater]")
{
    const json releases = json::array({
        { { "tag_name", "v2.0.0-beta.1" }, { "prerelease", true },  { "draft", false } },
        { { "tag_name", "v2.0.0-beta.2" }, { "prerelease", true },  { "draft", true }  },
        { { "tag_name", "v1.2.0" },        { "prerelease", false }, { "draft", false } },
        { { "tag_name", "v1.1.0" },        { "prerelease", false }, { "draft", false } }
    });

    auto stable = update_release::select_latest(releases, "stable");
    REQUIRE(stable.has_value());
    CHECK((*stable)["tag_name"] == "v1.2.0");

    auto beta = update_release::select_latest(releases, "beta");
    REQUIRE(beta.has_value());
    CHECK((*beta)["tag_name"] == "v2.0.0-beta.1");

    CHECK_FALSE(update_release::select_latest(json::array(), "stable").has_value());
    CHECK_FALSE(update_release::select_latest(releases, "nightly").has_value());
}

TEST_CASE("update_release: finds platform and checksum assets", "[updater]")
{
    const json release = {
        { "tag_name", "v1.2.0"                                                                                                                            },
        { "assets",   json::array({ { { "name", "millennium-v1.2.0-linux-x86_64.tar.gz" }, { "browser_download_url", "linux" } },
                                  { { "name", "millennium-v1.2.0-windows-x86_64.zip" }, { "browser_download_url", "windows" } },
                                  { { "name", "millennium-v1.2.0-windows-x86_64.sha256" }, { "browser_download_url", "checksum" } } }) }
    };

    auto asset = update_release::find_platform_asset(release, "windows-x86_64.zip");
    REQUIRE(asset.has_value());
    CHECK((*asset)["browser_download_url"] == "windows");

    auto checksum = update_release::find_checksum_asset(release, *asset);
    REQUIRE(checksum.has_value());
    CHECK((*checksum)["browser_download_url"] == "checksum");

    CHECK_FALSE(update_release::find_platform_asset(release, "macos-x86_64.zip").has_value());
    CHECK_FALSE(update_release::find_platform_asset(json::object(), "windows-x86_64.zip").has_value());
    CHECK_FALSE(update_release::find_checksum_asset(release,
                                                    json{
                                                        { "name", "not-an-archive.tar.gz" }
    })
                    .has_value());
}

TEST_CASE("update_release: parses sha256 sidecars strictly", "[updater]")
{
    const std::string upper = "BA7816BF8F01CFEA414140DE5DAE2223B00361A396177A9CB410FF61F20015AD";
    auto digest = update_release::parse_sha256("  " + upper + "  millennium-v1.0.0-windows-x86_64.zip\r\n");
    REQUIRE(digest.has_value());
    CHECK(*digest == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");

    CHECK_FALSE(update_release::parse_sha256("").has_value());
    CHECK_FALSE(update_release::parse_sha256("abc").has_value());
    CHECK_FALSE(update_release::parse_sha256(std::string(64, 'g')).has_value());
    CHECK_FALSE(update_release::parse_sha256(std::string(64, 'a') + "not-a-space").has_value());
}

TEST_CASE("crypto: sha256_file matches known digest", "[updater]")
{
    TempDirectory temp;
    const auto file = temp.path / "abc.txt";
    {
        std::ofstream output(file, std::ios::binary);
        output << "abc";
    }

    CHECK(Crypto::sha256_file(file) == "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    CHECK(Crypto::sha256_file(temp.path / "missing.txt").empty());
}

TEST_CASE("zip: rejects traversal entries before extracting anything", "[updater]")
{
    TempDirectory temp;
    const auto destination = temp.path / "dest";
    const auto archive = temp.path / "malicious.zip";
    REQUIRE(create_zip(archive, {
                                    { "good.txt",       "good"    },
                                    { "../outside.txt", "escaped" }
    }));

    CHECK_FALSE(Util::ExtractZipArchive(archive.string(), destination.string()));
    CHECK_FALSE(std::filesystem::exists(destination / "good.txt"));
    CHECK_FALSE(std::filesystem::exists(temp.path / "outside.txt"));
}

TEST_CASE("zip: rejects Windows separator traversal and absolute entries", "[updater]")
{
    TempDirectory temp;
    const auto destination = temp.path / "dest";

    const auto backslash_archive = temp.path / "backslash.zip";
    REQUIRE(create_zip(backslash_archive, {
                                              { "..\\outside.txt", "escaped" }
    }));
    CHECK_FALSE(Util::ExtractZipArchive(backslash_archive.string(), destination.string()));
    CHECK_FALSE(std::filesystem::exists(temp.path / "outside.txt"));

    const auto absolute_archive = temp.path / "absolute.zip";
    const auto absolute_entry = (temp.path / "absolute.txt").generic_string();
    REQUIRE(create_zip(absolute_archive, {
                                             { absolute_entry, "escaped" }
    }));
    CHECK_FALSE(Util::ExtractZipArchive(absolute_archive.string(), destination.string()));
    CHECK_FALSE(std::filesystem::exists(temp.path / "absolute.txt"));
}

TEST_CASE("zip: extracts valid nested files", "[updater]")
{
    TempDirectory temp;
    const auto destination = temp.path / "dest";
    const auto archive = temp.path / "valid.zip";
    REQUIRE(create_zip(archive, {
                                    { "nested/hello.txt", "hello" }
    }));

    CHECK(Util::ExtractZipArchive(archive.string(), destination.string()));
    CHECK(read_file(destination / "nested" / "hello.txt") == "hello");
}

TEST_CASE("zip: rejects size, count and duplicate path limits before extracting", "[store][zip]")
{
    TempDirectory temp;
    const auto archive = temp.path / "limits.zip";
    REQUIRE(create_zip(archive, {
                                    { "one.txt", "12345" },
                                    { "two.txt", "67890" }
    }));
    Util::ZipLimits limits;
    limits.max_file_bytes = 4;
    CHECK_FALSE(Util::ExtractZipArchive(archive.string(), (temp.path / "file-limit").string(), nullptr, limits));
    limits.max_file_bytes = 10;
    limits.max_total_bytes = 9;
    CHECK_FALSE(Util::ExtractZipArchive(archive.string(), (temp.path / "total-limit").string(), nullptr, limits));
    limits.max_total_bytes = 100;
    limits.max_entries = 1;
    CHECK_FALSE(Util::ExtractZipArchive(archive.string(), (temp.path / "count-limit").string(), nullptr, limits));
    CHECK_FALSE(std::filesystem::exists(temp.path / "file-limit"));
    CHECK_FALSE(std::filesystem::exists(temp.path / "total-limit"));
    CHECK_FALSE(std::filesystem::exists(temp.path / "count-limit"));
    const auto collision = temp.path / "collision.zip";
    REQUIRE(create_zip(collision, {
                                      { "same.txt", "one" },
                                      { "SAME.txt", "two" }
    }));
    CHECK_FALSE(Util::ExtractZipArchive(collision.string(), (temp.path / "collision").string()));
}

TEST_CASE("zip: rejects symbolic links and CRC corruption", "[store][zip]")
{
    TempDirectory temp;
    const auto link = temp.path / "symlink.zip";
    REQUIRE(create_zip(link,
                       {
                           { "link", "../../outside" }
    },
                       0120777u << 16));
    CHECK_FALSE(Util::ExtractZipArchive(link.string(), (temp.path / "links").string()));
    CHECK_FALSE(std::filesystem::exists(temp.path / "links"));
    const auto corrupt = temp.path / "crc.zip";
    REQUIRE(create_zip(corrupt, {
                                    { "file.txt", "unique-payload-12345" }
    }));
    auto bytes = read_file(corrupt);
    const auto payload = bytes.find("unique-payload-12345");
    REQUIRE(payload != std::string::npos);
    bytes[payload] = 'X';
    {
        std::ofstream stream(corrupt, std::ios::binary | std::ios::trunc);
        stream.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
    }
    CHECK_FALSE(Util::ExtractZipArchive(corrupt.string(), (temp.path / "corrupt").string()));
}

TEST_CASE("zip: actual output cannot exceed forged ZIP size metadata", "[store][zip]")
{
    TempDirectory temp;
    const auto archive = temp.path / "forged-size.zip";
    REQUIRE(create_zip(archive, {
                                    { "file.txt", "unique-payload-12345" }
    }));
    auto bytes = read_file(archive);
    const auto central = bytes.find(std::string("PK\x01\x02", 4));
    REQUIRE(central != std::string::npos);
    REQUIRE(bytes.size() > central + 28);
    for (const auto offset : { std::size_t(22), central + 24 }) {
        bytes[offset] = 1;
        bytes[offset + 1] = bytes[offset + 2] = bytes[offset + 3] = 0;
    }
    {
        std::ofstream stream(archive, std::ios::binary | std::ios::trunc);
        stream.write(bytes.data(), static_cast<std::streamsize>(bytes.size()));
    }
    Util::ZipLimits limits;
    limits.max_file_bytes = 2;
    limits.max_total_bytes = 2;
    const auto output = temp.path / "forged-output";
    CHECK_FALSE(Util::ExtractZipArchive(archive.string(), output.string(), nullptr, limits));
    if (std::filesystem::exists(output / "file.txt")) CHECK(std::filesystem::file_size(output / "file.txt") <= 2);
}

TEST_CASE("zip: rejects portable Windows device paths", "[store][zip]")
{
    TempDirectory temp;
    const auto archive = temp.path / "device.zip";
    REQUIRE(create_zip(archive, {
                                    { "nested/NUL.txt", "payload" }
    }));
    CHECK_FALSE(Util::ExtractZipArchive(archive.string(), (temp.path / "device").string()));
    CHECK_FALSE(std::filesystem::exists(temp.path / "device"));
}

TEST_CASE("zip: reports extraction failures instead of returning success", "[updater]")
{
    TempDirectory temp;
    const auto destination = temp.path / "dest";
    std::filesystem::create_directories(destination);
    {
        std::ofstream blocker(destination / "blocked");
        blocker << "file, not a directory";
    }

    const auto archive = temp.path / "partial.zip";
    REQUIRE(create_zip(archive, {
                                    { "good.txt",         "good"           },
                                    { "blocked/file.txt", "cannot extract" }
    }));

    CHECK_FALSE(Util::ExtractZipArchive(archive.string(), destination.string()));
}
