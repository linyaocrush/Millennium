#include <catch2/catch_test_macros.hpp>

#include "millennium/theme_class_remapper.h"

#include <algorithm>
#include <atomic>
#include <filesystem>
#include <format>
#include <fstream>
#include <iterator>
#include <sstream>
#include <string>
#include <thread>
#include <unordered_set>
#include <utility>
#include <vector>

namespace
{
struct located_roots
{
    std::filesystem::path repo;
    std::filesystem::path fixtures;
};

located_roots locate_roots()
{
    std::vector<std::filesystem::path> starts;
    starts.push_back(std::filesystem::path(__FILE__).parent_path());
    starts.push_back(std::filesystem::current_path());

    for (auto base : starts) {
        std::error_code ec;
        base = std::filesystem::weakly_canonical(std::filesystem::absolute(base, ec), ec);
        if (ec) continue;
        for (int i = 0; i < 12; ++i) {
            const auto map = base / "src" / "class_maps" / "11255874.json";
            const auto fixtures = base / "tests" / "fixtures" / "rust_parity" / "class_remapper";
            if (std::filesystem::exists(map) && std::filesystem::exists(fixtures)) return { base, fixtures };
            if (base == base.parent_path()) break;
            base = base.parent_path();
        }
    }
    return {};
}

const located_roots& roots()
{
    static const located_roots value = locate_roots();
    return value;
}

std::string read_bin(const std::filesystem::path& path)
{
    std::ifstream stream(path, std::ios::binary);
    REQUIRE(stream.good());
    std::string data((std::istreambuf_iterator<char>(stream)), std::istreambuf_iterator<char>());
    REQUIRE((stream.good() || stream.eof()));
    return data;
}

std::unordered_set<std::string> read_live(const std::filesystem::path& path)
{
    std::unordered_set<std::string> live;
    const std::string raw = read_bin(path);
    size_t start = 0;
    while (start <= raw.size()) {
        const size_t end = raw.find('\n', start);
        std::string line = raw.substr(start, end == std::string::npos ? std::string::npos : end - start);
        if (!line.empty() && line.back() == '\r') line.pop_back();
        if (!line.empty()) live.insert(std::move(line));
        if (end == std::string::npos) break;
        start = end + 1;
    }
    return live;
}

std::vector<std::filesystem::path> list_files(const std::filesystem::path& directory, const std::string& extension)
{
    std::vector<std::filesystem::path> files;
    for (const auto& entry : std::filesystem::directory_iterator(directory)) {
        if (entry.is_regular_file() && entry.path().extension() == extension) files.push_back(entry.path());
    }
    std::sort(files.begin(), files.end());
    return files;
}

std::string stats_text(const theme_class_remapper::stats& value)
{
    return std::format("{} {} {}\n", value.remapped, value.expanded, value.unmapped);
}

std::string strip_trailing_newline(std::string text)
{
    if (!text.empty() && text.back() == '\n') text.pop_back();
    return text;
}

theme_class_remapper make_remapper(const std::string& table, const std::unordered_set<std::string>& live)
{
    return theme_class_remapper(
        [table]()
    {
        return table;
    }, [live]()
    {
        return live;
    });
}

std::filesystem::path make_steam_ui(const std::string& name, const std::string& index_html, bool with_nested)
{
    const auto root = std::filesystem::temp_directory_path() / name;
    std::filesystem::remove_all(root);
    std::filesystem::create_directories(root / "css" / "nested");
    std::ofstream(root / "index.html") << index_html;
    std::ofstream(root / "css" / "a.css") << ".cGtmpwuGgRg- { color: red; }";
    std::ofstream(root / "css" / "ignored.js") << ".not-a-css-class { color: red; }";
    if (with_nested) std::ofstream(root / "css" / "nested" / "b.css") << ".from-nested, .nested_2 { color: blue; }";
    return root;
}
} // namespace

TEST_CASE("rust_parity/class_remapper", "[rust_parity][class_remapper]")
{
    SECTION("rewrites fixture stylesheets byte for byte")
    {
        const auto& r = roots();
        REQUIRE_FALSE(r.fixtures.empty());
        const std::string map_table = read_bin(r.repo / "src" / "class_maps" / "11255874.json");
        const std::string edge_table = read_bin(r.fixtures / "tables" / "edge.json");

        struct scenario
        {
            std::filesystem::path css_dir;
            std::string table;
            std::filesystem::path live_path;
        };
        const std::vector<scenario> scenarios = {
            { r.fixtures / "css" / "real", map_table,  r.fixtures / "live" / "live_real.txt" },
            { r.fixtures / "css" / "edge", edge_table, r.fixtures / "live" / "live_edge.txt" },
        };

        for (const auto& item : scenarios) {
            const auto live = read_live(item.live_path);
            const auto files = list_files(item.css_dir, ".css");
            REQUIRE_FALSE(files.empty());
            for (const auto& file : files) {
                INFO("css fixture: " << file.filename().string());
                auto remapper = make_remapper(item.table, live);
                REQUIRE(remapper.active());
                theme_class_remapper::stats counters;
                const std::string output = remapper.rewrite(read_bin(file), &counters);
                REQUIRE(output == read_bin(file.parent_path() / (file.stem().string() + ".out")));
                REQUIRE(stats_text(counters) == read_bin(file.parent_path() / (file.stem().string() + ".stats")));
            }
        }
    }

    SECTION("rewrites fixture scripts byte for byte")
    {
        const auto& r = roots();
        REQUIRE_FALSE(r.fixtures.empty());
        const std::string map_table = read_bin(r.repo / "src" / "class_maps" / "11255874.json");
        const std::string edge_table = read_bin(r.fixtures / "tables" / "edge.json");

        struct scenario
        {
            std::filesystem::path js_dir;
            std::string table;
            std::filesystem::path live_path;
        };
        const std::vector<scenario> scenarios = {
            { r.fixtures / "js" / "real", map_table,  r.fixtures / "live" / "live_real.txt" },
            { r.fixtures / "js" / "edge", edge_table, r.fixtures / "live" / "live_edge.txt" },
        };

        for (const auto& item : scenarios) {
            const auto live = read_live(item.live_path);
            const auto files = list_files(item.js_dir, ".js");
            REQUIRE_FALSE(files.empty());
            for (const auto& file : files) {
                INFO("js fixture: " << file.filename().string());
                auto remapper = make_remapper(item.table, live);
                REQUIRE(remapper.active());
                const std::string input = read_bin(file);
                const std::string stem = file.stem().string();

                {
                    theme_class_remapper::stats counters;
                    const std::string output = remapper.rewrite_script(input, &counters, true);
                    REQUIRE(output == read_bin(file.parent_path() / (stem + ".expand.out")));
                    REQUIRE(stats_text(counters) == read_bin(file.parent_path() / (stem + ".expand.stats")));
                }
                {
                    theme_class_remapper::stats counters;
                    const std::string output = remapper.rewrite_script(input, &counters, false);
                    REQUIRE(output == read_bin(file.parent_path() / (stem + ".noexpand.out")));
                    REQUIRE(stats_text(counters) == read_bin(file.parent_path() / (stem + ".noexpand.stats")));
                }
            }
        }
    }

    SECTION("status strings and error branches")
    {
        const auto& r = roots();
        REQUIRE_FALSE(r.fixtures.empty());
        const std::string map_table = read_bin(r.repo / "src" / "class_maps" / "11255874.json");
        const std::string edge_table = read_bin(r.fixtures / "tables" / "edge.json");
        const auto live_edge = read_live(r.fixtures / "live" / "live_edge.txt");

        const auto read_table = [&](const std::string& name)
        {
            return read_bin(r.fixtures / "tables" / name);
        };

        struct exact_case
        {
            const char* name;
            std::string table;
            std::filesystem::path live_path;
        };
        const std::vector<exact_case> exact_cases = {
            { "real_active",     map_table,                         r.fixtures / "live" / "live_real.txt"       },
            { "real_outdated",   map_table,                         r.fixtures / "live" / "live_subset.txt"     },
            { "real_none_match", map_table,                         r.fixtures / "live" / "live_none_match.txt" },
            { "edge_active",     edge_table,                        r.fixtures / "live" / "live_edge.txt"       },
            { "missing_build",   read_table("missing_build.json"),  r.fixtures / "live" / "live_edge.txt"       },
            { "no_table",        std::string{},                     r.fixtures / "live" / "live_edge.txt"       },
            { "live_empty",      edge_table,                        r.fixtures / "live" / "live_empty.txt"      },
            { "empty_map",       read_table("empty_map.json"),      r.fixtures / "live" / "live_edge.txt"       },
            { "map_array",       read_table("map_array.json"),      r.fixtures / "live" / "live_edge.txt"       },
            { "map_wrong_type",  read_table("map_wrong_type.json"), r.fixtures / "live" / "live_edge.txt"       },
            { "map_string",      read_table("map_string.json"),     r.fixtures / "live" / "live_edge.txt"       },
            { "map_null",        read_table("map_null.json"),       r.fixtures / "live" / "live_edge.txt"       },
            { "multi_null",      read_table("multi_null.json"),     r.fixtures / "live" / "live_edge.txt"       },
            { "multi_array",     read_table("multi_array.json"),    r.fixtures / "live" / "live_edge.txt"       },
            { "names_array",     read_table("names_array.json"),    r.fixtures / "live" / "live_edge.txt"       },
            { "names_null",      read_table("names_null.json"),     r.fixtures / "live" / "live_edge.txt"       },
            { "build_float",     read_table("build_float.json"),    r.fixtures / "live" / "live_edge.txt"       },
            { "build_big",       read_table("build_big.json"),      r.fixtures / "live" / "live_edge.txt"       },
        };

        for (const auto& item : exact_cases) {
            INFO("status case: " << item.name);
            auto remapper = make_remapper(item.table, read_live(item.live_path));
            const std::string expected = read_bin(r.fixtures / "status" / (std::string(item.name) + ".status"));
            REQUIRE(remapper.status() + "\n" == expected);
            CHECK(&remapper.status() == &remapper.status());
            CHECK(remapper.active() == expected.starts_with("active"));
        }

        const char* error_status_cases[] = { "bad_json",         "missing_map",  "map_value_wrong_type", "map_number", "wrong_build_type",
                                             "multi_wrong_type", "multi_string", "names_missing",        "root_array" };
        for (const char* name : error_status_cases) {
            INFO("error status case: " << name);
            const std::string prefix = read_bin(r.fixtures / "status" / (std::string(name) + ".prefix"));
            auto remapper = make_remapper(read_table(std::string(name) + ".json"), live_edge);
            const std::string status = remapper.status();
            REQUIRE(status.starts_with(prefix));
            REQUIRE(status.size() > prefix.size());
            CHECK_FALSE(remapper.active());
        }

        {
            theme_class_remapper throwing_table(
                []() -> std::string
            {
                throw std::runtime_error("table loader exploded");
            }, [live_edge]()
            {
                return live_edge;
            });
            CHECK_FALSE(throwing_table.active());
            CHECK(throwing_table.status() == "inactive, failed to load the class table: table loader exploded");
        }
        {
            theme_class_remapper throwing_live(
                [edge_table]()
            {
                return edge_table;
            }, []() -> std::unordered_set<std::string>
            {
                throw std::runtime_error("live loader exploded");
            });
            CHECK_FALSE(throwing_live.active());
            // The original propagated live-loader exceptions out of active(); the shim keeps
            // the remapper inactive and reports the error through status instead.
            CHECK(throwing_live.status().starts_with("inactive, failed to load the class table: "));
            CHECK(throwing_live.status().find("live loader exploded") != std::string::npos);
        }
        {
            theme_class_remapper throwing_unknown(
                []() -> std::string
            {
                throw 42;
            }, [live_edge]()
            {
                return live_edge;
            });
            CHECK_FALSE(throwing_unknown.active());
            CHECK(throwing_unknown.status().starts_with("inactive, failed to load the class table: "));
        }
    }

    SECTION("scans class tokens from fixtures")
    {
        const auto& r = roots();
        REQUIRE_FALSE(r.fixtures.empty());
        const auto files = list_files(r.fixtures / "scan", ".css");
        REQUIRE_FALSE(files.empty());
        for (const auto& file : files) {
            INFO("scan fixture: " << file.filename().string());
            const auto found = theme_class_remapper::scan_class_tokens(read_bin(file));
            std::vector<std::string> sorted(found.begin(), found.end());
            std::sort(sorted.begin(), sorted.end());
            std::string expected;
            for (const auto& token : sorted)
                expected += token + "\n";
            REQUIRE(expected == read_bin(file.parent_path() / (file.stem().string() + ".tokens")));
        }
    }

    SECTION("edge behaviors and inactive handling")
    {
        const auto& r = roots();
        REQUIRE_FALSE(r.fixtures.empty());
        const std::string edge_table = read_bin(r.fixtures / "tables" / "edge.json");
        const auto live_edge = read_live(r.fixtures / "live" / "live_edge.txt");

        auto remapper = make_remapper(edge_table, live_edge);
        REQUIRE(remapper.active());

        {
            const std::string css = ".gpfocus, .gpfocuswithin, .Focusable, .Panel { a: b }";
            CHECK(remapper.rewrite(css) == css);
            const std::string camel = ".BroadcastDetailsSection { a: b }";
            theme_class_remapper::stats counters;
            CHECK(remapper.rewrite(camel, &counters) == camel);
            CHECK(counters.unmapped == 0);
        }
        {
            // Avoid a live readable name here: expansions that preserve the literal live class
            // are intentionally not idempotent in the original algorithm.
            const std::string css = "._3gY0aBuNR8_NPTpXIYfkby .Title .Solo { animation: _3gY0aBuNR8_NPTpXIYfkby 1s; }";
            const std::string once = remapper.rewrite(css);
            CHECK(remapper.rewrite(once) == once);
        }
        {
            theme_class_remapper::stats counters = { 7, 7, 7 };
            CHECK(remapper.rewrite("", &counters).empty());
            CHECK(stats_text(counters) == "0 0 0\n");
            CHECK(remapper.rewrite_script("", &counters).empty());
            CHECK(stats_text(counters) == "0 0 0\n");
            CHECK(remapper.rewrite_script("q('.Title');", nullptr, false) == "q('.Title');");
            CHECK(remapper.rewrite("._3gY0aBuNR8_NPTpXIYfkby{a:b}", nullptr) == ".cGtmpwuGgRg-{a:b}");
        }
        {
            const char raw[] = { '.', '\0', '\xff', ' ', '{', ' ', 'c', 'o', 'l', 'o', 'r', ':', ' ', 'r', 'e', 'd', ' ', '}' };
            const std::string binary(raw, sizeof(raw));
            CHECK(remapper.rewrite(binary) == binary);
            CHECK(remapper.rewrite_script(binary, nullptr, true) == binary);
            CHECK(theme_class_remapper::scan_class_tokens("") == std::unordered_set<std::string>{});
            CHECK(theme_class_remapper::scan_directory("/nonexistent/millennium/dir").empty());
        }
        {
            auto inactive = make_remapper(std::string{}, live_edge);
            REQUIRE_FALSE(inactive.active());
            const std::string css = "._3gY0aBuNR8_NPTpXIYfkby{a:b}";
            theme_class_remapper::stats counters = { 1, 2, 3 };
            CHECK(inactive.rewrite(css, &counters) == css);
            CHECK(stats_text(counters) == "0 0 0\n");
            const std::string script = "q('._3gY0aBuNR8_NPTpXIYfkby .Title')";
            counters = { 1, 2, 3 };
            CHECK(inactive.rewrite_script(script, &counters) == script);
            CHECK(stats_text(counters) == "0 0 0\n");
        }
        {
            auto outdated = make_remapper(read_bin(r.repo / "src" / "class_maps" / "11255874.json"), read_live(r.fixtures / "live" / "live_subset.txt"));
            REQUIRE(outdated.active());
            CHECK(outdated.status().starts_with("active for table build 11255874 (20/9816 mapped classes present"));
            CHECK(outdated.status().find("out of date") != std::string::npos);
            const std::string once = outdated.rewrite(".Title { a: b }");
            CHECK_FALSE(once.empty());
        }
    }

    SECTION("directory and steam ui scanning")
    {
        {
            const auto root = make_steam_ui("millennium_rust_parity_remap_ui", "<script type=\"module\" src=\"/library.js\"></script>", true);
            const auto found = theme_class_remapper::scan_steam_ui(root);
            CHECK(found.contains("cGtmpwuGgRg-"));
            CHECK(found.contains("from-nested"));
            CHECK(found.contains("nested_2"));
            CHECK_FALSE(found.contains("not-a-css-class"));
            CHECK(theme_class_remapper::scan_directory(root).contains("from-nested"));
            std::filesystem::remove_all(root);
        }
        {
            const auto root = make_steam_ui("millennium_rust_parity_remap_webpack", "<script defer=\"defer\" src=\"/library.js\"></script>", false);
            CHECK(theme_class_remapper::scan_steam_ui(root).empty());
            auto remapper = theme_class_remapper(
                [table = read_bin(roots().fixtures / "tables" / "edge.json")]()
            {
                return table;
            }, [root]()
            {
                return theme_class_remapper::scan_steam_ui(root);
            });
            CHECK_FALSE(remapper.active());
            std::filesystem::remove_all(root);
        }
        {
            const auto root = make_steam_ui("millennium_rust_parity_remap_single_quote", "<script type='module' src=\"/library.js\"></script>", false);
            CHECK(theme_class_remapper::scan_steam_ui(root).empty());
            std::filesystem::remove_all(root);
        }
        CHECK(theme_class_remapper::scan_steam_ui("/nonexistent/steamui").empty());
    }

    SECTION("concurrent rewrite and lazy initialization")
    {
        const auto& r = roots();
        REQUIRE_FALSE(r.fixtures.empty());
        const std::string edge_table = read_bin(r.fixtures / "tables" / "edge.json");
        const auto live_edge = read_live(r.fixtures / "live" / "live_edge.txt");
        const std::string expected_status = strip_trailing_newline(read_bin(r.fixtures / "status" / "edge_active.status"));
        const std::string css_input = read_bin(r.fixtures / "css" / "edge" / "edge_css_features.css");
        const std::string css_expected = read_bin(r.fixtures / "css" / "edge" / "edge_css_features.out");
        const std::string js_input = read_bin(r.fixtures / "js" / "edge" / "edge_script.js");
        const std::string js_expected = read_bin(r.fixtures / "js" / "edge" / "edge_script.expand.out");
        const std::string js_expected_flat = read_bin(r.fixtures / "js" / "edge" / "edge_script.noexpand.out");

        const auto parse_stats = [](const std::string& text)
        {
            theme_class_remapper::stats value;
            std::istringstream stream(text);
            REQUIRE(static_cast<bool>(stream >> value.remapped >> value.expanded >> value.unmapped));
            return value;
        };
        const auto css_stats = parse_stats(read_bin(r.fixtures / "css" / "edge" / "edge_css_features.stats"));
        const auto js_stats = parse_stats(read_bin(r.fixtures / "js" / "edge" / "edge_script.expand.stats"));
        const auto js_stats_flat = parse_stats(read_bin(r.fixtures / "js" / "edge" / "edge_script.noexpand.stats"));

        {
            auto shared = make_remapper(edge_table, live_edge);
            REQUIRE(shared.active());
            constexpr int thread_count = 8;
            constexpr int iterations = 50;
            std::atomic<int> failures = 0;
            std::vector<std::thread> workers;
            workers.reserve(thread_count);
            for (int t = 0; t < thread_count; ++t) {
                workers.emplace_back([&, t]()
                {
                    try {
                        for (int iteration = 0; iteration < iterations; ++iteration) {
                            if (!shared.active()) ++failures;
                            if (shared.status() != expected_status) ++failures;

                            theme_class_remapper::stats st;
                            const std::string css_out = shared.rewrite(css_input, &st);
                            if (css_out != css_expected || st.remapped != css_stats.remapped || st.expanded != css_stats.expanded || st.unmapped != css_stats.unmapped) ++failures;

                            const bool expand = ((t + iteration) % 2) == 0;
                            const std::string js_out = shared.rewrite_script(js_input, &st, expand);
                            const auto& expected_stats = expand ? js_stats : js_stats_flat;
                            if (js_out != (expand ? js_expected : js_expected_flat) || st.remapped != expected_stats.remapped || st.expanded != expected_stats.expanded ||
                                st.unmapped != expected_stats.unmapped) {
                                ++failures;
                            }
                        }
                    } catch (...) {
                        ++failures;
                    }
                });
            }
            for (auto& worker : workers)
                worker.join();
            CHECK(failures.load() == 0);
        }
        {
            std::atomic<int> table_calls = 0;
            std::atomic<int> live_calls = 0;
            theme_class_remapper fresh(
                [&]() -> std::string
            {
                table_calls.fetch_add(1);
                return edge_table;
            }, [&]() -> std::unordered_set<std::string>
            {
                live_calls.fetch_add(1);
                return live_edge;
            });

            constexpr int thread_count = 8;
            std::atomic<int> ready = 0;
            std::atomic<bool> go = false;
            std::atomic<int> failures = 0;
            std::vector<std::thread> workers;
            workers.reserve(thread_count);
            for (int t = 0; t < thread_count; ++t) {
                workers.emplace_back([&, t]()
                {
                    ready.fetch_add(1);
                    while (!go.load()) {
                    }
                    try {
                        for (int iteration = 0; iteration < 10; ++iteration) {
                            if ((t + iteration) % 2 == 0) {
                                if (fresh.status() != expected_status) ++failures;
                            } else if (!fresh.active()) {
                                ++failures;
                            }
                            theme_class_remapper::stats st;
                            if (fresh.rewrite(css_input, &st) != css_expected) ++failures;
                            if (st.remapped != css_stats.remapped || st.expanded != css_stats.expanded || st.unmapped != css_stats.unmapped) ++failures;
                            if (fresh.rewrite_script(js_input, &st, true) != js_expected) ++failures;
                            if (st.remapped != js_stats.remapped || st.expanded != js_stats.expanded || st.unmapped != js_stats.unmapped) ++failures;
                        }
                    } catch (...) {
                        ++failures;
                    }
                });
            }
            while (ready.load() < thread_count) {
            }
            go.store(true);
            for (auto& worker : workers)
                worker.join();

            CHECK(failures.load() == 0);
            CHECK(table_calls.load() == 1);
            CHECK(live_calls.load() == 1);
            CHECK(fresh.status() == expected_status);
        }
    }
} // TEST_CASE rust_parity/class_remapper
