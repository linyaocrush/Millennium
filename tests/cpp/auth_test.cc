/**
 * ==================================================
 *   _____ _ _ _             _
 *  |     |_| | |___ ___ ___|_|_ _ _____
 *  | | | | | | | -_|   |   | | | |     |
 *  |_|_|_|_|_|_|___|_|_|_|_|_|___|_|_|_|
 *
 * ==================================================
 *
 * Copyright (c) 2026 Project Millennium
 *
 * Permission is hereby granted, free of charge, to any person obtaining a copy
 * of this software and associated documentation files (the "Software"), to deal
 * in the Software without restriction, including without limitation the rights
 * to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
 * copies of the Software, and to permit persons to whom the Software is
 * furnished to do so, subject to the following conditions:
 *
 * The above copyright notice and this permission notice shall be included in all
 * copies or substantial portions of the Software.
 *
 * THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
 * IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
 * FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
 * AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
 * LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
 * OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
 * SOFTWARE.
 */

#include "millennium/auth.h"
#include "millennium/ipc_security.h"
#include <algorithm>
#include <catch2/catch_test_macros.hpp>
#include <cstdlib>
#include <filesystem>
#include <fstream>
#include <set>
#include <string>

TEST_CASE("auth: build_random_string respects length and charset", "[auth]")
{
    const std::string allowed = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

    CHECK(build_random_string(0).empty());

    for (const size_t length : { 1, 16, 32, 128, 512 }) {
        const std::string value = build_random_string(length);
        CHECK(value.size() == length);
        for (const char c : value) {
            CHECK(allowed.find(c) != std::string::npos);
        }
    }
}

TEST_CASE("auth: build_random_string produces distinct, non-trivial values", "[auth]")
{
    std::set<std::string> values;
    for (int i = 0; i < 200; ++i) {
        values.insert(build_random_string(32));
    }
    CHECK(values.size() == 200);
}

TEST_CASE("auth: session tokens have expected sizes and are stable", "[auth]")
{
    const std::string auth_token = GetAuthToken();
    CHECK(auth_token.size() == 128);
    CHECK(GetAuthToken() == auth_token);

    const std::string path_token = GetScrambledApiPathToken();
    CHECK(path_token.size() == 32);
    CHECK(GetScrambledApiPathToken() == path_token);
    CHECK(auth_token != path_token);
}

TEST_CASE("auth: ConstantTimeEquals compares values correctly", "[auth]")
{
    CHECK(ConstantTimeEquals("", ""));
    CHECK(ConstantTimeEquals("secret-token", "secret-token"));
    CHECK_FALSE(ConstantTimeEquals("secret-token", "secret-tokeN"));
    CHECK_FALSE(ConstantTimeEquals("secret-token", "secret-token "));
    CHECK_FALSE(ConstantTimeEquals("short", "longer-value"));
    CHECK(ConstantTimeEquals(std::string_view("abc\0def", 7), std::string_view("abc\0def", 7)));
    CHECK_FALSE(ConstantTimeEquals(std::string_view("abc\0def", 7), std::string_view("abc\0deg", 7)));
}

TEST_CASE("ipc_security: restrict_endpoint_to_owner tightens endpoint permissions", "[ipc_security]")
{
    const auto path = std::filesystem::temp_directory_path() / ("millennium-ipc-perm-test-" + std::to_string(std::rand()) + ".sock");
    {
        std::ofstream file(path, std::ios::binary);
        file << "endpoint";
    }

    REQUIRE(plugin_ipc::restrict_endpoint_to_owner(path.string()));

#ifndef _WIN32
    struct stat info
    {
    };
    REQUIRE(stat(path.c_str(), &info) == 0);
    CHECK((info.st_mode & 0777) == (S_IRUSR | S_IWUSR));
#endif

    std::error_code ec;
    std::filesystem::remove(path, ec);
}
