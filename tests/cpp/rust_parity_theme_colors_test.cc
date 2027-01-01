#include "head/css_parser.h"

#include <catch2/catch_test_macros.hpp>
#include <format>
#include <string>
#include <vector>

namespace
{
// The pre-migration get_colors implementation, retained only as a test oracle.
std::string reference_theme_colors(const nlohmann::json& colors)
{
    if (!colors.is_object()) return ":root {}";
    std::string root = ":root {";
    for (const auto& [color, value] : colors.items()) {
        if (!value.is_string()) continue;
        const std::string color_value = value.get<std::string>();
        if (color_value.empty()) continue;
        root += std::format("{}: {};", color, color_value);
    }
    root += "}";
    return root;
}

} // namespace

TEST_CASE("Saved theme color CSS preserves object order and raw text", "[rust][theme_colors]")
{
    std::vector<nlohmann::json> inputs = { nullptr, true, 7, "text", nlohmann::json::array(), nlohmann::json::object() };
    inputs.push_back({
        { "--z", "rgb(1, 2, 3)" },
        { "--empty", "" },
        { "--space", " " },
        { "--number", 1 },
        { "--boolean", false },
        { "--null", nullptr },
        { "--object", nlohmann::json::object() },
        { "--array", nlohmann::json::array() },
        { "--a", "#aabbcc" },
        { "--unicode-颜色", "颜色\"\\;" },
        { std::string("--nul\0name", 10), std::string("value\0text", 10) },
        { "", "value" },
    });
    for (const auto& colors : inputs) {
        CAPTURE(colors);
        REQUIRE(head::css_parser::generate_theme_colors_css(colors) == reference_theme_colors(colors));
    }
}

TEST_CASE("Saved theme color CSS matches legacy output for mixed large maps", "[rust][theme_colors]")
{
    for (const size_t count : { size_t(1), size_t(128), size_t(1024) }) {
        auto colors = nlohmann::json::object();
        for (size_t index = count; index > 0; --index) {
            const auto name = std::format("--color-{:04}", index);
            if (index % 7 == 0)
                colors[name] = nullptr;
            else if (index % 5 == 0)
                colors[name] = index;
            else if (index % 3 == 0)
                colors[name] = "";
            else
                colors[name] = "rgba(20, 40, 60, 0.75)";
        }
        CAPTURE(count);
        REQUIRE(head::css_parser::generate_theme_colors_css(colors) == reference_theme_colors(colors));
    }
}
