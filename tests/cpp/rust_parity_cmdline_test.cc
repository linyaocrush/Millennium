#include "millennium/cmdline_parser.h"

#include <catch2/catch_test_macros.hpp>

TEST_CASE("cmdline_parser: parses tokens and strips quotes", "[cmdline_parser]")
{
    command basic("  steamwebhelper.exe   -cef    --flag  ");
    CHECK(basic.exec == "steamwebhelper.exe");
    REQUIRE(basic.params.size() == 2);
    CHECK(basic.params[0] == "-cef");
    CHECK(basic.params[1] == "--flag");
    CHECK(basic.executable() == "steamwebhelper.exe");

    command quoted("\"C:\\Program Files\\Steam\\steam.exe\" \"-path=x y\" tail");
    CHECK(quoted.exec == "C:\\Program Files\\Steam\\steam.exe");
    REQUIRE(quoted.params.size() == 2);
    CHECK(quoted.params[0] == "-path=x y");
    CHECK(quoted.params[1] == "tail");
    CHECK(quoted.executable() == "steam.exe");

    command empty_quoted("cmd \"\" next");
    REQUIRE(empty_quoted.params.size() == 1);
    CHECK(empty_quoted.params[0] == "next");

    command null_cmd(nullptr);
    CHECK(null_cmd.exec.empty());
    CHECK(null_cmd.params.empty());
}

TEST_CASE("cmdline_parser: mutates parameters and rebuilds command", "[cmdline_parser]")
{
    command line("steam.exe -old value");
    line.ensure_param("-old", "updated");
    REQUIRE(line.params.size() == 2);
    CHECK(line.params[0] == "-old=updated");
    CHECK(line.params[1] == "value");

    line.ensure_param("-new");
    REQUIRE(line.params.size() == 3);
    CHECK(line.params[0] == "-new");

    line.remove_param("-old");
    REQUIRE(line.params.size() == 2);
    CHECK(line.params[0] == "-new");
    CHECK(line.params[1] == "value");

#ifdef _WIN32
    CHECK(line.build() == "steam.exe -new value");
#else
    CHECK(line.build() == "steam.exe -new value");
#endif
}
