#include "millennium/http.h"
#include <catch2/catch_test_macros.hpp>
#include <chrono>
#include <filesystem>
#include <string>
#include <thread>
#ifdef _WIN32
#include <winsock2.h>
#else
#include <arpa/inet.h>
#include <sys/socket.h>
#include <unistd.h>
#endif

namespace
{
class http_fixture
{
#ifdef _WIN32
    using socket_type = SOCKET;
    static constexpr socket_type invalid = INVALID_SOCKET;
    WSADATA m_wsa{};
#else
    using socket_type = int;
    static constexpr socket_type invalid = -1;
#endif
    socket_type m_socket = invalid;
    std::thread m_thread;
    static void close_socket(socket_type fd)
    {
#ifdef _WIN32
        closesocket(fd);
#else
        close(fd);
#endif
    }

  public:
    std::string url;
    explicit http_fixture(const std::string& body)
    {
#ifdef _WIN32
        if (WSAStartup(MAKEWORD(2, 2), &m_wsa) != 0) throw std::runtime_error("WSAStartup failed");
#endif
        m_socket = socket(AF_INET, SOCK_STREAM, IPPROTO_TCP);
        REQUIRE(m_socket != invalid);
        sockaddr_in address{};
        address.sin_family = AF_INET;
        address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
        REQUIRE(bind(m_socket, reinterpret_cast<sockaddr*>(&address), sizeof(address)) == 0);
        REQUIRE(listen(m_socket, 1) == 0);
#ifdef _WIN32
        int length = sizeof(address);
#else
        socklen_t length = sizeof(address);
#endif
        REQUIRE(getsockname(m_socket, reinterpret_cast<sockaddr*>(&address), &length) == 0);
        url = "http://127.0.0.1:" + std::to_string(ntohs(address.sin_port)) + "/package";
        m_thread = std::thread([this, body]
        {
            const auto peer = accept(m_socket, nullptr, nullptr);
            if (peer == invalid) return;
            char request[4096];
            (void)recv(peer, request, sizeof(request), 0);
            const auto response = "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: " + std::to_string(body.size()) + "\r\n\r\n" + body;
            size_t offset = 0;
            while (offset < response.size()) {
#ifdef _WIN32
                const auto count = send(peer, response.data() + offset, static_cast<int>(response.size() - offset), 0);
#else
                const auto count = send(peer, response.data() + offset, response.size() - offset, MSG_NOSIGNAL);
#endif
                if (count <= 0) break;
                offset += static_cast<size_t>(count);
            }
            close_socket(peer);
        });
    }
    ~http_fixture()
    {
#ifdef _WIN32
        shutdown(m_socket, SD_BOTH);
#else
        shutdown(m_socket, SHUT_RDWR);
#endif
        close_socket(m_socket);
        if (m_thread.joinable()) m_thread.join();
#ifdef _WIN32
        WSACleanup();
#endif
    }
};
} // namespace

TEST_CASE("HTTP metadata stops reading at its byte budget", "[store][http]")
{
    http_fixture server(std::string(64 * 1024, 'x'));
    CHECK_THROWS_AS(Http::Get(server.url.c_str(), false, 2, nullptr, 32), HttpError);
}

TEST_CASE("HTTP download contains callback exceptions and removes incomplete files", "[store][http]")
{
    const std::string body(4096, 'x');
    http_fixture server(body);
    const auto file = std::filesystem::temp_directory_path() / ("millennium-http-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    CHECK_THROWS(Http::DownloadWithProgress({ server.url, body.size() }, file, [](size_t, size_t)
    {
        throw std::runtime_error("callback failed");
    }));
    CHECK_FALSE(std::filesystem::exists(file));
}

TEST_CASE("HTTP rejects oversized downloads and non-HTTP protocols before creating files", "[store][http]")
{
    const auto file = std::filesystem::temp_directory_path() / "millennium-http-rejected";
    CHECK_THROWS_AS(Http::DownloadWithProgress({ "https://example.invalid/archive", 64 }, file, {}, nullptr, 32), HttpError);
    CHECK_THROWS_AS(Http::DownloadWithProgress({ "file:///etc/passwd", 0 }, file, {}), HttpError);
    CHECK_THROWS_AS(Http::Get("file:///etc/passwd", false), HttpError);
    CHECK_FALSE(std::filesystem::exists(file));
}

TEST_CASE("HTTP removes downloads if the final progress notification fails", "[store][http]")
{
    const std::string body(32, 'x');
    http_fixture server(body);
    const auto file = std::filesystem::temp_directory_path() / ("millennium-http-final-" + std::to_string(std::chrono::steady_clock::now().time_since_epoch().count()));
    int completions = 0;
    CHECK_THROWS(Http::DownloadWithProgress({ server.url, body.size() }, file, [&](size_t received, size_t total)
    {
        if (received == total && ++completions == 2) throw std::runtime_error("final callback failed");
    }));
    CHECK(completions == 2);
    CHECK_FALSE(std::filesystem::exists(file));
}
