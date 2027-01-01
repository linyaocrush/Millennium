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

#pragma once

#include "millennium/plugin_ipc.h"
#include "millennium/win32_text.h"

#include <cstdint>
#include <string>
#include <vector>

#ifdef _WIN32
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <winsock2.h>
#include <afunix.h>
#include <windows.h>
#include <aclapi.h>
#include <sddl.h>
#else
#include <sys/stat.h>
#include <unistd.h>
#if defined(__APPLE__)
#include <sys/socket.h>
#include <sys/un.h>
#endif
#endif

namespace plugin_ipc
{
/**
 * Restrict an IPC endpoint path to the current user only.
 * Unix: chmod 0600. Windows: replace the DACL with an owner-only protected DACL.
 * Returns true on success.
 */
inline bool restrict_endpoint_to_owner(const std::string& path)
{
#ifdef _WIN32
    auto wide_path = win32_text::utf8_to_wide(path);
    PSECURITY_DESCRIPTOR descriptor = nullptr;
    if (!ConvertStringSecurityDescriptorToSecurityDescriptorA("D:P(A;;GA;;;OW)", SDDL_REVISION_1, &descriptor, nullptr)) {
        return false;
    }

    BOOL dacl_present = FALSE;
    BOOL dacl_defaulted = FALSE;
    PACL dacl = nullptr;
    if (!GetSecurityDescriptorDacl(descriptor, &dacl_present, &dacl, &dacl_defaulted) || !dacl_present || dacl == nullptr) {
        LocalFree(descriptor);
        return false;
    }

    const DWORD result = SetNamedSecurityInfoW(wide_path.data(), SE_FILE_OBJECT, DACL_SECURITY_INFORMATION, nullptr, nullptr, dacl, nullptr);
    LocalFree(descriptor);
    return result == ERROR_SUCCESS;
#else
    return ::chmod(path.c_str(), S_IRUSR | S_IWUSR) == 0;
#endif
}

/**
 * Return the peer process ID of a connected AF_UNIX socket, or -1 when unavailable.
 */
inline int64_t peer_process_id(socket_fd fd)
{
#ifdef _WIN32
    ULONG pid = 0;
    DWORD bytes_returned = 0;
    if (::WSAIoctl(fd, SIO_AF_UNIX_GETPEERPID, nullptr, 0, &pid, sizeof(pid), &bytes_returned, nullptr, nullptr) == SOCKET_ERROR) {
        return -1;
    }
    return static_cast<int64_t>(pid);
#elif defined(__linux__)
    struct ucred credentials
    {
    };
    socklen_t length = sizeof(credentials);
    if (::getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &credentials, &length) != 0) {
        return -1;
    }
    return static_cast<int64_t>(credentials.pid);
#elif defined(__APPLE__) && defined(LOCAL_PEERPID)
    int pid = 0;
    socklen_t length = sizeof(pid);
    if (::getsockopt(fd, SOL_LOCAL, LOCAL_PEERPID, &pid, &length) != 0) {
        return -1;
    }
    return static_cast<int64_t>(pid);
#else
    (void)fd;
    return -1;
#endif
}

/**
 * Check whether the peer of a connected AF_UNIX socket belongs to the current user.
 */
inline bool peer_is_same_user(socket_fd fd)
{
#ifdef _WIN32
    const int64_t peer_pid = peer_process_id(fd);
    if (peer_pid <= 0) return false;

    HANDLE peer_process = ::OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, static_cast<DWORD>(peer_pid));
    if (peer_process == nullptr) return false;

    HANDLE peer_token = nullptr;
    HANDLE self_token = nullptr;
    bool same_user = false;

    if (::OpenProcessToken(peer_process, TOKEN_QUERY, &peer_token) && ::OpenProcessToken(::GetCurrentProcess(), TOKEN_QUERY, &self_token)) {
        DWORD peer_size = 0;
        DWORD self_size = 0;
        ::GetTokenInformation(peer_token, TokenUser, nullptr, 0, &peer_size);
        ::GetTokenInformation(self_token, TokenUser, nullptr, 0, &self_size);

        if (peer_size > 0 && self_size > 0) {
            std::vector<uint8_t> peer_buffer(peer_size);
            std::vector<uint8_t> self_buffer(self_size);
            if (::GetTokenInformation(peer_token, TokenUser, peer_buffer.data(), peer_size, &peer_size) &&
                ::GetTokenInformation(self_token, TokenUser, self_buffer.data(), self_size, &self_size)) {
                const auto* peer_user = reinterpret_cast<const TOKEN_USER*>(peer_buffer.data());
                const auto* self_user = reinterpret_cast<const TOKEN_USER*>(self_buffer.data());
                same_user = ::EqualSid(peer_user->User.Sid, self_user->User.Sid) != FALSE;
            }
        }
    }

    if (peer_token != nullptr) ::CloseHandle(peer_token);
    if (self_token != nullptr) ::CloseHandle(self_token);
    ::CloseHandle(peer_process);
    return same_user;
#elif defined(__linux__)
    struct ucred credentials
    {
    };
    socklen_t length = sizeof(credentials);
    if (::getsockopt(fd, SOL_SOCKET, SO_PEERCRED, &credentials, &length) != 0) {
        return false;
    }
    return credentials.uid == ::geteuid();
#elif defined(__APPLE__)
    uid_t uid = 0;
    gid_t gid = 0;
    if (::getpeereid(fd, &uid, &gid) != 0) {
        return false;
    }
    return uid == ::geteuid();
#else
    (void)fd;
    return false;
#endif
}
} // namespace plugin_ipc
