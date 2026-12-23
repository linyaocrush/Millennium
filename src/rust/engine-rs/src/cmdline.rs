//! Platform-specific command-line argument lookup.
//!
//! Mirrors the original `src/engine/cmdline_api.cc`:
//!
//! - Windows: `GetCommandLineW` + `CommandLineToArgvW`, comparing each UTF-16
//!   argument against the widened bytes of the requested argument (the C++
//!   implementation widened each byte 1:1, so non-ASCII bytes widen verbatim).
//! - Linux: loads `Plat_CommandLineParamExists` from `libtier0_s.so`.
//! - macOS: `_NSGetArgc` / `_NSGetArgv`.
//!
//! Returns `1` when present, `0` when absent, `-1` when the platform loader
//! failed to open its library, and `-2` when the platform symbol is missing.

/// Query whether the current process command line contains `target`.
///
/// Returns `1` when present, `0` when absent, `-1`/`-2` on tier0 loader failures.
///
/// # Safety
///
/// `target` must point to `target_len` readable bytes (may be null when 0).
#[no_mangle]
pub unsafe extern "C" fn m_cmdline_has_argument(target: *const u8, target_len: usize) -> i32 {
    let target = if target_len == 0 {
        &[][..]
    } else if target.is_null() {
        return 0;
    } else {
        // SAFETY: pointer/length contract documented on the function.
        unsafe { core::slice::from_raw_parts(target, target_len) }
    };
    platform_has_argument(target)
}

#[cfg(windows)]
fn platform_has_argument(target: &[u8]) -> i32 {
    use core::ffi::c_void;

    #[link(name = "shell32")]
    extern "system" {
        fn CommandLineToArgvW(cmd_line: *const u16, argc: *mut i32) -> *mut *mut u16;
    }
    extern "system" {
        fn GetCommandLineW() -> *const u16;
        fn LocalFree(hmem: *mut c_void) -> *mut c_void;
    }

    let target: Vec<u16> = target.iter().map(|&byte| u16::from(byte)).collect();
    let mut argc = 0i32;
    // SAFETY: GetCommandLineW returns a process-lifetime NUL-terminated string.
    let argv = unsafe { CommandLineToArgvW(GetCommandLineW(), &mut argc) };
    if argv.is_null() {
        return 0;
    }
    let mut found = false;
    for i in 0..argc.max(0) as usize {
        // SAFETY: argv points to argc NUL-terminated UTF-16 strings.
        let arg = unsafe { *argv.add(i) };
        if arg.is_null() {
            continue;
        }
        let mut len = 0usize;
        // SAFETY: arg is NUL-terminated.
        while unsafe { *arg.add(len) } != 0 {
            len += 1;
        }
        // SAFETY: `len` code units were just scanned.
        if unsafe { core::slice::from_raw_parts(arg, len) } == target.as_slice() {
            found = true;
            break;
        }
    }
    // SAFETY: argv was returned by CommandLineToArgvW.
    unsafe { LocalFree(argv.cast()) };
    i32::from(found)
}

#[cfg(all(unix, not(target_os = "macos")))]
fn platform_has_argument(target: &[u8]) -> i32 {
    // Replicate C `c_str()`: use bytes up to the first NUL.
    let truncated = match target.iter().position(|&b| b == 0) {
        Some(pos) => &target[..pos],
        None => target,
    };
    let mut c_string = Vec::with_capacity(truncated.len() + 1);
    c_string.extend_from_slice(truncated);
    c_string.push(0);

    let lib_name = b"libtier0_s.so\0";
    // SAFETY: NUL-terminated strings are valid for the duration of the call.
    let handle = unsafe { libc::dlopen(lib_name.as_ptr().cast(), libc::RTLD_NOW) };
    if handle.is_null() {
        return -1;
    }
    let symbol_name = b"Plat_CommandLineParamExists\0";
    // SAFETY: handle is an open dlopen handle and the symbol name is NUL-terminated.
    let symbol = unsafe { libc::dlsym(handle, symbol_name.as_ptr().cast()) };
    if symbol.is_null() {
        // SAFETY: handle is open and not used afterwards.
        unsafe { libc::dlclose(handle) };
        return -2;
    }
    // SAFETY: the Steam tier0 exported symbol has this C signature.
    let func: unsafe extern "C" fn(*const libc::c_char) -> bool =
        unsafe { core::mem::transmute(symbol) };
    // SAFETY: c_string is NUL-terminated.
    let result = unsafe { func(c_string.as_ptr().cast()) };
    // SAFETY: handle is open and no longer used.
    unsafe { libc::dlclose(handle) };
    i32::from(result)
}

#[cfg(target_os = "macos")]
fn platform_has_argument(target: &[u8]) -> i32 {
    extern "C" {
        fn _NSGetArgc() -> *mut libc::c_int;
        fn _NSGetArgv() -> *mut *mut *mut libc::c_char;
    }
    // SAFETY: both libSystem accessors return process-lifetime pointers.
    let argc = unsafe { _NSGetArgc() };
    let argv = unsafe { _NSGetArgv() };
    if argc.is_null() || argv.is_null() || unsafe { *argv }.is_null() {
        return 0;
    }
    let count = unsafe { *argc };
    let args = unsafe { *argv };
    let target_truncated = match target.iter().position(|&b| b == 0) {
        Some(pos) => &target[..pos],
        None => target,
    };
    for i in 1..count {
        // SAFETY: args has `count` entries of NUL-terminated C strings.
        let arg = unsafe { *args.add(i as usize) };
        if arg.is_null() {
            continue;
        }
        let mut len = 0usize;
        // SAFETY: arg is NUL-terminated.
        while unsafe { *arg.add(len) } != 0 {
            len += 1;
        }
        let bytes = unsafe { core::slice::from_raw_parts(arg.cast::<u8>(), len) };
        if bytes == target_truncated {
            return 1;
        }
    }
    0
}

#[cfg(not(any(windows, unix)))]
fn platform_has_argument(_target: &[u8]) -> i32 {
    0
}

#[cfg(test)]
mod tests {
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn missing_tier0_reports_loader_failure() {
        // The test binary runs outside Steam, so libtier0_s.so is unavailable.
        let status = super::m_cmdline_has_argument(b"-steam".as_ptr(), 6);
        assert_eq!(status, -1);
    }
}
