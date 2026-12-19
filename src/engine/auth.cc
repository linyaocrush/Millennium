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

#if !defined(_WIN32) && !defined(_GNU_SOURCE)
#define _GNU_SOURCE
#endif

#include "millennium/auth.h"

#include <array>
#include <cstdint>
#include <stdexcept>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <bcrypt.h>
#else
#include <cerrno>
#include <fcntl.h>
#include <unistd.h>
#if defined(__APPLE__) || defined(__FreeBSD__) || defined(__OpenBSD__) || defined(__NetBSD__)
#include <cstdlib>
#else
#include <sys/random.h>
#endif
#endif

namespace
{
/**
 * Fill @p out with cryptographically secure random bytes from the OS.
 * Throws std::runtime_error when no secure source is available.
 */
void fill_secure_random(uint8_t* out, size_t length)
{
#ifdef _WIN32
    const NTSTATUS status = BCryptGenRandom(nullptr, out, static_cast<ULONG>(length), BCRYPT_USE_SYSTEM_PREFERRED_RNG);
    if (!BCRYPT_SUCCESS(status)) {
        throw std::runtime_error("BCryptGenRandom failed while generating authentication token");
    }
#elif defined(__APPLE__) || defined(__FreeBSD__) || defined(__OpenBSD__) || defined(__NetBSD__)
    arc4random_buf(out, length);
#else
    size_t filled = 0;

#if defined(__linux__)
    while (filled < length) {
        const ssize_t n = ::getrandom(out + filled, length - filled, 0);
        if (n < 0) {
            if (errno == EINTR) continue;
            break;
        }
        filled += static_cast<size_t>(n);
    }
#endif

    if (filled < length) {
        const int fd = ::open("/dev/urandom", O_RDONLY | O_CLOEXEC);
        if (fd < 0) {
            throw std::runtime_error("unable to open /dev/urandom while generating authentication token");
        }
        while (filled < length) {
            const ssize_t n = ::read(fd, out + filled, length - filled);
            if (n < 0) {
                if (errno == EINTR) continue;
                ::close(fd);
                throw std::runtime_error("failed to read /dev/urandom while generating authentication token");
            }
            if (n == 0) {
                ::close(fd);
                throw std::runtime_error("unexpected EOF from /dev/urandom while generating authentication token");
            }
            filled += static_cast<size_t>(n);
        }
        ::close(fd);
    }
#endif
}
} // namespace

/**
 * @brief Build a random string of given length.
 * This function generates a random string of the specified length using
 * alphanumeric characters backed by the operating system CSPRNG.
 */
const std::string build_random_string(size_t length)
{
    static constexpr std::string_view charset = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    static constexpr uint32_t charset_size = static_cast<uint32_t>(charset.size());
    /* Largest multiple of charset_size that fits in a byte; bytes >= limit are rejected. */
    static constexpr uint8_t rejection_limit = static_cast<uint8_t>(256u - (256u % charset_size));

    std::string token;
    token.reserve(length);

    std::array<uint8_t, 64> buffer{};
    while (token.size() < length) {
        fill_secure_random(buffer.data(), buffer.size());
        for (const uint8_t byte : buffer) {
            if (byte >= rejection_limit) continue;
            token.push_back(charset[byte % charset_size]);
            if (token.size() == length) break;
        }
    }

    return token;
}

/**
 * Constant-time comparison for tokens and other secrets. Returns false on differing lengths.
 */
bool ConstantTimeEquals(std::string_view lhs, std::string_view rhs)
{
    const size_t lhs_size = lhs.size();
    const size_t rhs_size = rhs.size();
    size_t diff = lhs_size ^ rhs_size;

    const size_t max_size = lhs_size < rhs_size ? rhs_size : lhs_size;
    for (size_t i = 0; i < max_size; ++i) {
        const uint8_t a = i < lhs_size ? static_cast<uint8_t>(lhs[i]) : 0;
        const uint8_t b = i < rhs_size ? static_cast<uint8_t>(rhs[i]) : 0;
        diff |= static_cast<size_t>(a ^ b);
    }

    return diff == 0;
}

/**
 * Just a basic security measure, and doesn't overly matter since this is all local.
 * But it stops casual snooping. It also prevent actual fs paths clashing with internal api paths.
 */
const std::string GetScrambledApiPathToken()
{
    static const std::string scrambledApiPathToken = build_random_string(32);
    return scrambledApiPathToken;
}

/**
 * Get the auth token for the current session.
 * Currently only used in the IPC to validate requests, but it can be used elsewhere if needed.
 *
 * @returns {std::string} - The auth token for the current session.
 */
const std::string GetAuthToken()
{
    static const std::string authToken = build_random_string(128);
    return authToken;
}
