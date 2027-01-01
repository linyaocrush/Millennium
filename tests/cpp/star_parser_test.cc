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

#include "millennium/star_parser.h"
#include <atomic>
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <nlohmann/json.hpp>
#include <stdexcept>
#include <string>
#include <vector>

namespace
{
constexpr uint8_t SEC_METADATA = 0x01;
constexpr uint8_t SEC_BACKEND = 0x02;
constexpr uint8_t SEC_FRONTEND = 0x03;
constexpr uint8_t SEC_WEBKIT = 0x04;
constexpr uint8_t SEC_ASSETS = 0x05;
constexpr uint8_t FLAG_COMPRESSED = 0x80;
constexpr size_t STAR_HEADER_SIZE = 12;
constexpr size_t STAR_ENTRY_SIZE = 256;

struct section_spec
{
    uint8_t id;
    uint8_t flags;
    uint32_t meta_flags;
    std::vector<uint8_t> data;
};

void write_u16(std::vector<uint8_t>& out, uint16_t value)
{
    out.push_back(static_cast<uint8_t>(value & 0xFF));
    out.push_back(static_cast<uint8_t>((value >> 8) & 0xFF));
}

void write_u32(std::vector<uint8_t>& out, uint32_t value)
{
    for (int i = 0; i < 4; ++i)
        out.push_back(static_cast<uint8_t>((value >> (8 * i)) & 0xFF));
}

void write_u64(std::vector<uint8_t>& out, uint64_t value)
{
    for (int i = 0; i < 8; ++i)
        out.push_back(static_cast<uint8_t>((value >> (8 * i)) & 0xFF));
}

void patch_u32(std::vector<uint8_t>& out, size_t offset, uint32_t value)
{
    for (int i = 0; i < 4; ++i)
        out[offset + i] = static_cast<uint8_t>((value >> (8 * i)) & 0xFF);
}

void patch_u64(std::vector<uint8_t>& out, size_t offset, uint64_t value)
{
    for (int i = 0; i < 8; ++i)
        out[offset + i] = static_cast<uint8_t>((value >> (8 * i)) & 0xFF);
}

uint32_t fnv1a(const uint8_t* data, size_t length)
{
    uint32_t hash = 0x811c9dc5u;
    for (size_t i = 0; i < length; ++i) {
        hash = (hash ^ data[i]) * 0x01000193u;
    }
    return hash;
}

std::vector<uint8_t> to_bytes(const std::string& text)
{
    return std::vector<uint8_t>(text.begin(), text.end());
}

std::vector<uint8_t> msgpack_metadata(nlohmann::json metadata)
{
    const auto packed = nlohmann::json::to_msgpack(metadata);
    return std::vector<uint8_t>(packed.begin(), packed.end());
}

std::vector<uint8_t> build_sub_entries(const std::vector<std::pair<std::string, std::vector<uint8_t>>>& entries)
{
    std::vector<uint8_t> out;
    write_u32(out, static_cast<uint32_t>(entries.size()));
    for (const auto& [name, data] : entries) {
        write_u16(out, static_cast<uint16_t>(name.size()));
        write_u32(out, static_cast<uint32_t>(data.size()));
        out.insert(out.end(), name.begin(), name.end());
        out.insert(out.end(), data.begin(), data.end());
    }
    return out;
}

std::vector<uint8_t> build_star(const std::vector<section_spec>& sections, uint8_t star_flags = 0)
{
    const size_t table_size = sections.size() * STAR_ENTRY_SIZE;
    const size_t data_start = STAR_HEADER_SIZE + table_size;

    std::vector<uint8_t> out(data_start, 0);
    out[0] = 'S';
    out[1] = 'T';
    out[2] = 'A';
    out[3] = 'R';
    out[4] = 2; /* format version */
    out[6] = static_cast<uint8_t>(sections.size());
    out[7] = star_flags;

    size_t data_offset = data_start;
    for (size_t i = 0; i < sections.size(); ++i) {
        const auto& section = sections[i];
        const size_t entry = STAR_HEADER_SIZE + i * STAR_ENTRY_SIZE;
        out[entry + 0] = section.id;
        out[entry + 1] = section.flags;
        patch_u32(out, entry + 4, section.meta_flags);
        patch_u64(out, entry + 8, data_offset);
        patch_u64(out, entry + 16, section.data.size());
        patch_u32(out, entry + 24, fnv1a(section.data.data(), section.data.size()));

        out.insert(out.end(), section.data.begin(), section.data.end());
        data_offset += section.data.size();
    }

    return out;
}

std::vector<uint8_t> wrap_with_shim(const std::vector<uint8_t>& star, const std::string& shim, bool correct_hash = true)
{
    const size_t star_start = 4 + shim.size();
    std::vector<uint8_t> out;
    write_u32(out, static_cast<uint32_t>(shim.size()));
    out.insert(out.end(), shim.begin(), shim.end());
    out.insert(out.end(), star.begin(), star.end());

    uint32_t stored = fnv1a(reinterpret_cast<const uint8_t*>(shim.data()), shim.size());
    if (!correct_hash) stored ^= 0xDEADBEEFu;
    patch_u32(out, star_start + 8, stored);
    return out;
}

class temp_file
{
  public:
    explicit temp_file(const std::vector<uint8_t>& data)
    {
        static std::atomic<uint64_t> counter{ 0 };
        const auto unique = std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()) + "-" + std::to_string(counter.fetch_add(1));
        path_ = std::filesystem::temp_directory_path() / ("millennium-star-test-" + unique + ".star");
        std::ofstream file(path_, std::ios::binary | std::ios::trunc);
        file.write(reinterpret_cast<const char*>(data.data()), static_cast<std::streamsize>(data.size()));
    }

    ~temp_file()
    {
        std::error_code ec;
        std::filesystem::remove(path_, ec);
    }

    const std::filesystem::path& path() const
    {
        return path_;
    }

  private:
    std::filesystem::path path_;
};

section_spec metadata_section(nlohmann::json metadata = nullptr)
{
    if (metadata.is_null()) {
        metadata = {
            { "id",          "test-plugin"     },
            { "name",        "Test Plugin"     },
            { "description", "A test plugin"   },
            { "author",      "Millennium Test" },
            { "version",     "1.2.3"           },
        };
    }
    return section_spec{ SEC_METADATA, 0, 0, msgpack_metadata(metadata) };
}
} // namespace

TEST_CASE("star_parser: parses a minimal metadata-only star file", "[star_parser]")
{
    temp_file file(build_star({ metadata_section() }));

    auto plugin = parse_star_file(file.path());
    REQUIRE(plugin.has_value());
    CHECK(plugin->plugin_name == "test-plugin");
    CHECK(plugin->plugin_json["name"] == "test-plugin");
    CHECK(plugin->plugin_json["common_name"] == "Test Plugin");
    CHECK(plugin->plugin_json["description"] == "A test plugin");
    CHECK(plugin->plugin_json["author"] == "Millennium Test");
    CHECK(plugin->plugin_json["version"] == "1.2.3");
    CHECK(plugin->plugin_json["backendType"] == "lua");
    CHECK(plugin->plugin_json["useBackend"] == false);
    CHECK(plugin->plugin_json["trusted"] == false);
    CHECK(plugin->format == plugin_manager::plugin_format::star);
    CHECK_FALSE(plugin->is_trusted);
    CHECK_FALSE(plugin->has_frontend_js);
    CHECK_FALSE(plugin->has_webkit_js);
    CHECK(plugin->plugin_base_dir == file.path());
}

TEST_CASE("star_parser: exposes frontend and webkit javascript bundles", "[star_parser]")
{
    auto metadata = metadata_section();
    section_spec frontend{
        SEC_FRONTEND, 0, 0, build_sub_entries({ { "bundle.js", to_bytes("console.log('front');") } }
           )
    };
    section_spec webkit{
        SEC_WEBKIT, 0, 0, build_sub_entries({ { "bundle.js", to_bytes("console.log('webkit');") } }
           )
    };
    temp_file file(build_star({ metadata, frontend, webkit }));

    auto plugin = parse_star_file(file.path());
    REQUIRE(plugin.has_value());
    CHECK(plugin->has_frontend_js);
    CHECK(plugin->has_webkit_js);
    CHECK_FALSE(plugin->plugin_json["useBackend"].get<bool>());
    CHECK(star_read_javascript(file.path(), star_js_section::frontend) == "console.log('front');");
    CHECK(star_read_javascript(file.path(), star_js_section::webkit) == "console.log('webkit');");
}

TEST_CASE("star_parser: requires an entry point when a backend section is present", "[star_parser]")
{
    auto with_entry = metadata_section({
        { "id",    "backend-plugin" },
        { "name",  "Backend"        },
        { "entry", "main.lua"       }
    });
    section_spec backend{ SEC_BACKEND, 0, 0, to_bytes("return {}") };
    temp_file valid_file(build_star({ with_entry, backend }));

    auto plugin = parse_star_file(valid_file.path());
    REQUIRE(plugin.has_value());
    CHECK(plugin->plugin_json["useBackend"].get<bool>());
    CHECK(plugin->backend_entry == "main.lua");

    temp_file invalid_file(build_star({ metadata_section(), backend }));
    CHECK_FALSE(parse_star_file(invalid_file.path()).has_value());
}

TEST_CASE("star_parser: copies dependency metadata fields", "[star_parser]")
{
    auto metadata = metadata_section({
        { "id",           "dependent"                               },
        { "name",         "Dependent"                               },
        { "version",      "2.0.0"                                   },
        { "requires",     nlohmann::json::array({ "base@>=1.0.0" }) },
        { "dependencies", nlohmann::json::array({ "optional" })     },
    });
    temp_file file(build_star({ metadata }));

    auto plugin = parse_star_file(file.path());
    REQUIRE(plugin.has_value());
    REQUIRE(plugin->plugin_json.contains("requires"));
    REQUIRE(plugin->plugin_json.contains("dependencies"));
    CHECK(plugin->plugin_json["requires"][0] == "base@>=1.0.0");
    CHECK(plugin->plugin_json["dependencies"][0] == "optional");
}

TEST_CASE("star_parser: shim prefix is verified and accepted when the hash matches", "[star_parser]")
{
    const auto star = build_star({ metadata_section() });
    temp_file valid_file(wrap_with_shim(star, "shim-bytes"));
    auto plugin = parse_star_file(valid_file.path());
    REQUIRE(plugin.has_value());
    CHECK(plugin->plugin_name == "test-plugin");

    temp_file bad_file(wrap_with_shim(star, "shim-bytes", false));
    CHECK_FALSE(parse_star_file(bad_file.path()).has_value());
}

TEST_CASE("star_parser: rejects truncated, malformed and oversized headers", "[star_parser]")
{
    const auto valid = build_star({ metadata_section() });

    temp_file empty({});
    temp_file garbage(to_bytes("not a star file at all"));
    CHECK_FALSE(parse_star_file(empty.path()).has_value());
    CHECK_FALSE(parse_star_file(garbage.path()).has_value());

    for (size_t length = 0; length < valid.size(); length += 13) {
        std::vector<uint8_t> truncated(valid.begin(), valid.begin() + static_cast<std::ptrdiff_t>(length));
        temp_file file(truncated);
        REQUIRE_NOTHROW(parse_star_file(file.path()));
    }

    auto wrong_magic = valid;
    wrong_magic[0] = 'X';
    temp_file magic_file(wrong_magic);
    CHECK_FALSE(parse_star_file(magic_file.path()).has_value());

    auto wrong_version = valid;
    wrong_version[4] = 3;
    temp_file version_file(wrong_version);
    CHECK_FALSE(parse_star_file(version_file.path()).has_value());

    auto too_many_sections = valid;
    too_many_sections[6] = 33;
    temp_file sections_file(too_many_sections);
    CHECK_FALSE(parse_star_file(sections_file.path()).has_value());

    auto truncated_table = valid;
    truncated_table.resize(STAR_HEADER_SIZE + STAR_ENTRY_SIZE - 1);
    temp_file table_file(truncated_table);
    CHECK_FALSE(parse_star_file(table_file.path()).has_value());

    auto unknown_required = build_star({
        metadata_section(), section_spec{ 0x7F, 0, 2 /* META_FLAG_REQUIRED */, {} }
    });
    temp_file required_file(unknown_required);
    CHECK_FALSE(parse_star_file(required_file.path()).has_value());

    auto oversized = build_star({
        metadata_section(), section_spec{ SEC_BACKEND, 0, 0, {} }
    });
    /* Set the second section length beyond the 256 MB eager section limit. */
    patch_u64(oversized, STAR_HEADER_SIZE + STAR_ENTRY_SIZE + 16, 256ull * 1024ull * 1024ull + 1);
    temp_file oversized_file(oversized);
    CHECK_FALSE(parse_star_file(oversized_file.path()).has_value());

    auto huge_offset = build_star({ metadata_section() });
    patch_u64(huge_offset, STAR_HEADER_SIZE + 8, 0xFFFFFFFFFFFFFFF0ull);
    temp_file offset_file(huge_offset);
    REQUIRE_NOTHROW(parse_star_file(offset_file.path()));
    CHECK_FALSE(parse_star_file(offset_file.path()).has_value());
}

TEST_CASE("star_parser: rejects malformed or missing metadata", "[star_parser]")
{
    temp_file no_metadata(build_star({
        section_spec{ SEC_FRONTEND, 0, 0, build_sub_entries({}) }
    }));
    CHECK_FALSE(parse_star_file(no_metadata.path()).has_value());

    section_spec bad_msgpack{ SEC_METADATA, 0, 0, to_bytes("\xC1") };
    temp_file bad_msgpack_file(build_star({ bad_msgpack }));
    CHECK_FALSE(parse_star_file(bad_msgpack_file.path()).has_value());

    temp_file wrong_shape(build_star({ metadata_section(nlohmann::json::array({ 1, 2, 3 })) }));
    CHECK_FALSE(parse_star_file(wrong_shape.path()).has_value());

    temp_file missing_id(build_star({
        metadata_section({ { "name", "No Id" } }
        )
    }));
    CHECK_FALSE(parse_star_file(missing_id.path()).has_value());

    /* Compressed metadata section that fails decompression (oversized output). */
    std::vector<uint8_t> bomb;
    write_u32(bomb, 64u * 1024u * 1024u + 1u);
    section_spec compressed_bomb{ SEC_METADATA, FLAG_COMPRESSED, 0, bomb };
    temp_file bomb_file(build_star({ compressed_bomb }));
    CHECK_FALSE(parse_star_file(bomb_file.path()).has_value());

    /* Compressed metadata section with a truncated literal stream. */
    std::vector<uint8_t> malformed;
    write_u32(malformed, 16);
    malformed.push_back(0xF0);
    section_spec compressed_malformed{ SEC_METADATA, FLAG_COMPRESSED, 0, malformed };
    temp_file malformed_file(build_star({ compressed_malformed }));
    CHECK_FALSE(parse_star_file(malformed_file.path()).has_value());
}

TEST_CASE("star_parser: reads the asset index and rejects malformed asset tables", "[star_parser]")
{
    std::vector<uint8_t> icon_data;
    write_u32(icon_data, 123);
    icon_data.insert(icon_data.end(), { 1, 2, 3, 4 });
    std::vector<uint8_t> raw_data = { 0, 0, 0, 0 };

    auto assets = build_sub_entries({
        { "assets/icon.png", icon_data },
        { "notes.txt",       raw_data  }
    });
    temp_file file(build_star({
        metadata_section(), section_spec{ SEC_ASSETS, 0, 0, assets }
    }));

    auto index = star_read_asset_index(file.path());
    REQUIRE(index.size() == 2);
    REQUIRE(index.contains("assets/icon.png"));
    CHECK(index.at("assets/icon.png").uncompressed_length == 123);
    CHECK(index.at("assets/icon.png").compressed_length == icon_data.size());
    CHECK(index.at("assets/icon.png").file_offset > 0);
    CHECK(index.at("notes.txt").uncompressed_length == 0);

    /* A compressed asset section is rejected. */
    temp_file compressed_assets(build_star({
        metadata_section(), section_spec{ SEC_ASSETS, FLAG_COMPRESSED, 0, assets }
    }));
    CHECK(star_read_asset_index(compressed_assets.path()).empty());

    /* A bogus entry count is rejected without allocating based on it. */
    std::vector<uint8_t> bogus_count;
    write_u32(bogus_count, 65537);
    temp_file many_assets(build_star({
        metadata_section(), section_spec{ SEC_ASSETS, 0, 0, bogus_count }
    }));
    CHECK(star_read_asset_index(many_assets.path()).empty());

    /* Truncated entry name/data inside the table does not crash. */
    std::vector<uint8_t> truncated_assets;
    write_u32(truncated_assets, 1);
    write_u16(truncated_assets, 100);
    write_u32(truncated_assets, 100);
    truncated_assets.push_back('x');
    temp_file truncated_file(build_star({
        metadata_section(), section_spec{ SEC_ASSETS, 0, 0, truncated_assets }
    }));
    REQUIRE_NOTHROW(star_read_asset_index(truncated_file.path()));
    CHECK(star_read_asset_index(truncated_file.path()).size() <= 1);
}

TEST_CASE("star_parser: malformed inputs never throw out of the public parsing API", "[star_parser]")
{
    auto frontend = build_sub_entries({
        { "bundle.js", to_bytes("console.log(1);") }
    });
    const auto valid = build_star({
        metadata_section(), section_spec{ SEC_FRONTEND, 0, 0, frontend }
    });

    for (size_t i = 0; i < valid.size(); ++i) {
        auto mutated = valid;
        mutated[i] ^= 0xA5;
        temp_file file(mutated);
        REQUIRE_NOTHROW(parse_star_file(file.path()));
        REQUIRE_NOTHROW(star_read_javascript(file.path(), star_js_section::frontend));
        REQUIRE_NOTHROW(star_read_asset_index(file.path()));
    }
}

TEST_CASE("star_parser: rejects oversized JavaScript sub-entry counts", "[star_parser]")
{
    std::vector<uint8_t> bogus_count;
    write_u32(bogus_count, UINT32_MAX);
    temp_file file(build_star({
        section_spec{ SEC_FRONTEND, 0, 0, bogus_count }
    }));

    CHECK(star_read_javascript(file.path(), star_js_section::frontend).empty());
}

TEST_CASE("star_decompress: decodes literals and back-references", "[star_parser]")
{
    const uint8_t literal[] = { 5, 0, 0, 0, 0x50, 'h', 'e', 'l', 'l', 'o' };
    CHECK(star_decompress(literal, sizeof(literal)) == std::vector<uint8_t>{ 'h', 'e', 'l', 'l', 'o' });

    const uint8_t repeated[] = { 5, 0, 0, 0, 0x10, 'a', 1, 0 };
    CHECK(star_decompress(repeated, sizeof(repeated)) == std::vector<uint8_t>{ 'a', 'a', 'a', 'a', 'a' });

    std::vector<uint8_t> extended;
    write_u32(extended, 20);
    extended.push_back(0xF0);
    extended.push_back(5);
    for (int i = 0; i < 20; ++i)
        extended.push_back(static_cast<uint8_t>('a' + i));
    auto decoded = star_decompress(extended.data(), extended.size());
    REQUIRE(decoded.size() == 20);
    CHECK(decoded.front() == 'a');
    CHECK(decoded.back() == 't');
}

TEST_CASE("star_decompress: rejects malformed streams and decompression bombs", "[star_parser]")
{
    const auto decompress = [](const std::vector<uint8_t>& data)
    {
        return star_decompress(data.data(), data.size());
    };

    CHECK_THROWS_AS(star_decompress(nullptr, 0), std::runtime_error);
    CHECK_THROWS_AS(decompress({ 1, 2, 3 }), std::runtime_error);

    /* Declared output larger than the 64 MB limit. */
    CHECK_THROWS_AS(decompress({ 0x01, 0x00, 0x00, 0x04 }), std::runtime_error);
    /* Declared output exactly at the limit but missing literal data. */
    CHECK_THROWS_AS(decompress({ 0x00, 0x00, 0x00, 0x04, 0xF0 }), std::runtime_error);

    /* Literal exceeds declared output. */
    CHECK_THROWS_AS(decompress({ 2, 0, 0, 0, 0x50, 'h', 'e', 'l', 'l', 'o' }), std::runtime_error);
    /* Truncated match offset. */
    CHECK_THROWS_AS(decompress({ 1, 0, 0, 0, 0x10, 'a', 1 }), std::runtime_error);
    /* Zero match offset. */
    CHECK_THROWS_AS(decompress({ 5, 0, 0, 0, 0x10, 'a', 0, 0 }), std::runtime_error);
    /* Match offset points before the start of the output buffer. */
    CHECK_THROWS_AS(decompress({ 5, 0, 0, 0, 0x00, 1, 0 }), std::runtime_error);
    /* Match copy exceeds declared output. */
    CHECK_THROWS_AS(decompress({ 3, 0, 0, 0, 0x10, 'a', 1, 0 }), std::runtime_error);
    /* Extended literal length overflows the output. */
    CHECK_THROWS_AS(decompress({ 1, 0, 0, 0, 0xF0, 255, 255, 255 }), std::runtime_error);
}
