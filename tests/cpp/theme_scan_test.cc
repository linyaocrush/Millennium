#include <catch2/catch_test_macros.hpp>

#include "rust/engine_rs.h"
#include <nlohmann/json.hpp>
#include <algorithm>
#include <atomic>
#include <chrono>
#include <filesystem>
#include <fstream>
#include <string>
#include <vector>

namespace
{
namespace fs = std::filesystem;

std::string utf8(const fs::path& path)
{
    const auto text = path.generic_u8string();
    return { reinterpret_cast<const char*>(text.data()), text.size() };
}

struct theme_fixture
{
    fs::path root;
    void* scanner = m_theme_scan_create();

    theme_fixture()
    {
        static std::atomic_uint64_t counter{};
        const auto suffix = std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()) + "-" + std::to_string(counter++);
        root = fs::temp_directory_path() / ("millennium-theme-ffi-" + suffix);
        fs::create_directories(root);
    }

    ~theme_fixture()
    {
        m_theme_scan_destroy(scanner);
        std::error_code error;
        fs::remove_all(root, error);
    }

    void write(const std::string& name, const std::string& json)
    {
        const auto directory = root / fs::u8path(name);
        fs::create_directories(directory);
        std::ofstream file(directory / "skin.json", std::ios::binary);
        file << json;
    }

    int scan(const MThemeScanEntry*& rows, size_t& count)
    {
        const auto path = utf8(root);
        return m_theme_scan_refresh(scanner, reinterpret_cast<const uint8_t*>(path.data()), path.size(), &rows, &count, nullptr, 0);
    }
};

std::string native(const MThemeScanEntry& row)
{
    return { reinterpret_cast<const char*>(row.native_data), row.native_len };
}
} // namespace

TEST_CASE("Rust theme scanner preserves UTF-8 names, stable ordering and original skin member order", "[theme_scan]")
{
    theme_fixture fixture;
    REQUIRE(fixture.scanner != nullptr);
    const std::string unicode = "\xE4\xB8\xBB\xE9\xA2\x98";
    fixture.write("zeta", R"({"z":1,"a":{"second":2,"first":1},"conditions":{"wide":true,"narrow":false}})");
    fixture.write("alpha", R"({"name":"Alpha"})");
    fixture.write(unicode, R"({"name":"Unicode"})");
    fs::create_directory(fixture.root / "missing");

    const MThemeScanEntry* rows = nullptr;
    size_t count = 0;
    REQUIRE(fixture.scan(rows, count) == 1);
    REQUIRE(count == 3);
    CHECK(native(rows[0]) == "alpha");
    CHECK(native(rows[1]) == "zeta");
    CHECK(native(rows[2]) == unicode);
    const auto data = nlohmann::ordered_json::parse(rows[1].json_data, rows[1].json_data + rows[1].json_len);
    CHECK(data.dump() == R"({"z":1,"a":{"second":2,"first":1},"conditions":{"wide":true,"narrow":false}})");
    CHECK(rows[0].changed == 1);
    CHECK(rows[1].changed == 1);

    // An unchanged refresh carries no raw JSON across the ABI.
    CHECK(fixture.scan(rows, count) == 0);
    CHECK(rows == nullptr);
    CHECK(count == 0);

    fixture.write("alpha", R"({"name":"Updated Alpha"})");
    REQUIRE(fixture.scan(rows, count) == 1);
    REQUIRE(count == 3);
    CHECK(rows[0].changed == 1);
    CHECK(rows[1].changed == 0);
    CHECK(rows[2].changed == 0);

    fs::remove_all(fixture.root / "zeta");
    fixture.write("missing", R"({"name":"New"})");
    REQUIRE(fixture.scan(rows, count) == 1);
    REQUIRE(count == 3);
    CHECK(native(rows[0]) == "alpha");
    CHECK(native(rows[1]) == "missing");
    CHECK(rows[0].changed == 0);
    CHECK(rows[1].changed == 1);
}

TEST_CASE("Rust theme validation matches nlohmann JSON acceptance", "[theme_scan]")
{
    theme_fixture fixture;
    const std::vector<std::string> cases{ R"({"second":2,"first":[true,null,-1.5e3]})",
                                          "true",
                                          "null",
                                          "[]",
                                          "{} trailing",
                                          "{broken}",
                                          "[1,]",
                                          "1e99999",
                                          "1e-99999",
                                          R"("\ud83d\ude00")",
                                          R"("\ud800")",
                                          R"("\udc00")",
                                          R"("\\ud800")",
                                          std::string("\xef\xbb\xbf") + "{}",
                                          std::string("\"\xff\"", 3),
                                          std::string(1000, '[') + "0" + std::string(1000, ']') };
    const auto path = utf8(fixture.root / "theme" / "skin.json");
    for (const auto& json : cases) {
        CAPTURE(json);
        fixture.write("theme", json);
        CHECK((m_theme_file_is_valid(reinterpret_cast<const uint8_t*>(path.data()), path.size()) != 0) == nlohmann::json::accept(json));
    }
    fs::remove(fixture.root / "theme" / "skin.json");
    CHECK(m_theme_file_is_valid(reinterpret_cast<const uint8_t*>(path.data()), path.size()) == 0);
}

TEST_CASE("Rust theme names keep native filesystem ordering across incremental scans", "[theme_scan]")
{
    theme_fixture fixture;
    // U+E000 sorts after U+1F600 in UTF-16 and before it in UTF-8.
    const std::string bmp = "\xEE\x80\x80";
    const std::string supplementary = "\xF0\x9F\x98\x80";
    fixture.write(bmp, "{}");
    fixture.write(supplementary, "{}");
    std::vector<fs::path> expected{ fs::u8path(bmp), fs::u8path(supplementary) };
    std::sort(expected.begin(), expected.end());
    const MThemeScanEntry* rows = nullptr;
    size_t count = 0;
    REQUIRE(fixture.scan(rows, count) == 1);
    REQUIRE(count == 2);
    CHECK(native(rows[0]) == utf8(expected[0]));
    CHECK(native(rows[1]) == utf8(expected[1]));

    fixture.write(utf8(expected[0]), R"({"changed":true})");
    REQUIRE(fixture.scan(rows, count) == 1);
    REQUIRE(count == 2);
    CHECK(native(rows[0]) == utf8(expected[0]));
    CHECK(native(rows[1]) == utf8(expected[1]));
    CHECK(rows[0].changed == 1);
    CHECK(rows[1].changed == 0);
    fs::remove_all(fixture.root / expected[0]);
    REQUIRE(fixture.scan(rows, count) == 1);
    REQUIRE(count == 1);
    CHECK(native(rows[0]) == utf8(expected[1]));
    CHECK(rows[0].changed == 0);
}

TEST_CASE("Rust theme scan errors leave the previous root cache usable", "[theme_scan]")
{
    theme_fixture fixture;
    fixture.write("theme", "{}");
    const MThemeScanEntry* rows = nullptr;
    size_t count = 0;
    REQUIRE(fixture.scan(rows, count) == 1);
    REQUIRE(count == 1);
    const auto invalid_root = fixture.root / "not-a-directory";
    std::ofstream(invalid_root) << "file";
    const auto path = utf8(invalid_root);
    CHECK(m_theme_scan_refresh(fixture.scanner, reinterpret_cast<const uint8_t*>(path.data()), path.size(), &rows, &count, nullptr, 0) < 0);
    CHECK(rows == nullptr);
    CHECK(count == 0);
    CHECK(fixture.scan(rows, count) == 0);
    CHECK(rows == nullptr);
    CHECK(count == 0);
}

TEST_CASE("Rust theme scan FFI rejects invalid handles and paths", "[theme_scan]")
{
    const MThemeScanEntry* rows = reinterpret_cast<const MThemeScanEntry*>(1);
    size_t count = 10;
    CHECK(m_theme_scan_refresh(nullptr, nullptr, 0, &rows, &count, nullptr, 0) < 0);
    CHECK(rows == nullptr);
    CHECK(count == 0);
    CHECK(m_theme_file_is_valid(nullptr, 0) == 0);
    m_theme_scan_destroy(nullptr);
}
