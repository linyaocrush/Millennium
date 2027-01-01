#include "head/store_catalog.h"

#include <catch2/catch_test_macros.hpp>
#include <stdexcept>

using head::store::catalog;
using head::store::json;

namespace
{
json plugin_detail()
{
    return {
        { "id",            "abcdefghijkl"                                                                  },
        { "pluginJson",    { { "name", "example" }, { "common_name", "Example" }, { "author", "Author" } } },
        { "hasValidBuild", true                                                                            },
        { "downloadUrl",   "/api/v1/plugins/download?id=abcdefghijkl&n=example.star"                       },
        { "fileSize",      1024                                                                            }
    };
}

json theme_detail()
{
    return {
        { "id",        "abcdefghijklmnopqrst"                                                },
        { "name",      "Theme"                                                               },
        { "skin_data", { { "github", { { "owner", "author" }, { "repo_name", "theme" } } } } },
        { "downloads", 42                                                                    },
        { "tags",      { "dark", { { "name", "minimal" } } }                                 }
    };
}
} // namespace

TEST_CASE("Store parses public theme and plugin metadata", "[store][catalog]")
{
    const auto themes = head::store::parse_catalog("theme", {
                                                                { "data", json::array({ theme_detail() }) }
    });
    REQUIRE(themes.size() == 1);
    CHECK(themes[0]["owner"] == "author");
    CHECK(themes[0]["repo"] == "theme");
    CHECK(themes[0]["tags"] == json::array({ "dark", "minimal" }));
    CHECK(themes[0]["downloads"] == 42);
    CHECK(themes[0]["official"] == true);
    CHECK(themes[0]["webUrl"] == "https://steambrew.app/theme?id=abcdefghijklmnopqrst");
    const auto plugin = head::store::parse_detail("plugin", "abcdefghijkl", plugin_detail());
    CHECK(plugin["name"] == "Example");
    CHECK(plugin["pluginName"] == "example");
    CHECK(plugin["author"] == "Author");
    CHECK(plugin["size"] == 1024);
    CHECK(plugin["webUrl"] == "https://steambrew.app/plugin?id=abcdefghijkl");
}

TEST_CASE("Store rejects malformed and unsafe catalog responses", "[store][catalog]")
{
    CHECK_THROWS(head::store::parse_catalog("theme", json::object()));
    CHECK_THROWS(head::store::parse_catalog("theme", {
                                                         { "error", "failed" }
    }));
    CHECK_THROWS(head::store::parse_catalog("plugin", json::array({ "invalid" })));
    CHECK_THROWS(head::store::parse_detail("plugin", "../../etc", plugin_detail()));
    CHECK_THROWS(head::store::parse_detail("plugin", "other", plugin_detail()));
    CHECK_THROWS(head::store::parse_catalog("invalid", json::array()));
    auto plugin = plugin_detail();
    plugin["pluginJson"]["name"] = "../escape";
    CHECK_THROWS(head::store::parse_detail("plugin", "abcdefghijkl", plugin));
    CHECK_FALSE(head::store::valid_catalog_id("id?query=value"));
    CHECK_FALSE(head::store::valid_catalog_id(""));
}

TEST_CASE("Store parses the public v2 theme statistics and commit envelope", "[store][catalog]")
{
    const json response = {
        { "name",         "BlueArchive"                                                                                                                                             },
        { "description",  "BlueArchive Steam theme"                                                                                                                                 },
        { "read_me",      "# Theme\n<img src=\"https://raw.githubusercontent.com/author/theme/main/cover.png\" width=\"711px\">"                                                    },
        { "header_image", "https://raw.githubusercontent.com/author/theme/main/cover.png"                                                                                           },
        { "commit_data",  { { "oid", "7255a0e4da66cab3845adec6bc1fab999e06afe7" }, { "committedDate", "2026-12-20T19:18:14Z" } }                                                    },
        { "data",         { { "id", "1wwKwvHrFuzMs7Kb1Uzu" }, { "download", 39188 }, { "github", { { "owner", "author" }, { "repo", "theme" } } } }                                 },
        { "skin_data",    { { "name", "BlueArchive" }, { "author", "Author" }, { "tags", { "Blue", "Light" } }, { "github", { { "owner", "author" }, { "repo_name", "theme" } } } } }
    };
    const auto list = head::store::parse_catalog("theme", json::array({ response }));
    REQUIRE(list.size() == 1);
    CHECK(list[0]["id"] == "1wwKwvHrFuzMs7Kb1Uzu");
    CHECK(list[0]["downloads"] == 39188);
    CHECK(list[0]["image"] == response["header_image"]);
    CHECK(list[0]["tags"] == json::array({ "Blue", "Light" }));
    const auto detail = head::store::parse_detail("theme", "1wwKwvHrFuzMs7Kb1Uzu", response);
    CHECK(detail["name"] == "BlueArchive");
    CHECK(detail["owner"] == "author");
    CHECK(detail["readme"] == response["read_me"]);
    CHECK(detail["commit"] == response["commit_data"]["oid"]);
    CHECK(detail["updatedAt"] == response["commit_data"]["committedDate"]);
}

TEST_CASE("Store preserves the public plugin repository and full download identity", "[store][catalog]")
{
    auto response = plugin_detail();
    response["repoOwner"] = "author";
    response["repoName"] = "Custom-buttons";
    response["downloadCount"] = 303;
    response["commitDate"] = "2026-12-01T00:00:00Z";
    response["initCommitId"] = "e0c2bd7fc690f0904b458372dff88d00072b4798";
    response["commitId"] = "latest-commit";
    response["readme"] = "# Example";
    response["downloadUrl"] = "/api/v1/plugins/download/?id=e0c2bd7fc690f0904b458372dff88d00072b4798&n=Custom-buttons.star";
    catalog data([&](const std::string&)
    {
        return response.dump();
    });
    const auto item = data.resolve_install("plugin", "abcdefghijkl");
    CHECK(item["owner"] == "author");
    CHECK(item["repo"] == "Custom-buttons");
    CHECK(item["initCommitId"] == response["initCommitId"]);
    CHECK(item["commit"] == "latest-commit");
    CHECK(item["updatedAt"] == response["commitDate"]);
    CHECK(item["downloads"] == 303);
    CHECK(item["downloadUrl"] == "https://steambrew.app" + response["downloadUrl"].get<std::string>());
}

TEST_CASE("Store caches results and preserves stale catalog on refresh failure", "[store][catalog]")
{
    int requests = 0;
    bool fail = false;
    catalog data([&](const std::string& url)
    {
        ++requests;
        CHECK(url == "https://steambrew.app/api/v2");
        if (fail) throw std::runtime_error("HTTP 503");
        return json::array({ theme_detail() }).dump();
    });
    CHECK(data.list("theme")["items"].size() == 1);
    CHECK(data.list("theme")["stale"] == false);
    CHECK(requests == 1);
    fail = true;
    const auto stale = data.list("theme", true);
    CHECK(stale["stale"] == true);
    CHECK(stale["items"].size() == 1);
    CHECK(stale["error"] == "HTTP 503");
    CHECK(requests == 2);
}

TEST_CASE("Store resolves official downloads server side and rejects external URLs", "[store][catalog]")
{
    auto detail = plugin_detail();
    catalog data([&](const std::string& url)
    {
        CHECK(url == "https://steambrew.app/api/v1/plugin/abcdefghijkl");
        return detail.dump();
    });
    CHECK(data.resolve_install("plugin", "abcdefghijkl")["downloadUrl"] == "https://steambrew.app/api/v1/plugins/download?id=abcdefghijkl&n=example.star");
    detail["downloadUrl"] = "https://evil.example/plugin.zip";
    CHECK_THROWS(data.resolve_install("plugin", "abcdefghijkl"));
    detail = plugin_detail();
    detail["fileSize"] = 1024ULL * 1024 * 1024;
    CHECK_THROWS(data.resolve_install("plugin", "abcdefghijkl"));
    detail = plugin_detail();
    detail["hasValidBuild"] = false;
    CHECK_THROWS(data.resolve_install("plugin", "abcdefghijkl"));
}

TEST_CASE("Store obtains README from fixed GitHub metadata route", "[store][catalog]")
{
    catalog data([](const std::string& url)
    {
        if (url == "https://steambrew.app/api/v2/details/abcdefghijklmnopqrst") return theme_detail().dump();
        CHECK(url == "https://api.github.com/repos/author/theme/readme");
        return json({
                        { "encoding", "base64"           },
                        { "content",  "IyBU\naGVtZQ==\n" },
                        { "path",     "docs/README.md"   }
        })
            .dump();
    });
    const auto detail = data.detail("theme", "abcdefghijklmnopqrst");
    CHECK(detail["readme"] == "# Theme");
    CHECK(detail["readmeBaseUrl"] == "https://raw.githubusercontent.com/author/theme/HEAD/docs/");
}

TEST_CASE("Store uses the official download counter endpoint", "[store][catalog]")
{
    int requests = 0;
    catalog data([&](const std::string& url)
    {
        ++requests;
        CHECK(url == "https://steambrew.app/api/bump/plugin/abcdefghijkl");
        return std::string("{\"success\":true}");
    });
    data.count_download("plugin", "abcdefghijkl");
    CHECK(requests == 1);
    CHECK_THROWS(data.count_download("plugin", "../../bad"));
    CHECK(requests == 1);
}

TEST_CASE("Store rejects malformed README encoding and oversized responses", "[store][catalog]")
{
    catalog data([](const std::string& url)
    {
        if (url.starts_with("https://steambrew.app/")) return theme_detail().dump();
        return json({
                        { "encoding", "base64" },
                        { "content",  "===="   }
        })
            .dump();
    });
    const auto detail = data.detail("theme", "abcdefghijklmnopqrst");
    CHECK(detail["readme"] == "");
    CHECK(detail.contains("readmeError"));
    catalog oversized([](const std::string&)
    {
        return std::string(8 * 1024 * 1024 + 1, 'x');
    });
    CHECK(oversized.list("theme")["stale"] == true);
    CHECK(oversized.list("theme")["items"].empty());
}
