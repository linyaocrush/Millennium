#include "millennium/star_parser.h"

#include <algorithm>
#include <catch2/catch_test_macros.hpp>
#include <cstdint>
#include <filesystem>
#include <fstream>
#include <map>
#include <sstream>
#include <stdexcept>
#include <string>
#include <vector>

namespace
{
std::filesystem::path fixture_root()
{
    std::vector<std::filesystem::path> starts;
    starts.push_back(std::filesystem::path(__FILE__).parent_path());
    starts.push_back(std::filesystem::current_path());

    for (auto base : starts)
    {
        std::error_code ec;
        base = std::filesystem::weakly_canonical(std::filesystem::absolute(base, ec), ec);
        if (ec) continue;
        for (int i = 0; i < 12; ++i)
        {
            if (std::filesystem::exists(base / "tests" / "cpp" / "star_parser_test.cc")) return base / "tests" / "fixtures" / "rust_parity" / "star";
            if (base == base.parent_path()) break;
            base = base.parent_path();
        }
    }
    return {};
}

std::vector<uint8_t> read_bin(const std::filesystem::path& path)
{
    std::ifstream f(path, std::ios::binary);
    REQUIRE(f.good());
    f.seekg(0, std::ios::end);
    const auto size = static_cast<size_t>(f.tellg());
    f.seekg(0, std::ios::beg);
    std::vector<uint8_t> data(size);
    if (size > 0) f.read(reinterpret_cast<char*>(data.data()), static_cast<std::streamsize>(size));
    REQUIRE(f.good());
    return data;
}

std::string read_text(const std::filesystem::path& path)
{
    const auto bytes = read_bin(path);
    return std::string(bytes.begin(), bytes.end());
}

std::vector<std::filesystem::path> sorted_entries(const std::filesystem::path& dir, const std::string& extension)
{
    std::vector<std::filesystem::path> entries;
    for (const auto& entry : std::filesystem::directory_iterator(dir))
    {
        if (!entry.is_regular_file()) continue;
        if (entry.path().extension() == extension) entries.push_back(entry.path());
    }
    std::sort(entries.begin(), entries.end());
    return entries;
}

uint64_t fnv1a64(const uint8_t* data, size_t length)
{
    uint64_t hash = 14695981039346656037ull;
    for (size_t i = 0; i < length; ++i)
    {
        hash ^= data[i];
        hash *= 1099511628211ull;
    }
    return hash;
}

std::string hex_bytes(const std::string& s)
{
    static constexpr char digits[] = "0123456789abcdef";
    std::string out;
    out.reserve(s.size() * 2);
    for (unsigned char c : s)
    {
        out.push_back(digits[c >> 4]);
        out.push_back(digits[c & 0x0F]);
    }
    return out;
}

std::vector<uint8_t> serialize_assets(const std::unordered_map<std::string, AssetEntry>& index)
{
    std::map<std::string, AssetEntry> sorted(index.begin(), index.end());
    std::string out;
    for (const auto& [name, entry] : sorted)
    {
        out += hex_bytes(name);
        out += '\t';
        out += std::to_string(entry.file_offset);
        out += '\t';
        out += std::to_string(entry.compressed_length);
        out += '\t';
        out += std::to_string(entry.uncompressed_length);
        out += '\n';
    }
    return std::vector<uint8_t>(out.begin(), out.end());
}

void require_bytes_equal(const std::vector<uint8_t>& actual, const std::vector<uint8_t>& expected, const std::string& label)
{
    INFO(label);
    REQUIRE(actual.size() == expected.size());
    for (size_t i = 0; i < actual.size(); ++i)
    {
        if (actual[i] != expected[i])
        {
            FAIL("byte mismatch at offset " << i);
        }
    }
}
} // namespace

TEST_CASE("rust_parity/star", "[rust_parity][star]")
{
    const auto root = fixture_root();
    REQUIRE_FALSE(root.empty());
    REQUIRE(std::filesystem::exists(root));

    SECTION("star_decompress fixtures")
    {
        const auto dir = root / "decompress";
        const auto inputs = sorted_entries(dir, ".in");
        REQUIRE_FALSE(inputs.empty());

        for (const auto& input_path : inputs)
        {
            const auto base = input_path.parent_path() / input_path.stem();
            const auto input = read_bin(input_path);
            const auto out_path = base.string() + ".out";
            const auto err_path = base.string() + ".err";
            const auto meta_path = base.string() + ".meta";
            const bool has_out = std::filesystem::exists(out_path);
            const bool has_err = std::filesystem::exists(err_path);
            const bool has_meta = std::filesystem::exists(meta_path);
            INFO(input_path.filename().string());
            REQUIRE((has_out || has_err || has_meta));

            if (has_out)
            {
                const auto expected = read_bin(out_path);
                const auto actual = star_decompress(input.data(), input.size());
                require_bytes_equal(actual, expected, input_path.filename().string());
            }
            if (has_err)
            {
                const auto expected_message = read_text(err_path);
                bool threw = false;
                try
                {
                    (void)star_decompress(input.data(), input.size());
                }
                catch (const std::runtime_error& ex)
                {
                    threw = true;
                    CHECK(std::string(ex.what()) == expected_message);
                }
                CHECK(threw);
            }
            if (has_meta)
            {
                std::ifstream meta(meta_path);
                REQUIRE(meta.good());
                std::string line;
                size_t expected_len = 0;
                uint64_t expected_hash = 0;
                bool has_len = false;
                bool has_hash = false;
                while (std::getline(meta, line))
                {
                    if (line.rfind("len=", 0) == 0)
                    {
                        expected_len = static_cast<size_t>(std::stoull(line.substr(4)));
                        has_len = true;
                    }
                    else if (line.rfind("fnv1a64=", 0) == 0)
                    {
                        expected_hash = std::stoull(line.substr(8));
                        has_hash = true;
                    }
                }
                REQUIRE(has_len);
                REQUIRE(has_hash);

                const auto actual = star_decompress(input.data(), input.size());
                CHECK(actual.size() == expected_len);
                CHECK(fnv1a64(actual.data(), actual.size()) == expected_hash);
            }
        }
    }

    SECTION("star file fixtures")
    {
        const auto dir = root / "files";
        const auto stars = sorted_entries(dir, ".star");
        REQUIRE_FALSE(stars.empty());

        for (const auto& star_path : stars)
        {
            const auto base = star_path.string();
            INFO(star_path.filename().string());

            const auto frontend_path = base + ".frontend";
            if (std::filesystem::exists(frontend_path))
            {
                const auto expected = read_bin(frontend_path);
                const auto js = star_read_javascript(star_path, star_js_section::frontend);
                const std::vector<uint8_t> actual(js.begin(), js.end());
                require_bytes_equal(actual, expected, star_path.filename().string() + " frontend");
            }

            const auto webkit_path = base + ".webkit";
            if (std::filesystem::exists(webkit_path))
            {
                const auto expected = read_bin(webkit_path);
                const auto js = star_read_javascript(star_path, star_js_section::webkit);
                const std::vector<uint8_t> actual(js.begin(), js.end());
                require_bytes_equal(actual, expected, star_path.filename().string() + " webkit");
            }

            const auto assets_path = base + ".assets";
            if (std::filesystem::exists(assets_path))
            {
                const auto expected = read_bin(assets_path);
                const auto actual = serialize_assets(star_read_asset_index(star_path));
                require_bytes_equal(actual, expected, star_path.filename().string() + " assets");
            }
        }
    }

    SECTION("null input still throws runtime_error")
    {
        CHECK_THROWS_AS(star_decompress(nullptr, 0), std::runtime_error);
    }
}
