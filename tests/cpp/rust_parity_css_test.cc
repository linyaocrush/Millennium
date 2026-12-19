#include "head/css_parser.h"

#include <algorithm>
#include <catch2/catch_test_macros.hpp>
#include <filesystem>
#include <fstream>
#include <functional>
#include <iterator>
#include <map>
#include <nlohmann/json.hpp>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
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
            if (std::filesystem::exists(base / "tests" / "cpp" / "rust_parity_css_test.cc")) {
                return base / "tests" / "fixtures" / "rust_parity" / "css";
            }
            if (base == base.parent_path()) break;
            base = base.parent_path();
        }
    }
    return {};
}

std::string read_text(const std::filesystem::path& path)
{
    std::ifstream file(path, std::ios::binary);
    REQUIRE(file.good());
    std::string data((std::istreambuf_iterator<char>(file)), std::istreambuf_iterator<char>());
    return data;
}

nlohmann::json read_json(const std::filesystem::path& path)
{
    return nlohmann::json::parse(read_text(path));
}

std::vector<std::filesystem::path> sorted_files(const std::filesystem::path& dir, const std::string& extension)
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

void require_expected_throw(const std::string& expected, const std::function<void()>& fn)
{
    bool caught = false;
    try
    {
        fn();
    }
    catch (const std::out_of_range&)
    {
        caught = true;
        CHECK(expected == "out_of_range");
    }
    catch (const std::invalid_argument&)
    {
        caught = true;
        CHECK(expected == "invalid_argument");
    }
    catch (const std::exception&)
    {
        caught = true;
        CHECK(expected == "exception");
    }
    CHECK(caught);
}

template<typename Fn> void check_optional_result(const nlohmann::json& c, Fn&& fn)
{
    const std::string kind = c.at("result").get<std::string>();
    if (kind == "throw")
    {
        require_expected_throw(c.at("exception").get<std::string>(), [&]() { (void)fn(); });
        return;
    }
    try
    {
        const std::optional<std::string> actual = fn();
        if (kind == "null")
        {
            CHECK_FALSE(actual.has_value());
        }
        else
        {
            REQUIRE(kind == "value");
            REQUIRE(actual.has_value());
            CHECK(*actual == c.at("value").get<std::string>());
        }
    }
    catch (const std::exception& ex)
    {
        FAIL("unexpected exception: " << ex.what());
    }
}

std::map<std::string, std::string> properties_from_pairs(const nlohmann::json& pairs)
{
    std::map<std::string, std::string> result;
    for (const auto& pair : pairs)
        result[pair.at(0).get<std::string>()] = pair.at(1).get<std::string>();
    return result;
}

std::map<std::string, std::pair<std::string, std::string>> property_map_from_pairs(const nlohmann::json& pairs)
{
    std::map<std::string, std::pair<std::string, std::string>> result;
    for (const auto& pair : pairs)
        result[pair.at(0).get<std::string>()] = { pair.at(1).at(0).get<std::string>(), pair.at(1).at(1).get<std::string>() };
    return result;
}
} // namespace

TEST_CASE("rust_parity/css", "[rust_parity][css]")
{
    const auto root = fixture_root();
    REQUIRE_FALSE(root.empty());
    REQUIRE(std::filesystem::exists(root));

    SECTION("convert_from_hex fixtures")
    {
        const auto document = read_json(root / "convert_from_hex.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string color = c.at("color").get<std::string>();
            const int type = c.at("type").get<int>();
            INFO(color << " type=" << type);
            check_optional_result(c, [&]() { return head::css_parser::convert_from_hex(color, static_cast<head::color_type>(type)); });
        }
    }

    SECTION("convert_to_hex fixtures")
    {
        const auto document = read_json(root / "convert_to_hex.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string color = c.at("color").get<std::string>();
            const int type = c.at("type").get<int>();
            INFO(color << " type=" << type);
            check_optional_result(c, [&]() { return head::css_parser::convert_to_hex(color, static_cast<head::color_type>(type)); });
        }
    }

    SECTION("trim fixtures")
    {
        const auto document = read_json(root / "trim.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string input = c.at("input").get<std::string>();
            INFO("input=" << input);
            CHECK(head::css_parser::trim(input) == c.at("expected").get<std::string>());
        }
    }

    SECTION("shorthand fixtures")
    {
        const auto document = read_json(root / "shorthand.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string input = c.at("input").get<std::string>();
            INFO("input=" << input);
            CHECK(head::css_parser::expand_shorthand_hex(input) == c.at("expected").get<std::string>());
        }
    }

    SECTION("try_raw_parse fixtures")
    {
        const auto document = read_json(root / "try_raw_parse.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string input = c.at("input").get<std::string>();
            INFO("input=" << input);
            CHECK(static_cast<int>(head::css_parser::try_raw_parse(input)) == c.at("expected").get<int>());
        }
    }

    SECTION("parse_color fixtures")
    {
        const auto document = read_json(root / "parse_color.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string input = c.at("input").get<std::string>();
            INFO("input=" << input);
            CHECK(static_cast<int>(head::css_parser::parse_color(input)) == c.at("expected").get<int>());
        }
    }

    SECTION("extract_root_block fixtures")
    {
        const auto document = read_json(root / "extract_root_block.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string name = c.at("name").get<std::string>();
            const std::string input = c.at("input").get<std::string>();
            INFO(name);
            CHECK(head::css_parser::extract_root_block(input) == c.at("expected").get<std::string>());
        }
    }

    SECTION("parse_properties fixtures")
    {
        const auto document = read_json(root / "parse_properties.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string name = c.at("name").get<std::string>();
            const std::string block = c.at("block").get<std::string>();
            INFO(name);
            std::map<std::string, std::string> properties;
            std::map<std::string, std::pair<std::string, std::string>> propertyMap;
            head::css_parser::parse_properties(block, properties, propertyMap);

            const auto expectedProperties = properties_from_pairs(c.at("properties"));
            const auto expectedPropertyMap = property_map_from_pairs(c.at("propertyMap"));
            REQUIRE(properties == expectedProperties);
            REQUIRE(propertyMap == expectedPropertyMap);
        }

        std::map<std::string, std::string> properties = { { "--pre-existing", "#123" } };
        std::map<std::string, std::pair<std::string, std::string>> propertyMap = { { "--pre-existing", { "Pre", "Existing" } } };
        head::css_parser::parse_properties("--new: #fff;", properties, propertyMap);
        CHECK(properties.size() == 2);
        CHECK(properties.at("--pre-existing") == "#123");
        CHECK(properties.at("--new") == "#fff");
        CHECK(propertyMap.size() == 2);
        CHECK(propertyMap.at("--pre-existing") == std::make_pair(std::string("Pre"), std::string("Existing")));
        CHECK(propertyMap.at("--new") == std::make_pair(std::string(), std::string()));
    }

    SECTION("generate_color_metadata fixtures")
    {
        const auto document = read_json(root / "generate_color_metadata.json");
        const auto& cases = document.at("cases");
        REQUIRE_FALSE(cases.empty());
        for (const auto& c : cases)
        {
            const std::string name = c.at("name").get<std::string>();
            const auto properties = properties_from_pairs(c.at("properties"));
            const auto propertyMap = property_map_from_pairs(c.at("propertyMap"));
            INFO(name);
            const std::string kind = c.at("result").get<std::string>();
            if (kind == "throw")
            {
                require_expected_throw(
                    c.at("exception").get<std::string>(), [&]() { (void)head::css_parser::generate_color_metadata(properties, propertyMap); });
            }
            else
            {
                REQUIRE(kind == "value");
                const auto actual = head::css_parser::generate_color_metadata(properties, propertyMap);
                CHECK(actual.dump() == c.at("dump").get<std::string>());
            }
        }
    }

    SECTION("parse_root_colors theme fixtures")
    {
        const auto themes_dir = root / "themes";
        const auto stylesheets = sorted_files(themes_dir, ".css");
        REQUIRE(stylesheets.size() >= 10);

        for (const auto& css_path : stylesheets)
        {
            const auto base = themes_dir / css_path.stem();
            const auto json_path = base.string() + ".json";
            const auto err_path = base.string() + ".err";
            INFO(css_path.filename().string());
            if (std::filesystem::exists(json_path))
            {
                const auto expected = read_text(json_path);
                const auto actual = head::css_parser::parse_root_colors(css_path.string());
                CHECK(actual.dump() == expected);
            }
            else if (std::filesystem::exists(err_path))
            {
                const std::string expected = head::css_parser::trim(read_text(err_path));
                require_expected_throw(expected, [&]() { (void)head::css_parser::parse_root_colors(css_path.string()); });
            }
            else
            {
                FAIL("missing golden output for " << css_path.filename().string());
            }
        }

        const auto missing = root / "themes" / "definitely_missing_stylesheet.css";
        REQUIRE_FALSE(std::filesystem::exists(missing));
        const auto missing_result = head::css_parser::parse_root_colors(missing.string());
        CHECK(missing_result.is_array());
        CHECK(missing_result.empty());
        CHECK(missing_result.dump() == "[]");
    }
}
