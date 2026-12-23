//! OS CSPRNG token generation and constant-time comparison.

use core::ffi::c_char;
use m_ffi::{guard_ffi, write_output, MError};
use std::sync::OnceLock;

#[cfg(unix)]
fn fill_from_urandom(out: &mut [u8]) -> Result<(), String> {
    let path = b"/dev/urandom\0";
    let mut filled = 0usize;
    // SAFETY: `path` is a NUL-terminated C string.
    let fd = unsafe { libc::open(path.as_ptr().cast(), libc::O_RDONLY | libc::O_CLOEXEC) };
    if fd < 0 {
        return Err("unable to open /dev/urandom while generating authentication token".into());
    }
    while filled < out.len() {
        // SAFETY: `out[filled..]` is writable and `fd` is an open descriptor.
        let n = unsafe { libc::read(fd, out[filled..].as_mut_ptr().cast(), out.len() - filled) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            // SAFETY: `fd` was opened above and is not closed elsewhere.
            unsafe { libc::close(fd) };
            return Err("failed to read /dev/urandom while generating authentication token".into());
        }
        if n == 0 {
            // SAFETY: `fd` was opened above and is not closed elsewhere.
            unsafe { libc::close(fd) };
            return Err(
                "unexpected EOF from /dev/urandom while generating authentication token".into(),
            );
        }
        filled += n as usize;
    }
    // SAFETY: `fd` was opened above and is not closed elsewhere.
    unsafe { libc::close(fd) };
    Ok(())
}

#[cfg(windows)]
fn fill_secure_random(out: &mut [u8]) -> Result<(), String> {
    #[link(name = "bcrypt")]
    extern "system" {
        fn BCryptGenRandom(
            h_algorithm: *mut core::ffi::c_void,
            pb_buffer: *mut u8,
            cb_buffer: u32,
            dw_flags: u32,
        ) -> i32;
    }
    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 0x0000_0002;
    let mut filled = 0usize;
    while filled < out.len() {
        let chunk = core::cmp::min(out.len() - filled, u32::MAX as usize);
        // SAFETY: the output slice is valid writable memory for `chunk` bytes.
        let status = unsafe {
            BCryptGenRandom(
                core::ptr::null_mut(),
                out.as_mut_ptr().add(filled),
                chunk as u32,
                BCRYPT_USE_SYSTEM_PREFERRED_RNG,
            )
        };
        if status < 0 {
            return Err("BCryptGenRandom failed while generating authentication token".into());
        }
        filled += chunk;
    }
    Ok(())
}

#[cfg(all(
    unix,
    any(
        target_os = "macos",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    )
))]
fn fill_secure_random(out: &mut [u8]) -> Result<(), String> {
    // SAFETY: `out` is valid writable memory for its full length.
    unsafe { libc::arc4random_buf(out.as_mut_ptr().cast(), out.len()) };
    Ok(())
}

#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "freebsd",
        target_os = "openbsd",
        target_os = "netbsd"
    ))
))]
fn fill_secure_random(out: &mut [u8]) -> Result<(), String> {
    let mut filled = 0usize;

    #[cfg(target_os = "linux")]
    while filled < out.len() {
        // SAFETY: `out[filled..]` is valid writable memory.
        let n =
            unsafe { libc::getrandom(out.as_mut_ptr().add(filled).cast(), out.len() - filled, 0) };
        if n < 0 {
            let err = std::io::Error::last_os_error();
            if err.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            break;
        }
        if n == 0 {
            break;
        }
        filled += n as usize;
    }

    if filled < out.len() {
        return fill_from_urandom(&mut out[filled..]);
    }
    Ok(())
}

#[cfg(not(any(windows, unix)))]
fn fill_secure_random(_out: &mut [u8]) -> Result<(), String> {
    Err("no secure random source is available on this platform".into())
}

fn build_random_string(length: usize) -> Result<Vec<u8>, MError> {
    const CHARSET: &[u8] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";
    let charset_size = CHARSET.len() as u32;
    // Largest multiple of charset_size that fits in a byte; bytes >= limit are rejected.
    let rejection_limit = (256u32 - (256u32 % charset_size)) as u8;

    let mut token = Vec::new();
    token
        .try_reserve_exact(length)
        .map_err(|_| MError::nomem("failed to allocate authentication token"))?;
    let mut buffer = [0u8; 64];
    while token.len() < length {
        fill_secure_random(&mut buffer).map_err(MError::internal)?;
        for &byte in &buffer {
            if byte >= rejection_limit {
                continue;
            }
            token.push(CHARSET[(byte as u32 % charset_size) as usize]);
            if token.len() == length {
                break;
            }
        }
    }
    Ok(token)
}

static AUTH_TOKEN: OnceLock<Result<Vec<u8>, MError>> = OnceLock::new();
static SCRAMBLED_API_PATH_TOKEN: OnceLock<Result<Vec<u8>, MError>> = OnceLock::new();

fn token_from(
    cell: &'static OnceLock<Result<Vec<u8>, MError>>,
    length: usize,
) -> Result<Vec<u8>, MError> {
    match cell.get_or_init(|| build_random_string(length)) {
        Ok(token) => Ok(token.clone()),
        Err(err) => Err(MError::new(err.code, err.message.clone())),
    }
}

fn write_bytes_out(
    bytes: Vec<u8>,
    out_data: *mut *mut u8,
    out_len: *mut usize,
) -> Result<(), MError> {
    if out_data.is_null() || out_len.is_null() {
        return Err(MError::invalid_input("output pointer is null"));
    }
    // SAFETY: both output pointers were checked for null above.
    unsafe { write_output(bytes, out_data, out_len) };
    Ok(())
}

/// Build a random alphanumeric string of the requested length.
///
/// # Safety
///
/// `out_data`/`out_len` must be valid writable pointers and `err_buf` valid
/// or null when `err_cap == 0`.
#[no_mangle]
pub unsafe extern "C" fn m_auth_build_random_string(
    length: usize,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input("output pointer is null"));
        }
        // SAFETY: checked above.
        unsafe {
            *out_data = core::ptr::null_mut();
            *out_len = 0;
        }
        let token = build_random_string(length)?;
        write_bytes_out(token, out_data, out_len)
    })
}

/// Fetch the per-session token: `0` = auth token (128 chars), `1` = scrambled
/// API path token (32 chars). The token is generated once per process.
///
/// # Safety
///
/// Same as [`m_auth_build_random_string`].
#[no_mangle]
pub unsafe extern "C" fn m_auth_get_token(
    kind: u32,
    out_data: *mut *mut u8,
    out_len: *mut usize,
    err_buf: *mut c_char,
    err_cap: usize,
) -> i32 {
    guard_ffi(err_buf, err_cap, || {
        if out_data.is_null() || out_len.is_null() {
            return Err(MError::invalid_input("output pointer is null"));
        }
        // SAFETY: checked above.
        unsafe {
            *out_data = core::ptr::null_mut();
            *out_len = 0;
        }
        let token = match kind {
            0 => token_from(&AUTH_TOKEN, 128)?,
            1 => token_from(&SCRAMBLED_API_PATH_TOKEN, 32)?,
            _ => return Err(MError::invalid_input("unknown authentication token kind")),
        };
        write_bytes_out(token, out_data, out_len)
    })
}

/// Constant-time byte comparison. Returns `1` when equal, `0` otherwise.
///
/// # Safety
///
/// When `lhs_len`/`rhs_len` are non-zero the corresponding pointers must be
/// readable for that many bytes.
#[no_mangle]
pub unsafe extern "C" fn m_auth_constant_time_equals(
    lhs: *const u8,
    lhs_len: usize,
    rhs: *const u8,
    rhs_len: usize,
) -> u8 {
    let lhs = if lhs_len == 0 {
        &[][..]
    } else if lhs.is_null() {
        return 0;
    } else {
        // SAFETY: pointer/length contract documented above.
        unsafe { core::slice::from_raw_parts(lhs, lhs_len) }
    };
    let rhs = if rhs_len == 0 {
        &[][..]
    } else if rhs.is_null() {
        return 0;
    } else {
        // SAFETY: pointer/length contract documented above.
        unsafe { core::slice::from_raw_parts(rhs, rhs_len) }
    };

    let mut diff = lhs.len() ^ rhs.len();
    let max_len = core::cmp::max(lhs.len(), rhs.len());
    for i in 0..max_len {
        let a = lhs.get(i).copied().unwrap_or(0);
        let b = rhs.get(i).copied().unwrap_or(0);
        diff |= usize::from(a ^ b);
        core::hint::black_box(diff);
    }
    u8::from(diff == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn random_strings_use_expected_charset_and_length() {
        for length in [0usize, 1, 17, 128] {
            let token = build_random_string(length).unwrap();
            assert_eq!(token.len(), length);
            assert!(token.iter().all(|b| b.is_ascii_alphanumeric()));
        }
        let a = build_random_string(32).unwrap();
        let b = build_random_string(32).unwrap();
        assert_ne!(a, b);
    }

    #[test]
    fn constant_time_equals_matches_semantics() {
        let eq = |a: &[u8], b: &[u8]| unsafe {
            m_auth_constant_time_equals(a.as_ptr(), a.len(), b.as_ptr(), b.len())
        };
        assert_eq!(eq(b"", b""), 1);
        assert_eq!(eq(b"abc", b"abc"), 1);
        assert_eq!(eq(b"abc", b"abd"), 0);
        assert_eq!(eq(b"abc", b"ab"), 0);
        assert_eq!(eq(b"ab", b"abc"), 0);
        assert_eq!(eq(&[0], &[0, 0]), 0);
    }

    #[test]
    fn tokens_are_stable_and_sized() {
        let token = token_from(&AUTH_TOKEN, 128).unwrap();
        assert_eq!(token.len(), 128);
        assert_eq!(token_from(&AUTH_TOKEN, 128).unwrap(), token);
        let scrambled = token_from(&SCRAMBLED_API_PATH_TOKEN, 32).unwrap();
        assert_eq!(scrambled.len(), 32);
        assert_ne!(token, scrambled);
    }

    #[test]
    fn ffi_rejects_null_output_and_unknown_token_kind() {
        let mut err = [0i8; 128];
        let status = unsafe {
            m_auth_build_random_string(
                8,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                err.as_mut_ptr(),
                err.len(),
            )
        };
        assert_eq!(status, m_ffi::M_ERR_INVALID_INPUT);

        let mut data: *mut u8 = core::ptr::null_mut();
        let mut len = 0usize;
        let status =
            unsafe { m_auth_get_token(7, &mut data, &mut len, err.as_mut_ptr(), err.len()) };
        assert_eq!(status, m_ffi::M_ERR_INVALID_INPUT);
        assert!(data.is_null());
    }
}
