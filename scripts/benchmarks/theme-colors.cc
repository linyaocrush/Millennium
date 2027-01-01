// Offline Release benchmark. The CMake millennium_theme_colors_benchmark target
// links the production CONFIG accessor, C++ color shim and aggregate Rust library.
#include "head/css_parser.h"
#include "head/default_cfg.h"
#include "millennium/config.h"
#include "millennium/environment.h"

#include <algorithm>
#include <chrono>
#include <filesystem>
#include <format>
#include <iostream>
#include <stdexcept>
#include <vector>

namespace
{
std::filesystem::path config_root;
size_t checksum = 0;

nlohmann::json old_get_colors()
{
    if (!CONFIG.get({ "themes", "themeColors", "benchmark" }).is_object()) return ":root {}";
    const auto colors = CONFIG.get({ "themes", "themeColors", "benchmark" });
    std::string root = ":root {";
    for (const auto& [name, value] : colors.items()) {
        if (!value.is_string()) continue;
        const auto text = value.get<std::string>();
        if (!text.empty()) root += std::format("{}: {};", name, text);
    }
    root += "}";
    return root;
}

nlohmann::json new_get_colors()
{
    return head::css_parser::generate_theme_colors_css(CONFIG.get({ "themes", "themeColors", "benchmark" }));
}

template <typename Before, typename After> void compare(const std::string& label, size_t iterations, Before before, After after)
{
    const auto measure = [&](const auto& operation)
    {
        const auto started = std::chrono::steady_clock::now();
        for (size_t iteration = 0; iteration < iterations; ++iteration)
            checksum += operation();
        return std::chrono::duration<double, std::micro>(std::chrono::steady_clock::now() - started).count() / static_cast<double>(iterations);
    };
    for (size_t warmup = 0; warmup < 5; ++warmup) {
        measure(before);
        measure(after);
    }
    std::vector<double> old_samples, new_samples;
    for (size_t sample = 0; sample < 31; ++sample) {
        if (sample % 2 == 0) {
            old_samples.push_back(measure(before));
            new_samples.push_back(measure(after));
        } else {
            new_samples.push_back(measure(after));
            old_samples.push_back(measure(before));
        }
    }
    std::cout << label << " iterations=" << iterations << " samples_us before=[";
    for (const auto sample : old_samples)
        std::cout << sample << ',';
    std::cout << "] after=[";
    for (const auto sample : new_samples)
        std::cout << sample << ',';
    std::sort(old_samples.begin(), old_samples.end());
    std::sort(new_samples.begin(), new_samples.end());
    std::cout << "] median/p95 before=" << old_samples[15] << '/' << old_samples[29] << "us after=" << new_samples[15] << '/' << new_samples[29] << "us\n";
}
} // namespace

std::string platform::environment::get(std::string)
{
    return config_root.string();
}

int main()
{
    try {
        config_root = std::filesystem::temp_directory_path() / ("millennium-color-bench-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
        std::filesystem::create_directories(config_root);
        auto& config = CONFIG;
        config.shutdown_writer();
        std::cout << "5 warmups, 31 alternating samples; real CONFIG get + JSON snapshot + C ABI packing/render/copy/free + JSON string. No HTTP/CEF/Steam.\n";
        for (const size_t count : { size_t(0), size_t(8), size_t(128), size_t(1024) }) {
            auto colors = nlohmann::json::object();
            for (size_t index = 0; index < count; ++index)
                colors[std::format("--color-{:04}", index)] = "rgba(20, 40, 60, 0.75)";
            config.set({ "themes", "themeColors", "benchmark" }, colors, true);
            if (old_get_colors() != new_get_colors()) throw std::runtime_error("theme color output mismatch");
            compare(std::format("theme-colors count={}", count), count <= 8 ? 1000 : 100,
                    []
            {
                return old_get_colors().get_ref<const std::string&>().size();
            }, []
            {
                return new_get_colors().get_ref<const std::string&>().size();
            });
        }
        // Candidate audit: compare the existing in-place merge against only the
        // input serialization required by a JSON ABI. Parsing/output are extra.
        const auto defaults = head::get_default_config();
        auto current = defaults;
        compare("default-config existing merge vs JSON-input-serialization lower-bound", 1000,
                [&]
        {
            config.merge_default_config(current, defaults, "");
            return current.size();
        }, [&]
        {
            return current.dump().size() + defaults.dump().size();
        });
        if (checksum == 0) throw std::runtime_error("benchmark produced no output");
        std::filesystem::remove_all(config_root);
        return 0;
    } catch (const std::exception& error) {
        std::cerr << error.what() << '\n';
        return 1;
    }
}
