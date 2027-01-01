#include "head/store_github.h"
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <fstream>
#include <iterator>

using head::store::json;

TEST_CASE("store: GitHub contents decode wrapped base64 completely and reject malformed input", "[store][github]")
{
    using head::store::decode_github_content;
    CHECK(decode_github_content("SGVs\nbG8sIFdv\r\ncmxkIQ==\n") == "Hello, World!");
    CHECK(decode_github_content("aGVs\nbG8=\n") == "hello");
    CHECK(decode_github_content("").empty());
    CHECK_THROWS(decode_github_content("aGVs!bG8="));
    CHECK_THROWS(decode_github_content("aGVsbG8=ZXZpbA=="));
    CHECK_THROWS(decode_github_content("a"));
    CHECK_THROWS(decode_github_content("Zg==="));
    CHECK_THROWS(decode_github_content("Zh=="));
}

TEST_CASE("store: GitHub repository input accepts canonical repositories and browsing links", "[store][github]")
{
    using head::store::parse_github_repository;
    CHECK((parse_github_repository("owner/my-repo") == std::pair{ std::string("owner"), std::string("my-repo") }));
    CHECK((parse_github_repository(" https://github.com/Owner/my_repo.git/tree/main?tab=readme ") == std::pair{ std::string("Owner"), std::string("my_repo") }));
    CHECK(parse_github_repository("https://github.com/owner/repo/").has_value());
}

TEST_CASE("store: GitHub input rejects alternate origins and path injection", "[store][github]")
{
    for (const auto* input :
         { "", "owner", "owner/repo/extra", "http://github.com/owner/repo", "https://github.com.evil/owner/repo", "https://evil@github.com/owner/repo",
           "https://github.com/../repo", "owner/..", "owner/%2e%2e", "owner/repo?redirect=evil", R"(owner/repo\evil)", "owner:/repo", "-owner/repo", "owner/repo name" }) {
        INFO(input);
        CHECK_FALSE(head::store::parse_github_repository(input).has_value());
    }
}

namespace
{
json release(unsigned id, const std::string& date, bool prerelease = false, bool draft = false)
{
    return {
        { "id",           id                                                                                                           },
        { "published_at", date                                                                                                         },
        { "prerelease",   prerelease                                                                                                   },
        { "draft",        draft                                                                                                        },
        { "assets",       json::array({ { { "id", id + 10 }, { "name", "plugin.star" }, { "size", 1024 }, { "state", "uploaded" } } }) }
    };
}

json source(const std::string& revision, const std::string& version, const std::string& date)
{
    return {
        { "owner",       "Owner"  },
        { "repo",        "Repo"   },
        { "kind",        "plugin" },
        { "revision",    revision },
        { "version",     version  },
        { "publishedAt", date     }
    };
}
} // namespace

TEST_CASE("store: GitHub releases honor prerelease settings and reject missing or oversized assets", "[store][github]")
{
    const auto stable = release(1, "2026-01-01T00:00:00Z");
    const auto beta = release(2, "2026-02-01T00:00:00Z", true);
    const auto draft = release(3, "2026-03-01T00:00:00Z", false, true);
    const auto releases = json::array({ beta, stable, draft });
    CHECK(head::store::select_github_release(releases, false)->at("id") == 1);
    CHECK(head::store::select_github_release(releases, true)->at("id") == 2);
    CHECK_FALSE(head::store::select_github_release(json::object(), true).has_value());
    CHECK_FALSE(head::store::select_github_release(json::array(), true).has_value());
    auto oversized = stable;
    oversized["assets"][0]["size"] = 300ULL * 1024 * 1024;
    CHECK_FALSE(head::store::select_github_release(json::array({ oversized }), true).has_value());
    auto incomplete = stable;
    incomplete["assets"][0]["state"] = "new";
    CHECK_FALSE(head::store::select_github_release(json::array({ incomplete }), true).has_value());
}

TEST_CASE("store: update comparison rejects downgrade, unchanged and different repositories", "[store][github]")
{
    using head::store::github_update_available;
    const auto installed = source("release:2", "2.0.0-beta.1", "2026-02-01");
    CHECK(github_update_available(installed, source("release:3", "2.0.0", "2026-03-01")));
    CHECK_FALSE(github_update_available(installed, source("release:1", "1.9.0", "2026-04-01")));
    CHECK_FALSE(github_update_available(installed, installed));
    auto other = source("release:3", "3.0.0", "2026-03-01");
    other["owner"] = "another-owner";
    CHECK_FALSE(github_update_available(installed, other));
    auto associated = installed;
    associated["revision"] = "";
    CHECK(github_update_available(associated, installed));
}

TEST_CASE("store: non-semantic releases use publication dates and themes follow branch heads", "[store][github]")
{
    using head::store::github_update_available;
    auto installed = source("old", "nightly", "2026-01-01");
    auto newer = source("new", "nightly-new", "2026-02-01");
    CHECK(github_update_available(installed, newer));
    CHECK_FALSE(github_update_available(newer, installed));
    installed["kind"] = newer["kind"] = "theme";
    CHECK(github_update_available(installed, newer));
    CHECK(github_update_available(newer, installed));
    newer["publishedAt"] = installed["publishedAt"];
    CHECK(github_update_available(installed, newer));
}

TEST_CASE("store: package identities cannot replace internal components or use special paths", "[store][github]")
{
    using head::store::valid_package_name;
    CHECK(valid_package_name("example-plugin", "plugin"));
    CHECK(valid_package_name("repo", "theme"));
    for (const auto* name : { "core", "CORE", "__internal__", "__tmp_example", "../escape", "NUL", "con.txt", "COM1", "LPT9.zip" }) {
        INFO(name);
        CHECK_FALSE(valid_package_name(name, "plugin"));
    }
}

TEST_CASE("store: replacing a release asset with the same version is an update", "[store][github]")
{
    auto installed = source("release:1:asset:10", "1.0.0", "2026-01-01");
    installed["releaseId"] = 1;
    auto replacement = installed;
    replacement["revision"] = "release:1:asset:11";
    CHECK(head::store::github_update_available(installed, replacement));
    replacement["publishedAt"] = "2025-12-01";
    CHECK_FALSE(head::store::github_update_available(installed, replacement));
    replacement["publishedAt"] = "2026-02-01";
    replacement["releaseId"] = 0;
    replacement["version"] = "0.9.0";
    CHECK_FALSE(head::store::github_update_available(installed, replacement));
}

namespace
{
struct PackageUpdateFixture
{
    std::filesystem::path root =
        std::filesystem::temp_directory_path() / ("millennium-store-update-test-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    std::filesystem::path installed = root / "installed";
    std::filesystem::path incoming = root / "incoming";
    std::filesystem::path merged = root / "merged";

    PackageUpdateFixture()
    {
        std::filesystem::create_directories(installed);
        std::filesystem::create_directories(incoming);
    }

    ~PackageUpdateFixture()
    {
        std::error_code ignored;
        std::filesystem::remove_all(root, ignored);
    }

    static void write(const std::filesystem::path& path, const std::string& content)
    {
        std::ofstream stream(path, std::ios::binary);
        stream << content;
        stream.close();
        REQUIRE(stream.good());
    }

    static std::string read(const std::filesystem::path& path)
    {
        std::ifstream stream(path, std::ios::binary);
        return { std::istreambuf_iterator<char>(stream), std::istreambuf_iterator<char>() };
    }
};
} // namespace

TEST_CASE("store: official plugin update URLs encode identifiers and retain the installation identity", "[store][install]")
{
    const auto zip = head::store::official_plugin_update_source("official&id=other", "plugin & name", "new-commit", false);
    CHECK(zip.at("downloadUrl") == "https://steambrew.app/api/v1/plugins/download?id=official%26id%3Dother&n=plugin%20%26%20name.zip");
    CHECK(zip.at("localName") == "plugin & name");
    CHECK(zip.at("pluginName") == zip.at("localName"));
    CHECK(zip.at("officialId") == "official&id=other");
    CHECK(zip.at("revision") == "new-commit");
    CHECK(zip.at("format") == "zip");
    CHECK(zip.at("preserveLocal") == true);
    const auto star = head::store::official_plugin_update_source("official", "example", "commit", true);
    CHECK(star.at("format") == "star");
    CHECK(star.at("downloadUrl") == "https://steambrew.app/api/v1/plugins/download?id=official&n=example.star");
    CHECK_THROWS(head::store::official_plugin_update_source("", "example", "commit", false));
    CHECK_THROWS(head::store::official_plugin_update_source("official", "core", "commit", false));
    CHECK_THROWS(head::store::official_plugin_update_source("official", "../escape", "commit", false));
}

TEST_CASE("store: official directory updates preserve local files and stage replacements without changing the installation", "[store][install]")
{
    PackageUpdateFixture fixture;
    std::filesystem::create_directory(fixture.installed / "state");
    PackageUpdateFixture::write(fixture.installed / "state" / "runtime.db", "user state");
    PackageUpdateFixture::write(fixture.installed / "plugin.json", "old manifest");
    PackageUpdateFixture::write(fixture.incoming / "plugin.json", "new manifest");
    PackageUpdateFixture::write(fixture.incoming / "new.js", "new code");
    head::store::prepare_package_update(fixture.installed, fixture.incoming, fixture.merged);
    CHECK(PackageUpdateFixture::read(fixture.merged / "state" / "runtime.db") == "user state");
    CHECK(PackageUpdateFixture::read(fixture.merged / "plugin.json") == "new manifest");
    CHECK(PackageUpdateFixture::read(fixture.merged / "new.js") == "new code");
    CHECK(PackageUpdateFixture::read(fixture.installed / "plugin.json") == "old manifest");
    CHECK_FALSE(std::filesystem::exists(fixture.installed / "new.js"));
}

TEST_CASE("store: staging conflicts and reused staging paths leave installed files intact", "[store][install]")
{
    PackageUpdateFixture fixture;
    PackageUpdateFixture::write(fixture.installed / "kept.txt", "keep");
    SECTION("file replaced by a directory")
    {
        std::filesystem::create_directory(fixture.incoming / "kept.txt");
    }
    SECTION("directory replaced by a file")
    {
        std::filesystem::create_directory(fixture.installed / "nested");
        PackageUpdateFixture::write(fixture.incoming / "nested", "conflict");
    }
    SECTION("existing staging directory")
    {
        std::filesystem::create_directory(fixture.merged);
        PackageUpdateFixture::write(fixture.merged / "sentinel", "untouched");
    }
    SECTION("staging inside an installed source")
    {
        fixture.merged = fixture.installed / "nested-staging";
    }
    CHECK_THROWS(head::store::prepare_package_update(fixture.installed, fixture.incoming, fixture.merged));
    CHECK(PackageUpdateFixture::read(fixture.installed / "kept.txt") == "keep");
    if (std::filesystem::exists(fixture.merged / "sentinel")) CHECK(PackageUpdateFixture::read(fixture.merged / "sentinel") == "untouched");
}

TEST_CASE("store: update staging rejects installed and incoming symbolic links", "[store][install]")
{
    PackageUpdateFixture fixture;
    PackageUpdateFixture::write(fixture.installed / "kept.txt", "keep");
    std::filesystem::path source;
    SECTION("installed link")
    {
        source = fixture.installed;
    }
    SECTION("incoming link")
    {
        source = fixture.incoming;
    }
    std::error_code error;
    std::filesystem::create_symlink(fixture.installed / "kept.txt", source / "link", error);
    if (error) SKIP("Creating symbolic links is unavailable on this platform");
    CHECK_THROWS(head::store::prepare_package_update(fixture.installed, fixture.incoming, fixture.merged));
    CHECK(PackageUpdateFixture::read(fixture.installed / "kept.txt") == "keep");
}

TEST_CASE("store: theme updates reject missing or invalid commits before downloading", "[store][install]")
{
    PackageUpdateFixture fixture;
    for (const auto* revision : { "", "invalid-commit" }) {
        const auto result = head::store::install_github_package(
            {
                { "kind",     "theme"  },
                { "official", true     },
                { "revision", revision }
        },
            fixture.root, {}, true);
        CHECK_FALSE(result.at("success").get<bool>());
        CHECK(result.at("error") == "Theme update has no valid commit identifier");
    }
}
