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

#include "millennium/http.h"
#include "millennium/millennium_lifecycle.h"
#include "millennium/config.h"
#include "millennium/crypto.h"

#include <atomic>
#include <chrono>
#include <cstdio>
#include <memory>
#include <limits>
#include <stdexcept>
#include <thread>

struct ResponseBuffer
{
    std::string bytes;
    size_t limit;
};

static size_t WriteByteCallback(char* ptr, size_t size, size_t nmemb, ResponseBuffer* data) noexcept
{
    if (size && nmemb > std::numeric_limits<size_t>::max() / size) return 0;
    const auto count = size * nmemb;
    if (count > data->limit - data->bytes.size()) return 0;
    try {
        data->bytes.append(ptr, count);
        return count;
    } catch (...) {
        return 0;
    }
}

static size_t WriteFileCallback(void* ptr, size_t size, size_t nmemb, void* userdata) noexcept
{
    auto* data = static_cast<DownloadData*>(userdata);
    if (size && nmemb > std::numeric_limits<size_t>::max() / size) return 0;
    const auto count = size * nmemb;
    if (count > data->maxBytes - data->downloaded) return 0;
    const size_t written = fwrite(ptr, 1, count, data->fp);
    data->downloaded += written;
    try {
        if (data->progressCallback) data->progressCallback(data->downloaded, data->totalSize);
    } catch (...) {
        return 0;
    }
    return written;
}

static std::string get_proxy_url()
{
    return CONFIG.get({ "network", "proxy" }, "").get<std::string>();
}

static void apply_proxy(CURL* curl)
{
    const std::string proxy = get_proxy_url();
    if (proxy.empty()) {
        return;
    }

    curl_easy_setopt(curl, CURLOPT_PROXY, proxy.c_str());

    const std::string username = CONFIG.get({ "network", "proxyUsername" }, "").get<std::string>();
    const std::string stored_pw = CONFIG.get({ "network", "proxyPassword" }, "").get<std::string>();

    if (!username.empty()) {
        const std::string password = Crypto::is_encrypted(stored_pw) ? Crypto::decrypt(stored_pw) : stored_pw;
        const std::string userpwd = username + ":" + password;
        curl_easy_setopt(curl, CURLOPT_PROXYUSERPWD, userpwd.c_str());
    }
}

namespace
{
struct CurlDeleter
{
    void operator()(CURL* handle) const
    {
        if (handle) curl_easy_cleanup(handle);
    }
};
using CurlHandle = std::unique_ptr<CURL, CurlDeleter>;

struct FileCloser
{
    void operator()(FILE* file) const
    {
        if (file) fclose(file);
    }
};
using FileHandle = std::unique_ptr<FILE, FileCloser>;

long get_http_status(CURL* curl)
{
    long status = 0;
    curl_easy_getinfo(curl, CURLINFO_RESPONSE_CODE, &status);
    return status;
}

/** Number of times a retryable HTTP request is attempted before giving up. */
constexpr int kMaxHttpAttempts = 3;

void restrict_protocols(CURL* curl, const std::string& url)
{
    const bool secure = url.starts_with("https://");
    if (!secure && !url.starts_with("http://")) throw HttpError("Unsupported HTTP URL protocol");
    curl_easy_setopt(curl, CURLOPT_PROTOCOLS_STR, secure ? "https" : "http,https");
    curl_easy_setopt(curl, CURLOPT_REDIR_PROTOCOLS_STR, secure ? "https" : "http,https");
    curl_easy_setopt(curl, CURLOPT_MAXREDIRS, 5L);
}

void enable_cancellation(CURL* curl, const std::atomic<bool>* cancel)
{
    if (!cancel) return;
    curl_easy_setopt(curl, CURLOPT_NOPROGRESS, 0L);
    curl_easy_setopt(curl, CURLOPT_XFERINFODATA, cancel);
    curl_easy_setopt(curl, CURLOPT_XFERINFOFUNCTION, +[](void* data, curl_off_t, curl_off_t, curl_off_t, curl_off_t) -> int
    {
        return static_cast<const std::atomic<bool>*>(data)->load() ? 1 : 0;
    });
}

bool is_retryable_http_failure(CURLcode res, long http_status)
{
    if (res != CURLE_OK) return true;
    return http_status == 429 || http_status >= 500;
}
} // namespace

namespace Http
{

std::string Get(const char* url, bool retry, const long timeout, const std::atomic<bool>* cancel, size_t max_bytes)
{
    CurlHandle curl(curl_easy_init());
    if (!curl) throw HttpError("Failed to initialize curl for GET request");

    CURLcode res = CURLE_OK;
    long http_status = 0;
    ResponseBuffer response{ {}, max_bytes };
    restrict_protocols(curl.get(), url);

    curl_easy_setopt(curl.get(), CURLOPT_URL, url);
    curl_easy_setopt(curl.get(), CURLOPT_WRITEFUNCTION, WriteByteCallback);
    curl_easy_setopt(curl.get(), CURLOPT_WRITEDATA, &response);
    curl_easy_setopt(curl.get(), CURLOPT_USERAGENT, MILLENNIUM_USERAGENT);
    curl_easy_setopt(curl.get(), CURLOPT_NOSIGNAL, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_FOLLOWLOCATION, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_CONNECTTIMEOUT, 15L);
    curl_easy_setopt(curl.get(), CURLOPT_TIMEOUT, timeout);
    enable_cancellation(curl.get(), cancel);
    apply_proxy(curl.get());

    for (int attempt = 1;; ++attempt) {
        response.bytes.clear();
        res = curl_easy_perform(curl.get());
        http_status = get_http_status(curl.get());
        if (res == CURLE_OK && http_status >= 200 && http_status < 300) break;

        const bool retryable = res != CURLE_WRITE_ERROR && !(cancel && cancel->load()) && is_retryable_http_failure(res, http_status);
        if (!retry || !retryable || attempt >= kMaxHttpAttempts || millennium_lifecycle::get().terminate.flag.load()) {
            if (millennium_lifecycle::get().terminate.flag.load() && retry) {
                throw HttpError("Thread termination flag is set, aborting HTTP request.");
            }
            if (res == CURLE_OK) {
                throw HttpError("curl GET failed: HTTP " + std::to_string(http_status));
            }
            throw HttpError(std::string("curl GET failed: ") + curl_easy_strerror(res));
        }
        for (int tick = 0; tick < (5 << (attempt - 1)); ++tick) {
            if (cancel && cancel->load()) throw HttpError("GET cancelled");
            std::this_thread::sleep_for(std::chrono::milliseconds(100));
        }
    }
    return response.bytes;
}

std::string Post(const char* url, const std::string& postData, bool retry)
{
    CurlHandle curl(curl_easy_init());
    if (!curl) throw HttpError("Failed to initialize curl for POST request");

    CURLcode res = CURLE_OK;
    long http_status = 0;
    ResponseBuffer response{ {}, 16 * 1024 * 1024 };
    restrict_protocols(curl.get(), url);

    curl_easy_setopt(curl.get(), CURLOPT_URL, url);
    curl_easy_setopt(curl.get(), CURLOPT_POST, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_POSTFIELDS, postData.c_str());
    curl_easy_setopt(curl.get(), CURLOPT_POSTFIELDSIZE, postData.size());
    curl_easy_setopt(curl.get(), CURLOPT_WRITEFUNCTION, WriteByteCallback);
    curl_easy_setopt(curl.get(), CURLOPT_WRITEDATA, &response);
    curl_easy_setopt(curl.get(), CURLOPT_USERAGENT, MILLENNIUM_USERAGENT);
    curl_easy_setopt(curl.get(), CURLOPT_NOSIGNAL, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_FOLLOWLOCATION, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_CONNECTTIMEOUT, 15L);
    curl_easy_setopt(curl.get(), CURLOPT_TIMEOUT, 30L);
    apply_proxy(curl.get());

    for (int attempt = 1;; ++attempt) {
        response.bytes.clear();
        res = curl_easy_perform(curl.get());
        http_status = get_http_status(curl.get());
        if (res == CURLE_OK && http_status >= 200 && http_status < 300) break;

        const bool retryable = res != CURLE_WRITE_ERROR && is_retryable_http_failure(res, http_status);
        if (!retry || !retryable || attempt >= kMaxHttpAttempts || millennium_lifecycle::get().terminate.flag.load()) {
            if (millennium_lifecycle::get().terminate.flag.load() && retry) {
                throw HttpError("Thread termination flag is set, aborting HTTP request.");
            }
            if (res == CURLE_OK) {
                throw HttpError("curl POST failed: HTTP " + std::to_string(http_status));
            }
            throw HttpError(std::string("curl POST failed: ") + curl_easy_strerror(res));
        }
        std::this_thread::sleep_for(std::chrono::milliseconds(1000));
    }
    return response.bytes;
}

void DownloadWithProgress(const std::tuple<std::string, size_t>& download_info, const std::filesystem::path& destPath, std::function<void(size_t, size_t)> progressCallback,
                          const std::atomic<bool>* cancel, size_t max_bytes)
{
    const auto& [url, expectedSize] = download_info;
    if (!max_bytes || expectedSize > max_bytes) throw HttpError("Download exceeds the size limit");

    CurlHandle curl(curl_easy_init());
    if (!curl) throw std::runtime_error("Failed to initialize curl");
    restrict_protocols(curl.get(), url);

#ifdef _WIN32
    FileHandle fp(_wfopen(destPath.c_str(), L"wb"));
#else
    FileHandle fp(fopen(destPath.c_str(), "wb"));
#endif
    if (!fp) throw std::runtime_error("Failed to open file: " + destPath.string());
    struct Cleanup
    {
        const std::filesystem::path& path;
        FileHandle& file;
        bool complete = false;
        ~Cleanup()
        {
            if (!complete) {
                file.reset();
                std::error_code ignored;
                std::filesystem::remove(path, ignored);
            }
        }
    } cleanup{ destPath, fp };

    CURLcode res = CURLE_OK;
    DownloadData downloadData = { fp.get(), 0, progressCallback, expectedSize, max_bytes };

    curl_easy_setopt(curl.get(), CURLOPT_URL, url.c_str());
    curl_easy_setopt(curl.get(), CURLOPT_FOLLOWLOCATION, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_CONNECTTIMEOUT, 15L);
    curl_easy_setopt(curl.get(), CURLOPT_LOW_SPEED_LIMIT, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_LOW_SPEED_TIME, 30L);
    curl_easy_setopt(curl.get(), CURLOPT_TIMEOUT, 300L);
    curl_easy_setopt(curl.get(), CURLOPT_NOSIGNAL, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_MAXFILESIZE_LARGE, static_cast<curl_off_t>(max_bytes));
    enable_cancellation(curl.get(), cancel);
    apply_proxy(curl.get());

    if (!expectedSize) {
        curl_easy_setopt(curl.get(), CURLOPT_NOBODY, 1L);
        res = curl_easy_perform(curl.get());
        if (res == CURLE_OK) {
            curl_off_t contentLength = 0;
            if (curl_easy_getinfo(curl.get(), CURLINFO_CONTENT_LENGTH_DOWNLOAD_T, &contentLength) == CURLE_OK && contentLength > 0) {
                downloadData.totalSize = static_cast<size_t>(contentLength);
            }
        }
    }

    curl_easy_setopt(curl.get(), CURLOPT_NOBODY, 0L);
    curl_easy_setopt(curl.get(), CURLOPT_URL, url.c_str());
    curl_easy_setopt(curl.get(), CURLOPT_WRITEFUNCTION, WriteFileCallback);
    curl_easy_setopt(curl.get(), CURLOPT_WRITEDATA, &downloadData);
    curl_easy_setopt(curl.get(), CURLOPT_FOLLOWLOCATION, 1L);
    curl_easy_setopt(curl.get(), CURLOPT_USERAGENT, MILLENNIUM_USERAGENT);
    apply_proxy(curl.get());

    res = curl_easy_perform(curl.get());
    const long response_code = get_http_status(curl.get());
    const size_t downloaded = downloadData.downloaded;
    const size_t total_size = downloadData.totalSize;

    fp.reset();

    if (res != CURLE_OK) {
        std::filesystem::remove(destPath);
        throw std::runtime_error("Download failed: " + std::string(curl_easy_strerror(res)));
    }

    if (response_code < 200 || response_code >= 300) {
        std::filesystem::remove(destPath);
        throw std::runtime_error("Download failed: HTTP " + std::to_string(response_code));
    }

    if (expectedSize > 0 && downloaded != expectedSize) {
        std::filesystem::remove(destPath);
        throw std::runtime_error("Download failed: expected " + std::to_string(expectedSize) + " bytes, received " + std::to_string(downloaded));
    }

    if (progressCallback) {
        progressCallback(downloaded, total_size);
    }
    cleanup.complete = true;
}

} // namespace Http
