#include "head/store_state.h"
#include <catch2/catch_test_macros.hpp>

using nlohmann::json;

TEST_CASE("Store installation state follows scanner removals rather than saved sources", "[store][state]")
{
    const json sources = json::array({
        { { "id", "github:owner/repo" }, { "kind", "plugin" }, { "localName", "example" }, { "owner", "Owner" }, { "repo", "Repo" }, { "revision", "v1" } }
    });
    const json plugins = json::array({
        { { "data", { { "name", "example" }, { "common_name", "Example" } } }, { "enabled", true } }
    });
    const auto before = head::store::installed_snapshot(plugins, json::array(), sources);
    REQUIRE(before.size() == 1);
    CHECK(before[0]["sourceId"] == "github:owner/repo");
    CHECK(before[0]["enabled"] == true);
    CHECK(head::store::installed_snapshot(json::array(), json::array(), sources).empty());
    auto disabled = plugins;
    disabled[0]["enabled"] = false;
    CHECK(head::store::installed_snapshot(disabled, json::array(), sources)[0]["enabled"] == false);
}

TEST_CASE("Store source associations remain scoped by kind and installed name", "[store][state]")
{
    const json sources = json::array({
        { { "id", "github:owner/repo" }, { "kind", "plugin" }, { "localName", "same" }, { "owner", "owner" }, { "repo", "repo" } }
    });
    const json manifest = {
        { "name",   "Theme"                                            },
        { "github", { { "owner", "theme" }, { "repo_name", "theme" } } }
    };
    const json themes = json::array({
        { { "native", "same" }, { "data", manifest } }
    });
    const auto snapshot = head::store::installed_snapshot(json::array(), themes, sources);
    REQUIRE(snapshot.size() == 1);
    CHECK_FALSE(snapshot[0].contains("sourceId"));
    CHECK(snapshot[0]["owner"] == "theme");
    CHECK(snapshot[0]["repo"] == "theme");
    CHECK(head::store::repository_key("Owner", "Repo") == head::store::repository_key("owner", "repo"));
    CHECK(head::store::repository_key("", "repo").empty());
}

TEST_CASE("Store theme activation follows the configured directory across switches", "[store][state]")
{
    const json themes = json::array({
        { { "native", "first" },  { "data", { { "name", "Shared display name" } } } },
        { { "native", "second" }, { "data", { { "name", "Shared display name" } } } }
    });
    const json plugins = json::array({
        { { "data", { { "name", "first" } } }, { "enabled", false } }
    });
    const auto first = head::store::installed_snapshot(plugins, themes, json::array(), "first");
    REQUIRE(first.size() == 3);
    CHECK_FALSE(first[0]["enabled"].get<bool>());
    CHECK(first[1]["enabled"] == true);
    CHECK(first[2]["enabled"] == false);

    const auto second = head::store::installed_snapshot(plugins, themes, json::array(), "second");
    CHECK(second[1]["enabled"] == false);
    CHECK(second[2]["enabled"] == true);
    for (const auto* active : { "default", "missing", "Shared display name", "" }) {
        const auto snapshot = head::store::installed_snapshot(plugins, themes, json::array(), active);
        CHECK(snapshot[1]["enabled"] == false);
        CHECK(snapshot[2]["enabled"] == false);
    }
    CHECK(head::store::installed_snapshot(plugins, json::array(), json::array(), "first").size() == 1);
}

TEST_CASE("Store registry excludes download URLs and untrusted metadata", "[store][state]")
{
    const auto safe = head::store::public_source({
        { "id", "example" },
        { "kind", "plugin" },
        { "downloadUrl", "https://attacker.invalid/a.zip" },
        { "digest", "untrusted" },
        { "localName", 123 },
        { "name", std::string(2048, 'x') }
    });
    CHECK(safe["id"] == "example");
    CHECK_FALSE(safe.contains("downloadUrl"));
    CHECK_FALSE(safe.contains("digest"));
    CHECK_FALSE(safe.contains("localName"));
    CHECK_FALSE(safe.contains("name"));
    CHECK(head::store::installed_snapshot(json::array({ nullptr, "bad", json::object() }), json::array(), json::array()).empty());
}

TEST_CASE("Malformed local display metadata does not break store status", "[store][state]")
{
    const auto plugins = json::array({
        { { "data", { { "name", "example" }, { "common_name", 3 } } }, { "enabled", "invalid" } },
        { { "data", { { "name", "core" } } } },
        { { "data", { { "name", "__internal__" } } } }
    });
    const auto sources = json::array({
        { { "kind", 3 }, { "localName", "example" } }
    });
    const auto snapshot = head::store::installed_snapshot(plugins, json::array(), sources);
    REQUIRE(snapshot.size() == 1);
    CHECK(snapshot[0]["name"] == "example");
    CHECK(snapshot[0]["enabled"] == false);
}
