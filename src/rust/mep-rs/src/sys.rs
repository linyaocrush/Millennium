//! Platform socket helpers for the MEP server (AF_UNIX stream sockets).

#[cfg(unix)]
use std::ffi::CString;

pub const INVALID_FD: usize = usize::MAX;

#[cfg(unix)]
pub fn last_error() -> i32 {
    std::io::Error::last_os_error().raw_os_error().unwrap_or(0)
}

#[cfg(windows)]
pub fn last_error() -> i32 {
    unsafe { WSAGetLastError() }
}

pub fn startup() -> Result<(), (i32, String)> {
    #[cfg(windows)]
    {
        let mut data = WsaDataBuf([0u8; 512]);
        let result = unsafe { WSAStartup(0x0202, data.0.as_mut_ptr()) };
        if result != 0 {
            return Err((result, "mep: WSAStartup()".into()));
        }
    }
    Ok(())
}

pub fn cleanup() {
    #[cfg(windows)]
    unsafe {
        WSACleanup();
    }
}

#[cfg(unix)]
fn c_string(path: &[u8]) -> Option<CString> {
    // Match C `c_str()`: truncate at the first NUL.
    let end = path.iter().position(|&b| b == 0).unwrap_or(path.len());
    CString::new(&path[..end]).ok()
}

pub fn remove_path(path: &[u8]) {
    #[cfg(unix)]
    if let Some(c) = c_string(path) {
        unsafe { libc::unlink(c.as_ptr()) };
    }
    #[cfg(windows)]
    if let Ok(path) = std::str::from_utf8(path) {
        let _ = std::fs::remove_file(path);
    }
}

pub fn create_socket() -> Result<usize, (i32, String)> {
    #[cfg(unix)]
    {
        let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
        if fd < 0 {
            return Err((last_error(), "mep: socket()".into()));
        }
        let fd = fd as usize;
        set_noinherit(fd);
        Ok(fd)
    }
    #[cfg(windows)]
    {
        let fd = unsafe {
            WSASocketW(
                1, // AF_UNIX
                1, // SOCK_STREAM
                0,
                std::ptr::null(),
                0,
                // Keep handles private while allowing the worker's blocking
                // recv and an event sender's send to run concurrently.
                0x80 | 0x01, // WSA_FLAG_NO_HANDLE_INHERIT | WSA_FLAG_OVERLAPPED
            )
        };
        if fd == INVALID_FD {
            return Err((last_error(), "mep: WSASocket()".into()));
        }
        Ok(fd)
    }
}

pub fn set_noinherit(fd: usize) {
    #[cfg(unix)]
    unsafe {
        let _ = libc::fcntl(fd as libc::c_int, libc::F_SETFD, libc::FD_CLOEXEC);
    }
    #[cfg(windows)]
    {
        let _ = fd;
    }
}

#[cfg(unix)]
fn sockaddr_un(path: &[u8]) -> libc::sockaddr_un {
    let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    #[cfg(target_os = "macos")]
    {
        addr.sun_len = std::mem::size_of::<libc::sockaddr_un>() as u8;
        addr.sun_family = libc::AF_UNIX as u8;
    }
    #[cfg(not(target_os = "macos"))]
    {
        addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
    }
    let dst = unsafe {
        std::slice::from_raw_parts_mut(addr.sun_path.as_mut_ptr().cast::<u8>(), addr.sun_path.len())
    };
    let len = std::cmp::min(path.len(), dst.len() - 1);
    dst[..len].copy_from_slice(&path[..len]);
    addr
}

pub fn bind(fd: usize, path: &[u8]) -> Result<(), (i32, String)> {
    #[cfg(unix)]
    {
        let addr = sockaddr_un(path);
        let result = unsafe {
            libc::bind(
                fd as libc::c_int,
                (&addr as *const libc::sockaddr_un).cast(),
                std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t,
            )
        };
        if result < 0 {
            return Err((last_error(), "mep: bind()".into()));
        }
        Ok(())
    }
    #[cfg(windows)]
    {
        let addr = windows_sockaddr(path);
        let result = unsafe {
            wsa_bind(
                fd,
                &addr as *const SockaddrUn,
                std::mem::size_of::<SockaddrUn>() as i32,
            )
        };
        if result != 0 {
            return Err((last_error(), "mep: bind()".into()));
        }
        Ok(())
    }
}

pub fn listen(fd: usize) -> Result<(), (i32, String)> {
    #[cfg(unix)]
    if unsafe { libc::listen(fd as libc::c_int, 16) } < 0 {
        return Err((last_error(), "mep: listen()".into()));
    }
    #[cfg(windows)]
    if unsafe { wsa_listen(fd, 16) } != 0 {
        return Err((last_error(), "mep: listen()".into()));
    }
    Ok(())
}

pub fn accept(fd: usize) -> usize {
    #[cfg(unix)]
    {
        let client = unsafe {
            libc::accept(
                fd as libc::c_int,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if client < 0 {
            INVALID_FD
        } else {
            client as usize
        }
    }
    #[cfg(windows)]
    {
        let client = unsafe { wsa_accept(fd, std::ptr::null_mut(), std::ptr::null_mut()) };
        if client == INVALID_FD {
            INVALID_FD
        } else {
            client
        }
    }
}

pub fn shutdown(fd: usize) {
    #[cfg(unix)]
    unsafe {
        libc::shutdown(fd as libc::c_int, libc::SHUT_RDWR);
    }
    #[cfg(windows)]
    unsafe {
        wsa_shutdown(fd, 2 /* SD_BOTH */);
    }
}

pub fn close_fd(fd: usize) {
    #[cfg(unix)]
    unsafe {
        libc::close(fd as libc::c_int);
    }
    #[cfg(windows)]
    unsafe {
        wsa_closesocket(fd);
    }
}

pub fn recv_some(fd: usize, buf: &mut [u8]) -> isize {
    #[cfg(unix)]
    {
        let n = unsafe { libc::recv(fd as libc::c_int, buf.as_mut_ptr().cast(), buf.len(), 0) };
        n as isize
    }
    #[cfg(windows)]
    {
        let len = std::cmp::min(buf.len(), i32::MAX as usize) as i32;
        unsafe { wsa_recv(fd, buf.as_mut_ptr(), len, 0) as isize }
    }
}

pub fn recv_all(fd: usize, buf: &mut [u8]) -> bool {
    let mut total = 0usize;
    while total < buf.len() {
        let n = recv_some(fd, &mut buf[total..]);
        if n <= 0 {
            return false;
        }
        total += n as usize;
    }
    true
}

pub fn send_all(fd: usize, buf: &[u8]) -> bool {
    let mut total = 0usize;
    while total < buf.len() {
        let chunk = &buf[total..];
        #[cfg(unix)]
        let s = unsafe {
            libc::send(
                fd as libc::c_int,
                chunk.as_ptr().cast(),
                chunk.len(),
                SEND_FLAGS,
            )
        } as isize;
        #[cfg(windows)]
        let s = {
            let len = std::cmp::min(chunk.len(), i32::MAX as usize) as i32;
            unsafe { wsa_send(fd, chunk.as_ptr(), len, 0) as isize }
        };
        if s <= 0 {
            return false;
        }
        total += s as usize;
    }
    true
}

#[cfg(target_os = "linux")]
const SEND_FLAGS: i32 = libc::MSG_NOSIGNAL;
#[cfg(all(unix, not(target_os = "linux")))]
const SEND_FLAGS: i32 = 0;

/// Open a throwaway connection to wake a thread blocked in `accept()`.
pub fn wake_connect(path: &[u8]) {
    #[cfg(unix)]
    {
        let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) };
        if fd >= 0 {
            let addr = sockaddr_un(path);
            unsafe {
                libc::connect(
                    fd,
                    (&addr as *const libc::sockaddr_un).cast(),
                    std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t,
                );
                libc::close(fd);
            }
        }
    }
    #[cfg(windows)]
    {
        if let Ok(fd) = create_socket() {
            let addr = windows_sockaddr(path);
            unsafe {
                wsa_connect(
                    fd,
                    &addr as *const SockaddrUn,
                    std::mem::size_of::<SockaddrUn>() as i32,
                );
            }
            close_fd(fd);
        }
    }
}

#[cfg(windows)]
#[repr(C, align(8))]
struct WsaDataBuf([u8; 512]);

#[cfg(windows)]
#[repr(C)]
struct SockaddrUn {
    sun_family: u16,
    sun_path: [u8; 108],
}

#[cfg(windows)]
fn windows_sockaddr(path: &[u8]) -> SockaddrUn {
    let mut addr = SockaddrUn {
        sun_family: 1,
        sun_path: [0; 108],
    };
    let len = std::cmp::min(path.len(), addr.sun_path.len() - 1);
    addr.sun_path[..len].copy_from_slice(&path[..len]);
    addr
}

#[cfg(windows)]
#[link(name = "ws2_32")]
extern "system" {
    fn WSAStartup(w_version_requested: u16, lp_wsadata: *mut u8) -> i32;
    fn WSACleanup() -> i32;
    fn WSASocketW(
        af: i32,
        socket_type: i32,
        protocol: i32,
        lp_protocol_info: *const std::ffi::c_void,
        group: u32,
        flags: u32,
    ) -> usize;
    #[link_name = "bind"]
    fn wsa_bind(s: usize, name: *const SockaddrUn, namelen: i32) -> i32;
    #[link_name = "listen"]
    fn wsa_listen(s: usize, backlog: i32) -> i32;
    #[link_name = "accept"]
    fn wsa_accept(s: usize, addr: *mut std::ffi::c_void, addrlen: *mut i32) -> usize;
    #[link_name = "connect"]
    fn wsa_connect(s: usize, name: *const SockaddrUn, namelen: i32) -> i32;
    #[link_name = "recv"]
    fn wsa_recv(s: usize, buf: *mut u8, len: i32, flags: i32) -> i32;
    #[link_name = "send"]
    fn wsa_send(s: usize, buf: *const u8, len: i32, flags: i32) -> i32;
    #[link_name = "shutdown"]
    fn wsa_shutdown(s: usize, how: i32) -> i32;
    #[link_name = "closesocket"]
    fn wsa_closesocket(s: usize) -> i32;
    fn WSAGetLastError() -> i32;
}
