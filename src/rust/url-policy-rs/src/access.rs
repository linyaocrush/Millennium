use super::{guarded_bool, policy, raw_bytes};
use core::ffi::c_char;
use std::panic::catch_unwind;

/// Classify a CEF context as denied (0), web (1), or client (2).
/// # Safety
/// `origin` must contain `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m_url_caller(origin: *const c_char, len: usize, isolated: bool) -> u8 {
    catch_unwind(|| {
        let url = policy::parse(unsafe { raw_bytes(origin.cast(), len) });
        if !url.valid {
            return 0;
        }
        if policy::is_steam_owned(&url.host, true) {
            if url.scheme != b"https" {
                return 0;
            }
            if policy::is_safe_for_js(&url.scheme, &url.host, true) {
                return if url.host == policy::STEAM_LOOPBACK {
                    2
                } else {
                    1
                };
            }
        }
        u8::from(isolated)
    })
    .unwrap_or(0)
}

fn property_path(path: &[u8]) -> bool {
    path.len() <= 256
        && path.split(|&c| c == b'.').all(|part| {
            !part.is_empty()
                && !part[0].is_ascii_digit()
                && !matches!(part, b"constructor" | b"prototype" | b"__proto__")
                && part
                    .iter()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$'))
        })
}

/// Web IPC decision: deny (0), allow (1), or require an enabled plugin (2).
/// # Safety
/// `method` must contain `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m_url_web_message(
    id: i32,
    core: bool,
    method: *const c_char,
    len: usize,
) -> u8 {
    let method = unsafe { raw_bytes(method.cast(), len) };
    match id {
        0 => u8::from(
            !core
                || matches!(
                    method,
                    b"Core_GetSystemColors" | b"Core_LoadQuickCss" | b"Core_GetBackendConfig"
                ),
        ),
        1 => 1,
        2 if !core && property_path(method) => 2,
        3 if !core => 2,
        _ => 0,
    }
}

/// # Safety
/// `name` must contain `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m_url_single_name(name: *const c_char, len: usize) -> u8 {
    guarded_bool(|| {
        let name = unsafe { raw_bytes(name.cast(), len) };
        !matches!(name, b"" | b"." | b"..")
            && !name.iter().any(|c| matches!(c, b'/' | b'\\' | 0))
            && !(cfg!(windows)
                && (name.contains(&b':') || name.ends_with(b".") || name.ends_with(b" ")))
    })
}

/// # Safety
/// `url` must contain `len` readable bytes.
#[no_mangle]
pub unsafe extern "C" fn m_url_origin_len(url: *const c_char, len: usize) -> usize {
    let url = unsafe { raw_bytes(url.cast(), len) };
    let Some(start) = url.windows(3).position(|s| s == b"://") else {
        return 0;
    };
    let start = start + 3;
    start
        + url[start..]
            .iter()
            .take_while(|c| !matches!(c, b'/' | b'?' | b'#'))
            .count()
}

/// Encode a virtual path (slash preserved, space as '+') or a query value.
/// # Safety
/// `value` must contain `len` readable bytes and `out` must be a separate
/// writable buffer of at least `3 * len` bytes.
#[no_mangle]
pub unsafe extern "C" fn m_url_encode(
    value: *const c_char,
    len: usize,
    path: bool,
    out: *mut c_char,
) -> usize {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut n = 0;
    for &c in unsafe { raw_bytes(value.cast(), len) } {
        if path && c == b' ' {
            unsafe { out.add(n).write(b'+' as c_char) };
            n += 1;
        } else if c.is_ascii_alphanumeric()
            || matches!(c, b'-' | b'_' | b'.' | b'~')
            || (path && c == b'/')
        {
            unsafe { out.add(n).write(c as c_char) };
            n += 1;
        } else {
            let encoded = [b'%', HEX[(c >> 4) as usize], HEX[(c & 15) as usize]];
            unsafe {
                out.add(n)
                    .cast::<u8>()
                    .copy_from_nonoverlapping(encoded.as_ptr(), 3)
            };
            n += 3;
        }
    }
    n
}

/// Decode a virtual path in place, ignoring malformed percent signs as before.
/// # Safety
/// `data` must point to `len` exclusively accessible, initialized bytes.
#[no_mangle]
pub unsafe extern "C" fn m_url_decode_path(data: *mut c_char, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    let bytes = unsafe { std::slice::from_raw_parts_mut(data.cast::<u8>(), len) };
    let (mut read, mut written) = (0, 0);
    while read < len {
        let c = bytes[read];
        read += 1;
        bytes[written] = match c {
            b'+' => b' ',
            b'%' => {
                let Some([a, b]) = bytes.get(read..read + 2) else {
                    continue;
                };
                let (Some(hi), Some(lo)) = ((*a as char).to_digit(16), (*b as char).to_digit(16))
                else {
                    continue;
                };
                read += 2;
                (hi * 16 + lo) as u8
            }
            _ => c,
        };
        written += 1;
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn property_components() {
        assert!(property_path(b"$plugin._action2"));
        assert!(property_path(&[b'a'; 256]));
        assert!(!property_path(&[b'a'; 257]));
        for path in [
            "",
            "a.",
            "a..b",
            "a.1",
            "a.prototype.b",
            "constructor",
            "__proto__.x",
        ] {
            assert!(!property_path(path.as_bytes()));
        }
    }
    #[test]
    fn query_bytes() {
        let text = "中 &~";
        let mut out = vec![0u8; text.len() * 3];
        let n = unsafe {
            m_url_encode(
                text.as_ptr().cast(),
                text.len(),
                false,
                out.as_mut_ptr().cast(),
            )
        };
        assert_eq!(&out[..n], b"%E4%B8%AD%20%26~");
    }
}
